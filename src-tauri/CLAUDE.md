# Backend rules (Rust / Tauri)

Applies to all **new or touched** code. Existing modules (`rusqlite`, ad-hoc graphs) are legacy:
migrate them when you touch them, don't refactor unrelated code in the same PR.

## 1. Principles
- **SOLID**: one responsibility per type/module; depend on traits, not concrete types
  (e.g. `Chat` for LLMs, repositories for DB); inject dependencies via constructors.
- **DRY**: no duplicated logic. Search for an existing helper before writing one; if two places
  need the same code, move it to `shared/` or the module's service.
- Small functions, early returns, `Result<T, AppError>` everywhere — no `unwrap()` outside tests.
- **One main type per file**: each struct/trait (with its `impl`s) gets its own file, named after it
  in `snake_case` (`Flow` → `flow.rs`). `mod.rs` only declares and re-exports.

## 2. Module layout (NestJS-style)
One folder per feature under `src/modules/`. Each module owns its layers:

```
src/
  lib.rs              # app setup, registers commands from each module
  shared/             # error, db connection, config, utils used by 2+ modules
  entities/           # SeaORM entities (generated/maintained, one file per table)
  ai_kit/             # one file per type (see §4)
    mod.rs  prompt.rs  tool.rs  agent.rs  step.rs  flow.rs  flow_ctx.rs
    steps/            # agent_step.rs, fn_step.rs, parallel_step.rs
    testing/          # fakes shared by all tests (see §6)
  modules/
    library/
      mod.rs          # pub use; nothing else
      commands.rs     # "controller": #[tauri::command] only — parse input, call service, map output
      service.rs      # business logic; no Tauri types, no SQL
      repo.rs         # DB access via SeaORM only
      dto.rs          # serde input/output structs for commands
      flows/          # AI flows of this module (config only, see §4)
```

Rules:
- `commands` → `service` → `repo`. Never skip a layer or call upward.
- Modules talk to each other through the other module's **service**, never its repo.
- DTOs are the only types crossing the Tauri boundary; entities stay inside repo/service.

## 3. Database — SeaORM
- ORM: **SeaORM** (`sea-orm`, `sea-orm-migration`). Entities are the models. Supports SQLite (app)
  and Postgres (server) with the same code.
- All DB access goes through `repo.rs` using SeaORM entities/`ActiveModel`. No raw SQL strings
  unless SeaORM cannot express it (then use `Statement` inside the repo, with a short comment why).
- Schema changes = a new migration in `src-tauri/migration/`. Never edit an applied migration.
- Transactions are opened in the service (`db.transaction(...)`), repos accept `&impl ConnectionTrait`.

```rust
// repo.rs
pub struct ChapterRepo;
impl ChapterRepo {
    pub async fn by_novel(db: &impl ConnectionTrait, novel_id: i64) -> Result<Vec<chapter::Model>, AppError> {
        Ok(chapter::Entity::find()
            .filter(chapter::Column::NovelId.eq(novel_id))
            .order_by_asc(chapter::Column::Index)
            .all(db)
            .await?)
    }
}
```

## 4. AI work — `ai_kit` (Agent, Tool, Prompt, Flow, Step)
Every AI feature (translate, wiki, smart merge, ...) is a **Flow** of **Steps**. The engine
(`ai_kit`) is written once; a new flow only configures prompts, tools and steps.

```rust
// ai_kit — shared, do not copy per feature
pub struct Prompt { pub name: &'static str, pub system: String, pub user: String } // {{var}} templates

pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;              // snake_case, English
    fn schema(&self) -> serde_json::Value;       // OpenAI function schema
    fn run(&self, args: serde_json::Value, ctx: &mut FlowCtx) -> Result<serde_json::Value, AppError>;
}

pub struct Agent { pub prompt: Prompt, pub tools: Vec<Arc<dyn Tool>>, pub llm: Arc<dyn Chat>, pub max_turns: u8 }

pub trait Step: Send + Sync {
    fn name(&self) -> &'static str;
    fn run(&self, ctx: &mut FlowCtx) -> Result<StepOutcome, AppError>;
}
pub enum StepOutcome { Next, Goto(&'static str), Done }

pub struct FlowCtx { pub vars: serde_json::Map<String, serde_json::Value>, pub trace: Vec<StepTrace> }
pub struct StepTrace { pub step: &'static str, pub input: Value, pub output: Value, pub ms: u64 }

pub struct Flow { pub name: &'static str, pub steps: Vec<Box<dyn Step>> }
impl Flow { pub fn run(&self, ctx: &mut FlowCtx) -> Result<(), AppError> { /* loop + trace */ } }
```

Built-in steps live in `ai_kit` (`AgentStep`, `FnStep`, `ParallelStep`, ...). A feature flow:

```rust
// modules/library/flows/translate.rs — config only
pub fn translate_flow(llm: Arc<dyn Chat>, repo: Arc<WikiRepo>) -> Flow {
    Flow {
        name: "translate_chapter",
        steps: vec![
            Box::new(FnStep::new("load_glossary", load_glossary(repo.clone()))),
            Box::new(AgentStep::new("translate", Agent {
                prompt: prompts::translate(),
                tools: vec![Arc::new(LookupTerm::new(repo))],
                llm,
                max_turns: 4,
            })),
            Box::new(FnStep::new("save_result", save_result)),
        ],
    }
}
```

Rules:
- Prompts live in `flows/prompts.rs` (or `.md` via `include_str!`), never inline in logic.
- One tool = one struct implementing `Tool`; reuse tools across flows.
- Steps read/write only `FlowCtx.vars`; no hidden global state.
- Every step is traced (`StepTrace`) so a run can be inspected/replayed when debugging.
- Each flow has at least one test running it end to end with `FakeChat` (§6).

## 5. Comments & naming
- English only. Function/tool/step names in English (`snake_case` fn, `PascalCase` types).
- Doc comment (`///`) one line on public items when the name is not enough. No line-by-line comments.
- `// why:` style notes only for non-obvious decisions or workarounds.

## 6. Tests
- Every file has its own unit tests **at the bottom of the same file**:
  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;
      use crate::ai_kit::testing::{FakeChat, FakeTool, test_db};
      // ...
  }
  ```
- Tests reuse the real base types (`Flow`, `Step`, `Agent`, `Tool`, repos) plus shared fakes from
  `ai_kit/testing/` (`FakeChat` with scripted replies, `FakeTool`, `test_db()` = in-memory SQLite
  with migrations). Never re-define a fake inside one test file; add it to `testing/` instead.
- Fakes implement the same traits as production code, so a trait change breaks the fake at
  compile time, not silently at runtime.
- `testing/` is `#[cfg(test)]`-only. Test names describe behavior: `skips_step_when_cached`.
- No separate test files or `tests/` folder: every test, including end-to-end flow tests, lives in
  the `mod tests` of the file it covers. `testing/` holds only shared fakes, never tests.

## 7. Before a PR
`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass. Keep PRs to one feature/module.

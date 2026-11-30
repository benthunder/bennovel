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

## 2. Module layout (clean architecture, NestJS-style modules)
One folder per feature under `src/modules/`. The core of a module (service, ports, dto) knows
nothing about Tauri, HTTP or SQL; **adapters** at the edge connect it to the outside:
- **inbound adapters** call the service: Tauri commands today, HTTP (axum) / CLI later.
- **outbound adapters** implement the module's **ports** (traits): SeaORM repos for the DB,
  `ai_kit::Chat` for LLMs.

```
src/
  lib.rs              # app setup, registers each module's tauri commands
  shared/             # AppError, db connect, library_file, helpers used by 2+ modules
  entities/           # SeaORM entities (one file per table)
  ai_kit/             # one file per type (see §4); `Chat` is the LLM port
    mod.rs  prompt.rs  tool.rs  agent.rs  step.rs  flow.rs  flow_ctx.rs ...
    steps/            # agent_step.rs, fn_step.rs, ...
    testing/          # fakes shared by all tests (see §6)
  modules/
    replace_rules/                    # reference module
      mod.rs                          # declares + re-exports; nothing else
      dto.rs                          # serde input/output of the use cases
      service.rs                      # use cases; depends on ports only (generic `R: Port`)
      ports/replace_rules_repo.rs     # outbound port (trait)
      adapters/
        tauri_commands.rs             # inbound: #[tauri::command] only — build service, call it
        sea_orm_replace_rules_repo.rs # outbound: port implemented with SeaORM
        (http_routes.rs)              # inbound, when a server needs it
      flows/                          # AI flows of this module (config only, see §4)
```

Rules:
- Dependencies point inward: `adapters` → `service` → `ports`. The core never imports
  `tauri`, `axum` or `sea_orm`; only adapters (and `entities/`, `shared/` db helpers) do.
- Inbound adapters only map request → dto → service call → response. No logic, so a new
  adapter (HTTP, CLI) reuses the same service unchanged.
- A port is a trait owned by the module that needs it; its async methods return
  `impl Future<Output = ...> + Send`. Services take ports as generics (`Service<R: Repo>`).
- Modules talk to each other through the other module's **service**, never its adapters.
- DTOs are the only types crossing an adapter boundary; entities stay inside outbound adapters.
- Tauri-only helpers (`shared::user_db`, which needs an `AppHandle`) are used by inbound
  Tauri adapters only.

## 3. Database — SeaORM
- ORM: **SeaORM** (`sea-orm`, `sea-orm-migration`). Entities are the models. Supports SQLite (app)
  and Postgres (server) with the same code.
- All DB access goes through outbound repo adapters using SeaORM entities/`ActiveModel`. No raw SQL strings
  unless SeaORM cannot express it (then use `Statement` inside the adapter, with a short comment why).
- Schema changes = a new migration in `src-tauri/migration/`. Never edit an applied migration.
  Until the SeaORM baseline migration lands, the schema is still owned by `library/db.rs`
  (`shared::connect` runs it before opening SeaORM).
- Transactions are opened in the service through a port method; adapters accept `&impl ConnectionTrait`.

```rust
// adapters/sea_orm_chapter_repo.rs
impl ChapterRepo for SeaOrmChapterRepo {
    async fn by_novel(&self, novel_id: i64) -> Result<Vec<Chapter>, AppError> {
        Ok(chapter::Entity::find()
            .filter(chapter::Column::NovelId.eq(novel_id))
            .order_by_asc(chapter::Column::Number)
            .all(&self.db)
            .await?
            .into_iter()
            .map(Chapter::from)
            .collect())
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
      use crate::ai_kit::testing::{FakeChat, FakeTool, seed_book, test_db};
      // ...
  }
  ```
- Tests reuse the real base types (`Flow`, `Step`, `Agent`, `Tool`, SeaORM adapters) plus shared fakes
  from `ai_kit/testing/` (`FakeChat` with scripted replies, `FakeTool`, `test_db()` = a fresh migrated
  SQLite file, `seed_book()`). Async tests use `#[tokio::test]`. Never re-define a fake inside one test file; add it to `testing/` instead.
- Fakes implement the same traits as production code, so a trait change breaks the fake at
  compile time, not silently at runtime.
- `testing/` is `#[cfg(test)]`-only. Test names describe behavior: `skips_step_when_cached`.
- No separate test files or `tests/` folder: every test, including end-to-end flow tests, lives in
  the `mod tests` of the file it covers. `testing/` holds only shared fakes, never tests.

## 7. Before a PR
`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass. Keep PRs to one feature/module.

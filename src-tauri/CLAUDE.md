# Backend rules (Rust / Tauri)

Applies to all **new or touched** code. Existing modules (`rusqlite`, ad-hoc graphs) are legacy:
migrate them when you touch them, don't refactor unrelated code in the same PR.

Target (decided): no `rusqlite` in business code and no `rust-langgraph`. rusqlite stays only
inside SQLite-specific adapters (backup: VACUUM INTO / backup API; loading sqlite-vec);
AI flows use `ai_kit` only. Don't add new uses of either.

## 1. Principles
- **SOLID**: one responsibility per type/module; depend on traits, not concrete types
  (e.g. `Chat` for LLMs, repositories for DB); inject dependencies via constructors.
- **DRY**: no duplicated logic. Search for an existing helper before writing one; if two places
  need the same code, move it to `shared/` or the module's service.
- Small functions, early returns, `Result<T, AppError>` everywhere — no `unwrap()` outside tests.
- **One main type per file**: each struct/trait (with its `impl`s) gets its own file, named after it
  in `snake_case` (`Flow` → `flow.rs`). `mod.rs` only declares and re-exports.

## 2. Layout: Cargo workspace + clean architecture
`src-tauri/` is the workspace root (Tauri CLI, CI and Android paths point here). The core and the
adapters live in crates that any app can reuse; today's app is Tauri, a server (axum) comes later.

```
src-tauri/
  Cargo.toml            # [workspace] + the Tauri app package
  crates/
    core/               # bennovel-core: no tauri, sea_orm, axum
      src/ai_kit/       # Prompt, Tool, Agent, Step, Flow, FlowCtx, ...; `Chat` = LLM port (§4)
      src/shared/       # AppError, library_file, now_ms, ...
      src/modules/<feature>/
        mod.rs          # declares + re-exports; nothing else
        dto.rs          # serde input/output of the use cases
        service.rs      # use cases; depends on ports only (generic `R: Port`)
        ports/<x>_repo.rs   # outbound ports (traits)
        flows/          # AI flows of this module (config only, §4)
      src/testing/      # shared fakes: FakeChat, FakeTool, Fake<X>Repo (feature `testing`)
    infra/              # bennovel-infra: outbound adapters
      src/entities/     # SeaORM entities, one file per table
      src/modules/<feature>/sea_orm_<x>_repo.rs   # ports implemented with SeaORM
      src/testing/      # test_db() (tables from entities), seed_*() (feature `testing`)
  src/                  # the Tauri app (bennovel)
    lib.rs              # app setup, registers commands
    shared/             # Tauri-only helpers (user_db: AppHandle → migrated DB)
    modules/<feature>/tauri_commands.rs   # inbound adapters
    library/, book/     # legacy code, migrated module by module
  (apps/server/)        # later: axum inbound adapters over the same core + infra
```

Rules:
- Dependencies point inward: app → infra → core. `core` never depends on tauri, sea_orm or axum;
  only adapters do.
- Inbound adapters only map request → dto → service call → response. No logic, so a new
  adapter (HTTP, CLI) reuses the same service unchanged.
- A port is a trait owned by the core module that needs it; its async methods return
  `impl Future<Output = ...> + Send`. Services take ports as generics (`Service<R: Repo>`).
- Modules talk to each other through the other module's **service**, never its adapters.
- DTOs are the only types crossing an adapter boundary; entities stay inside infra.
- Legacy code (`src/library`, `src/book`) may call core services; core never calls legacy.

## 3. Database — SeaORM
- ORM: **SeaORM** (`sea-orm`, `sea-orm-migration`). Entities are the models. Supports SQLite (app)
  and Postgres (server) with the same code.
- All DB access goes through infra repo adapters using SeaORM entities/`ActiveModel`; map errors
  with `.map_err(db_err)` (the core's `AppError` doesn't know SeaORM). No raw SQL strings
  unless SeaORM cannot express it (then use `Statement` inside the adapter, with a short comment why).
- Schema changes = a new migration in `src-tauri/crates/migration/`. Never edit an applied migration.
  Until the SeaORM baseline migration lands, the schema is still owned by `library/db.rs`
  (the app's `shared::open_library` runs it, then `bennovel_infra::connect`). An app test checks
  every entity reads from a migrated library.
- Transactions are opened in the service through a port method; adapters accept `&impl ConnectionTrait`.

```rust
// crates/infra/src/modules/chapters/sea_orm_chapter_repo.rs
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
    fn run<'a>(&'a self, args: Value, ctx: &'a mut FlowCtx) -> BoxFuture<'a, Result<Value, AppError>>;
}

pub struct Agent { pub prompt: Prompt, pub tools: Vec<Arc<dyn Tool>>, pub llm: Arc<dyn Chat>, pub max_turns: u8 }

pub trait Step: Send + Sync {
    fn name(&self) -> &'static str;
    fn run<'a>(&'a self, ctx: &'a mut FlowCtx) -> BoxFuture<'a, Result<StepOutcome, AppError>>;
}
pub enum StepOutcome { Next, Goto(&'static str), Done }

pub struct FlowCtx { pub vars: serde_json::Map<String, serde_json::Value>, pub trace: Vec<StepTrace> }
pub struct StepTrace { pub step: &'static str, pub input: Value, pub output: Value, pub ms: u64 }

pub struct Flow { pub name: &'static str, pub steps: Vec<Box<dyn Step>> }
impl Flow { pub async fn run(&self, ctx: &mut FlowCtx) -> Result<(), AppError> { /* loop + trace */ } }
// why async: tools and steps call async repo ports. `Chat` stays sync (blocking HTTP),
// so the app runs a flow on a blocking thread (`spawn_blocking` + `block_on`).
```

Built-in steps live in `ai_kit` (`AgentStep`, `FnStep`, `ParallelStep`, ...). A feature flow:

```rust
// crates/core/src/modules/translate/flows/translate.rs — config only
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
- Every file has its own unit tests **at the bottom of the same file** (`#[cfg(test)] mod tests`).
  Async tests use `#[tokio::test]`.
- Core tests use the real base types (`Flow`, `Agent`, services) plus shared fakes from
  `bennovel_core::testing` (`FakeChat` with scripted replies, `FakeTool`, in-memory `Fake<X>Repo`).
- Infra tests use the real SeaORM adapters on `bennovel_infra::testing::test_db()` (a fresh SQLite
  file with every entity's table) and `seed_*()`, including one test running the core service
  through the real adapter.
- Never re-define a fake inside one test file; add it to the crate's `testing/` instead. Fakes
  implement the same traits as production code, so a trait change breaks them at compile time.
- `testing/` is compiled only for tests or with feature `testing`, and holds no tests of its own
  beyond its files' `mod tests`. Test names describe behavior: `skips_step_when_cached`.
- No `tests/` folders: every test lives in the `mod tests` of the file it covers.

## 7. Before a PR
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass. Keep PRs to one feature/module.

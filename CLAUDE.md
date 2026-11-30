# BenNovel — project rules

Novel reader with multi-language AI translation.
- `src/` — React 19 + TypeScript + Vite (mobile/desktop UI; landing page is exported from it).
- `src-tauri/` — Rust backend (Tauri 2). Backend rules: [`src-tauri/CLAUDE.md`](src-tauri/CLAUDE.md).
- Cloud API: Supabase (separate repo `bennovel-backend`).

## Git (gitflow)
- `main` = released code only. `develop` = integration branch; every PR targets `develop`.
- Branch names: `feature/<name>`, `fix/<name>`, `release/<x.y.z>`, `hotfix/<name>`.
- Releases: `release/*` from `develop` → merge to `main` + tag `v<x.y.z>` → merge back to `develop`.
- Hotfix: from `main`, merge to `main` and `develop`.
- One topic per PR. Never push directly to `main`/`develop`.

## Code style (all languages)
- Names (functions, tools, types, files) in English.
- Comments in English, short, only where the "why" is not obvious. No line-by-line or essay comments.
- SOLID + DRY: extract shared logic instead of copy-paste; reuse existing helpers first.

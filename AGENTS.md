# Agent Instructions
Keep security, performance, scalability, and maintainability in mind for consumer release.

## Stack Context
Tauri v2 · Rust 1.75+ · React 19 · Vite · Vanilla CSS Modules (no Tailwind, CRA, or Next.js).

## Context Pointers
- **Cross-module or unfamiliar subsystem** → read [`docs/OVERVIEW.md`](docs/OVERVIEW.md) (system map & contracts).
- **Domain & glossary** → [`CONTEXT.md`](CONTEXT.md) | **Design system** → [`DESIGN.md`](DESIGN.md) | **Layout** → [`ARCHITECTURE.md`](ARCHITECTURE.md)
- **Frontend rules** → [`src/AGENTS.md`](src/AGENTS.md) | **Rust rules** → [`src-tauri/AGENTS.md`](src-tauri/AGENTS.md) | **CSS rules** → [`docs/agents/css_rules.md`](docs/agents/css_rules.md)

## Verification & Gotchas
- **Outside Judge:** Run `npm run check:all` before handoff (and `npm run test:isolated` when touching Rust).
- **Binary lock gotcha:** Never run bare `cargo test` while Kodon is running; use `npm run test:isolated` (`CARGO_TARGET_DIR=target-agent`).
- **Dev isolation:** Use `npm run tauri:dev` (isolated identifier & grayscaled icons; see [ADR 0005](docs/adr/0005-environment-isolation-for-dev-vs-prod.md)), never bare `npm run tauri dev`.
- **Windows plugin junction:** After cloning or moving a worktree, run `npm install` to refresh `tauri-plugin-react-issue-reporter`.

## Boundary Rules (Ask First)
- RULE-A1: **Ask before** modifying `tauri.conf.json`, `package.json`, or `Cargo.toml`. Never install dependencies autonomously.
- RULE-A2: **Ask before** creating new top-level components or pages (verify placement in `ARCHITECTURE.md`).
- RULE-A3: **Ask before** adding new root-level docs. Use `docs/` or update existing files.
- RULE-A4: **Ask before** committing code.

## Shared Rules & Budgets
- Route all Tauri IPC, events, version, and updater calls through [`src/utils/tauri.js`](src/utils/tauri.js).
- Never duplicate utilities (`src/utils/` or Rust modules) or docs (write once, link).
- Keep non-test source files `<=600` lines (review for split at `>250` React / `>300` Rust lines).

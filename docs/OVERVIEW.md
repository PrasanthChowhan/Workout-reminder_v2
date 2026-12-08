# System Overview

## Context Pointers
- **Domain terminology & state machine** → [`CONTEXT.md`](../CONTEXT.md)
- **Component & Rust module layout** → [`ARCHITECTURE.md`](../ARCHITECTURE.md)
- **Design tokens & CSS rules** → [`DESIGN.md`](../DESIGN.md), [`docs/agents/css_rules.md`](agents/css_rules.md)
- **SQLite schema & migrations** → [`docs/agents/database-schema.md`](agents/database-schema.md)
- **Dev vs. Prod isolation** → [`docs/adr/0005-environment-isolation-for-dev-vs-prod.md`](adr/0005-environment-isolation-for-dev-vs-prod.md)
- **CI/CD & release workflows** → [`docs/workflows.md`](workflows.md)

## Subsystems, Contracts & Invariants

| Subsystem | Entry / Owner | Contract & Invariant |
|---|---|---|
| **IPC Bridge** | [`src/utils/tauri.js`](../src/utils/tauri.js) | Single-entry Tauri bridge (`invoke`, `listen`, `getAppVersion`, `checkAppUpdates`); direct `@tauri-apps/*` imports outside this file are banned. |
| **Backend Commands** | [`src-tauri/src/commands/`](../src-tauri/src/commands/) | Thin wrappers (`<=10` lines) delegating to `core/` and `db/` modules; zero `.unwrap()` in production code. |
| **Persistence (SQLite)** | [`src-tauri/src/db/`](../src-tauri/src/db/) & [`src-tauri/src/utils/db/`](../src-tauri/src/utils/db/) | Async `sqlx::SqlitePool`; multi-table writes use transactions; schema versioned via `PRAGMA user_version`. |
| **Sync & OAuth** | [`src-tauri/src/core/sync/`](../src-tauri/src/core/sync/) | PKCE OAuth on ephemeral `127.0.0.1:0` port; refresh token in OS keyring; ZIP snapshots verified by SHA-256. |
| **Timer & Window** | [`src-tauri/src/core/background_loop.rs`](../src-tauri/src/core/background_loop.rs), [`src-tauri/src/system/`](../src-tauri/src/system/) | 1s tokio tick; native `CloseRequested` completes active breaks before hiding window. |
| **Frontend UI** | [`src/components/`](../src/components/) | React 19 + Vanilla CSS Modules; modals wrap `<Modal>`; icons export from `Icons.jsx`. |

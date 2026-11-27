# Project Guidance

This repository is a full-stack Rust workspace built with **Leptos 0.8** (SSR + WASM hydration), **Axum 0.8**, **SeaORM 1.1**, **PostgreSQL / Supabase**, and **Tailwind CSS v4**.

## Workspace Structure

- `crates/domain` — Shared SSR + WASM DTOs, enums, business rules, `AppError`/`AppResult`, and `garde` validation. Must stay free of server-only dependencies (`sea-orm`, `axum`, `reqwest`, `tokio`).
- `crates/entity` — SeaORM 1.1 entity definitions mapped 1:1 to PostgreSQL tables and enums. Do **not** alter schema table names, column names, or enum values without an explicit migration plan.
- `crates/server` — Server-only HTTP middleware/handlers (`http.rs`), `AppState` (`state.rs`), Supabase Auth/Storage client (`supabase.rs`), crypto/PKCE/URL validation (`crypto.rs`), authorization guards (`authz.rs`), and SeaORM repositories (`repo/`).
- `crates/app` — Leptos 0.8 frontend and Axum SSR binary (`main.rs`), server functions (`api.rs`), pages (`pages/`), layout shell (`shell/`), and reusable UI primitives (`ui/`).

## Hard Constraints

1. **SSR + WASM Feature Discipline**: Keep every `server` crate import strictly behind `#[cfg(feature = "ssr")]` or inside `#[server]` bodies. Never enable both `ssr` and `hydrate` at once.
2. **Runtime Preservation**: Keep the single-threaded Tokio runtime (`new_current_thread` with a 16 MiB thread stack) in `crates/app/src/main.rs`.
3. **Transactional Mutations**: Wrap every multi-table write in a SeaORM transaction (`db.begin().await` → `txn.commit().await`).
4. **AuthZ & Error Contract**: Enforce permissions through `crates/server/src/authz.rs` and return `domain::AppResult<T>` from repository functions.
5. **Contract–Client Link Invariant**: `Contracts.client_id` is the sole link between `Projects` and `Clients`. Never soft-delete `Contracts` rows when removing an uploaded PDF; clear file/signature columns and revert `Projects.status` to `Pending` instead.
6. **Clean Browser Resources**: Any client-side `URL.createObjectURL` preview must be revoked on removal, reset, and `on_cleanup`, and `<input type="file">` values must be cleared after handling `on:change`.

## Required Verification Suite

Before finishing any change, verify that all five commands pass with zero warnings:

```bash
cargo fmt --all -- --check
cargo clippy -p domain -p entity -p server --all-targets -- -D warnings
cargo clippy -p app --no-default-features --features ssr -- -D warnings
cargo check -p app --lib --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo test -p domain -p server
```

See [README.md](README.md), [CONTRIBUTING.md](CONTRIBUTING.md), [INFRASTRUCTURE.md](INFRASTRUCTURE.md), and [REASONIX.md](REASONIX.md) for setup, local Docker/Supabase scripts, and architectural invariants.

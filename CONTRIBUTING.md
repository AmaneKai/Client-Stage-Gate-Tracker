# Contributing to Client Stage Gate Tracker

## Architecture Guidelines

1. **Crate Boundaries**
   - `crates/domain`: Pure Rust only (must compile to both native and `wasm32-unknown-unknown`). No database, HTTP, or DOM dependencies.
   - `crates/entity`: SeaORM models matching the existing Supabase PostgreSQL `public` and `auth.users` schema 1:1. Do not alter existing table/column/enum names.
   - `crates/server`: All authorization checks MUST go through `crates/server/src/authz.rs` (`assert_project_access`, `assert_project_staff`, `assert_project_owner`, `assert_project_client`, `assert_staff`, `assert_global_owner`). All multi-table writes (cascading soft deletes, ticket rollups, dual contract approvals, gate decisions) MUST execute inside SeaORM transactions.
   - `crates/app`: Leptos 0.8 SSR + WASM UI. All server RPCs live in `crates/app/src/api.rs` and delegate directly to `crates/server`.

2. **Pre-PR Checklist**
   - `cargo fmt --check`
   - `cargo clippy -p domain -p entity -p server --all-targets -- -D warnings`
   - `cargo clippy -p app --no-default-features --features ssr -- -D warnings`
   - `cargo test -p domain -p server`
   - `cargo leptos build --release`

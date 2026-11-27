# Contributing to Client Stage Gate Tracker

Use this guide to start local dev, follow crate boundaries, add features safely, and pass pull request checks.

## One-Command Local Dev Setup

Use `scripts/dev-up.sh` to run the full stack locally in Docker with no manual Supabase or Rust toolchain setup.

You need:

- Docker running on your machine.
- Node.js (`npx`), `curl`, and `openssl`.

Steps:

1. Start local Supabase, apply `scripts/local-schema.sql`, seed roles and departments, create storage buckets, and start the dev container.

```bash
./scripts/dev-up.sh
```

2. Open `http://localhost:3000/signup/staff` in your browser.
3. Sign up with one of the seeded dev invite codes:
   - Project Owner: `DEVOWNER2026`
   - Project Team: `DEVTEAM22026`
4. Follow live compiler and server logs when needed.

```bash
docker compose --profile dev logs -f dev
```

5. Stop all local dev containers when you finish.

```bash
./scripts/dev-down.sh
```

Warning: Passing `--reset` deletes all local Supabase database data and starts from a clean schema.

To wipe and rebuild the local database from scratch, run:

```bash
./scripts/dev-up.sh --reset
```

The task is done when `http://localhost:3000` loads `/login` and your new staff account opens `/dashboard`.

## Architecture and Crate Boundaries

The workspace has four Rust crates. Each crate has one clear job.

- **`crates/domain`:** Pure Rust types, enums, `garde` validators, `AppError`, date rollups, status rules, and fractional sort keys. Fractional sort keys are short text strings that reorder items without updating siblings. This crate must compile on native targets and `wasm32-unknown-unknown`. Never add database, HTTP, or browser dependencies here.
- **`crates/entity`:** SeaORM 1.1 models mapped 1:1 to `public.*` and `auth.users` in Supabase PostgreSQL. Keep existing table, column, and enum names exact.
- **`crates/server`:** Backend logic only. It holds config (`config.rs`), database pool (`db.rs`), Supabase client (`supabase.rs`), and crypto checks (`crypto.rs`). It also holds Axum middleware (`http.rs`), auth guards (`authz.rs`), and repository modules (`repo/`).
- **`crates/app`:** Leptos 0.8 full-stack web UI. Contains server functions (`api.rs`), routes (`lib.rs`), server entry point (`main.rs`), pages (`pages/`), layout shell (`shell/`), and reusable UI components (`ui/`).

### Feature Flags in `crates/app`

`crates/app` defines two mutually exclusive features: `ssr` (server binary) and `hydrate` (WebAssembly browser library). Neither feature is active by default.

- Always pass `--no-default-features --features ssr` when checking or linting server code in `app`.
- Always pass `--no-default-features --features hydrate --target wasm32-unknown-unknown` when checking browser code in `app`.
- Keep all `server` crate imports inside `#[cfg(feature = "ssr")]` blocks or inside `#[server]` function bodies.

### Single-Threaded Tokio Runtime

`crates/app/src/main.rs` builds a single-threaded Tokio runtime (`new_current_thread`) on a thread with a 16 MiB stack.

Warning: Do not replace `main()` with `#[tokio::main]`. Leptos SSR uses thread-local `SendWrapper` values that panic if another thread drops them. Debug view trees can also overflow the default stack.

## Core Engineering Rules

Follow these rules in every change:

1. **Enforce authorization through `crates/server/src/authz.rs`.** Call `assert_authenticated`, `assert_project_access`, `assert_project_staff`, `assert_project_owner`, `assert_project_client`, `assert_staff`, or `assert_global_owner` in every repository function. Never trust client-supplied IDs without resolving their parent project through the `resolve_*_project` helpers.
2. **Wrap multi-table writes in SeaORM transactions.** Start transactions with `db.begin().await` and finish with `txn.commit().await`. Use them for cascading soft deletes, rollups, contract approvals, gate decisions, and project creation.
3. **Use soft deletes on domain tables.** Set `is_deleted = true` and `deleted_at = Some(now)` instead of deleting rows. Filter reads with `IsDeleted.eq(false)`. Hard-delete join rows (`RoleAssignments`, `TicketAssigned`, `TicketTags`) only when removing a link.
4. **Let PostgreSQL generate UUIDs.** Use `ActiveValue::NotSet` for primary keys on insert. Never generate entity UUIDs in the browser.
5. **Validate inputs with `garde`.** Define input structs in `crates/domain/src/validation.rs` and call `input.validate()` before writing to the database.
6. **Return `domain::AppResult<T>` from server modules.** Map `AppError` to `ServerFnError` in `crates/app/src/api.rs` with `map_err`.
7. **Protect client-only boundaries.** Never send `notes_team` on `VariableDto` to client users. Filter variables to `client_visible = true` for clients.
8. **Verify uploaded files by magic bytes.** Use `validate_image_bytes` and `validate_pdf_bytes` in `crates/server/src/crypto.rs`. Never trust a file extension or `Content-Type` header alone.
9. **Keep `Tickets.workflow_id` and `Contracts.client_id` required.** Every ticket belongs to a workflow, and every project has a client through its contract.

## How to Add a Server Function

Use this procedure to expose a new backend action to the Leptos UI.

You need:

- The request input shape, return DTO (data transfer object), and access rule for the action.

Steps:

1. Define the input struct with `garde::Validate` in `crates/domain/src/validation.rs`.
2. Define the output DTO in `crates/domain/src/dto.rs`. Re-export new modules in `crates/domain/src/lib.rs` if you add a file.
3. Add the business logic function in the matching repository module under `crates/server/src/repo/`.
4. Call the matching guard from `crates/server/src/authz.rs` at the start of the repository function.
5. Validate the input with `input.validate()` and execute multi-table writes inside a SeaORM transaction.
6. Add a `#[server]` wrapper function in `crates/app/src/api.rs`. Call `require_ctx()?` for signed-in endpoints and map errors with `.map_err(map_err)`.
7. Call the new server function from a page or component under `crates/app/src/pages/`.

The task is done when the SSR clippy check, the WebAssembly hydrate check, and unit tests all pass.

## How to Add a New Page and Route

Use this procedure to add a new screen to the browser router.

You need:

- A route path and the required user role.

Steps:

1. Create a new file under `crates/app/src/pages/` and export it in `crates/app/src/pages/mod.rs`.
2. Wrap authenticated pages in `<AppShell>` from `crates/app/src/shell/app_shell.rs`.
3. Register the `<Route>` in `crates/app/src/lib.rs` inside `<Routes>`.
4. Update `AUTH_PAGES` and `is_public` in `crates/app/src/shell/auth_context.rs` if unauthenticated users should access the route.
5. Add a navigation link in `crates/app/src/shell/app_shell.rs` if the page belongs in the left sidebar.
6. Add a section label in `section_label()` in `crates/app/src/shell/app_shell.rs` or call `use_breadcrumbs().set(...)` for custom breadcrumbs.

The task is done when the route renders in SSR and hydrates in the browser without console errors.

## How to Build UI Components and Styles

Keep reusable UI pieces separate from page logic:

- Put shared UI primitives (buttons, badges, cards, inputs, tables, dialogs, toasts, uploads) in `crates/app/src/ui/`.
- Re-export new UI components from `crates/app/src/ui/mod.rs`.
- Use headless interactive primitives from `biji-ui` and Lucide icons from `leptos_icons` with `icondata`.
- Define design tokens, colors, and fonts in `style/globals.css` using Tailwind CSS v4 `@theme` variables.
- Use `tw_merge` when components accept custom `class` overrides.

## How to Update Database Entities

Use this procedure when a table or column changes in Supabase PostgreSQL.

Warning: Do not rename existing tables, columns, or PostgreSQL enum values unless the Supabase database schema changes first. The app runs no automatic migrations.

You need:

- The exact PostgreSQL table name, column types, and enum values from Supabase.

Steps:

1. Update or add the SeaORM model file in `crates/entity/src/`. Set exact `schema_name` and `table_name` attributes.
2. Export any new entity module in `crates/entity/src/lib.rs`.
3. Add or update PostgreSQL enum mappings in `crates/entity/src/sea_orm_active_enums.rs`.
4. Add matching domain enums in `crates/domain/src/enums.rs` and conversion helpers in `crates/server/src/repo/mod.rs`.
5. Update affected repository queries in `crates/server/src/repo/`.

The task is done when `cargo clippy -p domain -p entity -p server --all-targets -- -D warnings` passes.

## How to Write and Run Tests

This workspace tests business logic and server guards without a live database.

- Put pure domain tests (validation, status transitions, date rollups, sort keys, project status) in `crates/domain/tests/domain_tests.rs`.
- Put server tests (auth guards, CSP headers, HMAC invite codes, magic-byte file checks, analytics math) in `crates/server/tests/server_tests.rs`.
- Use `sea_orm::MockDatabase` with `DatabaseBackend::Postgres` to mock database query results in `crates/server/tests/server_tests.rs`.

Run all tests with:

```bash
cargo test -p domain -p server
```

Run a single test by name with:

```bash
cargo test -p server authz_blocks_idor
```

## Pre-Pull-Request Checklist

Run every check below before opening a pull request. The first five commands match `.github/workflows/ci.yml` exactly.

1. Check code formatting.

```bash
cargo fmt --all -- --check
```

2. Run Clippy on the backend and shared crates.

```bash
cargo clippy -p domain -p entity -p server --all-targets -- -D warnings
```

3. Run Clippy on the Leptos SSR target.

```bash
cargo clippy -p app --no-default-features --features ssr -- -D warnings
```

4. Check that the WebAssembly hydrate library compiles.

```bash
cargo check -p app --lib --no-default-features --features hydrate --target wasm32-unknown-unknown
```

5. Run unit and authorization tests.

```bash
cargo test -p domain -p server
```

6. Build the full production bundle when you change UI, routes, assets, or CSS.

```bash
cargo leptos build --release
```

Your branch is ready for review when all six commands exit with status `0` and zero warnings.

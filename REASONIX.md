# REASONIX.md — Client Stage-Gate Tracker

> Canonical project memory for the Rust workspace. Covers stack, workspace
> layout, design rules, and schema invariants. Update as the codebase evolves.

---

## Stack

- **Language & Toolchain**: Rust (edition 2024, `cargo-leptos`)
- **Full-Stack Web**: Leptos 0.8 (SSR + WASM hydration) + Axum 0.8
- **ORM**: SeaORM 1.1 (`crates/entity` mapped 1:1 to PostgreSQL tables/enums)
- **Database & Auth**: PostgreSQL + Supabase Auth (`auth.users` bridged 1:1 to `public."Profiles"`) + Supabase Storage (`contracts`, `images`)
- **Validation**: `garde` (`crates/domain/src/validation.rs`)
- **Styling**: Tailwind CSS v4 (`style/tailwind.css`)

---

## Workspace Layout

| Crate | Purpose |
|---|---|
| `crates/domain` | Pure SSR + WASM types, DTOs, enums, business rules (`rules.rs`), `AppError`/`AppResult`, and `garde` validation inputs |
| `crates/entity` | SeaORM 1.1 entities & PostgreSQL enum definitions (do **not** alter table names, column names, or enum variants) |
| `crates/server` | Server-only Axum routes/middleware (`http.rs`), `AppState` (`state.rs`), Supabase REST/Auth/Storage client (`supabase.rs`), crypto/PKCE/URL helpers (`crypto.rs`), authorization guards (`authz.rs`), and SeaORM repositories (`repo/`) |
| `crates/app` | Leptos 0.8 UI, pages (`pages/`), shell (`shell/`), reusable UI primitives (`ui/`), `#[server]` functions (`api.rs`), and the Axum SSR entrypoint (`main.rs`) |

---

## Non-Negotiable Architecture Rules

1. **Dual-target compilation (`ssr` & `hydrate`)**: Keep all `server` crate imports strictly behind `#[cfg(feature = "ssr")]` or inside `#[server]` function bodies so both `--no-default-features --features ssr` and `--no-default-features --features hydrate --target wasm32-unknown-unknown` compile cleanly.
2. **Single-threaded Tokio runtime with 16 MiB stack**: `crates/app/src/main.rs` intentionally spawns the server on a `new_current_thread` runtime with a 16 MiB stack for Leptos SSR. Do not replace it with a default multi-threaded runtime.
3. **Transactions for multi-table writes**: Wrap all multi-table DB mutations in SeaORM transactions (`db.begin().await` → `txn.commit().await`).
4. **Centralized AuthZ**: Preserve existing authorization guards in `crates/server/src/authz.rs` and return `domain::AppResult<T>` from every repository function.
5. **Storage & URL safety**: Image URLs persisted on tickets, comments, gates, and issues must pass `validate_storage_image_urls` against `{supabase_url}/storage/v1/object/public/images/`. Contract PDFs are uploaded to `{project_id}/{uuid}.pdf` and old storage objects are deleted only after DB commit succeeds.

---

## Key Domain & Schema Rules

1. **Soft deletes**: Domain tables use `is_deleted` + `deleted_at`. Join tables (`RoleAssignments`, `RolePermissions`, `TicketAssigned`, `TicketTags`) are hard-deleted only when the relationship is removed. Soft-deleting an entity does not cascade-delete join rows.
2. **UUIDs originate from the DB** (except generated storage object keys like `{project_id}/{uuid}.pdf`).
3. **TicketAssigned diff-ing**: Updates compute add/remove diffs rather than delete-all/re-insert, preserving original `assigned_date` for unchanged entries.
4. **Contracts are 1:1 with Projects** (`project_id` unique). Blank on project creation (`file_path = NULL`); PO uploads the PDF; both PO and Client sign independently. Deleting a contract clears `file_path`, `contract_name`, and signature fields while keeping `is_deleted = false` so the `Contracts.client_id` link remains intact, and reverts `Projects.status` to `Pending`.
5. **A project always has a client**: The only Clients↔Projects link is `Contracts.client_id`, which is **NOT NULL**. Creating a project unconditionally inserts its contract row, and updating a project's client updates the contract row atomically. Never relax `client_id` to nullable or soft-delete the contract row.
6. **Gates have no name/description**: Identified by `number` only. Approval is recorded via `GateSignatures` (one client signature).
7. **Polymorphic integrity**: `Comments.(parent_type, parent_id)` and `Images.(parent_type, parent_id)` enforce referential integrity at the application layer.
8. **Tickets always belong to a Workflow**: `Tickets.workflow_id` is **NOT NULL**. Subtasks are capped at 1 level deep within the same `workflow_id`.
9. **HistoryEvent `DELETE` action**: Records who **soft-deleted a ticket** (not a profile deletion). `target_profile_id` is meaningful for `ASSIGNED` / `UNASSIGNED` / `WATCHER_CHANGED` only.

---

## Verification Commands

Run all five checks before considering any change complete:

```bash
cargo fmt --all -- --check
cargo clippy -p domain -p entity -p server --all-targets -- -D warnings
cargo clippy -p app --no-default-features --features ssr -- -D warnings
cargo check -p app --lib --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo test -p domain -p server
```

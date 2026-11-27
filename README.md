# Client Stage Gate Tracker

Client Stage Gate Tracker is a full-stack Rust web app for managing client software projects.
It tracks work through six levels: projects, stages, phases, modules, workflows, and tickets.

## Core Features

- **Project hierarchy:** Organize projects into stages, phases, modules, workflows, and tickets.
- **Ticket boards:** Manage tickets on Kanban boards with status tracking (`PENDING`, `IN_PROGRESS`, `FINISHED`) and drag-and-drop updates.
- **Automatic date rollups:** Calculate planned and actual dates up from tickets to workflows, modules, and phases.
- **Stage gate reviews:** Require client approval or rejection at each stage gate after all phases finish.
- **Dual-approval PDF contracts:** Upload one PDF contract per project. Both the Project Owner and the client sign it.
- **Project variables:** Store links, credentials, and repository URLs. Hide team notes from clients automatically.
- **Issue reporting:** Report bugs and feature requests with urgency levels and reproduction steps. Link each issue 1-to-1 with a ticket.
- **Read-only Gantt chart:** View planned and actual schedules across phases, modules, and workflows.
- **Dashboard analytics:** View project progress, weekly ticket velocity, and upcoming deadlines by user role.
- **Role-based access control:** Separate permissions for Project Owners, Project Team staff, and clients.

## Tech Stack

- **Web framework:** Leptos 0.8 with SSR (builds HTML on the server) and WebAssembly (runs code in the browser).
- **HTTP server:** Axum 0.8 on Tokio, with Tower HTTP compression, tracing, body limits, and security headers.
- **Database layer:** SeaORM 1.1 (a Rust tool that maps PostgreSQL tables to Rust structs) over `sqlx-postgres`.
- **Auth and file storage:** Supabase GoTrue REST API and Supabase Storage REST API through `reqwest`.
- **Frontend libraries:** `leptos-fetch`, `leptos-use-*`, `biji-ui`, `leptos_ui`, `tw_merge`, `leptos_icons`, `icondata` (Lucide icons), and Tailwind CSS v4.
- **Validation and security:** `garde` validates inputs on both server and browser. `infer` checks magic bytes (file headers that prove real file types). HMAC-SHA256 hashes invite codes.

## Workspace Layout

```text
Cargo.toml                  # Workspace manifest and cargo-leptos settings
Dockerfile                  # Multi-stage dev and production container build
docker-compose.yml          # Docker Compose config for production and dev
.env.example                # Environment variable template
scripts/
├── dev-up.sh               # One-command local Supabase + Docker dev startup
├── dev-down.sh             # Stops local dev container and Supabase
└── local-schema.sql        # Canonical public schema matching crates/entity
crates/
├── domain/                 # Pure Rust DTOs, enums, validation, date rollups, and sort keys
├── entity/                 # SeaORM 1.1 models mapped 1:1 to public.* and auth.users
├── server/                 # Axum middleware, Supabase clients, auth guards, and repository modules
└── app/                    # Leptos 0.8 SSR server binary and WebAssembly browser library
style/
└── globals.css             # Tailwind CSS v4 theme tokens and base styles
public/
└── assets/logo/            # Static SVG brand assets
```

## Prerequisites

Install these tools before you run the app:

1. Install Rust 1.85 or newer. The workspace uses Rust Edition 2024.
2. Add the formatting, linting, and WebAssembly components.

```bash
rustup component add rustfmt clippy
rustup target add wasm32-unknown-unknown
```

3. Install `cargo-leptos` to build the server, WebAssembly bundle, and CSS together.

```bash
cargo install --locked cargo-leptos
```

4. Install the Tailwind CSS v4 standalone CLI (`tailwindcss`) on your `PATH`.

Warning: `style/globals.css` uses Tailwind CSS v4 syntax (`@import "tailwindcss";`). Tailwind CSS v3 will fail to compile the stylesheet.

5. Create or access a Supabase project with PostgreSQL, Supabase Auth, and Supabase Storage enabled.

## Supabase Setup

This app does not run SQL migrations on startup. Your Supabase project must match the expected schema and settings first.

1. Confirm your PostgreSQL database has the `auth.users` table and all 22 `public` tables defined in `crates/entity/src/`.
2. Confirm your database has all 10 PostgreSQL enums defined in `crates/entity/src/sea_orm_active_enums.rs`.
3. Insert the required role rows into `public."Roles"`:
   - `Project Owner`
   - `Project Team`
   - `Client Viewer`
4. Insert the required department rows into `public."Department"`:
   - `Project Owner`
   - `Project Team`
5. Create two buckets in Supabase Storage:
   - `images`: public bucket for ticket, comment, gate, and issue images.
   - `contracts`: private bucket for project PDF contracts.
6. Add your callback URL to Supabase Auth redirect URLs. For local development, add `http://localhost:3000/signup-callback`.

## Environment Variables

The server loads `.env` at startup and validates all keys in `crates/server/src/config.rs`. Startup stops immediately if a required key is missing or invalid.

The variable names keep the `NEXT_PUBLIC_*` prefix so existing deployment configs work without renaming keys.

| Variable | Required | Default | Purpose |
| --- | --- | --- | --- |
| `DATABASE_URL` | Yes | None | PostgreSQL connection URL for SeaORM. |
| `NEXT_PUBLIC_SUPABASE_URL` | Yes | None | Valid Supabase project URL (no trailing slash needed). |
| `NEXT_PUBLIC_SUPABASE_ANON_KEY` | Yes | None | Supabase public key for Auth API requests. |
| `SUPABASE_SERVICE_ROLE_KEY` | Yes | None | Supabase service role key for Storage API requests. |
| `CLIENT_INVITE_PEPPER` | Production only | Built-in dev string | Secret key for HMAC-SHA256 hashing of invite codes. |
| `PORT` | No | `3000` | Port that the server binds on `0.0.0.0`. |
| `NODE_ENV` | No | `development` | Set to `production` in production. `APP_ENV` also works. |
| `NEXT_PUBLIC_SITE_URL` | No | `http://localhost:<PORT>` | Public site URL used for `/signup-callback` links. |
| `NEXT_PUBLIC_ALLOWED_CONNECT_ORIGINS` | No | Empty | Comma-separated extra origins allowed in CSP `connect-src`. |
| `RUST_LOG` | No | `info` | Log filter for `tracing_subscriber` (for example `server=debug`). |

Warning: Keep `NODE_ENV=development` on `http://localhost:3000`. Setting `NODE_ENV=production` marks session cookies as `Secure`, so browsers drop them over plain HTTP.

Warning: Set a strong `CLIENT_INVITE_PEPPER` before you deploy. The server refuses to start in production if `CLIENT_INVITE_PEPPER` is empty.

## Run in Development

Follow these steps to start the local development server with hot reload.

You need:

- All prerequisites installed.
- A configured Supabase project.

Steps:

1. Copy `.env.example` to `.env`.

```bash
cp .env.example .env
```

2. Fill in `DATABASE_URL`, `NEXT_PUBLIC_SUPABASE_URL`, `NEXT_PUBLIC_SUPABASE_ANON_KEY`, and `SUPABASE_SERVICE_ROLE_KEY` in `.env`.
3. Confirm `NODE_ENV=development` and `PORT=3000` in `.env`.

Warning: Do not run `cargo run -p app --features ssr` directly. That command skips the WebAssembly bundle and Tailwind CSS build, so the browser loads broken assets.

4. Start the development watcher.

```bash
cargo leptos watch
```

5. Open `http://localhost:3000` in your browser.

The task is done when the terminal prints `Listening on http://0.0.0.0:3000` and `/login` renders with full styles.

Note: `cargo leptos watch` also opens port `3001` for automatic browser reload.

### One-Command Local Dev (Docker + Local Supabase)

Use this script to start everything locally without installing Rust, `cargo-leptos`, or Tailwind CSS.

You need:

- Docker running on your machine.
- Node.js (`npx`), `curl`, and `openssl`.

Steps:

1. Run the bootstrap script from the workspace root.

```bash
./scripts/dev-up.sh
```

2. Open `http://localhost:3000/signup/staff` in your browser.
3. Sign up using `DEVOWNER2026` (Project Owner) or `DEVTEAM22026` (Project Team).
4. Stop everything later with `./scripts/dev-down.sh`, or wipe and recreate the local database with `./scripts/dev-up.sh --reset`.

### Run Development in Docker (Hosted Supabase)

Use Docker Compose directly if you already have a hosted Supabase project in `.env`.

1. Copy `.env.example` to `.env` and fill in your Supabase and database values.
2. Start the hot-reload container.

```bash
docker compose --profile dev up --build dev
```

3. Open `http://localhost:3000` in your browser.

## Build and Run for Production

Follow these steps to compile and run the optimized release bundle.

You need:

- All prerequisites installed (or Docker installed for container builds).
- Production `.env` values or environment variables, including `NODE_ENV=production` and `CLIENT_INVITE_PEPPER`.
- An HTTPS reverse proxy in front of the server, because production sets `Secure` session cookies.

### Option A: Build and Run with Docker

1. Build and start the production container.

```bash
docker compose up --build app
```

2. Or build the image directly for a container registry or cloud host.

```bash
docker build -t client-stage-gate-tracker:latest .
docker run --rm --env-file .env -p 3000:3000 client-stage-gate-tracker:latest
```

### Option B: Build and Run on the Host

1. Build the server binary, WebAssembly bundle, and minified CSS.

```bash
cargo leptos build --release
```

2. Verify that `target/release/app` and `target/site/` both exist.

Warning: The release binary serves WebAssembly, CSS, and logo files from `target/site/`. Do not deploy `target/release/app` without `target/site/`.

3. Run the server binary from the workspace root.

```bash
./target/release/app
```

If you move `target/release/app` to a container or another folder, copy `target/site/` with it and set these environment variables:

```bash
LEPTOS_OUTPUT_NAME=client-stage-gate-tracker
LEPTOS_SITE_ROOT=site
LEPTOS_SITE_PKG_DIR=pkg
```

The task is done when the server binds `0.0.0.0:<PORT>` and serves `/login` with zero missing asset errors.

## Application Routes and HTTP Endpoints

### Browser Routes

| Route | Purpose | Access |
| --- | --- | --- |
| `/` | Redirects to `/login`, `/dashboard` (client), or `/projects` (staff). | Public |
| `/login` | Signs in with email and password. | Public |
| `/signup/staff` | Creates a staff account with a department invite code. | Public |
| `/signup/client` | Creates a client account with a client invite code. | Public |
| `/dashboard` | Shows role-specific progress, velocity, and upcoming deadlines. | Signed-in user |
| `/projects` | Lists accessible projects and creates new projects. | Signed-in user |
| `/projects/:projectId` | Shows project stages, stats, members, and the Gantt chart. | Project member |
| `/projects/:projectId/stages/:stageId` | Manages phases, modules, and workflows in a stage. | Project member |
| `/projects/:projectId/stages/:stageId/gate` | Reviews stage gates, decisions, and gate comments. | Project member |
| `/projects/:projectId/workflows/:workflowId` | Manages tickets, tags, comments, and activity on a Kanban board. | Project member |
| `/projects/:projectId/contract` | Uploads, views, deletes, and signs the project PDF contract. | Project member |
| `/projects/:projectId/variables` | Manages project links, credentials, and repository references. | Project member |
| `/projects/:projectId/issues` | Reports and tracks project issues. | Project member |
| `/projects/:projectId/dashboard-analytics` | Shows project-level analytics charts and metrics. | Project member |
| `/clients` | Lists client companies and generates client invite codes. | Staff only |
| `/team` | Lists internal staff profiles and generates staff invite codes. | Signed-in user |

### Server HTTP Endpoints

| Method and Path | Purpose | Limits and Auth |
| --- | --- | --- |
| `GET /signup-callback` | Exchanges a Supabase PKCE code for session cookies and redirects to `/dashboard`. | Public |
| `POST /api/uploads/images` | Uploads JPG, PNG, or WebP files to the `images` bucket after magic-byte checks. | Signed-in user; 25 MB body, 5 MB per file |
| `POST /api/uploads/contracts/{project_id}` | Uploads a PDF contract to the `contracts` bucket after `%PDF-` magic-byte checks. | Project Owner only; 20 MB body, 15 MB PDF |
| `GET /api/contracts/{project_id}/pdf` | Proxies the project contract PDF with `Cache-Control: private, no-store`. | Project member |
| `GET \| POST /api/{*fn_name}` | Serves all Leptos server functions defined in `crates/app/src/api.rs`. | Checked inside each handler |

## User Roles and Access Rules

The server identifies users through `HttpOnly` session cookies (`csgt_access_token` and `csgt_refresh_token`). Middleware refreshes expired tokens automatically.

- **Project Owner (global):** A staff member in the `Project Owner` department. Creates clients and generates staff or client invite codes.
- **Project Owner (project):** A staff member with the `Project Owner` role on a project. Edits or deletes the project, manages members, uploads or deletes the contract, and signs as owner.
- **Project Team:** A staff member assigned to a project. Edits stages, phases, modules, workflows, tickets, tags, and variables.
- **Client:** A user whose profile has a `client_id`. Views contracted projects, approves or rejects stage gates after all phases finish, signs the contract as client, and reports issues. Clients cannot modify project structure or read `notes_team` on variables.

## Verification Commands

Run these commands to check formatting, lints, WebAssembly compilation, and tests. Tests run against pure Rust logic and a mocked database, so they need no live database connection.

```bash
cargo fmt --all -- --check
cargo clippy -p domain -p entity -p server --all-targets -- -D warnings
cargo clippy -p app --no-default-features --features ssr -- -D warnings
cargo check -p app --lib --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo test -p domain -p server
cargo leptos build --release
```

## Troubleshooting

- **Login succeeds, then the app sends you back to `/login`:** Check `NODE_ENV` in `.env`. Set `NODE_ENV=development` when running over `http://localhost:3000`.
- **Startup fails with `CLIENT_INVITE_PEPPER must be set in production`:** Set `CLIENT_INVITE_PEPPER` to a random string. Locally, set `NODE_ENV=development` instead.
- **Database fails on pooler port `6543`:** Switch `DATABASE_URL` to port `5432` (Session Pooler) or a direct PostgreSQL URL.
- **Tailwind CSS fails to compile `style/globals.css`:** Run `tailwindcss --help` and confirm you installed Tailwind CSS v4, not v3.
- **Project creation fails with `Project Owner role not found`:** Insert `Project Owner`, `Project Team`, and `Client Viewer` into `public."Roles"`.
- **Pages load without styles or interactivity:** Stop using `cargo run` and run `cargo leptos watch` instead.

## More Documentation

- Read [CONTRIBUTING.md](CONTRIBUTING.md) for crate boundaries, step-by-step development guides, testing instructions, and the pull request checklist.
- Read [INFRASTRUCTURE.md](INFRASTRUCTURE.md) for runtime settings, database pooling, Supabase storage, security headers, deployment packaging, and CI details.

# Infrastructure Guide

This guide documents runtime architecture, database settings, external services, security controls, deployment, and CI for Client Stage Gate Tracker.

## System Architecture

Client Stage Gate Tracker runs as one stateless Rust server process backed by Supabase.

```mermaid
flowchart LR
    Browser["Browser (HTML + WebAssembly)"] --> Proxy["HTTPS Reverse Proxy"]
    Proxy --> Server["Axum + Leptos SSR Server (:3000)"]
    Server --> DB["Supabase PostgreSQL (SeaORM Pool)"]
    Server --> Auth["Supabase GoTrue Auth REST API"]
    Server --> Storage["Supabase Storage REST API (images, contracts)"]
    Browser --> Fonts["Google Fonts"]
```

- **Browser:** Loads server-rendered HTML, CSS, and the WebAssembly bundle (code that runs in the browser).
- **HTTPS Reverse Proxy:** Handles TLS (HTTPS encryption) and forwards HTTP traffic to the Rust server.
- **Axum + Leptos SSR Server:** Serves HTML, WebAssembly assets, Leptos server functions, and authenticated file upload or download routes.
- **Supabase PostgreSQL:** Stores all application tables and `auth.users`.
- **Supabase GoTrue Auth:** Handles sign-in, sign-up, token verification, token refresh, and sign-out.
- **Supabase Storage:** Stores uploaded images and private PDF contracts.

## Runtime Process and Assets

The server compiles to one native binary (`target/release/app`) plus one static asset folder (`target/site/`).

### Threading and Stack

`crates/app/src/main.rs` starts a single-threaded Tokio runtime (`new_current_thread`) on a thread named `csgt-server` with a 16 MiB stack.

Warning: Do not change `main()` to multi-threaded `#[tokio::main]`. Leptos SSR drops thread-local `SendWrapper` values on the creating thread and panics across threads.

### Ports and Listeners

- **Server HTTP port:** Binds `0.0.0.0:<PORT>`. `PORT` defaults to `3000` and overrides `site-addr` in `Cargo.toml`.
- **Development reload port:** `cargo leptos watch` opens port `3001` for live reload. Production does not use port `3001`.

### Middleware Pipeline

Every HTTP request passes through these Axum layers in order:

1. `TraceLayer` logs HTTP requests and responses.
2. `CompressionLayer` applies gzip or brotli response compression.
3. `security_headers_middleware` adds security and Content Security Policy (CSP) headers.
4. `session_middleware` verifies `csgt_access_token` with Supabase and refreshes expired tokens using `csgt_refresh_token`.
5. Route handlers serve custom HTTP endpoints, Leptos server functions (`/api/{*fn_name}`), SSR pages, and static files under `target/site/`.

### Request Size Limits and Logging

- **Default body limit:** Uses the Axum default (`2 MB`) on standard routes and server functions.
- **Image upload route (`POST /api/uploads/images`):** Allows request bodies up to `25 MB` and individual images up to `5 MB`.
- **Contract upload route (`POST /api/uploads/contracts/{project_id}`):** Allows request bodies up to `20 MB` and PDFs up to `15 MB`.
- **Logging:** Writes structured logs to stdout via `tracing_subscriber`. Control verbosity with `RUST_LOG` (default `info`).

## Database Infrastructure

The server connects to Supabase PostgreSQL through SeaORM 1.1 (`sqlx-postgres` with `runtime-tokio-rustls`). Rustls provides TLS in pure Rust, so the host needs no OpenSSL package.

### Connection Pool Settings

`crates/server/src/db.rs` sets these fixed pool parameters:

| Setting | Value | Notes |
| --- | --- | --- |
| `max_connections` | `20` | Maximum open database connections per server instance. |
| `min_connections` | `2` | Minimum idle connections kept open. |
| `connect_timeout` | `10s` | Timeout for opening a new TCP and TLS connection. |
| `acquire_timeout` | `10s` | Timeout for borrowing a connection from the pool. |
| `idle_timeout` | `300s` | Closes idle connections after 5 minutes. |
| `sqlx_logging` | `false` | Disables raw SQL query logging. |

Warning: `sqlx-postgres` uses prepared statements by default. If port `6543` (Transaction Pooler) fails, switch `DATABASE_URL` to port `5432` (Session Pooler) or a direct URL.

### Schema and Seed Requirements

The server runs no SQL migrations at startup. Maintain the PostgreSQL schema externally before deploying changes.

- **Required tables:** `auth.users` and all 22 `public.*` tables mapped in `crates/entity/src/`.
- **Required enums:** All 10 PostgreSQL enums mapped in `crates/entity/src/sea_orm_active_enums.rs`.
- **Required seed rows in `public."Roles"`:** `Project Owner`, `Project Team`, and `Client Viewer`.
- **Required seed rows in `public."Department"`:** `Project Owner` and `Project Team`.
- **Row-level locking:** Dual contract approvals run `SELECT ... FOR UPDATE` on `public."Contracts"` inside a PostgreSQL transaction.

## External Services

### Supabase Auth (GoTrue)

`crates/server/src/supabase.rs` calls Supabase GoTrue over HTTPS with `reqwest` (`rustls-tls`) and a `20s` request timeout.

- Sends `NEXT_PUBLIC_SUPABASE_ANON_KEY` in the `apikey` header.
- Calls `/auth/v1/token` (password, refresh token, and PKCE code exchange), `/auth/v1/signup`, `/auth/v1/user`, and `/auth/v1/logout`.
- Requires `<NEXT_PUBLIC_SITE_URL>/signup-callback` in the Supabase Auth allowed redirect URL list.

### Supabase Storage

`crates/server/src/supabase.rs` calls Supabase Storage with `SUPABASE_SERVICE_ROLE_KEY`. The browser never receives this key.

| Bucket | Visibility | Object Path Pattern | Allowed Files |
| --- | --- | --- | --- |
| `images` | Public | `{tickets\|comments\|gates\|issues}/{uuid}.{jpg\|png\|webp}` | JPG, PNG, WebP up to `5 MB` |
| `contracts` | Private | `{project_id}/{sanitized_name}.pdf` | PDF (`%PDF-`) up to `15 MB` |

- `POST /api/uploads/images` verifies magic bytes (header bytes proving real file types) with `infer` and deletes partial uploads on failure.
- `POST /api/uploads/contracts/{project_id}` uploads to Storage before updating PostgreSQL and deletes the uploaded file if the database write fails.
- `GET /api/contracts/{project_id}/pdf` checks project access and streams PDF bytes with `Cache-Control: private, no-store`.

### Google Fonts

`crates/app/src/lib.rs` links Google Fonts (`Hanken Grotesk`, `Inter`, `JetBrains Mono`, `Great Vibes`) from `https://fonts.googleapis.com` and `https://fonts.gstatic.com`.

## Security Controls

### Session Cookies

`crates/server/src/http.rs` stores tokens in two cookies: `csgt_access_token` and `csgt_refresh_token`.

- Both cookies set `HttpOnly=true`, `Path=/`, and `SameSite=Lax`.
- Both cookies set `Secure=true` when `NODE_ENV=production` or `APP_ENV=production`.

### HTTP Security Headers

`security_headers_middleware` adds these headers to every response:

- `X-Frame-Options: DENY`
- `X-Content-Type-Options: nosniff`
- `Referrer-Policy: origin-when-cross-origin`
- `Strict-Transport-Security: max-age=63072000; includeSubDomains`
- `Content-Security-Policy` built by `build_csp()` in `crates/server/src/http.rs`.

The CSP header allows `'wasm-unsafe-eval'` for WebAssembly, the configured Supabase origin, `wss://*.supabase.co`, `NEXT_PUBLIC_ALLOWED_CONNECT_ORIGINS`, Google Fonts, and `blob:` PDF embeds. It sets `frame-ancestors 'none'`.

### Secrets and Key Rotation

Keep `DATABASE_URL`, `SUPABASE_SERVICE_ROLE_KEY`, and `CLIENT_INVITE_PEPPER` strictly on the server.

- Startup fails in production if `CLIENT_INVITE_PEPPER` is empty.

Warning: Rotating `CLIENT_INVITE_PEPPER` invalidates every existing invite code hash in `public."Clients"` and `public."Department"`. Regenerate all active invite codes after rotating the pepper.

## Production Deployment

The repository ships a multi-stage `Dockerfile`, `.dockerignore`, and `docker-compose.yml` for containerized builds.

### Docker Image Stages

- **`toolchain`:** `rust:1-bookworm` with `wasm32-unknown-unknown`, `cargo-leptos`, `binaryen`, and Tailwind CSS v4 CLI (`amd64` and `arm64`).
- **`dev`:** Runs `cargo leptos watch` on ports `3000` and `3001` with cached Cargo and target volumes.
- **`builder`:** Runs `cargo leptos build --release` to compile `/app/target/release/app` and `/app/target/site/`.
- **`runtime`:** Default target on `debian:bookworm-slim` running as non-root `appuser` with a `HEALTHCHECK` on `GET /login`.

### Deploy Steps

You need:

- A Linux host or container platform with outbound HTTPS access to Supabase and PostgreSQL.
- An HTTPS reverse proxy or load balancer.
- Production environment variables configured (see [README.md](README.md)).

Steps:

1. Build the production Docker image.

```bash
docker build -t client-stage-gate-tracker:latest .
```

2. Or run with Docker Compose on the target host.

```bash
docker compose up -d --build app
```

Warning: If you deploy the raw binary without Docker, copy `target/site/` alongside `target/release/app`. Set `LEPTOS_OUTPUT_NAME=client-stage-gate-tracker`, `LEPTOS_SITE_ROOT`, and `LEPTOS_SITE_PKG_DIR=pkg` if `Cargo.toml` is not present.

3. Configure your HTTPS reverse proxy with these settings:
   - Handle TLS at the proxy and forward HTTP to `127.0.0.1:<PORT>`.
   - Set maximum request body size to at least `25 MB` for image and contract uploads.
   - Set upstream read timeout to at least `30s` (above the `20s` Supabase HTTP timeout).
   - Preserve `Cookie` and `Set-Cookie` headers.
4. Set `NODE_ENV=production` and a strong `CLIENT_INVITE_PEPPER` in the runtime environment.
5. Point your external health check at `GET /login`. That route renders HTTP `200` without querying PostgreSQL or Supabase Auth.

The deployment is done when `GET /login` returns HTTP `200` over HTTPS and login sets `Secure` `HttpOnly` cookies.

### Horizontal Scaling

The server stores no session state in memory, so you can run multiple replicas behind a load balancer.

Warning: Each replica allocates up to `20` PostgreSQL connections. Keep `replicas * 20` below your Supabase PostgreSQL connection limit.

## CI Pipeline

`.github/workflows/ci.yml` runs on every push to `main` and every pull request.

- **Runner:** `ubuntu-latest` with Rust `stable`, `rustfmt`, `clippy`, `wasm32-unknown-unknown`, and `Swatinem/rust-cache@v2`.
- **Checks run in CI:**
  1. `cargo fmt --all -- --check`
  2. `cargo clippy -p domain -p entity -p server --all-targets -- -D warnings`
  3. `cargo clippy -p app --no-default-features --features ssr -- -D warnings`
  4. `cargo check -p app --lib --no-default-features --features hydrate --target wasm32-unknown-unknown`
  5. `cargo test -p domain -p server`
- **Not run in CI:** `cargo leptos build --release`, Tailwind CSS v4 compilation, and live database integration tests. Run `cargo leptos build --release` locally before deploying UI or asset changes.

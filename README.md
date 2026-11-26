# Client Stage Gate Tracker

## Overview

A full-stack Rust web application (**Leptos 0.8 SSR + WASM**, **Axum**, **SeaORM**, and **Tailwind CSS v4**) for managing client software projects through a structured stage-gate delivery lifecycle (`Projects → Stages → Phases → Modules → Workflows → Tickets`), complete with Kanban boards, dual-approval PDF contracts, project variables, issue reporting, role-based access control, and a read-only Gantt chart.

## Tech Stack

- **Full-Stack Web & SSR/WASM**: `leptos` (0.8) + `leptos_axum` + `leptos_router` + `leptos_meta` + `axum` + `tokio`
- **ORM & Database**: `sea-orm` (1.1, `sqlx-postgres`, `runtime-tokio-rustls`) mapped 1:1 to the existing Supabase PostgreSQL schema (zero schema migrations required)
- **Auth & Storage**: Supabase GoTrue REST API & Supabase Storage REST API via `reqwest` + `jsonwebtoken`, with `HttpOnly` session cookies and automatic refresh middleware
- **Frontend Ecosystem**: `leptos-fetch`, `leptos-use-*` micro-crates, `biji-ui`, `leptos_ui`, `tw_merge`, `leptos_icons` + `icondata` (Lucide), `leptos-chartistry`, Tailwind CSS v4
- **Validation & Security**: `garde` (shared native + WASM validation), `infer` (server-side magic-byte PDF/image validation), `hmac` + `sha2` + `hex` + `rand` (invite codes), `tower-http` (compression, tracing, body limits), strict security headers & CSP

## Workspace Structure

```text
Cargo.toml                  # Workspace manifest + cargo-leptos metadata
crates/
├── domain/                 # Pure Rust (native + wasm32): DTOs, enums, garde validation,
│                           #   scheduling/rollups, status transitions, fractional sort keys, colors
├── entity/                 # SeaORM 1.1 entities mapped 1:1 to public.* & auth.users
├── server/                 # Axum middleware, Supabase Auth/Storage clients, centralized AuthZ
│                           #   guards, SeaORM repositories & transactions, CSP/security headers
└── app/                    # Leptos 0.8 SSR + WASM application (all 15 routes, UI kit, charts, Gantt)
style/
└── globals.css             # Tailwind v4 @theme palette & typography tokens
public/
└── assets/logo/            # Static SVG brand assets
```

## Prerequisites

- Rust toolchain with `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- [`cargo-leptos`](https://github.com/leptos-rs/cargo-leptos)
- Tailwind CSS v4 CLI (`tailwindcss`)
- PostgreSQL / Supabase project with existing schema and `.env` configured (see `.env.example`)

## Getting Started

```bash
# 1. Copy environment template and fill in Supabase/Postgres credentials
cp .env.example .env

# 2. Run in development mode with hot reload on http://localhost:3000
cargo leptos watch

# 3. Build optimized production SSR + WASM + CSS bundle
cargo leptos build --release

# 4. Run the release binary
./target/release/app
```

## Verification Commands

```bash
cargo fmt --check
cargo clippy -p domain -p entity -p server --all-targets -- -D warnings
cargo clippy -p app --no-default-features --features ssr -- -D warnings
cargo test -p domain -p server
cargo check -p app --lib --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo leptos build --release
```

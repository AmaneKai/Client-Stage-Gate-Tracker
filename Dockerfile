# syntax=docker/dockerfile:1.7

FROM rust:1-bookworm AS toolchain

ARG TARGETARCH

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    pkg-config \
    libssl-dev \
    binaryen \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add wasm32-unknown-unknown

# Install cargo-binstall and cargo-leptos
RUN curl -L --proto '=https' --tlsv1.2 -sSf \
    https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash \
    && cargo binstall -y cargo-leptos

# Install Tailwind CSS v4 standalone CLI matching the build architecture
RUN case "${TARGETARCH:-amd64}" in \
      amd64) TW_ARCH="x64" ;; \
      arm64) TW_ARCH="arm64" ;; \
      *) echo "Unsupported TARGETARCH: ${TARGETARCH}" && exit 1 ;; \
    esac \
    && curl -fsSL -o /usr/local/bin/tailwindcss \
      "https://github.com/tailwindlabs/tailwindcss/releases/latest/download/tailwindcss-linux-${TW_ARCH}" \
    && chmod +x /usr/local/bin/tailwindcss

WORKDIR /app

# ── Development stage (hot reload with cargo leptos watch) ────────────────────
FROM toolchain AS dev

EXPOSE 3000 3001

CMD ["cargo", "leptos", "watch"]

# ── Production builder stage ──────────────────────────────────────────────────
FROM toolchain AS builder

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY style ./style
COPY public ./public

RUN cargo leptos build --release

# ── Minimal production runtime stage ──────────────────────────────────────────
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --shell /usr/sbin/nologin appuser

WORKDIR /app

COPY --from=builder /app/target/release/app /app/app
COPY --from=builder /app/target/site /app/site

RUN chown -R appuser:appuser /app

USER appuser

ENV LEPTOS_ENV="PROD" \
    LEPTOS_OUTPUT_NAME="client-stage-gate-tracker" \
    LEPTOS_SITE_ROOT="/app/site" \
    LEPTOS_SITE_PKG_DIR="pkg" \
    LEPTOS_SITE_ADDR="0.0.0.0:3000" \
    PORT="3000" \
    NODE_ENV="production" \
    RUST_LOG="info"

EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT:-3000}/login" > /dev/null || exit 1

CMD ["/app/app"]

#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

RESET_DB=false
for arg in "$@"; do
  case "$arg" in
    --reset) RESET_DB=true ;;
    -h|--help)
      echo "Usage: ./scripts/dev-up.sh [--reset]"
      echo "  --reset   Wipe local Supabase data and recreate the database from scratch."
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

require_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Error: required command '$1' is not installed." >&2
    exit 1
  fi
}

require_cmd docker
require_cmd npx
require_cmd curl
require_cmd openssl

if ! docker info >/dev/null 2>&1; then
  echo "Error: Docker daemon is not running. Start Docker first." >&2
  exit 1
fi

if [ "$RESET_DB" = true ]; then
  echo "==> Stopping dev container and wiping local Supabase data..."
  docker compose --profile dev down >/dev/null 2>&1 || true
  npx --yes supabase stop --no-backup >/dev/null 2>&1 || true
fi

if [ ! -f "supabase/config.toml" ] && [ ! -f "supabase/config.jsonc" ]; then
  echo "==> Initializing local Supabase config..."
  npx --yes supabase init --with-vscode-settings=false --with-intellij-settings=false
fi

echo "==> Starting local Supabase (PostgreSQL, Auth, Storage) in Docker..."
npx --yes supabase start -x realtime,edge-runtime,logflare,vector,imgproxy,studio,mailpit

STATUS_ENV="$(npx --yes supabase status -o env 2>/dev/null | grep -E '^[A-Z0-9_]+=')"
ANON_KEY="$(printf '%s\n' "$STATUS_ENV" | grep '^ANON_KEY=' | cut -d= -f2- | tr -d '"')"
SERVICE_ROLE_KEY="$(printf '%s\n' "$STATUS_ENV" | grep '^SERVICE_ROLE_KEY=' | cut -d= -f2- | tr -d '"')"

if [ -z "$ANON_KEY" ] || [ -z "$SERVICE_ROLE_KEY" ]; then
  echo "Error: failed to read ANON_KEY or SERVICE_ROLE_KEY from 'supabase status'." >&2
  exit 1
fi

DB_CONTAINER="$(docker ps --format '{{.Names}}' | grep '^supabase_db_' | head -n 1)"
if [ -z "$DB_CONTAINER" ]; then
  echo "Error: could not find running supabase_db_* container." >&2
  exit 1
fi

# Create .env if missing or still containing template placeholders
if [ ! -f ".env" ] || grep -q '<project-ref>' .env; then
  echo "==> Writing local Docker Supabase config to .env..."
  PEPPER="$(openssl rand -hex 32)"
  cat > .env <<EOF
# Stage-Gate Tracker — local Docker Supabase environment (gitignored)

NEXT_PUBLIC_SUPABASE_URL=http://host.docker.internal:54321
NEXT_PUBLIC_SUPABASE_ANON_KEY=${ANON_KEY}
SUPABASE_SERVICE_ROLE_KEY=${SERVICE_ROLE_KEY}

DATABASE_URL=postgresql://postgres:postgres@host.docker.internal:54322/postgres

CLIENT_INVITE_PEPPER=${PEPPER}

PORT=3000
NODE_ENV=development
NEXT_PUBLIC_SITE_URL=http://localhost:3000
NEXT_PUBLIC_ALLOWED_CONNECT_ORIGINS=http://localhost:3000,http://127.0.0.1:54321
RUST_LOG=info
EOF
else
  echo "==> Keeping existing .env file."
fi

# Read active pepper from .env (fallback matches crates/server/src/config.rs)
ACTIVE_PEPPER="$(grep -E '^CLIENT_INVITE_PEPPER=' .env | head -n 1 | cut -d= -f2- | tr -d '\r"' || true)"
if [ -z "$ACTIVE_PEPPER" ]; then
  ACTIVE_PEPPER="dev-client-invite-pepper-change-me"
fi

# Apply canonical schema only if public."Projects" does not exist yet
HAS_SCHEMA="$(docker exec "$DB_CONTAINER" psql -U postgres -d postgres -tAc \
  "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'Projects');")"

if [ "$HAS_SCHEMA" != "t" ]; then
  echo "==> Applying scripts/local-schema.sql to local PostgreSQL..."
  docker exec -i "$DB_CONTAINER" psql -U postgres -d postgres -v ON_ERROR_STOP=1 < scripts/local-schema.sql >/dev/null
else
  echo "==> Schema already applied."
fi

# Compute HMAC-SHA256 invite code hashes matching crates/server/src/crypto.rs
OWNER_CODE="DEVOWNER2026"
TEAM_CODE="DEVTEAM22026"
OWNER_HASH="$(printf '%s' "$OWNER_CODE" | openssl dgst -sha256 -hmac "$ACTIVE_PEPPER" | awk '{print $NF}')"
TEAM_HASH="$(printf '%s' "$TEAM_CODE" | openssl dgst -sha256 -hmac "$ACTIVE_PEPPER" | awk '{print $NF}')"

echo "==> Seeding required Roles and Department rows..."
docker exec -i "$DB_CONTAINER" psql -U postgres -d postgres -v ON_ERROR_STOP=1 >/dev/null <<SQL
INSERT INTO "public"."Roles" ("role_id", "name") VALUES
  (gen_random_uuid(), 'Project Owner'),
  (gen_random_uuid(), 'Project Team'),
  (gen_random_uuid(), 'Client Viewer')
ON CONFLICT ("name") DO NOTHING;

INSERT INTO "public"."Department" ("department_id", "name", "is_deleted", "invite_code_hash") VALUES
  (gen_random_uuid(), 'Project Owner', false, '${OWNER_HASH}'),
  (gen_random_uuid(), 'Project Team', false, '${TEAM_HASH}')
ON CONFLICT ("name") DO UPDATE
  SET "invite_code_hash" = EXCLUDED."invite_code_hash",
      "is_deleted" = false;
SQL

echo "==> Ensuring Supabase Storage buckets (images, contracts) exist..."
for spec in "images:true" "contracts:false"; do
  BUCKET="${spec%%:*}"
  IS_PUBLIC="${spec##*:}"
  HTTP_CODE="$(curl -sS -o /tmp/csgt_bucket_resp.txt -w '%{http_code}' \
    -X POST "http://127.0.0.1:54321/storage/v1/bucket" \
    -H "apikey: ${SERVICE_ROLE_KEY}" \
    -H "Authorization: Bearer ${SERVICE_ROLE_KEY}" \
    -H "Content-Type: application/json" \
    -d "{\"id\":\"${BUCKET}\",\"name\":\"${BUCKET}\",\"public\":${IS_PUBLIC}}")"
  if [ "$HTTP_CODE" = "200" ] || [ "$HTTP_CODE" = "201" ] || [ "$HTTP_CODE" = "409" ] || grep -qi "already exists" /tmp/csgt_bucket_resp.txt; then
    continue
  fi
  echo "Error: failed to create bucket '${BUCKET}' (HTTP ${HTTP_CODE}): $(cat /tmp/csgt_bucket_resp.txt)" >&2
  rm -f /tmp/csgt_bucket_resp.txt
  exit 1
done
rm -f /tmp/csgt_bucket_resp.txt

echo "==> Starting hot-reload dev container..."
docker compose --profile dev up -d --build --force-recreate dev

echo "==> Waiting for http://localhost:3000/login (first compile takes ~2-3 min; cached restarts ~10s)..."
for i in $(seq 1 180); do
  if curl -fsS -o /dev/null http://127.0.0.1:3000/login 2>/dev/null; then
    echo ""
    echo "Ready! Client Stage Gate Tracker is running:"
    echo "  App:                 http://localhost:3000"
    echo "  Staff signup:        http://localhost:3000/signup/staff"
    echo "  Project Owner code:  ${OWNER_CODE}"
    echo "  Project Team code:   ${TEAM_CODE}"
    echo ""
    echo "Useful commands:"
    echo "  Logs:  docker compose --profile dev logs -f dev"
    echo "  Stop:  ./scripts/dev-down.sh"
    exit 0
  fi
  if [ $((i % 10)) -eq 0 ]; then
    echo "  ...still building (${i}s)"
  fi
  sleep 2
done

echo "Timed out waiting for app. Check logs with: docker compose --profile dev logs -f dev" >&2
exit 1

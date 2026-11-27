#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

RESET_DB=false
for arg in "$@"; do
  case "$arg" in
    --reset) RESET_DB=true ;;
    -h|--help)
      echo "Usage: ./scripts/dev-down.sh [--reset]"
      echo "  --reset   Also delete local Supabase Docker database volumes."
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

echo "==> Stopping dev container..."
docker compose --profile dev down

echo "==> Stopping local Supabase containers..."
if [ "$RESET_DB" = true ]; then
  npx --yes supabase stop --no-backup
else
  npx --yes supabase stop
fi

echo "Local dev environment stopped."

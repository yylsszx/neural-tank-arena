#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ -z "${CLOUDFLARE_API_TOKEN:-}" ]]; then
  echo "CLOUDFLARE_API_TOKEN is required" >&2
  exit 1
fi
PROJECT="${CF_PAGES_PROJECT:-neural-tank-arena}"

./scripts/build_web.sh

echo "==> deploying web/dist to Cloudflare Pages project ${PROJECT}"
npx --yes wrangler@4 pages deploy web/dist \
  --project-name "${PROJECT}" \
  --branch main \
  --commit-dirty true

#!/usr/bin/env bash
# Pings IndexNow (Bing / ChatGPT Search / Yandex) with every canonical URL in site/sitemap.xml.
# Run right after deploying herdall.dev.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KEY="herdall-indexnow-6a8f3d2e1c9b4f7a"
HOST="herdall.dev"
KEY_LOCATION="https://${HOST}/${KEY}.txt"
SITEMAP="${ROOT_DIR}/site/sitemap.xml"

if [[ ! -f "${SITEMAP}" ]]; then
  echo "error: ${SITEMAP} not found" >&2
  exit 1
fi

PAYLOAD="$(node -e '
const fs = require("node:fs");
const xml = fs.readFileSync(process.argv[1], "utf8");
const urls = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);
console.log(JSON.stringify({
  host: process.argv[2],
  key: process.argv[3],
  keyLocation: process.argv[4],
  urlList: urls,
}));
' "${SITEMAP}" "${HOST}" "${KEY}" "${KEY_LOCATION}")"

echo "Submitting sitemap URLs to IndexNow..."
curl -fsS -X POST "https://api.indexnow.org/IndexNow" \
  -H "Content-Type: application/json; charset=utf-8" \
  -d "${PAYLOAD}" \
  -w "\nIndexNow HTTP status: %{http_code}\n"

#!/usr/bin/env bash
# Serve pwa/dist on http://localhost:${PORT:-8080} (localhost counts as a secure
# context, so the service worker and WebGPU work without TLS).
set -euo pipefail
cd "$(dirname "$0")/dist"
exec python3 -m http.server "${PORT:-8080}" --bind 127.0.0.1

#!/usr/bin/env bash
# Serve pwa/dist on http://localhost:${PORT:-8080}, brotli-aware (localhost counts as a
# secure context, so the service worker and WebGPU work without TLS).
set -euo pipefail
exec python3 "$(dirname "$0")/serve.py"

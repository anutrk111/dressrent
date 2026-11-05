#!/usr/bin/env bash
set -euo pipefail
contract="$(mktemp)"
client="$(mktemp)"
trap 'rm -f "$contract" "$client"' EXIT
cargo run --quiet -p dr-api -- openapi > "$contract"
diff -u contracts/openapi.json "$contract"
cp packages/api-client/src/schema.d.ts "$client"
pnpm --filter @dressrent/api-client generate
diff -u "$client" packages/api-client/src/schema.d.ts

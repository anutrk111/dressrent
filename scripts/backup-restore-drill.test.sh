#!/usr/bin/env bash
# Negative tests for the drill's target refusal.
set -e
# Refuse a non-dev container name.
out=$(DRILL_CONTAINER=some-prod-db bash scripts/backup-restore-drill.sh 2>&1 || true)
case "$out" in *"not the authorized dev instance"*) echo "OK: refuses non-dev target";; *) echo "FAIL: did not refuse non-dev target"; exit 1;; esac
# Refuse when the dev container isn't running (simulated by a wrong name).
out=$(DRILL_CONTAINER=dressrent-staging-1 bash scripts/backup-restore-drill.sh 2>&1 || true)
case "$out" in *"not the authorized dev instance"*) echo "OK: refuses staging-named target";; *) echo "FAIL"; exit 1;; esac
echo "PASS: safety negatives"

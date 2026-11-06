"""P9 acceptance rerun: all implemented AT filters + coverage report."""
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import evidence
import re
import shlex
import shutil
from pathlib import Path
import subprocess
import time

Path("artifacts").mkdir(exist_ok=True)
os.environ.setdefault("CI", "1")
results = []

def blocked(name, reason):
    results.append((name, "BLOCKED", "-", reason))
    print(f"BLOCKED {name}: {reason}", flush=True)

def run(name, command, timeout=300):
    if shutil.which(command[0]) is None:
        blocked(name, f"Missing executable {command[0]}")
        return False
    start = time.monotonic()
    try:
        result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=timeout)
        code, output = result.returncode, result.stdout
    except subprocess.TimeoutExpired as exc:
        code, output = 124, (exc.stdout or b"")
        if isinstance(output, bytes): output = output.decode(errors="replace")
    Path(f"artifacts/{name}.log").write_text(output)
    status = "PASS" if code == 0 else "FAIL"
    counts = re.findall(r"test result: ok\. (\d+) passed;", output)
    count = sum(map(int, counts))
    detail = f"{count} Rust tests passed" if counts else f"{time.monotonic()-start:.1f}s"
    summary = f"`{shlex.join(command)}`; {detail}; artifacts/{name}.log"
    results.append((name, status, str(code), summary))
    print(f"{status} {name} exit={code}", flush=True)
    return code == 0

def reachable(url, default_port):
    from urllib.parse import urlparse
    import socket
    if not url: return False
    parsed = urlparse(url)
    try:
        with socket.create_connection((parsed.hostname, parsed.port or default_port), timeout=2): pass
        return True
    except OSError: return False

run("format", ["cargo", "fmt", "--all", "--check"])
run("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings"])
run("openapi-drift", ["bash", "scripts/openapi-check.sh"])

for name in ["p1_crypto", "p1_token"]:
    run(name, ["bash", "scripts/cargo-test-filter.sh", name])

db_url = os.environ.get("DATABASE_URL", "")
if reachable(db_url, 5432):
    run("migrate", ["cargo", "run", "--quiet", "-p", "dr-api", "--", "migrate"])
    for name in [
        "at_01", "at_02", "at_03", "at_04", "at_05", "at_06",
        "at_08", "at_09", "at_11", "at_12", "at_13", "at_16",
        "at_18", "at_23", "at_24", "at_30", "at_45", "at_48",
        "p4_refund_cap", "p4_whole_hold_release", "p5_reschedule",
        "p5_reschedule_race", "p6_task_scope", "p7_deduction_cap",
        "p8_notification_queue", "p8_tryon_quota", "p3_hold_expiry",
    ]:
        run(name, ["bash", "scripts/cargo-test-filter.sh", name, "--features", "dr-api/db-tests"])
else:
    blocked("db-tests", "Reachable PostgreSQL DATABASE_URL required")

run("coverage-verify", ["python3", "scripts/at-coverage.py", "--verify"])
run("invariants", ["cargo", "run", "--quiet", "--locked", "-p", "dr-api", "--", "check-invariants"])

for name, reason in [
    ("e2e-browser-mobile", "Browser/mobile E2E device runs pending provider credentials"),
    ("manual-acceptance", "Remaining AT scenarios need manual/E2E runs (see coverage report)"),
]:
    blocked(name, reason)

lines = ["# P9 acceptance rerun", "", *evidence.header(), "", "| Gate | Result | Exit | Evidence |", "| --- | --- | --- | --- |"]
for name, status, code, summary in results:
    lines.append(f"| {name} | {status} | {code} | {summary.replace('|','/')} |")
Path("artifacts/verify-P9.md").write_text("\n".join(lines) + "\n")
raise SystemExit(1 if any(r[1] == "FAIL" for r in results) else 2 if any(r[1] == "BLOCKED" for r in results) else 0)

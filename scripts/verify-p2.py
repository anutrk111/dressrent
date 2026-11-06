"""P2 partner/listing application gates. Same status contract."""
import os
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
        "at_01",
        "at_02",
        "at_03",
        "at_05",
        "p2_publication_gate",
    ]:
        run(name, ["bash", "scripts/cargo-test-filter.sh", name, "--features", "dr-api/db-tests"])
else:
    blocked("p1-db-tests", "Reachable PostgreSQL DATABASE_URL required")

for name, reason in [
    ("category-evidence-rules", "Category evidence rules and agreement text pending business input"),
    ("decision-confirmation", "O-02 and O-06 confirmation required for production publishing"),
]:
    env_key = "OTP_CHECK_CREDENTIALS" if name == "provider-check-otp" else "STORAGE_CHECK_CREDENTIALS"
    if os.environ.get(env_key):
        run(name, ["scripts/provider-check.sh", name.split("-")[-1]])
    else:
        blocked(name, reason)

lines = ["# P2 verification", "", "| Gate | Result | Exit | Evidence |", "| --- | --- | --- | --- |"]
for name, status, code, summary in results:
    lines.append(f"| {name} | {status} | {code} | {summary.replace('|','/')} |")
Path("artifacts/verify-P2.md").write_text("\n".join(lines) + "\n")
raise SystemExit(1 if any(r[1] == "FAIL" for r in results) else 2 if any(r[1] == "BLOCKED" for r in results) else 0)

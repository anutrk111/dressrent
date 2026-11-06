"""Collect independent P0 gates without turning missing prerequisites into success."""
import os
import re
import shlex
from pathlib import Path
import shutil
import socket
import subprocess
import time
from urllib.parse import urlparse
from urllib.request import urlopen
from urllib.error import HTTPError

Path("artifacts").mkdir(exist_ok=True)
os.environ.setdefault("CI", "1")
os.environ.setdefault("EXPO_NO_TELEMETRY", "1")
os.environ.setdefault("EXPO_OFFLINE", "1")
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

def reachable(key):
    value = os.environ.get(key)
    if not value: return False
    url = urlparse(value)
    try:
        with socket.create_connection((url.hostname, url.port or (5432 if key == "DATABASE_URL" else 6379)), timeout=2): pass
        return True
    except OSError: return False

run("format", ["cargo", "fmt", "--all", "--check"])
run("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
run("unit-tests", ["cargo", "test", "--workspace"])
run("dev-feature-tests", ["cargo", "test", "--workspace", "--features", "dr-api/dev-routes"])
for name in ["p0_config_guard", "p0_startup_guard_process", "p0_test_routes_absent", "p0_redaction", "p0_domain", "p0_health", "p0_mock"]:
    run(name, ["bash", "scripts/cargo-test-filter.sh", name])

if reachable("DATABASE_URL"):
    run("db-tests", ["cargo", "test", "-p", "dr-persistence", "--features", "db-tests"])
    run("http-db-tests", ["cargo", "test", "-p", "dr-api", "--features", "db-tests,dev-routes"])
    for name in ["p0_idempotency", "p0_outbox", "p0_audit_append_only", "p0_migrate_idempotent", "p0_decisions_proposed"]:
        run(name, ["bash", "scripts/cargo-test-filter.sh", name, "--features", "dr-persistence/db-tests"])
    run("migrate-first", ["cargo", "run", "--quiet", "-p", "dr-api", "--", "migrate"])
    run("migrate-again", ["cargo", "run", "--quiet", "-p", "dr-api", "--", "migrate"])
else:
    blocked("db-tests-and-migrations", "Reachable PostgreSQL DATABASE_URL required")

run("pnpm-frozen", ["pnpm", "install", "--frozen-lockfile"])
run("typescript-lint", ["pnpm", "-r", "lint"])
run("typescript-types", ["pnpm", "-r", "typecheck"])
run("contract-tests", ["pnpm", "--filter", "@dressrent/api-client", "test"])
run("openapi-drift", ["bash", "scripts/openapi-check.sh"])
for app in ["web", "admin"]:
    run(f"{app}-build", ["pnpm", "--filter", f"@dressrent/{app}", "build"])
for platform in ["android", "ios"]:
    run(f"mobile-{platform}-export", ["pnpm", "--filter", "@dressrent/mobile", "exec", "expo", "export", "--platform", platform, "--output-dir", f"dist-{platform}"], timeout=600)

if shutil.which("docker"):
    run("compose", ["docker", "compose", "-f", "deploy/docker-compose.dev.yml", "up", "-d", "--wait"])
    run("compose-bucket-init", ["docker", "compose", "-f", "deploy/docker-compose.dev.yml", "--profile", "init", "run", "--rm", "bucket-init"])
    for service in ["api", "worker"]:
        run(f"docker-{service}", ["docker", "build", "-f", f"deploy/Dockerfile.{service}", "-t", f"dressrent-{service}:p0", "."], timeout=600)
else:
    blocked("compose-and-images", "Docker executable/daemon unavailable")

if reachable("DATABASE_URL") and reachable("REDIS_URL"):
    # Redis outage is tested through a separate unreachable Redis URL. It does not stop shared services.
    for mode in ["healthy", "redis-down"]:
        env = dict(os.environ, API_ADDR="127.0.0.1:18787")
        if mode == "redis-down": env["REDIS_URL"] = "redis://127.0.0.1:1"
        with Path(f"artifacts/live-{mode}.log").open("w") as log:
            proc = subprocess.Popen(["cargo", "run", "--quiet", "-p", "dr-api", "--", "serve"], env=env, stdout=log, stderr=log)
            try:
                responses = []
                for _ in range(100):
                    try:
                        with urlopen("http://127.0.0.1:18787/healthz", timeout=1) as response: responses.append(response.status)
                        break
                    except OSError: time.sleep(.2)
                try:
                    with urlopen("http://127.0.0.1:18787/readyz", timeout=4) as response: responses.append(response.status)
                except HTTPError as exc: responses.append(exc.code)
                expected = [200, 200 if mode == "healthy" else 503]
                results.append((f"live-{mode}", "PASS" if responses == expected else "FAIL", "0" if responses == expected else "1", str(responses)))
            finally:
                proc.terminate()
                try: proc.wait(timeout=8)
                except subprocess.TimeoutExpired: proc.kill(); proc.wait()
else: blocked("live-health-readiness", "Reachable PostgreSQL and Redis required")

for name, reason in [("native-binaries", "Android SDK/Xcode or configured EAS/signing required"), ("device-tests", "Built binaries and device/emulator required"), ("store-submission-approval", "Developer accounts and external review required"), ("provider-onboarding", "Named business owners and credentials required")]: blocked(name, reason)
lines = ["# P0 verification", "", "| Gate | Result | Exit | Evidence |", "| --- | --- | --- | --- |"]
for name, status, code, summary in results: lines.append(f"| {name} | {status} | {code} | {summary.replace('|','/')} |")
Path("artifacts/verify-P0.md").write_text("\n".join(lines)+"\n")
raise SystemExit(1 if any(r[1] == "FAIL" for r in results) else 2 if any(r[1] == "BLOCKED" for r in results) else 0)

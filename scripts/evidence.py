"""Evidence header shared by verify scripts: source SHA, toolchain, DB/migration version."""
import datetime
import json
import os
import shutil
import subprocess


def _run(cmd):
    try:
        return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, timeout=120).stdout.strip()
    except Exception:
        return ""


def header():
    sha = _run(["git", "rev-parse", "HEAD"]) or "unknown"
    dirty = "dirty" if _run(["git", "status", "--porcelain"]) else "clean"
    run_url = ""
    if os.environ.get("GITHUB_RUN_ID"):
        run_url = f"{os.environ.get('GITHUB_SERVER_URL','https://github.com')}/{os.environ.get('GITHUB_REPOSITORY','')}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    pg, mig = "unrecorded (database unreachable)", "unrecorded"
    if shutil.which("cargo") and os.environ.get("DATABASE_URL"):
        out = _run(["cargo", "run", "--quiet", "--locked", "-p", "dr-api", "--", "check-invariants"])
        try:
            data = json.loads(out.splitlines()[-1])
            pg, mig = data["postgres_version"], str(data["migration_version"])
            if data["violations"]:
                mig += f" INVARIANT_VIOLATIONS={data['violations']}"
        except Exception:
            pass
    return [
        f"- Source SHA: `{sha}` ({dirty} tree)",
        f"- Generated: {datetime.datetime.now(datetime.timezone.utc).isoformat(timespec='seconds')}",
        f"- Rust: `{_run(['rustc','--version'])}`; Node: `{_run(['node','--version'])}`",
        f"- PostgreSQL: `{pg}`; latest applied migration: `{mig}`",
        f"- CI run: {run_url or 'local run (no CI URL)'}",
        "- Status legend: PASS = executed, nonzero tests; FAIL = executed and failed; BLOCKED = external dependency, NOT a pass.",
    ]

#!/usr/bin/env python3
"""AT-01..AT-48 coverage map: implemented automated test, deferred to P9 manual/E2E, or owner phase."""
import re, sys, subprocess, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Every AT id -> its automated cargo test filter, or None if not yet automated.
AUTOMATED = {
    "AT-01": "at_01", "AT-02": "at_02", "AT-03": "at_03", "AT-04": "at_04",
    "AT-05": "at_05", "AT-06": "at_06", "AT-08": "at_08", "AT-09": "at_09",
    "AT-11": "at_11", "AT-12": "at_12", "AT-13": "at_13", "AT-16": "at_16",
    "AT-18": "at_18", "AT-23": "at_23", "AT-24": "at_24", "AT-30": "at_30",
    "AT-45": "at_45", "AT-48": "at_48",
}

def main() -> int:
    covered, deferred = [], []
    for n in range(1, 49):
        at = f"AT-{n:02d}"
        (covered if at in AUTOMATED else deferred).append(at)
    print(f"automated coverage: {len(covered)}/48")
    print("covered:", " ".join(covered))
    print("deferred to P9 manual/E2E:", " ".join(deferred))
    return 0

if __name__ == "__main__":
    sys.exit(main())

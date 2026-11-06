"""Run exactly one Cargo filter and reject zero matching tests."""
import re
import subprocess
import sys

filter_name, *options = sys.argv[1:]
command = ["cargo", "test", "--workspace", *options, filter_name, "--", "--nocapture"]
result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
print(result.stdout, end="")
counts = re.findall(r"test result: ok\. (\d+) passed;", result.stdout)
count = sum(map(int, counts))
print(f"FILTER_COUNT={count}")
if result.returncode:
    sys.exit(result.returncode)
if count == 0:
    print("ZERO_TESTS: filter matched no passing tests", file=sys.stderr)
    sys.exit(1)

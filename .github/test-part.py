"""Runs one part of the workspace's tests, so CI can share them out over several machines.

    python3 .github/test-part.py <part> <parts> [--list]

The integration tests are read from cargo and dealt out by how long they take, so a new test file
is always in exactly one part. Part 1 also has the unit tests and the doc tests. All tests of the
same name run together: `cargo test --test <name>` picks them by name in every package.
"""

import json
import subprocess
import sys

# Seconds of the slow ones, from a CI run. Only for an even split: anything not listed counts as
# DEFAULT, and a wrong number costs time, never a test.
SECONDS = {
    "shop_flow": 103,
    "make_process": 102,
    "queries": 49,
    "cosmetics_flow": 39,
    "convert": 34,
    "stripe_flow": 33,
    "auth_flow": 25,
    "scale": 23,
    "jobs": 22,
    "upload_flow": 20,
    "abuse_flow": 18,
    "faster_reads_flow": 18,
    "event_sets_flow": 17,
    "avatars_flow": 14,
    "public_sets_flow": 14,
    "search_flow": 14,
    "sec_account_editors": 13,
}
DEFAULT = 6
UNIT_TESTS = 245


def split(names, parts):
    """The tests of each part: the slowest first, each to the part with the least to do."""
    load = [UNIT_TESTS] + [0] * (parts - 1)
    tests = [[] for _ in range(parts)]
    for name in sorted(names, key=lambda n: (-SECONDS.get(n, DEFAULT), n)):
        part = load.index(min(load))
        tests[part].append(name)
        load[part] += SECONDS.get(name, DEFAULT)
    return tests


def test_names():
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=True,
        capture_output=True,
    ).stdout
    targets = [t for package in json.loads(out)["packages"] for t in package["targets"]]
    return {t["name"] for t in targets if "test" in t["kind"]}


def main():
    part, parts = int(sys.argv[1]), int(sys.argv[2])
    if not 1 <= part <= parts:
        sys.exit("the part must be between 1 and the number of parts")
    names = test_names()
    if not names:
        sys.exit("cargo names no integration tests")
    tests = split(names, parts)
    mine = tests[part - 1]
    if sorted(n for t in tests for n in t) != sorted(names):
        sys.exit("the parts don't add up to all tests")
    print(f"part {part} of {parts}: {len(mine)} of {len(names)} test files", flush=True)
    test = ["cargo", "test", "--workspace", "--no-fail-fast"]
    runs = []
    if part == 1:
        runs += [test + ["--lib", "--bins", "--examples"], test + ["--doc"]]
    if mine:
        runs.append(test + [arg for name in mine for arg in ("--test", name)])
    if "--list" in sys.argv:
        for run in runs:
            print(" ".join(run))
        return
    # Every run, also after a failed one: all failures show at once.
    failed = [run for run in runs if subprocess.run(run).returncode != 0]
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()

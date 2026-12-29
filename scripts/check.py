"""Everything to run after a change, in one go.

    python scripts/check.py                  compiles app and tests, checks codemap.md
    python scripts/check.py --test           also runs all tests
    python scripts/check.py --test find::    also runs the tests with this in their name
"""
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    args = sys.argv[1:]
    if args and args[0] != "--test":
        print(__doc__)
        return 2
    runs = [
        [sys.executable, "scripts/codemap.py"],
        ["cargo", "check", "--quiet", "--all-targets"],
    ]
    if args:
        runs.append(["cargo", "test", "--quiet", *args[1:]])
    failed = [" ".join(run[-2:]) for run in runs if subprocess.run(run, cwd=ROOT).returncode]
    print("failed: " + ", ".join(failed) if failed else "all right")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())

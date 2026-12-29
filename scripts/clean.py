"""Frees the space that old builds take in target/.

    python scripts/clean.py             removes old copies of crates, keeps the newest build of each
    python scripts/clean.py --all       removes all of target/debug and target/release, mugen.exe too
    python scripts/clean.py --dry-run   only says what would go (also with --all)

Everything it removes can be built again. Other folders in target/ are never touched, unlike with
`cargo clean`, which deletes them as well.
"""
import argparse
import os
import re
import shutil
from collections import defaultdict
from pathlib import Path

TARGET = Path(__file__).resolve().parents[1] / "target"
PROFILES = ("debug", "release")
# Copies of a crate made this close to its newest one belong to the same build.
# shortcut: goes by age, not by what cargo still needs. A wrong guess costs one recompile.
SAME_BUILD = 3600


def size(path):
    if path.is_dir():
        return sum(f.stat().st_size for f in path.rglob("*") if f.is_file())
    return path.stat().st_size


def building(profile):
    """Whether cargo is at work there: it keeps these files locked while it is."""
    for lock in (profile / ".cargo-lock", profile / ".cargo-build-lock"):
        if not lock.exists():
            continue
        with open(lock, "r+b") as file:
            try:
                if os.name == "nt":
                    import msvcrt

                    msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
                    msvcrt.locking(file.fileno(), msvcrt.LK_UNLCK, 1)
                else:
                    import fcntl

                    fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError:
                return True
    return False


def old(folder):
    """What is in a folder of cargo's from earlier builds of crates that were built again since."""
    crates = defaultdict(lambda: defaultdict(list))
    for path in folder.iterdir() if folder.is_dir() else ():
        # `librune-0123456789abcdef.rlib` in deps, `mugen-0abc1def2ghij` in incremental.
        if named := re.match(r"(.+?)-([0-9a-z]{13,16})(?:\.|$)", path.name):
            crates[named[1].removeprefix("lib")][named[2]].append(path)
    for builds in crates.values():
        made = {key: max(p.stat().st_mtime for p in paths) for key, paths in builds.items()}
        newest = max(made.values())
        for key, paths in builds.items():
            if newest - made[key] > SAME_BUILD:
                yield from paths


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    args.add_argument("--all", action="store_true")
    args.add_argument("--dry-run", action="store_true")
    args = args.parse_args()
    freed = failed = 0
    for profile in (TARGET / name for name in PROFILES):
        if not profile.is_dir():
            continue
        if building(profile):
            print(f"{profile.name}: cargo is building, left alone")
            continue
        if args.all:
            paths = list(profile.iterdir())
        else:
            paths = [*old(profile / "deps"), *old(profile / "incremental")]
        for path in paths:
            bytes_ = size(path)
            try:
                if args.dry_run:
                    pass
                elif path.is_dir():
                    shutil.rmtree(path)
                else:
                    path.unlink()
                freed += bytes_
            except OSError as error:
                failed += 1
                print(f"could not remove {path}: {error.strerror}")
    print(f"{'would free' if args.dry_run else 'freed'} {freed / 1e6:,.0f} MB")
    for path in sorted(TARGET.iterdir()) if TARGET.is_dir() else ():
        if path.is_dir():
            note = "" if path.name in PROFILES else "  (not a build of ours, never touched)"
            print(f"  target/{path.name}: {size(path) / 1e6:,.0f} MB{note}")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())

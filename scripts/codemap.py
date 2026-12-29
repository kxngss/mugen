"""Keeps the list of files in codemap.md in step with src/.

    python scripts/codemap.py          says which files are missing, gone or without a //! header
    python scripts/codemap.py --fix    adds missing files with their //! header, drops those that are gone

Read what it adds: the line should say what the file is responsible for. The table "To change this,
start here" and the rules are written by hand.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SRC, MAP = ROOT / "src", ROOT / "codemap.md"
LISTED = re.compile(r"- `([^`]+\.(?:rs|wgsl|pdf|py))`: ")


def header(path):
    if path.suffix != ".rs":
        return None
    words = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("//!") or not line[3:].strip():
            break
        words.append(line[3:].strip())
    return " ".join(words) or None


def order(name):
    """The root of a folder first, and then as the folders are."""
    return Path(name).with_suffix("").parts, name.endswith(".wgsl")


def main():
    lines = MAP.read_bytes().decode("utf-8").split("\n")
    listed = {m[1] for line in lines if (m := LISTED.match(line)) and not m[1].startswith("..")}
    files = {p.relative_to(SRC).as_posix() for p in SRC.rglob("*") if p.is_file()}
    bare = sorted(f for f in files if f.endswith(".rs") and not header(SRC / f))
    missing, gone = sorted(files - listed, key=order), sorted(listed - files)
    named = {p for p in re.findall(r"`([\w/]+/\w+\.(?:rs|wgsl))`", "\n".join(lines))}
    stale = sorted(p for p in named - listed if not (SRC / p).exists() and not (ROOT / p).exists())
    left = []
    if "--fix" in sys.argv[1:]:
        lines = [l for l in lines if not ((m := LISTED.match(l)) and m[1] in gone)]
        gone = []
        for name in missing:
            folder = name.split("/")[0].removesuffix(".rs")
            start = next((i for i, l in enumerate(lines) if l.startswith(f"### {folder}/")), None)
            if start is None:
                left.append(name)
                continue
            at = start + 2
            for i in range(start + 1, len(lines)):
                if lines[i].startswith("#"):
                    break
                if (m := LISTED.match(lines[i])) and (at <= start + 2 or order(m[1]) < order(name)):
                    at = i + (order(m[1]) < order(name))
            lines.insert(at, f"- `{name}`: {header(SRC / name) or 'TODO: say what this is.'}")
            print(f"added {name}")
        MAP.write_bytes("\n".join(lines).encode("utf-8"))
        missing = left
    for what, names in (
        ("not in codemap.md", missing),
        ("in codemap.md but gone", gone),
        ("named in codemap.md but does not exist", [p for p in stale if p not in gone]),
        ("no //! header", bare),
    ):
        for name in names:
            print(f"{what}: {name}")
    if missing or gone or stale or bare:
        return 1
    print(f"codemap.md: all {len(files)} files listed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

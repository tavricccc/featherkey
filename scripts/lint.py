"""Check the working tree against a Git revision without rewriting sources."""

import argparse
import difflib
import json
from pathlib import Path
import subprocess
import sys

LIMITS = {
    ".rs": (400, 600), ".xaml": (400, 600), ".cs": (400, 500),
    ".ps1": (400, 500), ".psm1": (400, 500), ".py": (400, 500),
    ".cpp": (400, 600), ".h": (400, 600),
}


def git(*args):
    return subprocess.check_output(["git", *args]).decode("utf-8")


def changes(base):
    revision = git("rev-parse", "--verify", "--end-of-options", base + "^{commit}").strip()
    existing = set(git("ls-tree", "-r", "--name-only", "-z", revision).split("\0"))
    paths = git("diff", "--no-renames", "--name-only", "-z", revision, "--").split("\0")
    paths += git("ls-files", "--others", "--exclude-standard", "-z").split("\0")
    for name in sorted(set(paths)):
        path = Path(name)
        if path.suffix.lower() not in LIMITS or not path.is_file():
            continue
        old = git("show", f"{revision}:{name}") if name in existing else ""
        yield path, old, path.read_text(encoding="utf-8-sig")


def added_lines(old, new):
    matcher = difflib.SequenceMatcher(None, old.splitlines(), new.splitlines(), autojunk=False)
    return {line for tag, _, _, start, end in matcher.get_opcodes() if tag != "equal"
            for line in range(start + 1, end + 1)}


def formatted(source):
    return subprocess.check_output(
        ["rustfmt", "--edition", "2021", "--emit", "stdout"], input=source.encode()
    ).decode().replace("\r\n", "\n")


def check_source(path, old, new):
    warning, limit = LIMITS[path.suffix.lower()]
    if (path.parts[0] == "tests" or path.stem.startswith("test_")
            or path.stem.endswith("_regression")):
        warning, limit = 600, 800
    before, after = len(old.splitlines()), len(new.splitlines())
    if after > max(limit, before):
        yield f"{path}: {before} -> {after} lines (limit {limit}). Split by responsibility."
    elif after > warning and after > before:
        print(f"warning: {path}: {after} lines (review above {warning}).")
    if path.suffix == ".py":
        compile(new, str(path), "exec")
    if path.suffix == ".rs" and (not old or formatted(old) == old):
        if formatted(new) != new:
            yield f"{path}: run rustfmt --edition 2021 on this file."


def clippy(crate, changed):
    command = [
        "cargo", "clippy", "--locked", "--no-deps", "--all-targets",
        "--target", "x86_64-pc-windows-msvc", "--message-format=json", "--",
        "-Wclippy::too_many_lines", "-Wclippy::cognitive_complexity",
        "-Wclippy::undocumented_unsafe_blocks", "-Wclippy::dbg_macro",
        "-Wclippy::todo", "-Wclippy::unimplemented",
    ]
    result = subprocess.run(command, cwd=crate, stdout=subprocess.PIPE)
    seen = set()
    for line in result.stdout.splitlines():
        record = json.loads(line)
        if record["reason"] != "compiler-message":
            continue
        message = record["message"]
        if message["level"] == "error":
            print(message["rendered"], file=sys.stderr)
        if message["level"] != "warning":
            continue
        for span in message["spans"]:
            path = Path(crate, span["file_name"]).resolve()
            if not span["is_primary"] or path not in changed:
                continue
            lines = range(span["line_start"], span["line_end"] + 1)
            if not changed[path].isdisjoint(lines) and message["rendered"] not in seen:
                seen.add(message["rendered"])
                yield message["rendered"]
    result.check_returncode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", required=True)
    parser.add_argument("--static-only", action="store_true")
    args = parser.parse_args()
    errors = []
    changed = {}
    new_cs = []
    for path, old, new in changes(args.base):
        errors.extend(check_source(path, old, new))
        if path.suffix == ".cs" and not old:
            new_cs.append(str(path))
        if path.suffix == ".rs":
            changed[path.resolve()] = added_lines(old, new)
    if new_cs:
        subprocess.run([
            "dotnet", "format", "whitespace", ".", "--folder", "--verify-no-changes",
            "--include", *new_cs,
        ], check=True)
    if not args.static_only:
        for crate in ("shared", "windows"):
            errors.extend(clippy(crate, changed))
    for error in errors:
        print(error, file=sys.stderr)
    if not errors:
        print(f"Source checks passed against {args.base} (static only: {args.static_only}).")
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())

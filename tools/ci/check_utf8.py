#!/usr/bin/env python3
"""Tracked text source must be valid UTF-8.

BYOND 516 reads DM as UTF-8, and Biome and git tooling assume it for the rest, so a stray cp1252 byte (an em
dash or curly quote pasted from an editor that saved in Windows-1252) is a bug: in a DM string it prints as a
replacement character, and in a TSX file it fails the Biome lint for every lane.

    python3 tools/ci/check_utf8.py             # every tracked text file
    python3 tools/ci/check_utf8.py --selftest

Files that are not UTF-8 on purpose (a fixture that proves a tool survives invalid bytes) are listed under
[lint.utf8] exempt_files / exempt_prefixes in tools/ci/lint_scopes.toml. Standard library only.
"""
import os
import subprocess
import sys
import tempfile
import tomllib

TEXT_EXTENSIONS = {
    ".dm", ".dme", ".dmf", ".dms", ".tsx", ".ts", ".js", ".jsx", ".mjs", ".cjs", ".css", ".scss", ".html",
    ".sh", ".cmd", ".bat", ".ps1", ".py", ".rs", ".toml", ".json", ".yml", ".yaml", ".md",
}


def load_scopes(root):
    path = os.path.join(root, "tools", "ci", "lint_scopes.toml")
    with open(path, "rb") as f:
        section = tomllib.load(f).get("lint", {}).get("utf8", {})
    return set(section.get("exempt_files", [])), tuple(section.get("exempt_prefixes", []))


def tracked_files(root):
    out = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, check=True).stdout
    return [p.decode("utf-8", "surrogateescape") for p in out.split(b"\0") if p]


def find_bad(root, files, exempt_files, exempt_prefixes):
    """Returns (path, line number, byte offset) for each file that is not UTF-8."""
    bad = []
    for rel in files:
        if os.path.splitext(rel)[1].lower() not in TEXT_EXTENSIONS:
            continue
        if rel in exempt_files or rel.startswith(exempt_prefixes):
            continue
        try:
            with open(os.path.join(root, rel), "rb") as f:
                data = f.read()
        except OSError:
            continue  # a tracked file deleted in the working tree
        try:
            data.decode("utf-8")
        except UnicodeDecodeError as e:
            bad.append((rel, data.count(b"\n", 0, e.start) + 1, e.start, data[e.start]))
    return bad


def check(root):
    exempt_files, exempt_prefixes = load_scopes(root)
    bad = find_bad(root, tracked_files(root), exempt_files, exempt_prefixes)
    for rel, line, offset, byte in bad:
        print(f"{rel}:{line}: byte 0x{byte:02x} at offset {offset} is not valid UTF-8 (a cp1252 dash, quote or sign?); "
              "convert it to UTF-8, or list an intentional fixture under [lint.utf8] in tools/ci/lint_scopes.toml")
    if bad:
        print(f"check_utf8: {len(bad)} file(s) are not valid UTF-8")
        return 1
    print("check_utf8: every tracked text file is valid UTF-8")
    return 0


def selftest():
    with tempfile.TemporaryDirectory() as root:
        def write(rel, data):
            full = os.path.join(root, rel)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "wb") as f:
                f.write(data)

        write("ok.dm", "// em dash \u2014 and section \u00a7\r\n".encode())
        write("cp1252.dm", b"// em dash \x97 here\n")
        write("mojibake_tail.tsx", b"x = '\xc3\x82\xa7'\n")
        write("truncated.md", "caf\u00e9".encode()[:-1])
        write("image.png", b"\x89PNG\xff\xfe")
        write("fixtures/bad.dm", b"var/a_\xffcache\n")
        write("fixtures/deep/bad.dm", b"\xff\n")
        write("other.dm", b"\xa7\n")
        files = ["ok.dm", "cp1252.dm", "mojibake_tail.tsx", "truncated.md", "image.png", "fixtures/bad.dm",
                 "fixtures/deep/bad.dm", "other.dm", "gone.dm"]
        got = sorted(b[0] for b in find_bad(root, files, {"other.dm"}, ("fixtures/",)))
        want = ["cp1252.dm", "mojibake_tail.tsx", "truncated.md"]
        if got != want:
            print(f"check_utf8 selftest FAILED: flagged {got}, wanted {want}")
            return 1
        line = find_bad(root, ["cp1252.dm"], set(), ())[0]
        if line[1] != 1 or line[3] != 0x97:
            print(f"check_utf8 selftest FAILED: reported {line}")
            return 1
    print("check_utf8 selftest passed")
    return 0


if __name__ == "__main__":
    if "--selftest" in sys.argv[1:]:
        sys.exit(selftest())
    sys.exit(check(os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))))

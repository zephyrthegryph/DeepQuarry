"""A stat-keyed per-file cache for the manifest generators (gen_dme.py, gen_mapping_dme.py, gen_test_includes.py).

The generators read every .dm file under code/ to learn a few facts about each (what it #includes, whether it holds a variant table,
the types it declares). A restart after a merge changes a handful of files, so the facts of every other file are kept in
`<cache>/<checkout>/<name>.pkl`, keyed by the file's path, size and mtime in nanoseconds: a file whose stat is unchanged is never opened.
The store lives OUTSIDE the worktree (nothing a build writes may dirty a checkout; it used to be `data/dme-gen-cache`, which showed as
untracked in a fixture repository with no .gitignore; an old one is left alone, ignored by git): `<cache>` is DME_CACHE_DIR, else E:/fluff-cache/dme-gen-cache (disk budget table
`dme-gen-cache`), else ~/.cache/fluff/dme-gen-cache, and `<checkout>` is a hash of the checkout's absolute path. A caller with a scratch
tree (a selftest) passes its own `store` directory.
A fact is a pure function of the file's text, so a hit gives exactly what a read would. The store carries a stamp (a hash of the
generator sources that compute the facts); a different stamp drops it. `DME_CACHE=0`, `--no-cache` or `CI` turns the cache off, and a
missing or corrupt store is a miss, never an error. Entries of files that no longer exist are dropped on save.
"""
from __future__ import annotations

import hashlib
import os
import pickle
import sys
import tempfile


def cache_root() -> str:
    # DME_CACHE_DIR: where the manifest generators keep their per-file cache (one subdirectory per checkout); never inside a worktree
    env = os.environ.get("DME_CACHE_DIR")
    if env:
        return os.path.abspath(env)
    if os.name == "nt" and os.path.isdir("E:/fluff-cache"):
        return "E:/fluff-cache/dme-gen-cache"
    return os.path.join(os.path.expanduser("~"), ".cache", "fluff", "dme-gen-cache")


def store_for(root: str) -> str:
    """The cache directory of the checkout at `root`: a hash of its absolute path (case-folded on Windows) under cache_root()."""
    key = os.path.normcase(os.path.abspath(root)).replace("\\", "/")
    return os.path.join(cache_root(), hashlib.sha256(key.encode("utf-8")).hexdigest()[:16])


def enabled() -> bool:
    # CI always generates from scratch: the cache is a local convenience, never what a gate's verdict rests on.
    return os.environ.get("DME_CACHE", "1") != "0" and "--no-cache" not in sys.argv and not os.environ.get("CI")


def stamp_of(*paths: str) -> str:
    h = hashlib.sha256()
    for p in paths:
        with open(p, "rb") as fh:
            h.update(fh.read())
        h.update(b"\0")
    return h.hexdigest()


def walk(top: str, root: str, suffix: str = ".dm"):
    """Every file under `top` ending in `suffix`, as (path relative to root with `/`, absolute path, size, mtime_ns), in os.walk order
    (a directory's files in name order, then its subdirectories in name order). The stat comes with the directory listing."""
    out = []

    def one(d: str) -> list[str]:
        dirs = []
        try:
            entries = sorted(os.scandir(d), key=lambda e: e.name)
        except OSError:
            return []
        # One relpath per directory, not per file: relpath(join(d, name), root) is relpath(d, root) joined with name (".": just
        # name). Per file it was about half the walk (0.5 of 0.84 s over 16.8k files, 2026-11-28).
        rel_d = os.path.relpath(d, root).replace("\\", "/")
        prefix = "" if rel_d == "." else rel_d + "/"
        for e in entries:
            try:
                if e.is_dir(follow_symlinks=False):
                    dirs.append(e.path)
                elif e.name.endswith(suffix):
                    st = e.stat()
                    out.append((prefix + e.name, e.path, st.st_size, st.st_mtime_ns))
            except OSError:
                continue
        return dirs

    # os.walk order: this directory's files, then each subdirectory depth first
    def rec(d: str) -> None:
        for sub in one(d):
            rec(sub)

    rec(top)
    return out


class FileCache:
    """`get(key, size, mtime_ns, compute)`: the stored fact when (size, mtime_ns) match, else `compute()` (stored)."""

    def __init__(self, root: str, name: str, stamp: str, use: bool = True, force: bool = False, store: str | None = None):
        self.use = use and (force or enabled())
        self.path = os.path.join(store or store_for(root), name + ".pkl")
        self.stamp = stamp
        self.entries: dict = {}
        self.memo: dict = {}
        self.used: set = set()
        self.dirty = False
        self.hits = self.misses = 0
        if self.use:
            try:
                with open(self.path, "rb") as fh:
                    data = pickle.load(fh)
                if data.get("stamp") == stamp:
                    self.entries = data["entries"]
                    self.memo = data.get("memo", {})
            except Exception:
                self.entries = {}
                self.memo = {}

    def get(self, key, size: int, mtime_ns: int, compute):
        self.used.add(key)
        e = self.entries.get(key)
        if e is not None and e[0] == size and e[1] == mtime_ns:
            self.hits += 1
            return e[2]
        self.misses += 1
        value = compute()
        if self.use:
            self.entries[key] = (size, mtime_ns, value)
            self.dirty = True
        return value

    def memo_get(self, key: str):
        return self.memo.get(key) if self.use else None

    def memo_put(self, key: str, value) -> None:
        if self.use:
            self.memo = {key: value}  # one result: the last inputs
            self.dirty = True

    def save(self) -> None:
        if not self.use:
            return
        gone = [k for k in self.entries if k not in self.used]
        if gone:
            for k in gone:
                del self.entries[k]
            self.dirty = True
        if not self.dirty:
            return
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            fd, tmp = tempfile.mkstemp(dir=os.path.dirname(self.path), suffix=".tmp")
            with os.fdopen(fd, "wb") as fh:
                pickle.dump({"stamp": self.stamp, "entries": self.entries, "memo": self.memo}, fh, protocol=pickle.HIGHEST_PROTOCOL)
            os.replace(tmp, self.path)
        except OSError:
            pass


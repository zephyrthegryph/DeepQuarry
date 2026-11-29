#!/usr/bin/env python3
"""Build-time step: regenerate stale .dmi files into a build-output tree.

FALLBACK ONLY. The live step is native, `dmbc steps icons` (tools/dmb/crates/dm-buildsteps/src/icons.rs): it records each
output's hash, regenerates a missing, changed or corrupt output, and writes canonical bytes with a pinned encoder. The build
runs this module only when the compiler predates that (it answers exit 10). Outputs written here are not canonical; the native
step regenerates them on its next run because their bytes no longer match its record.

For each foo.dmi.toml + foo.png pair under one of the source roots, emit
the corresponding .dmi into the build-output tree at the same relative
path. Example:

    icons/effects/effects.dmi.toml + icons/effects/effects.png
    -> icons/gen/icons/effects/effects.dmi

The build-output tree is wired into deepquarry.dme as a FILE_DIR that
takes precedence over the committed upstream tree — when an output .dmi
exists it shadows the committed icons/... .dmi at runtime, falling back
to upstream when missing.

Dirty rule:
    Cache a BLAKE2b digest of (PNG_bytes + separator + TOML_bytes) in a
    sidecar foo.dmi.hash next to the output .dmi. The pair is dirty when
    any of:
      * output .dmi missing
      * hash sidecar missing
      * recomputed input hash differs from sidecar

Why content-hash and not mtime: `git checkout` rewrites source-file mtimes
even when content is unchanged, so an mtime-based check considered every
file dirty after every branch switch — 2400+ files repacked for ~6 min of
work that produced byte-identical output. The hash sidecar isolates the
"did the bytes actually change" question from the "did the filesystem
update timestamps" question.

Repack itself is CPU-bound on PIL/Pillow; the dirty pass parallelises
across a thread pool (I/O bound) and the actual repack across a process
pool (true CPU work).

Usage:
    python -m tools.dq_icons.build_step --output icons/gen \
        icons modular_chomp/icons modular_dq/icons maps
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import time
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor, as_completed
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from . import repack as repack_mod  # noqa: E402

# Repack workers each hold whole sprite sheets in memory (some reach 2 GB), so the
# pool is small by default. DQ_ICON_WORKERS overrides it.
_DEFAULT_REPACK_WORKERS = 4


def configured_workers(env) -> int:
    """DQ_ICON_WORKERS: a plain decimal 1-32 (no sign, padding or leading zero), default 4; the same rule as the native step
    (dm-buildsteps/src/icons.rs, configured_workers)."""
    raw = env.get("DQ_ICON_WORKERS")
    if raw is None:
        return _DEFAULT_REPACK_WORKERS
    if not (0 < len(raw) <= 2 and raw.isascii() and raw.isdigit() and not raw.startswith("0") and 1 <= int(raw) <= 32):
        raise ValueError(f"DQ_ICON_WORKERS must be a whole number from 1 to 32, not {raw[:20]!r}")
    return int(raw)


def _pid_alive_waiter(pid: int):
    """Return a blocking callable that returns when process `pid` has exited."""
    if os.name == "nt":
        import ctypes

        kernel32 = ctypes.windll.kernel32
        SYNCHRONIZE = 0x00100000
        handle = kernel32.OpenProcess(SYNCHRONIZE, False, pid)
        if not handle:
            return None  # already gone, or not ours to watch

        def wait() -> None:
            kernel32.WaitForSingleObject(handle, 0xFFFFFFFF)

        return wait

    def wait() -> None:
        while os.getppid() == pid:
            time.sleep(1.0)

    return wait


def _exit_when_gone(pid: int, why: str) -> None:
    """Exit this process as soon as `pid` exits.

    Windows does not kill child processes with their parent. When a build is killed,
    its icon repack (and that repack's worker pool) would otherwise keep running,
    orphaned, holding gigabytes. Every repack process therefore watches its parent.
    """
    import threading

    wait = _pid_alive_waiter(pid)
    if wait is None:
        os._exit(3)

    def watch() -> None:
        wait()
        print(f"icon-repack: {why} (pid {pid}) exited; stopping", file=sys.stderr, flush=True)
        os._exit(3)

    threading.Thread(target=watch, name="parent-watch", daemon=True).start()


def _worker_init(parent_pid: int) -> None:
    _exit_when_gone(parent_pid, "repack main process")

# BLAKE2b truncated to 16 bytes -> 32-char hex digest. Plenty of bits
# against accidental collision for ~10k sources; cheaper to compute and
# write than a full 64-byte digest.
_HASH_BYTES = 16
_INPUT_SEPARATOR = b"\x00png-toml-separator\x00"


def _output_dmi_path(toml: Path, output_root: Path) -> Path:
    # foo/bar/baz.dmi.toml under cwd -> output_root/foo/bar/baz.dmi
    rel = toml.with_suffix("")  # strip .toml -> foo/bar/baz.dmi
    return output_root / rel


def _hash_sidecar_path(out_dmi: Path) -> Path:
    # foo.dmi -> foo.dmi.hash
    return out_dmi.with_name(out_dmi.name + ".hash")


def _hash_inputs(png: Path, toml: Path) -> str:
    h = hashlib.blake2b(digest_size=_HASH_BYTES)
    h.update(png.read_bytes())
    h.update(_INPUT_SEPARATOR)
    h.update(toml.read_bytes())
    return h.hexdigest()


# A shared repack cache (DQ_ICON_SEED, e.g. another checkout's icons/gen). A fresh
# worktree copies outputs whose hash sidecar matches its inputs instead of repacking
# every icon; anything that differs is repacked as usual.
_SEED_ROOT: Path | None = None
_OUTPUT_ROOT: Path | None = None


def _seed_from_cache(out_dmi: Path, current_hash: str) -> bool:
    if _SEED_ROOT is None or _OUTPUT_ROOT is None:
        return False
    try:
        rel = out_dmi.relative_to(_OUTPUT_ROOT)
    except ValueError:
        if os.environ.get("DQ_ICON_SEED_DEBUG"):
            print(f"seed outside {out_dmi}", file=sys.stderr)
        return False
    seed_dmi = _SEED_ROOT / rel
    seed_hash = _hash_sidecar_path(seed_dmi)
    try:
        if seed_hash.read_text(encoding="ascii").strip() != current_hash:
            if os.environ.get("DQ_ICON_SEED_DEBUG"):
                print(f"seed stale {rel}", file=sys.stderr)
            return False
        out_dmi.parent.mkdir(parents=True, exist_ok=True)
        import shutil

        shutil.copyfile(seed_dmi, out_dmi)
        _hash_sidecar_path(out_dmi).write_text(current_hash, encoding="ascii")
        return True
    except OSError as e:
        if os.environ.get("DQ_ICON_SEED_DEBUG"):
            print(f"seed miss {rel}: {e!r}", file=sys.stderr)
        return False


def _check_one(
    args: tuple[Path, Path],
) -> tuple[Path, Path, bool, str | None]:
    """Worker for the dirty-check thread pool.

    Returns (toml, out_dmi, dirty, current_hash). current_hash is None
    when the input is malformed (missing PNG sibling) — caller skips
    those silently the same way mtime mode used to.
    """
    toml, out_dmi = args
    png = toml.with_suffix("").with_suffix(".png")  # foo.dmi.toml -> foo.png
    if not png.exists():
        return toml, out_dmi, False, None
    current_hash = _hash_inputs(png, toml)
    if not out_dmi.exists():
        if _seed_from_cache(out_dmi, current_hash):
            return toml, out_dmi, False, current_hash
        return toml, out_dmi, True, current_hash
    sidecar = _hash_sidecar_path(out_dmi)
    if not sidecar.exists():
        return toml, out_dmi, True, current_hash
    try:
        cached_hash = sidecar.read_text(encoding="ascii").strip()
    except OSError:
        return toml, out_dmi, True, current_hash
    if cached_hash != current_hash:
        return toml, out_dmi, True, current_hash
    return toml, out_dmi, False, current_hash


def _repack_one(args: tuple[Path, Path, str]) -> tuple[Path, str | None]:
    """Worker for the repack process pool.

    Repacks `toml` into `out_dmi`, writes the hash sidecar on success.
    Returns (toml, error_str_or_None).
    """
    toml, out_dmi, input_hash = args
    tmp = out_dmi.with_name(f".{out_dmi.name}.{os.getpid()}-py.tmp")
    try:
        # Atomic: a temporary file beside the output, flushed to disk, renamed over it (a crash leaves the old file or the new
        # one, never a torn one).
        repack_mod.repack(toml, out_path=tmp)
        with open(tmp, "rb+") as f:
            os.fsync(f.fileno())
        os.replace(tmp, out_dmi)
        _hash_sidecar_path(out_dmi).write_text(input_hash, encoding="ascii")
        return toml, None
    except Exception as e:  # noqa: BLE001
        try:
            tmp.unlink()
        except OSError:
            pass
        return toml, f"{type(e).__name__}: {e}"


# Stat fingerprint fast path. Hashing every PNG on every build reads hundreds of MB to learn that
# nothing changed. After a pair passes the content-hash check (or is repacked) its source and output
# stats are recorded in <output>/.stat-manifest.json; a later run whose stats are identical skips the
# read. Any difference (a branch switch rewrites mtimes, an edit changes size or mtime) falls back to
# the BLAKE2b check above, which stays the authority. DQ_ICON_FORCE_HASH=1 ignores the manifest.
_MANIFEST_NAME = ".stat-manifest.json"
_MANIFEST_VERSION = 1


def _stat_sig(path: Path) -> str | None:
    try:
        st = path.stat()
    except OSError:
        return None
    return f"{st.st_size}:{st.st_mtime_ns}"


def _fingerprint(toml: Path, out_dmi: Path) -> str | None:
    png = toml.with_suffix("").with_suffix(".png")
    sigs = [_stat_sig(png), _stat_sig(toml), _stat_sig(out_dmi), _stat_sig(_hash_sidecar_path(out_dmi))]
    if any(x is None for x in sigs):
        return None
    return "|".join(sigs)  # type: ignore[arg-type]


def _load_manifest(output_root: Path) -> dict[str, str]:
    if os.environ.get("DQ_ICON_FORCE_HASH") == "1":
        return {}
    try:
        data = json.loads((output_root / _MANIFEST_NAME).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(data, dict) or data.get("version") != _MANIFEST_VERSION:
        return {}
    entries = data.get("entries")
    return entries if isinstance(entries, dict) else {}


def _save_manifest(output_root: Path, entries: dict[str, str]) -> None:
    try:
        output_root.mkdir(parents=True, exist_ok=True)
        tmp = output_root / (_MANIFEST_NAME + f".{os.getpid()}.tmp")
        tmp.write_text(json.dumps({"version": _MANIFEST_VERSION, "entries": entries}), encoding="utf-8")
        os.replace(tmp, output_root / _MANIFEST_NAME)
    except OSError:
        pass  # a missing manifest only costs the next run a hash pass


def _gather_tomls(roots: list[Path], output_root: Path) -> list[Path]:
    tomls: list[Path] = []
    for r in roots:
        if not r.exists():
            continue
        # Don't descend into the output tree itself if it happens to live
        # under one of the source roots (e.g. icons/gen inside icons/).
        for toml in r.rglob("*.dmi.toml"):
            try:
                toml.relative_to(output_root)
                continue  # the toml is inside the output tree — skip
            except ValueError:
                pass
            tomls.append(toml)
    tomls.sort()
    return tomls


def _sweep_stale(output_root: Path, live_dmis: set[Path]) -> int:
    """Delete every .dmi (and .hash sidecar) under output_root whose
    source was removed.

    When a PNG/TOML source pair gets deleted from the committed source
    tree the corresponding icons/gen/.../foo.dmi lingers indefinitely
    because nothing tracks back-references. This sweep walks the output
    tree once after the repack pass and prunes anything not in the live
    set (a few MB and ~250 files in the typical post-deletion state).

    Also removes empty parent directories left behind by the sweep so
    icons/gen stays tidy.
    """
    if not output_root.exists():
        return 0
    live = {os.path.normcase(str(p)) for p in live_dmis}
    removed = 0
    for dirpath, _dirs, files in os.walk(output_root):
        for name in files:
            if not name.endswith(".dmi"):
                continue
            f = Path(dirpath) / name
            if os.path.normcase(str(f)) in live:
                continue
            sidecar = _hash_sidecar_path(f)
            try:
                f.unlink()
                if sidecar.exists():
                    sidecar.unlink()
                removed += 1
            except OSError:
                pass
    # Sweep empty dirs bottom-up (os.walk topdown=False visits children first).
    if removed:
        for dirpath, _dirs, _files in os.walk(output_root, topdown=False):
            if Path(dirpath) == output_root:
                continue
            try:
                Path(dirpath).rmdir()  # only succeeds if empty
            except OSError:
                pass
    return removed


def run(roots: list[Path], output_root: Path) -> int:
    repack_workers = configured_workers(os.environ)  # before the scan: a bad value fails at once
    tomls = _gather_tomls(roots, output_root)
    if not tomls:
        return 0

    t0 = time.monotonic()

    # Pass 1: parallel dirty check (thread pool — bottleneck is file I/O,
    # hashing is cheap enough not to need processes).
    check_inputs = [(t, _output_dmi_path(t, output_root)) for t in tomls]
    dirty: list[tuple[Path, Path, str]] = []
    skipped = 0
    manifest = _load_manifest(output_root)
    new_manifest: dict[str, str] = {}
    pending: list[tuple[Path, Path]] = []
    for toml, out_dmi in check_inputs:
        fp = _fingerprint(toml, out_dmi)
        if fp is not None and manifest.get(toml.as_posix()) == fp:
            new_manifest[toml.as_posix()] = fp
            skipped += 1
        else:
            pending.append((toml, out_dmi))
    stat_skipped = skipped
    # 4x CPUs is a sweet spot for I/O bound work with cheap CPU per item.
    check_workers = min(16, 4 * repack_workers)
    with ThreadPoolExecutor(max_workers=check_workers) as pool:
        for toml, out_dmi, is_dirty, current_hash in pool.map(
            _check_one, pending, chunksize=32
        ):
            if current_hash is None:
                continue  # missing PNG sibling — ignored
            if is_dirty:
                dirty.append((toml, out_dmi, current_hash))
            else:
                skipped += 1

    check_dt = time.monotonic() - t0

    # Pass 2: parallel repack (process pool — PIL is CPU bound, GIL
    # would serialise it in threads).
    repacked = 0
    failures: list[tuple[Path, str]] = []
    if dirty:
        # Sequential cost per item is ~150ms; below ~30 dirty items the
        # process-pool startup tax dominates and serial is faster.
        if len(dirty) < 30:
            for args in dirty:
                toml, err = _repack_one(args)
                if err:
                    failures.append((toml, err))
                else:
                    repacked += 1
        else:
            with ProcessPoolExecutor(
                max_workers=repack_workers,
                initializer=_worker_init,
                initargs=(os.getpid(),),
            ) as pool:
                for toml, err in pool.map(_repack_one, dirty, chunksize=8):
                    if err:
                        failures.append((toml, err))
                    else:
                        repacked += 1

    # Record fingerprints of everything now known good (failed repacks stay out so they are retried).
    failed = {t for t, _ in failures}
    for toml, out_dmi in pending:
        if toml in failed:
            continue
        fp = _fingerprint(toml, out_dmi)
        if fp is not None:
            new_manifest[toml.as_posix()] = fp
    if new_manifest != manifest:
        _save_manifest(output_root, new_manifest)

    # Pass 3: sweep stale outputs whose source has been deleted. Cheap
    # bookkeeping — runs after every build, no-ops when nothing's stale.
    live_dmis = {out_dmi for _, out_dmi in check_inputs}
    pruned = _sweep_stale(output_root, live_dmis)

    dt = time.monotonic() - t0
    print(
        f"icon-repack: {repacked} regenerated into {output_root}, "
        f"{skipped} up-to-date ({stat_skipped} by stat), {pruned} stale pruned, "
        f"{len(failures)} failed in {dt:.1f}s "
        f"(dirty-check {check_dt:.1f}s)"
    )
    for p, msg in failures[:20]:
        print(f"  FAIL {p}: {msg}")
    if len(failures) > 20:
        print(f"  ... and {len(failures) - 20} more")
    return 1 if failures else 0


def _main_checkout_output(output: Path) -> str:
    """The same output tree in the repository's main checkout, when this is a worktree."""
    import subprocess

    try:
        common = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            capture_output=True, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0), text=True, timeout=10, check=True,
        ).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""
    if not common:
        return ""
    return str(Path(common).parent / output)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("roots", nargs="+", type=Path, help="Source roots to scan for *.dmi.toml.")
    ap.add_argument(
        "--output",
        type=Path,
        required=True,
        help="Build-output root. Generated .dmi files land at <output>/<source-relative-path>.",
    )
    args = ap.parse_args()
    global _SEED_ROOT, _OUTPUT_ROOT
    _OUTPUT_ROOT = args.output.resolve()
    seed = os.environ.get("DQ_ICON_SEED", "") or _main_checkout_output(args.output)
    if seed and Path(seed).is_dir() and Path(seed).resolve() != _OUTPUT_ROOT:
        _SEED_ROOT = Path(seed).resolve()
    # If the build that started us is killed, stop too (and the pool with us).
    if os.environ.get("DQ_ICON_NO_PARENT_WATCH") != "1":
        build_pid = os.environ.get("DQ_BUILD_PID", "")
        watched = int(build_pid) if build_pid.isdigit() else os.getppid()
        _exit_when_gone(watched, "build process")
    return run(args.roots, args.output.resolve())


if __name__ == "__main__":
    sys.exit(main())

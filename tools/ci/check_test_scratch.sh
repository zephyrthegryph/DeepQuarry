#!/usr/bin/env bash
# Rust tests under tools/dmb must not build scratch directories under E:/fluff-cache by hand: they take them from the shared per-process root in
# tools/dmb/shared/test_scratch.rs (`crate::test_scratch::root()` / `dir(label)`), which deletes itself when the test process exits.
# Fixed paths that are only compared as strings, and the daemon's own default roots, are listed here. The machine cache root convention
# (`let conventional = Path::new("E:/fluff-cache");` in dm-cache's machine_cache_root) only tests whether the directory exists; it creates nothing.
# `--selftest` proves the rule on a scratch tree: a hand-made scratch directory is flagged, the convention line and comments are not.
set -uo pipefail
cd "$(dirname "$0")/../.."
allow='dmb-bin|session-output-fixture|worktree-specific-cache|unused-resident-map-fixture|dmbd/cache|dmbd/publication-leases|dmb-daemon|dmb-native-v2\)|let conventional = Path::new\("E:/fluff-cache"\);|^[^:]*:[0-9]+:\s*//'

scan() {
	grep -rnE 'E:/fluff-cache' "$@" --include=*.rs 2>/dev/null | grep -vE "$allow" | grep -vE 'daemon/(resident|analysis)\.rs' || true
}

if [ "${1:-}" = "--selftest" ]; then
	tmp="$(mktemp -d)"
	trap 'rm -rf "$tmp"' EXIT
	mkdir -p "$tmp/good" "$tmp/bad"
	cat > "$tmp/good/a.rs" <<'RS'
    let conventional = Path::new("E:/fluff-cache");
    // a comment naming E:/fluff-cache is fine
RS
	cat > "$tmp/bad/b.rs" <<'RS'
    std::fs::create_dir_all("E:/fluff-cache/my-test-scratch").unwrap();
RS
	if [ -n "$(scan "$tmp/good")" ]; then echo "check_test_scratch selftest: convention line wrongly flagged"; exit 1; fi
	if [ -z "$(scan "$tmp/bad")" ]; then echo "check_test_scratch selftest: hand-made scratch dir not flagged"; exit 1; fi
	echo "check_test_scratch selftest: ok"
	exit 0
fi

hits="$(scan tools/dmb/crates tools/dmb/src)"
if [ -n "$hits" ]; then
	echo "check_test_scratch: scratch under E:/fluff-cache outside the shared guard (use crate::test_scratch::root() or dir()):"
	echo "$hits"
	exit 1
fi
echo "check_test_scratch: ok"

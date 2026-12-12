#!/usr/bin/env bash
# Test for tools/focused_test.sh's zero-run guard: a requested name that would run no test is refused before compiling (an abstract parent,
# named with its children; a glob matching only abstract parents), and after a run every asked test must be in the record (unrun_tests()).
# Before the guard, naming an abstract parent ran nothing and reported a pass: 88 children of 8 named parents never ran (2026-12-12).
#
#   bash tools/ci/test_focused_zero_run.sh
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
fails=0
ok() { echo "ok: $*"; }
fail() { echo "FAIL: $*"; fails=$((fails + 1)); }

for f in included_files test_types abstract_test_types resolve_test_name unrun_tests close_matches report_unknown; do
	eval "$(sed -n "/^$f() {/,/^}/p" "$ROOT/tools/focused_test.sh")"
done

cd "$T" && git init -q . && mkdir -p code/tests/unit_tests
echo '#include "code\tests\unit_tests\_unit_tests.dm"' >fluffstation.dme
printf '#include "fixture.dm"\n' >code/tests/unit_tests/_unit_tests.dm
cat >code/tests/unit_tests/fixture.dm <<'DM'
/datum/unit_test/plain_top
/datum/unit_test/pp
	abstract_type = /datum/unit_test/pp
/datum/unit_test/pp/emitter_firing
/datum/unit_test/pp/fusion
	abstract_type = /datum/unit_test/pp/fusion
/datum/unit_test/pp/fusion/decay/Run()
	return
/datum/unit_test/lone
	abstract_type = /datum/unit_test/lone
DM
git add -A

# resolve <args...>: prints the selected tests, then "bad=<0|1>", then what it reported (stderr).
resolve() {
	(
		all_types="" abstract_types="" bad_names=0 tests=()
		for a in "$@"; do resolve_test_name "$a"; done
		for t in "${tests[@]}"; do echo "sel $t"; done
		echo "bad=$bad_names"
	) 2>&1
}

out="$(resolve plain_top /datum/unit_test/pp/emitter_firing)"
grep -qx 'bad=0' <<<"$out" && grep -qx 'sel plain_top' <<<"$out" && grep -qx 'sel pp/emitter_firing' <<<"$out" \
	&& ok "concrete names are selected" || fail "concrete names: $out"

out="$(resolve pp)"
grep -qx 'bad=1' <<<"$out" && ok "an abstract parent is refused" || fail "abstract parent accepted: $out"
grep -q 'abstract parent' <<<"$out" && grep -qx '    pp/emitter_firing' <<<"$out" && grep -qx '    pp/fusion/decay' <<<"$out" \
	&& ok "the refusal names every concrete child" || fail "children not listed: $out"
grep -qx '    pp/fusion' <<<"$out" && fail "an abstract child was listed as runnable: $out" || ok "abstract children are not listed"
grep -q '^sel ' <<<"$out" && fail "an abstract parent added tests: $out" || ok "an abstract parent selects nothing"

out="$(resolve 'pp/*')"
grep -qx 'bad=0' <<<"$out" && grep -qx 'sel pp/emitter_firing' <<<"$out" && grep -qx 'sel pp/fusion/decay' <<<"$out" \
	&& ! grep -qx 'sel pp/fusion' <<<"$out" && ok "a glob selects the concrete children only" || fail "glob over children: $out"

out="$(resolve 'lon*')"
grep -qx 'bad=1' <<<"$out" && grep -q 'only abstract parents' <<<"$out" && ok "a glob matching only abstract parents is refused" \
	|| fail "abstract-only glob: $out"

out="$(resolve no_such_test)"
grep -qx 'bad=1' <<<"$out" && ok "an unknown name is still refused" || fail "unknown name accepted: $out"

# After the run: every asked test must be in the record (passed, failed or skipped).
cat >"$T/rec.json" <<'JSON'
{"tests": {"/datum/unit_test/plain_top": {"status": 0}, "/datum/unit_test/pp/emitter_firing": {"status": 2}}}
JSON
if command -v node >/dev/null; then
	out="$(unrun_tests "$T/rec.json" plain_top pp/emitter_firing)"
	[ -z "$out" ] && ok "run and skipped tests count as run" || fail "unrun_tests flagged a run test: $out"
	out="$(unrun_tests "$T/rec.json" plain_top /datum/unit_test/pp/fusion/decay)"
	[ "$out" = "/datum/unit_test/pp/fusion/decay" ] && ok "a test missing from the record is named" || fail "missing test not named: '$out'"
else
	fail "node is needed for unrun_tests"
fi

[ "$fails" -eq 0 ] && echo "test_focused_zero_run: all passed" || { echo "test_focused_zero_run: FAILED"; exit 1; }

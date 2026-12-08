#!/usr/bin/env bash
# Land the lane you are in on master, in seconds. No gates, no stamps, no queue: test what you judge reasonable first.
#
#   bash tools/land.sh          # from the lane's worktree, everything committed
#
# Fetches, merges origin/master, pushes to master, and on a lost race merges and pushes again.
# Refuses only: a checkout that is not a lane (the main checkout, test-server, play worktrees, master itself), a dirty tree, a merge conflict, and committing
# user save data. A lane that adds, moves or deletes .dm files (or merged master's) lands with its manifests regenerated: the dme merge driver unions
# include sets, which can leave an order gen_dme.py would not write (2026-11-07, window_dock.dm), so a stale manifest is committed here, never pushed.
# A conflict is left in the tree for you to resolve and commit; run this again afterwards. --light is accepted and means nothing.
set -uo pipefail
# Below normal priority, for this script and everything it starts (cargo and rustc, the analyzer, git): the machine is also the user's desktop.
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/run_below_normal.sh"
die() { echo "land: REFUSED: $*" >&2; exit 1; }
# Whether $1 is an ancestor of (or equal to) $2, as `git merge-base --is-ancestor` answers it, in one `git merge-base`: an ancestor is
# exactly its own best common ancestor with the other. `--is-ancestor` walks all of master's history when the answer is no (a lane
# with commits of its own, asked whether it is in master): 3 s per call on a quiet machine, and over 13 minutes under heavy disk load
# (2026-11-28, a land that timed out); merge-base stops where the two histories meet (0.25 s).
is_ancestor() { local base; base="$(git merge-base "$1" "$2" 2>/dev/null)" || return 1; [ "$base" = "$(git rev-parse -q --verify "$1^{commit}")" ]; }
# Regenerates fluffstation.dme (and the mapping manifest) when the lane's change against master touches what they list, and commits the difference.
regen_manifests() {
	[ -f tools/build/gen_dme.py ] || return 0
	git diff --quiet origin/master HEAD -- '*.dm' '*.dme' tools/build/dme_spec.txt tools/build/gen_dme.py tools/build/gen_mapping_dme.py 'maps/**' && return 0
	python3 tools/build/gen_dme.py >/dev/null || die "tools/build/gen_dme.py failed"
	[ ! -f tools/build/gen_mapping_dme.py ] || python3 tools/build/gen_mapping_dme.py >/dev/null || die "tools/build/gen_mapping_dme.py failed"
	local files=""; for f in fluffstation.dme fluffstation.mapping.dme 'maps/~mapping/variant_stubs.dm'; do [ -e "$f" ] && files="$files $f"; done
	git diff --quiet -- $files && return 0
	git add -- $files && git commit -q -m "Regenerate fluffstation.dme and fluffstation.mapping.dme (land: the merged manifest was stale)" -- $files || die "could not commit the regenerated manifests"
	echo "land: the manifest was stale after the merge; regenerated and committed it"
	[ -z "$(git status --porcelain --untracked-files=normal | head -n 1)" ] || die "regenerating the manifests left other changes: $(git status --short | head -3 | tr '\n' ' ')"
}
# The merge drivers (fluffstation.dme, baselines, lint_scopes.toml) are supplied per command; without them a plain merge conflicts on those files.
. "$(dirname "${BASH_SOURCE[0]}")/git_safe.sh" || die "cannot load git_safe.sh"
root="$(git rev-parse --show-toplevel 2>/dev/null)" || die "not in a git checkout"
root="$(cd "$root" && pwd -W 2>/dev/null || pwd)"
lanes="${LAND_LANE_ROOT:-E:/projects/dq-wt}"
case "$root" in
	"$lanes"/test-server|"$lanes"/test-server/*|"$lanes"/play|"$lanes"/play-*|"$lanes"/merge-base|"$lanes"/train-base) die "$root is not a lane checkout" ;;
	"$lanes"/*) ;;
	*) die "$root is not under $lanes: lease a lane (bash tools/lane_pool.sh lease <branch>)" ;;
esac
cd "$root" || exit 1
branch="$(git symbolic-ref -q --short HEAD)" || die "a detached HEAD: land from a lane branch"
case "$branch" in master|main) die "you are on $branch: land from a lane branch" ;; esac
git update-index -q --refresh >/dev/null 2>&1
# A file git lists as modified whose content equals the index is not an edit: its index entry was recorded from a CRLF copy (an editor
# wrote CRLF before `git add` normalised it) and the file is LF now, or the other way round. Git skips the content comparison when the
# recorded size differs, so `status` reports it modified for good and a refresh does not heal it (runtime/tools/run_dd.js, 2026-12-08).
# `git add` of such a path stages nothing and records the stat again; a path with a real change is left alone.
while IFS= read -r -d '' p; do
	git diff --quiet -- "$p" 2>/dev/null && git add -- "$p" 2>/dev/null
done < <(git diff-files --name-only -z 2>/dev/null)
[ -z "$(git status --porcelain --untracked-files=normal | head -n 1)" ] || { git status --short | head -8 >&2; die "the tree is not clean: commit your change first"; }
t0=$(date +%s)
for round in 1 2 3 4 5 6; do
	git fetch -q origin || die "git fetch failed"
	saves="$(git diff --name-only origin/master...HEAD -- 'data/player_saves' 'data/player_saves/*' | head -n 3 | tr '\n' ' ')"
	[ -z "$saves" ] || die "the lane commits user save data ($saves)"
	if is_ancestor HEAD origin/master; then echo "land: $branch is already in origin/master"; exit 0; fi
	if ! is_ancestor origin/master HEAD; then
		git merge -q --no-edit origin/master || die "a merge conflict with master: resolve and commit it, then run this again"
	fi
	regen_manifests
	sha="$(git rev-parse HEAD)"
	if git push -q origin "$sha:refs/heads/master"; then
		git fetch -q origin
		is_ancestor "$sha" origin/master || die "the push returned 0 but origin/master does not hold ${sha:0:12}"
		echo "land: landed $branch as ${sha:0:12} in $(( $(date +%s) - t0 )) s (round $round)"
		bash "$(dirname "${BASH_SOURCE[0]}")/post_push_check.sh" start 2>/dev/null || true # report only, returns at once
		cat "${HEALTH_STATE:-E:/fluff-cache/health}/MASTER_BROKEN.txt" 2>/dev/null >&2 || true
		exit 0
	fi
	git fetch -q origin 2>/dev/null || true
	if is_ancestor origin/master "$sha" 2>/dev/null; then die "the push failed although origin/master is behind ${sha:0:12}: not a lost race (auth, hook or network); git's message is above"; fi
	echo "land: lost a race for master (round $round); merging again"
done
die "master kept moving for 6 rounds; run this again"

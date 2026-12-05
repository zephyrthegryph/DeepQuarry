#!/usr/bin/env bash
# Sourced by the merge tooling (merge_master.sh, lane_pool.sh).
# Turns git's automatic stashing off for every git command the script runs, whatever a repository, worktree or user config says
# (merge --autostash / merge.autoStash, rebase.autoStash, pull.autoStash). Stashing is forbidden in these checkouts, and on a dirty
# or half-merged tree an automatic one fails halfway and leaves a stale index. Nothing in the tools passes --autostash.
_git_cfg_n="${GIT_CONFIG_COUNT:-0}"
for _git_cfg_k in merge.autoStash rebase.autoStash pull.autoStash; do
	export "GIT_CONFIG_KEY_$_git_cfg_n=$_git_cfg_k" "GIT_CONFIG_VALUE_$_git_cfg_n=false"
	_git_cfg_n=$((_git_cfg_n + 1))
done
# The merge driver for tools/ci/*_baseline.txt (.gitattributes merge=baseline; tools/ci/baseline_merge_driver.sh), supplied per command
# like the lines above so a clean worktree needs no `git config`. A branch whose tree lacks the script gets a normal conflict.
export "GIT_CONFIG_KEY_$_git_cfg_n=merge.baseline.driver" "GIT_CONFIG_VALUE_$_git_cfg_n=bash tools/ci/baseline_merge_driver.sh %O %A %B %P"
_git_cfg_n=$((_git_cfg_n + 1))
export "GIT_CONFIG_KEY_$_git_cfg_n=merge.baseline.name" "GIT_CONFIG_VALUE_$_git_cfg_n=shrink-only baseline merge"
_git_cfg_n=$((_git_cfg_n + 1))
# The merge driver for fluffstation.dme (.gitattributes merge=dme; tools/build/dme_merge_driver.sh): the generated manifest merges by
# its include sets, never by text. A branch whose tree lacks the script gets the driver's failure, and git a normal conflict.
export "GIT_CONFIG_KEY_$_git_cfg_n=merge.dme.driver" "GIT_CONFIG_VALUE_$_git_cfg_n=bash tools/build/dme_merge_driver.sh %O %A %B %P"
_git_cfg_n=$((_git_cfg_n + 1))
export "GIT_CONFIG_KEY_$_git_cfg_n=merge.dme.name" "GIT_CONFIG_VALUE_$_git_cfg_n=generated fluffstation.dme: merge the include sets"
_git_cfg_n=$((_git_cfg_n + 1))
# The merge driver for tools/ci/lint_scopes.toml (.gitattributes merge=lint-scopes; tools/ci/lint_scopes_merge_driver.sh): two sides
# that lower ceilings on the same or adjacent lines merge to the lower values; anything else conflicts as a text merge would.
export "GIT_CONFIG_KEY_$_git_cfg_n=merge.lint-scopes.driver" "GIT_CONFIG_VALUE_$_git_cfg_n=bash tools/ci/lint_scopes_merge_driver.sh %O %A %B %P"
_git_cfg_n=$((_git_cfg_n + 1))
export "GIT_CONFIG_KEY_$_git_cfg_n=merge.lint-scopes.name" "GIT_CONFIG_VALUE_$_git_cfg_n=lint_scopes.toml: the lower ceiling wins"
_git_cfg_n=$((_git_cfg_n + 1))
export GIT_CONFIG_COUNT="$_git_cfg_n"
unset _git_cfg_n _git_cfg_k


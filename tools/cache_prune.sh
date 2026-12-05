#!/usr/bin/env bash
# The cache prune is the disk budget now: tools/disk_budget.sh enforces tools/ci/disk_budget.toml (a size cap, an age cap and an eviction policy for
# every directory under E:/fluff-cache and every per-worktree growth dir, a total cap, the disk floor). Kept as the old entry point:
#
#   bash tools/cache_prune.sh [--dry-run]
exec bash "$(dirname "${BASH_SOURCE[0]}")/disk_budget.sh" enforce --force "$@"

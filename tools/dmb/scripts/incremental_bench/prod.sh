#!/usr/bin/env bash
# The production-dme run of the measurements: fluffstation.dme (-DCBT) through its own daemon, a warm request and then the
# given shapes (default: newtype midtype body), with a cold compile and dmb-equiv after the last one.
#
#   bash tools/dmb/scripts/incremental_bench/prod.sh <label> <dmbc.exe> [shape ...]
#
# Environment as for run_shapes.sh (DMB_INCREMENTAL_OUTPUT=0, DMB_LINK_VERIFY=1, DMB_COMPOSE_VERIFY=1, ...).
set -uo pipefail
label="${1:?usage: prod.sh <label> <dmbc.exe> [shape ...]}"
compiler="${2:?usage: prod.sh <label> <dmbc.exe> [shape ...]}"
shift 2
shapes=("$@")
[ ${#shapes[@]} -gt 0 ] || shapes=(newtype midtype body)
last="${shapes[${#shapes[@]}-1]}"
EQUIV_AFTER="${EQUIV_AFTER:-$last}" exec bash "$(dirname "$0")/run_shapes.sh" "$label" "$compiler" prod warm "${shapes[@]}"

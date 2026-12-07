#!/usr/bin/env bash
# Runs the edit shapes of shapes.py through one compiler on its own daemon and records, per request, the client log, the wall
# time and the daemon's CPU seconds (the process's TotalProcessorTime delta). tools/dmb/doc/incremental_core.md section 9.
#
#   bash tools/dmb/scripts/incremental_bench/run_shapes.sh <label> <dmbc.exe> [test|prod] [shape ...]
#
# label     names the run: its directory is data/incremental_bench/<label>/ in this worktree and its daemon namespace
#           is ib-<label>-<pid>; the compiler is copied into that directory first, so a rebuild cannot change it mid-run.
# test|prod fluffstation.test.dme (-DCBT -DCIBUILDING -DCITESTING -DDEBUG; the manifest is a copy of fluffstation.dme) or
#           fluffstation.dme (-DCBT). Default test.
# shapes    default: every shape of shapes.py in its order (warm first: a cold compile that fills the session).
#
# Environment passed to the daemon (it reads these when it starts, so they hold for the whole run): DMB_INCREMENTAL_OUTPUT,
# DMB_LINK_VERIFY, DMB_COMPOSE_VERIFY, ... set them on the command line. DMB_TIMINGS_DETAIL=1 is always on. WORKERS (default 4).
# EQUIV_AFTER=<shape>: after that shape's request, keep the daemon's output pair, compile the same tree cold with the same
# compiler (--no-daemon --no-cache) and compare the two with equiv.sh (dmb-equiv --all --ignore-debug --ignore-order);
# the verdict goes to <run>/equiv.txt and summary.tsv.
# The edited files and the manifest are restored at the end, also on interrupt; the daemon is retired at the end (it is ours).
# Then: python3 tools/dmb/scripts/incremental_bench/stages.py data/incremental_bench/<label>
set -uo pipefail
label="${1:?usage: run_shapes.sh <label> <dmbc.exe> [test|prod] [shape ...]}"
compiler="${2:?usage: run_shapes.sh <label> <dmbc.exe> [test|prod] [shape ...]}"
variant="${3:-test}"
shift 2; [ $# -gt 0 ] && shift
here="$(cd "$(dirname "$0")" && pwd)"
root="$(git -C "$here" rev-parse --show-toplevel)"
cd "$root" || exit 1
case "$variant" in
	test) dme=fluffstation.test.dme; defines=(-DCBT -DCIBUILDING -DCITESTING -DDEBUG); cp fluffstation.dme "$dme" ;;
	prod) dme=fluffstation.dme; defines=(-DCBT) ;;
	*) echo "run_shapes: variant must be test or prod" >&2; exit 2 ;;
esac
if [ $# -gt 0 ]; then shapes=("$@"); else read -r -a shapes <<<"$(python3 "$here/shapes.py" list)"; fi
out="$root/data/incremental_bench/$label"
mkdir -p "$out"
cp "$compiler" "$out/dmbc.exe" || exit 1
bin="$out/dmbc.exe"
ns="ib-$label-$$"
salt="s$(date +%s)$$"
hooks=code/content/metrics/metrics_hooks.dm
cp "$hooks" "$out/hooks.orig"
cp "$dme" "$out/dme.orig"
restore() {
	cp "$out/hooks.orig" "$hooks"
	cp "$out/dme.orig" "$dme"
	rm -f code/content/metrics/lane_bench_extra.dm
	DMB_DAEMON_NAMESPACE="$ns" "$bin" --daemon-retire >/dev/null 2>&1
}
trap restore EXIT
trap 'exit 130' INT TERM
export DMB_DAEMON_NAMESPACE="$ns" DMB_TIMINGS_DETAIL=1
winbin="$(cygpath -w "$bin" 2>/dev/null || echo "$bin")"
daemon_cpu() {
	# CPU seconds of this run's daemon (0 before it starts).
	powershell.exe -NoProfile -NonInteractive -Command "\$p = Get-CimInstance Win32_Process -Filter \"Name='dmbc.exe'\" | Where-Object { \$_.ExecutablePath -eq '$winbin' -and \$_.CommandLine -like '*--serve-daemon*' } | Select-Object -First 1; if (\$p) { '{0:F2} {1}' -f (Get-Process -Id \$p.ProcessId).TotalProcessorTime.TotalSeconds, \$p.ProcessId } else { '0 0' }" | tr -d '\r'
}
ms() { date +%s%N | cut -c1-13; }
echo "run_shapes: $label $variant compiler=$compiler namespace=$ns salt=$salt shapes=${shapes[*]}" | tee "$out/run.txt"
env | grep -E '^DMB_' | sort >>"$out/run.txt"
printf 'shape\texit\twall_s\tcpu_s\n' >"$out/summary.tsv"
for shape in "${shapes[@]}"; do
	python3 "$here/shapes.py" write "$shape" "$salt" "$root" "$dme" "$out/hooks.orig" "$out/dme.orig" || exit 1
	read -r before _ <<<"$(daemon_cpu)"
	start=$(ms)
	"$bin" compile "$dme" --progress --workers "${WORKERS:-4}" "${defines[@]}" >"$out/$shape.log" 2>&1
	code=$?
	end=$(ms)
	read -r after pid <<<"$(daemon_cpu)"
	cpu=$(python3 -c "print(f'{$after - $before:.2f}')")
	wall=$(python3 -c "print(f'{($end - $start) / 1000:.2f}')")
	printf '%s\t%s\t%s\t%s\n' "$shape" "$code" "$wall" "$cpu" | tee -a "$out/summary.tsv"
	echo "daemon pid $pid" >>"$out/$shape.log"
	if [ "${EQUIV_AFTER:-}" = "$shape" ]; then
		base="${dme%.dme}"
		mkdir -p "$out/equiv/daemon" "$out/equiv/cold"
		cp "$base.dmb" "$base.rsc" "$out/equiv/daemon/"
		DMB_DAEMON_NAMESPACE= "$bin" compile "$dme" --no-daemon --no-cache --workers "${WORKERS:-4}" "${defines[@]}" >"$out/equiv/cold.log" 2>&1
		cp "$base.dmb" "$base.rsc" "$out/equiv/cold/"
		verdict=$(bash "$here/equiv.sh" "$out/equiv/daemon" "$out/equiv/cold" "$out/equiv.txt" | tail -1)
		printf 'equiv-after-%s\t%s\n' "$shape" "$verdict" | tee -a "$out/summary.tsv"
	fi
done
cp "$out/summary.tsv" "$out/summary.done.tsv"

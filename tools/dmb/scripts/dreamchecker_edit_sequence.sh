#!/usr/bin/env bash
# DreamChecker through a daemon over an edit sequence on the real tree, for each compiler given: every step's
# `dmbc analyze dreamchecker --json` stdout and stderr, digested, and the checker's own trace line (DQ_ANALYZE_PARSE_TRACE).
#
#   bash tools/dmb/scripts/dreamchecker_edit_sequence.sh <out dir> label=<dmbc.exe> [label=<dmbc.exe> ...]
#
# Each compiler gets its own daemon (DMB_DAEMON_NAMESPACE) and runs the whole sequence, one compiler after the other. Steps
# (STEPS overrides): base, body (a string literal in admission_query.dm), base, var (a var added to /datum/act/input), base,
# proc (a proc added to /datum/act/input), base, moved (a proc moved to the end of another file), base, deleted (a file and its
# include removed), base. `base` restores both edited files and the manifest from HEAD. The outputs of two compilers are
# compared step by step (`cmp`); the summary says which differ. Writes <out dir>/<label>-<n>-<step>.{out,err} and
# <out dir>/summary.txt. Needs the generated files (`tools/build/build.sh gen`); restores the tree and retires the daemons on exit.
set -u
OUT="${1:?usage: dreamchecker_edit_sequence.sh <out dir> label=<dmbc.exe> ...}"
shift
ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT" || exit 1
mkdir -p "$OUT"
F_BODY=code/engine/actions/admission_query.dm
F_DECL=code/engine/lifeforms/input.dm
F_MOVE_TO=code/engine/actions/admission_query.dm
F_DELETE="${DELETE_FILE:-code/content/admin/topic.dm}"
DME=deepquarry.dme
read -r -a STEP_LIST <<<"${STEPS:-base body base var base proc base moved base deleted base}"
restore() {
  git show "HEAD:$F_BODY" > "$F_BODY"; git show "HEAD:$F_DECL" > "$F_DECL"; git show "HEAD:$DME" > "$DME"
  git show "HEAD:$F_DELETE" > "$F_DELETE"
}
NAMESPACES=()
finish() {
  restore
  for spec in "${NAMESPACES[@]}"; do
    DMB_DAEMON_NAMESPACE="${spec%%=*}" "${spec#*=}" --daemon-retire >> "$OUT/retire.log" 2>&1
  done
}
trap finish EXIT INT TERM
log() { echo "$*" | tee -a "$OUT/summary.txt" >&2; }
edit() {
  case "$1" in
    base) restore ;;
    body) sed -i 's/query options must be a named scalar map"/query options must be a named scalar map!"/' "$F_BODY" ;;
    var) sed -i 's/^\tvar\/params$/\tvar\/params\n\t\/\/\/ Edit-sequence probe.\n\tvar\/parity_probe = 0/' "$F_DECL" ;;
    proc) sed -i '0,/^\/\/\/ The lifeform plan of /s//\/datum\/act\/input\/proc\/parity_probe_proc()\n\treturn 41\n\n&/' "$F_DECL" ;;
    moved)
      # The first global proc of F_DECL's neighbour moves: cut from admission_query.dm's first `/proc/` to the next blank line,
      # appended to input.dm.
      awk 'BEGIN{m=0} !done && /^\/proc\// && m==0 {m=1} m==1 {print > "/dev/stderr"; if ($0=="") {m=2; done=1}; next} {print}' \
        "$F_MOVE_TO" > "$OUT/moved.tmp" 2> "$OUT/moved.proc"
      [ -s "$OUT/moved.proc" ] || { log "moved: no proc found"; exit 1; }
      mv "$OUT/moved.tmp" "$F_MOVE_TO"; { echo; cat "$OUT/moved.proc"; } >> "$F_DECL" ;;
    deleted)
      local inc; inc="#include \"$(printf '%s' "$F_DELETE" | sed 's#/#\\\\#g')\""
      grep -qF "$inc" "$DME" || { log "deleted: $DME has no $inc"; exit 1; }
      grep -vF "$inc" "$DME" > "$OUT/dme.tmp" && mv "$OUT/dme.tmp" "$DME"; rm -f "$F_DELETE" ;;
    *) echo "unknown step $1" >&2; exit 2 ;;
  esac
}
LABELS=()
for spec in "$@"; do
  label="${spec%%=*}"; bin="${spec#*=}"
  ns="dcseq-$label-$$"
  NAMESPACES+=("$ns=$bin")
  LABELS+=("$label")
  log "== $label: $bin (namespace $ns), $(git rev-parse --short HEAD)"
  n=0
  for step in "${STEP_LIST[@]}"; do
    n=$((n + 1))
    edit "$step"
    start=$(date +%s%N)
    DMB_DAEMON_AUTOSTART=1 DMB_DAEMON_NAMESPACE="$ns" DQ_ANALYZE_PARSE_TRACE=1 \
      bash tools/dq_machine_slots.sh run dm_compile --label "dcseq $label $step" -- \
      "$bin" analyze dreamchecker --json > "$OUT/$label-$n-$step.out" 2> "$OUT/$label-$n-$step.trace"
    code=$?
    end=$(date +%s%N)
    # The checker's stderr without its trace lines (the trace times vary; the rest is the output).
    grep -v "^dreamchecker\|^== machine slots\|^native \|^dmbd " "$OUT/$label-$n-$step.trace" > "$OUT/$label-$n-$step.err"
    done_line=$(grep "^dreamchecker: done at\|computing a new run\|moved the kept run" "$OUT/$label-$n-$step.trace" | tr '\n' ' ' | cut -c1-400)
    log "$(printf '%-8s %2d %-8s %7d ms exit %d out %s err %s | %s' "$label" "$n" "$step" $(((end - start) / 1000000)) "$code" \
      "$(md5sum < "$OUT/$label-$n-$step.out" | cut -c1-8)" "$(md5sum < "$OUT/$label-$n-$step.err" | cut -c1-8)" "$done_line")"
  done
  restore
done
status=0
if [ ${#LABELS[@]} -ge 2 ]; then
  a=${LABELS[0]}
  for b in "${LABELS[@]:1}"; do
    n=0
    for step in "${STEP_LIST[@]}"; do
      n=$((n + 1))
      if cmp -s "$OUT/$a-$n-$step.out" "$OUT/$b-$n-$step.out" && cmp -s "$OUT/$a-$n-$step.err" "$OUT/$b-$n-$step.err"; then
        log "$n $step: $a and $b identical"
      else
        log "$n $step: $a and $b DIFFER"; status=1
      fi
    done
  done
fi
exit $status

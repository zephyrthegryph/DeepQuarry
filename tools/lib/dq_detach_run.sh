# The far side of dq_detach (tools/lib/dq_detach.sh): runs in the hidden console Start-Process gave it, in the caller's
# directory, with the caller's environment, and runs DQ_DETACH_CMD with its output appended to DQ_DETACH_LOG.
cd "${DQ_DETACH_CWD:?}" || exit 1
log="${DQ_DETACH_LOG:-}"; [ -n "$log" ] || log=/dev/null   # empty: dq_detach was given /dev/null
cmd="${DQ_DETACH_CMD:?}"
unset DQ_DETACH_CMD DQ_DETACH_LOG DQ_DETACH_CWD
exec >>"$log" 2>&1 </dev/null
eval "exec $cmd"

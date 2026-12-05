# The far side of detach_process (tools/lib/detach_process.sh): runs in the hidden console Start-Process gave it, in the caller's
# directory, with the caller's environment, and runs DETACH_CMD with its output appended to DETACH_LOG.
cd "${DETACH_CWD:?}" || exit 1
log="${DETACH_LOG:-}"; [ -n "$log" ] || log=/dev/null   # empty: detach_process was given /dev/null
cmd="${DETACH_CMD:?}"
unset DETACH_CMD DETACH_LOG DETACH_CWD
exec >>"$log" 2>&1 </dev/null
eval "exec $cmd"

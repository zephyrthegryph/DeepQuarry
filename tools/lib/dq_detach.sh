# dq_detach: start a command in the background so that it outlives the caller and never opens a window on the desktop.
#
#   source tools/lib/dq_detach.sh
#   dq_detach <log> <command> [args...]    # stdout and stderr appended to <log> (/dev/null to drop them); DQ_DETACH_PID is set
#
# Why: a plain `( nohup cmd & )` borrows the caller's console. The agents' shells run in a hidden console that goes away when
# the tool call ends, so a long-lived background job (the post-push health check, the disk-budget housekeeping, a detached
# focused run, the run guard) is left with no console, and the next console program it starts (git, bash, node, tasklist)
# gets a brand-new one. With Windows Terminal as the default terminal that console is a visible window titled with the
# program's path ("...\Git\usr\bin\bash.exe", "...\git.exe"). Starting the job DETACHED (node's detached: true) has the same
# effect at once: no console, so its first console child opens one.
#
# On Windows the job is therefore started by PowerShell's Start-Process -WindowStyle Hidden: it gets a console of its own,
# created hidden, that lives as long as the job and is shared by its children, so none of them ever opens a window. (A
# headless conhost.exe was tried first: it exits early and takes the job with it.) Elsewhere it is an ordinary nohup.
#
# Every detached start in tools/ goes through here; tools/ci/test_detach.sh checks it and that no other `nohup` start remains.

# resolved once, when sourced: callers may change directory before calling
_DQ_DETACH_HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DQ_DETACH_PID=""

dq_detach() {
	local log="$1"
	shift
	DQ_DETACH_PID=""
	if [ "${OS:-}" = Windows_NT ] && [ "${DQ_DETACH_PLAIN:-0}" != 1 ] && command -v cygpath >/dev/null 2>&1 && command -v powershell.exe >/dev/null 2>&1; then
		local bash_w runner_w cmd
		# Git for Windows' own bash by full Windows path: a bare `bash` would resolve to System32's WSL launcher.
		bash_w="$(cygpath -w /usr/bin/bash.exe)"
		runner_w="$(cygpath -w "$_DQ_DETACH_HERE/dq_detach_run.sh")"
		# The command travels in the environment (printf %q, one word per argument), so no quoting survives two parsers.
		cmd="$(printf '%q ' "$@")"
		# /dev/null travels as an empty log: the runtime rewrites an environment value of /dev/null to "nul" for a native program
		# (PowerShell), and the far side would then append to a file named nul in the caller's directory
		local envlog="$log"; [ "$log" = /dev/null ] && envlog=""
		DQ_DETACH_PID="$(DQ_DETACH_CMD="$cmd" DQ_DETACH_LOG="$envlog" DQ_DETACH_CWD="$PWD" powershell.exe -NoProfile -NonInteractive -Command \
			"\$p = Start-Process -WindowStyle Hidden -PassThru -FilePath '$bash_w' -ArgumentList '\"$runner_w\"'; \$p.Id" </dev/null 2>/dev/null | tr -d '\r')"
		[ -n "$DQ_DETACH_PID" ] && return 0
		echo "dq_detach: WARNING the hidden start failed; starting '$1' with nohup" >&2
	fi
	nohup "$@" >>"$log" 2>&1 </dev/null &
	DQ_DETACH_PID=$!
	disown "$DQ_DETACH_PID" 2>/dev/null || true
	return 0
}

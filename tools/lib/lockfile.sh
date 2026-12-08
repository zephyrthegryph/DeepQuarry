# shellcheck shell=bash
# One lock protocol for the tool scripts (sourced; defines functions only, sets no shell options).
#
# A lock is a directory taken with an atomic mkdir. Its holder is recorded beside it, in "<dir>.owner" (key=value lines):
#   pid=<MSYS/Linux pid>  winpid=<Windows pid, when there is one>  start=<the process's start time from /proc/<pid>/stat, an opaque token>
# The owner file sits BESIDE the directory, not in it, so a script that still frees the lock with a bare `rmdir` (an older copy running in
# another worktree) keeps working.
#
# Staleness: a lock is broken only when its recorded holder is dead: its pid is gone, or its pid is alive but its start time differs (the
# pid was reused). A lock with no owner record (an older script took it, or its taker died between the mkdir and the write) is broken once
# the directory is older than the caller's grace. A breaker holds "<dir>.break" while it re-checks and removes, so two waiters never both
# break, and neither removes a lock someone took after the check. A holder whose section is long touches the directory (lock_keepalive),
# so an older script's mtime rule never breaks it either.
#
# The same protocol, with a heartbeat for holders whose identity a reader cannot verify, is used by the machine slots
# (tools/machine_slots.sh, tools/build/lib/machine_slots.ts): see owner_alive.
#
# Functions:
#   proc_start_marker <pid>            sets L_START to the process's start token ("" when the platform has no /proc)
#   owner_field_list                prints the pid=/winpid=/start= lines for this shell ($$)
#   owner_alive <file>          0 alive, 1 dead, 2 no pid recorded (the caller decides by age)
#   take_lockfile <dir> <timeout_s> <grace_s>   0 taken, 1 timed out (timeout 0: one try)
#   drop_lockfile <dir>             frees the lock if this shell holds it
#   lock_keepalive <dir>        starts a background loop that touches the lock every 30 s while this shell lives; sets L_KA_PID
#   lock_keepalive_stop
#   winpid_alive <winpid>       0 when a Windows process with that pid runs (native or Cygwin), through `ps -W`: never a native program
#   caller_watch_init / caller_alive   a long wait that must not outlive the process that asked for it (below)

proc_start_marker() { # <pid>: field 22 of /proc/<pid>/stat (start time in ticks since boot); the comm field may hold spaces, so cut after ')'
	L_START=""
	local s
	[ -r "/proc/$1/stat" ] || return 0
	read -r s <"/proc/$1/stat" 2>/dev/null || return 0
	s="${s##*) }"
	# after "comm) " the fields are 3..: state ppid pgrp session tty tpgid flags minflt cminflt majflt cmajflt utime stime cutime cstime priority nice threads itreal starttime
	set -- $s
	[ "$#" -ge 20 ] && L_START="${20}"
	return 0
}

owner_field_list() {
	local w=""
	[ -r "/proc/$$/winpid" ] && read -r w <"/proc/$$/winpid" 2>/dev/null
	proc_start_marker "$$"
	printf 'pid=%s\nwinpid=%s\nstart=%s\n' "$$" "${w:-$$}" "$L_START"
}

owner_alive() { # <file>
	local k v pid="" start=""
	[ -f "$1" ] || return 2
	while IFS='=' read -r k v; do
		case "$k" in pid) [ -z "$pid" ] && pid="$v" ;; start) [ -z "$start" ] && start="$v" ;; esac
	done <"$1" 2>/dev/null
	[ -n "$pid" ] || return 2
	kill -0 "$pid" 2>/dev/null || return 1
	if [ -n "$start" ]; then
		proc_start_marker "$pid"
		[ -n "$L_START" ] && [ "$L_START" != "$start" ] && return 1   # the pid was reused by a later process
	fi
	return 0
}

_lock_age() { # <path>: sets L_AGE (seconds since mtime; 0 when absent)
	local m
	m="$(stat -c %Y "$1" 2>/dev/null)" || m=""
	if [ -z "$m" ]; then L_AGE=0; else L_AGE=$(( ${EPOCHSECONDS:-$(date +%s)} - m )); fi
}

_lock_is_stale() { # <dir> <grace_s>
	local rc
	owner_alive "$1.owner"; rc=$?
	case "$rc" in
		0) return 1 ;;
		1) return 0 ;;
	esac
	_lock_age "$1"
	[ "$L_AGE" -gt "$2" ]
}

_lock_break() { # <dir> <grace_s>: removes a stale lock under <dir>.break; the break lock itself is stale after 10 s
	if ! mkdir "$1.break" 2>/dev/null; then
		_lock_age "$1.break"; [ "$L_AGE" -gt 10 ] && rmdir "$1.break" 2>/dev/null
		return 0
	fi
	if [ -d "$1" ] && _lock_is_stale "$1" "$2"; then
		echo "lockfile: breaking a stale lock $1 ($(tr '\n' ' ' <"$1.owner" 2>/dev/null || echo 'no owner record'))" >&2
		rm -f "$1.owner"; rmdir "$1" 2>/dev/null
	fi
	rmdir "$1.break" 2>/dev/null
	return 0
}

take_lockfile() { # <dir> <timeout_s> <grace_s>
	local dir="$1" timeout="${2:-60}" grace="${3:-120}" n=0 max
	max=$(( timeout * 10 ))
	while ! mkdir "$dir" 2>/dev/null; do
		[ -d "$dir" ] && _lock_is_stale "$dir" "$grace" && { _lock_break "$dir" "$grace"; continue; }
		n=$((n + 1)); [ "$n" -le "$max" ] || return 1
		sleep 0.1
	done
	owner_field_list >"$dir.owner"
	return 0
}

drop_lockfile() { # <dir>
	local k v pid=""
	if [ -f "$1.owner" ]; then
		while IFS='=' read -r k v; do [ "$k" = pid ] && { pid="$v"; break; }; done <"$1.owner" 2>/dev/null
		[ -n "$pid" ] && [ "$pid" != "$$" ] && return 0   # someone else's lock (ours was broken and retaken): leave it
		rm -f "$1.owner"
	fi
	rmdir "$1" 2>/dev/null
	return 0
}

lock_keepalive() { # <dir>
	local parent="$$"
	( while kill -0 "$parent" 2>/dev/null && [ -d "$1" ]; do touch "$1" 2>/dev/null; sleep 30; done ) >/dev/null 2>&1 &
	L_KA_PID=$!
}
lock_keepalive_stop() { [ -n "${L_KA_PID:-}" ] && kill "$L_KA_PID" 2>/dev/null; L_KA_PID=""; return 0; }

# ---- the caller watch: a wait never outlives the process that asked for it -----------------------------------------------------------
# An agent's shell runs in a hidden console that goes away with its tool call (ended, stopped, timed out, `timeout` killing its child's
# parent). A process still running after that has no console, and the next native console program it starts (cargo, git, node, tasklist)
# makes Git's bash allocate one; when Cygwin's invisible-console path falls back (cygwin-console-helper.exe), that console is a VISIBLE
# window titled "...\Git\usr\bin\bash.exe" (seen 2026-12-07: an orphaned `machine_slots.sh run cargo --label dmbc` waiter whose build.ts
# had died started cargo minutes later). So a long wait that later starts such a program (a machine slot queue, a lane pool ticket)
# records its caller once (caller_watch_init) and leaves when it is gone (caller_alive). Work meant to outlive its caller is started
# with detach_process (tools/lib/detach_process.sh): its parent is a native process, so it has no caller to watch.
#   WAIT_CALLER_WINPID   the Windows pid of a native caller (build.ts passes process.pid: a Cygwin process started by a native one sees PPID 1)
#   otherwise            the parent shell ($PPID, its start time guarding against pid reuse); PPID 1 (a native or detached parent) watches nothing
# A Windows pid is looked up at most every CALLER_CHECK_SEC (default 10) seconds; a lookup that fails counts as alive.
L_PS_AT=""; L_PS_OUT=""
winpid_alive() { # <winpid>
	local w="$1" now="${EPOCHSECONDS:-$(date +%s)}" line a b c d e
	case "$w" in '' | *[!0-9]*) return 1 ;; esac
	if [ "${OS:-}" != Windows_NT ]; then kill -0 "$w" 2>/dev/null; return; fi
	# `ps -W` is a Cygwin program (no console needed, unlike tasklist); one listing serves every lookup of the same second
	if [ "$now" != "$L_PS_AT" ]; then L_PS_OUT="$(ps -aW 2>/dev/null)" || return 0; L_PS_AT="$now"; fi
	while read -r a b c d e line; do
		case "$a" in *[!0-9]*) [ "$e" = "$w" ] && return 0 ;; *) [ "$d" = "$w" ] && return 0 ;; esac   # PID PPID PGID WINPID, after a status letter when there is one
	done <<<"$L_PS_OUT"
	return 1
}

CALLER_PID=""; CALLER_START=""; CALLER_WINPID=""; CALLER_AT=0; CALLER_LIVE=1
caller_watch_init() {
	CALLER_PID=""; CALLER_START=""; CALLER_WINPID=""; CALLER_AT=0; CALLER_LIVE=1
	# WAIT_CALLER_WINPID: the Windows pid of a native caller (build.ts passes process.pid); the wait ends when that process is gone
	case "${WAIT_CALLER_WINPID:-}" in '' | *[!0-9]*) ;; *) CALLER_WINPID="$WAIT_CALLER_WINPID"; return 0 ;; esac
	[ "${PPID:-1}" -gt 1 ] 2>/dev/null || return 0
	CALLER_PID="$PPID"
	proc_start_marker "$PPID"; CALLER_START="$L_START"
	return 0
}
caller_alive() { # 0 while the recorded caller lives, or when none is recorded
	if [ -n "$CALLER_PID" ]; then
		kill -0 "$CALLER_PID" 2>/dev/null || return 1
		if [ -n "$CALLER_START" ]; then proc_start_marker "$CALLER_PID"; [ -n "$L_START" ] && [ "$L_START" != "$CALLER_START" ] && return 1; fi
		return 0
	fi
	[ -n "$CALLER_WINPID" ] || return 0
	local now="${EPOCHSECONDS:-$(date +%s)}"
	# CALLER_CHECK_SEC: how often (seconds) a waiter looks up its native caller's Windows pid with ps -W
	if [ $(( now - CALLER_AT )) -ge "${CALLER_CHECK_SEC:-10}" ]; then
		CALLER_AT="$now"
		if winpid_alive "$CALLER_WINPID"; then CALLER_LIVE=1; else CALLER_LIVE=0; fi
	fi
	[ "$CALLER_LIVE" -eq 1 ]
}

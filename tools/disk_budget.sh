#!/usr/bin/env bash
# Keeps the disk use of everything the tooling writes outside git BOUNDED BY CONSTRUCTION. The manifest is tools/ci/disk_budget.toml:
# every directory under the cache root (E:/fluff-cache) and every per-worktree growth path has a size cap, an age cap and an eviction
# policy there; the cache as a whole has a total cap (CACHE_BUDGET_GB, default 60); a directory under the cache root that the
# manifest does not name is unknown: reported, and removed (once idle) only when it is clearly a cache (a log, stamp, dmb-*/dmt-* probe dir...).
# A file git tracks is never deleted in a worktree.
#
#   bash tools/disk_budget.sh enforce [--dry-run] [--force] [--aggressive] [--throttle MIN] [--quiet]
#   bash tools/disk_budget.sh status                         # sizes against caps, free space against the floor; changes nothing
#   bash tools/disk_budget.sh gate <what> [--throttle MIN] [--sync]   # refuse heavy work (exit 4) below the disk floor; above it,
#                                                         # enforce detached (--sync: now), throttled
#
# Eviction is least recently modified first, never a unit in use (modified within min_idle_min, the newest `keep`, a leased slot's own
# cargo target, a target a held cargo slot names as target=, a live analyzer key, the compiler version in dmb-bin/current) and never a
# directory a running process holds a file open in: a directory unit is renamed aside before it is deleted, and a refused rename keeps it
# whole and reports it as kept (a bare rm -rf deletes the open files too on Windows). Sizes come from `find -printf %s` stat listings, never `du`: a file-level table is ranked and
# sized from one listing (one find, one sort and one awk for ALL the file tables of a worktree or of the cache root, because every
# process start costs 100-200 ms on the dev machine), a directory-level table walks once and keeps the per-child sizes in
# <cache>/disk-budget/index.tsv for index_ttl_min.
#
# Run at every lease, release and dmbc daemon start (throttled to once per 10 minutes) and on demand. Below
# DISK_FLOOR_GB (default 50) free, every cap is scaled to aggressive_pct and idle protection drops to 5 minutes; if it is still
# under the floor, `gate` exits 4 and lease refuses heavy work with a clear message instead of filling the disk.
#
# Environment: TOOLS_CACHE_ROOT (E:/fluff-cache), WORKTREE_ROOT (E:/projects/dq-wt), DISK_MANIFEST, CACHE_BUDGET_GB, DISK_FLOOR_GB,
# DISK_EXCLUDE_WT ("pool-1 play": worktree names whose growth dirs and cargo targets are never touched), DISK_BUDGET=off
# (do nothing), DISK_FREE_GB (tests: pretend this many GB are free), DISK_TOOLS=0 (skip the dmbc cache pass).
set -uo pipefail
# One manifest for every caller. An old checkout carries an old copy of this script and of tools/ci/disk_budget.toml, and an old manifest
# calls a cache directory a newer one protects "unknown" (on 2026-12-09 a run from a checkout of 63dea04bd86 removed dmb-build-src and
# emptied dmb-build and dmb-dev). So a copy whose script or manifest differs from origin/master's runs origin/master's pair instead: both
# (and the files the script sources) are extracted to <cache>/disk-budget/canonical/<script blob>-<manifest blob>/ and exec'd. Not with
# DISK_MANIFEST set (tests and a deliberate manifest) or DISK_BUDGET_NO_DELEGATE=1 (testing a change to this script by hand).
if [ -z "${DISK_MANIFEST:-}" ] && [ "${DISK_BUDGET_NO_DELEGATE:-}" != 1 ] && [ "${DISK_BUDGET_DELEGATED:-}" != 1 ]; then
	_here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
	_sb="$(git -C "$_here/.." rev-parse -q --verify origin/master:tools/disk_budget.sh 2>/dev/null)" || _sb=""
	_mb="$(git -C "$_here/.." rev-parse -q --verify origin/master:tools/ci/disk_budget.toml 2>/dev/null)" || _mb=""
	if [ -n "$_sb" ] && [ -n "$_mb" ] && { [ "$(git hash-object "${BASH_SOURCE[0]}" 2>/dev/null)" != "$_sb" ] || [ "$(git hash-object "$_here/ci/disk_budget.toml" 2>/dev/null)" != "$_mb" ]; }; then
		_cbase="${TOOLS_CACHE_ROOT:-E:/fluff-cache}"; _cbase="${_cbase%/}/disk-budget/canonical"
		_cdir="$_cbase/${_sb:0:16}-${_mb:0:16}"
		if [ ! -f "$_cdir/tools/disk_budget.sh" ]; then
			_t="$_cdir.tmp$$"; rm -rf "$_t"; mkdir -p "$_t/tools/lib" "$_t/tools/ci"
			_ok=1
			for _f in tools/run_below_normal.sh tools/lib/lockfile.sh tools/lib/detach_process.sh tools/lib/detach_run.sh tools/ci/disk_budget.toml tools/disk_budget.sh; do
				git -C "$_here/.." show "origin/master:$_f" >"$_t/$_f" 2>/dev/null || { [ "$_f" = tools/lib/detach_run.sh ] || _ok=0; rm -f "$_t/$_f"; }
			done
			if [ "$_ok" = 1 ] && mkdir -p "$_cdir/tools" && cp -r "$_t/tools/." "$_cdir/tools/.tmp$$" 2>/dev/null; then
				for _f in run_below_normal.sh lib ci; do mv -f "$_cdir/tools/.tmp$$/$_f" "$_cdir/tools/$_f" 2>/dev/null; done
				mv -f "$_cdir/tools/.tmp$$/disk_budget.sh" "$_cdir/tools/disk_budget.sh"   # last: its presence means the set is whole
			fi
			rm -rf "$_t" "$_cdir/tools/.tmp$$"
			# older extractions: a few hundred KB each, one per master change of either file; kept a week
			find "$_cbase" -mindepth 1 -maxdepth 1 -type d ! -path "$_cdir" -mtime +7 -exec rm -rf {} + 2>/dev/null
		fi
		if [ -f "$_cdir/tools/disk_budget.sh" ]; then
			echo "disk_budget: this checkout's script or manifest differs from origin/master's; running origin/master's" >&2
			DISK_BUDGET_DELEGATED=1 exec bash "$_cdir/tools/disk_budget.sh" "$@"
		fi
		echo "disk_budget: this checkout's copy differs from origin/master's and origin/master's could not be extracted; refusing (update this checkout)" >&2
		exit 2
	fi
fi
# Below normal priority, for this script and everything it starts (cargo and rustc, the analyzer, git): the machine is also the user's desktop.
# run_below_normal.sh starts a powershell, so it is sourced only once a command is going to do work (below_normal_now), not for a throttled call.
below_normal_now() { . "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/run_below_normal.sh"; }
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/lib/lockfile.sh"
. "$HERE/lib/detach_process.sh"
MANIFEST="${DISK_MANIFEST:-$HERE/ci/disk_budget.toml}"
CACHE="${TOOLS_CACHE_ROOT:-E:/fluff-cache}"; CACHE="${CACHE%/}"
WT_ROOT="${WORKTREE_ROOT:-E:/projects/dq-wt}"; WT_ROOT="${WT_ROOT%/}"
STATE="${DISK_STATE:-$CACHE/disk-budget}"
LEASE_DIR="${LANE_LEASE_DIR:-$CACHE/lane-pool}"
# test-server is the user's permanent server folder (AGENTS.md section 4): never an ordinary worktree, whatever the environment or manifest say
# and the reserved pool slots (tools/lane_pool.sh RESERVED_SLOTS: pool-1, pool-c2, pool-light plus LANE_POOL_RESERVED) are their owners' to manage
# by hand: nothing in them (growth dirs, cargo targets, their cargo-targets/<slot> directory) is ever evicted. They were only protected while leased.
RESERVED_WT=""; for _s in 1 c2 light ${LANE_POOL_RESERVED:-}; do RESERVED_WT+=" pool-$_s"; done
EXCLUDE=" test-server$RESERVED_WT ${DISK_EXCLUDE_WT:-} "
printf -v NOW '%(%s)T' -1

declare -A M=()                 # manifest: M[<section>.<key>]
CACHE_TABLES=(); WT_TABLES=()
declare -A IDX_T=() IDX_S=()    # size index: when a directory was walked, bytes (per path)
IDX_DIRTY=0
declare -A BEFORE=() AFTER=() NREMOVED=() KEPT_BUSY=() PROT_B=() PROT_N=() DIRB=()
DRY=0; FORCE=0; AGGR=0; QUIET=0; THROTTLE=0; PARSED=0; SYNC=0
SCR=""   # scratch directory of this run
TRACKED=""   # a file of absolute paths git tracks in the worktree being processed

log() { [ "$QUIET" -eq 1 ] || echo "$*"; }
mb() { MB_R=$(( ${1:-0} / 1048576 )); }

# ---- manifest ---------------------------------------------------------------------------------------------------------------------
parse_manifest() {
	local line sec="" k v
	[ "$PARSED" -eq 1 ] && return 0
	PARSED=1
	[ -f "$MANIFEST" ] || { echo "disk_budget: manifest $MANIFEST not found" >&2; exit 2; }
	while IFS= read -r line || [ -n "$line" ]; do
		line="${line%%#*}"
		line="${line#"${line%%[![:space:]]*}"}"; line="${line%"${line##*[![:space:]]}"}"
		[ -n "$line" ] || continue
		if [[ "$line" =~ ^\[([A-Za-z0-9_.-]+)\]$ ]]; then
			sec="${BASH_REMATCH[1]}"
			case "$sec" in
				cache.*) CACHE_TABLES+=("${sec#cache.}") ;;
				worktree.*) WT_TABLES+=("${sec#worktree.}") ;;
			esac
		elif [[ "$line" =~ ^([A-Za-z0-9_]+)[[:space:]]*=[[:space:]]*(.*)$ ]]; then
			k="${BASH_REMATCH[1]}"; v="${BASH_REMATCH[2]}"
			M["$sec.$k"]="$v"
		fi
	done <"$MANIFEST"
}

# ---- numbers ----------------------------------------------------------------------------------------------------------------------
free_gb() {
	FREE_KNOWN=1
	if [ -n "${DISK_FREE_GB:-}" ]; then FREE_R="$DISK_FREE_GB"; return; fi
	FREE_R="$(df -Pk "$CACHE" 2>/dev/null | awk 'NR==2 {print int($4/1048576)}')"
	case "$FREE_R" in ''|*[!0-9]*) FREE_R=0; FREE_KNOWN=0 ;; esac
}
SCALE=100; MIN_IDLE_S=0; TOTAL_B=0; FLOOR_GB=50; TTL_S=1800
settings() {
	local total="${CACHE_BUDGET_GB:-${M[settings.total_gb]:-60}}" idle="${M[settings.min_idle_min]:-30}"
	FLOOR_GB="${DISK_FLOOR_GB:-${M[settings.floor_gb]:-50}}"
	TTL_S=$(( ${M[settings.index_ttl_min]:-30} * 60 ))
	SCALE=100
	if [ "$AGGR" -eq 1 ]; then SCALE="${M[settings.aggressive_pct]:-50}"; idle=5; fi
	MIN_IDLE_S=$(( idle * 60 ))
	TOTAL_B=$(( total * 1073741824 * SCALE / 100 ))
}
cap_bytes() { # <table> -> CAP_R (-1 = no size cap), scaled
	local t="$1"
	if [ -n "${M[$t.cap_gb]:-}" ]; then CAP_R=$(( ${M[$t.cap_gb]} * 1073741824 * SCALE / 100 ))
	elif [ -n "${M[$t.cap_mb]:-}" ]; then CAP_R=$(( ${M[$t.cap_mb]} * 1048576 * SCALE / 100 ))
	else CAP_R=-1; fi
}
evict_cap_bytes() { # <table> -> CAP_R: the cap the eviction pass enforces (glob_cap_gb: the part of a table the pass owns, when cap_gb covers more)
	local t="$1"
	if [ -n "${M[$t.glob_cap_gb]:-}" ]; then CAP_R=$(( ${M[$t.glob_cap_gb]} * 1073741824 * SCALE / 100 )); else cap_bytes "$t"; fi
}
idle_of() { # <table> -> IDLE_R seconds
	IDLE_R="$MIN_IDLE_S"
	[ -n "${M[$1.min_idle_min]:-}" ] && [ "$AGGR" -eq 0 ] && IDLE_R=$(( ${M[$1.min_idle_min]} * 60 ))
}
g2r() { # <glob, | separated> -> G_R: an anchored ERE over the file's base name
	# One character at a time. The old chain of ${r//x/y} substitutions ended in `${r//\}/\\}}`, whose replacement stops at the first `}`,
	# so every expression ended in a stray `}` ("^(.*\.bin})$") and no file of a glob table ever matched: those tables never evicted.
	local r="$1" out="" c i
	[ -n "$r" ] || { G_R=""; return; }
	for ((i = 0; i < ${#r}; i++)); do
		c="${r:i:1}"
		case "$c" in
			'*') out+='.*' ;;
			'?') out+='.' ;;
			'\' | '.' | '+' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$') out+="\\$c" ;;
			*) out+="$c" ;;   # `|` separates the globs: an alternation
		esac
	done
	G_R="^(${out})\$"
}

# ---- size index -------------------------------------------------------------------------------------------------------------------
index_load() {
	local t s p
	[ -f "$STATE/index.tsv" ] || return 0
	while IFS=$'\t' read -r t s p; do [ -n "$p" ] && { IDX_T["$p"]="$t"; IDX_S["$p"]="$s"; }; done <"$STATE/index.tsv"
}
index_save() {
	[ "$IDX_DIRTY" -eq 1 ] && [ "$DRY" -eq 0 ] || return 0
	mkdir -p "$STATE" 2>/dev/null || return 0
	local p
	for p in "${!IDX_T[@]}"; do printf '%s\t%s\t%s\n' "${IDX_T[$p]}" "${IDX_S[$p]:-0}" "$p"; done >"$STATE/index.tsv.$$" 2>/dev/null && mv -f "$STATE/index.tsv.$$" "$STATE/index.tsv"
}
index_drop() { unset 'IDX_T[$1]' 'IDX_S[$1]'; IDX_DIRTY=1; }
path_size() { # <path> -> SIZE_R (one stat walk, cached for the TTL)
	local p="$1" t="${IDX_T[$1]:-0}"
	if [ -f "$p" ]; then SIZE_R="$(stat -c %s "$p" 2>/dev/null || echo 0)"; return; fi
	if [ "$FORCE" -eq 0 ] && [ -n "${IDX_S[$p]:-}" ] && [ $(( NOW - t )) -lt "$TTL_S" ]; then SIZE_R="${IDX_S[$p]}"; return; fi
	SIZE_R="$(find "$p" -type f -printf '%s\n' 2>/dev/null | awk '{s+=$1} END {print s+0}')"
	IDX_T["$p"]="$NOW"; IDX_S["$p"]="$SIZE_R"; IDX_DIRTY=1
}
newest_mtime() { # <path> -> MT_R: newest mtime among the directories to depth 4 and the files to depth 2 (an active build touches these)
	local m
	if [ -f "$1" ]; then MT_R="$(stat -c %Y "$1" 2>/dev/null || echo 0)"; return; fi
	m="$( { find "$1" -maxdepth 4 -type d -printf '%T@\n'; find "$1" -maxdepth 2 -type f -printf '%T@\n'; } 2>/dev/null | sort -rn | head -1)"
	MT_R="${m%.*}"; [ -n "$MT_R" ] || MT_R="$NOW"
}

# ---- protections (no process starts: this runs per unit) --------------------------------------------------------------------------
LIVE_KEYS=""
# The running game servers' command lines: ONE process listing (a powershell, a second or more) per run, not one per unit.
LIVE_LIST=""; LIVE_LIST_DONE=0
live_list_once() {
	[ "$LIVE_LIST_DONE" -eq 1 ] && return 0
	LIVE_LIST_DONE=1
	LIVE_LIST="$(bash "${BASH_SOURCE[0]%/*}/live_world.sh" list 2>/dev/null)"
}
live_path() { local p="${1,,}"; p="${p//\\//}"; [[ "$p" =~ ^/([a-z])/ ]] && p="${BASH_REMATCH[1]}:/${p:3}"; LP="${p%/}"; }
live_unit() { # <path>: a running world's command line names this run directory
	live_list_once; live_path "$1"
	[ -n "$LIVE_LIST" ] && [[ "$LIVE_LIST" == *"$LP/"* ]]
}
live_worktree() { # <path>: a running world has this worktree as its -cd directory
	local nl=$'\n'
	live_list_once; live_path "$1"
	[ -n "$LIVE_LIST" ] && [[ "$nl$LIVE_LIST$nl" == *"-cd $LP"[" "$nl]* ]]
}
name_protected() { # <table> <unit path> -> 0 when a named protection applies
	local base="${2##*/}" prot=",${M[$1.protect]:-}," cur=""
	case "$EXCLUDE" in *" $base "*) return 0 ;; esac
	under_live_target "$2" && return 0
	case "$prot" in *,live-world,*) live_unit "$2" && return 0 ;; esac
	case "$prot" in *,leased-slot,*) [ -f "$LEASE_DIR/$base.lease" ] && return 0 ;; esac
	case "$prot" in
		*,analyze-keys,*)
			if [ -z "$LIVE_KEYS" ]; then
				LIVE_KEYS="$(ls "$WT_ROOT"/*/tools/analyze/target/*/analyze*.key 2>/dev/null | xargs -r cat 2>/dev/null | tr -d '\r')"$'\n'"none"
			fi
			[[ $'\n'"$LIVE_KEYS"$'\n' == *$'\n'"$base"$'\n'* ]] && return 0 ;;
	esac
	case "$prot" in
		*,dmb-current,*) read -r cur <"$CACHE/dmb-bin/current" 2>/dev/null; cur="${cur%$'\r'}"; [ "$base" = "$cur" ] && return 0 ;;
	esac
	return 1
}

# A directory a live build writes: the CARGO_TARGET_DIR of every held cargo machine slot (machine_slots.sh records it as target= in the
# holder's owner file). Every build of a cargo target in the tooling runs under that slot, so this names exactly the targets being written
# right now, whatever their mtimes say: a crate that takes 10 minutes to compile changes no directory for 10 minutes, longer than the
# 5-minute idle window under the floor.
LIVE_TARGETS=""; LIVE_TARGETS_DONE=0
live_targets_once() {
	[ "$LIVE_TARGETS_DONE" -eq 1 ] && return 0
	LIVE_TARGETS_DONE=1
	local f t
	for f in "$SLOTS_DIR"/*/slot.*/owner; do
		[ -f "$f" ] || continue
		t="$(sed -n 's/^target=//p' "$f" 2>/dev/null | tr -d '\r')"
		[ -n "$t" ] || continue
		live_path "$t"; LIVE_TARGETS+="$LP"$'\n'
	done
}
under_live_target() { # <path>: the path is inside a target a live build writes, or holds one
	local t
	live_targets_once
	[ -n "$LIVE_TARGETS" ] || return 1
	live_path "$1"
	while IFS= read -r t; do
		[ -n "$t" ] || continue
		case "$LP/" in "$t/"*) return 0 ;; esac
		case "$t/" in "$LP/"*) return 0 ;; esac
	done <<<"$LIVE_TARGETS"
	return 1
}
unit_remove() { # <dir> -> 0 removed, 1 in use (nothing changed): renamed aside first, so an open file anywhere inside refuses it
	local u="$1" tomb="${1%/*}/.evicting-$$-${1##*/}"
	mv -- "$u" "$tomb" 2>/dev/null || return 1
	rm -rf -- "$tomb" 2>/dev/null
	return 0
}

# ---- selection and eviction -------------------------------------------------------------------------------------------------------
# One awk decides, for every table at once, what to delete. Input (stdin): mtime TAB size TAB path, ascending by mtime. Spec file rows:
# id, path prefix, max depth below it, name regex, protected-name regex, cap bytes (-1 none), age days, keep, idle seconds. A file belongs to
# the table with the longest matching prefix. Writes $SCR/del.small (paths, bulk-removed), $SCR/del.big (id, size, path: removed one by one,
# so a delete a running process blocks is seen) and $SCR/summary (id, bytes before, bytes after if every delete succeeds, count).
select_evictions() { # <spec file>
	: >"$SCR/del.small"; : >"$SCR/del.big"; : >"$SCR/summary"
	awk -F'\t' -v now="$NOW" -v trk="${TRACKED:-}" -v spec="$1" -v dels="$SCR/del.small" -v delb="$SCR/del.big" -v sum="$SCR/summary" '
		BEGIN {
			# files git tracks (a worktree pass): never deleted, whatever their age or the cap
			if (trk != "") while ((getline l < trk) > 0) T[l]=1
			while ((getline l < spec) > 0) {
				split(l, f, "\t"); ns++
				id[ns]=f[1]; pre[ns]=f[2]; md[ns]=f[3]; gre[ns]=f[4]; pg[ns]=f[5]; cap[ns]=f[6]+0; age[ns]=f[7]+0; keep[ns]=f[8]+0; idle[ns]=f[9]+0
				ord[ns]=ns
			}
			for (i=1;i<=ns;i++) for (j=i+1;j<=ns;j++) if (length(pre[ord[j]]) > length(pre[ord[i]])) { t=ord[i]; ord[i]=ord[j]; ord[j]=t }
		}
		{
			m=int($1); s=$2+0; path=$3
			for (oi=1; oi<=ns; oi++) {
				i=ord[oi]; p=pre[i]
				if (p != "") { if (index(path, p "/") != 1) continue; rel=substr(path, length(p)+2) } else rel=path
				if (gsub("/", "/", rel) + 1 > md[i]) continue
				base=rel; sub(/.*\//, "", base)
				if (gre[i] != "" && base !~ gre[i]) continue
				if (pg[i] != "" && base ~ pg[i]) continue
				c[i]++; TR[i,c[i]]=(path in T); MT[i,c[i]]=m; SZ[i,c[i]]=s; PA[i,c[i]]=path; tot[i]+=s
				break
			}
		}
		END {
			for (i=1;i<=ns;i++) {
				n=c[i]; total=tot[i]; before=total; nd=0
				for (k=1;k<=n;k++) { prot[k] = ((n-k+1) <= keep[i]) || (now - MT[i,k] < idle[i]) || TR[i,k]; dk[k]=0 }
				if (age[i] > 0) for (k=1;k<=n;k++) if (!prot[k] && (now - MT[i,k]) > age[i]*86400) { dk[k]=1; total-=SZ[i,k] }
				if (cap[i] >= 0) for (k=1;k<=n && total>cap[i];k++) if (!prot[k] && !dk[k]) { dk[k]=1; total-=SZ[i,k] }
				for (k=1;k<=n;k++) if (dk[k]) { nd++; if (SZ[i,k] >= 100000000) print id[i] "\t" SZ[i,k] "\t" PA[i,k] > delb; else print PA[i,k] > dels }
				print id[i] "\t" before "\t" total "\t" nd > sum
			}
		}'
}
apply_evictions() { # reads $SCR/*; fills BEFORE/AFTER/NREMOVED/KEPT_BUSY per id
	local id b a n sz path nsmall
	while IFS=$'\t' read -r id b a n; do
		[ -n "${BEFORE[$id]:-}" ] || BEFORE["$id"]="$b"
		AFTER["$id"]="$a"; NREMOVED["$id"]=$(( ${NREMOVED[$id]:-0} + n ))
	done <"$SCR/summary"
	if [ "$DRY" -eq 1 ]; then
		nsmall=0
		while IFS= read -r path; do nsmall=$((nsmall + 1)); [ "$nsmall" -le 8 ] && log "  would remove $path"; done <"$SCR/del.small"
		[ "$nsmall" -gt 8 ] && log "  ... and $((nsmall - 8)) more files"
		while IFS=$'\t' read -r id sz path; do mb "$sz"; log "  would remove $path ($MB_R MB)"; done <"$SCR/del.big"
		return
	fi
	# A file goes with rm; a directory only through unit_remove (rename aside first): `rm -rf` of a directory a build is writing deletes
	# every file in it, the open ones included (Windows marks them delete-pending), and the test "still there? then it was in use" came after.
	if [ -s "$SCR/del.small" ]; then
		: >"$SCR/del.files"
		while IFS= read -r path; do
			if [ -d "$path" ] && [ ! -L "$path" ]; then
				unit_remove "$path" || log "  kept (in use): $path"
			else printf '%s\n' "$path" >>"$SCR/del.files"; fi
		done <"$SCR/del.small"
		xargs -d '\n' -r rm -f -- <"$SCR/del.files" 2>/dev/null
	fi
	while IFS=$'\t' read -r id sz path; do
		if [ -d "$path" ] && [ ! -L "$path" ]; then unit_remove "$path"; else rm -f -- "$path" 2>/dev/null; fi
		if [ -e "$path" ]; then
			KEPT_BUSY["$id"]=$(( ${KEPT_BUSY[$id]:-0} + 1 )); AFTER["$id"]=$(( ${AFTER[$id]:-0} + sz )); NREMOVED["$id"]=$(( ${NREMOVED[$id]:-0} - 1 ))
			mb "$sz"; log "  kept (in use): $path ($MB_R MB)"
		else
			mb "$sz"; log "  removed $path ($MB_R MB)"; index_drop "$path"
		fi
	done <"$SCR/del.big"
}

spec_row() { # <id> <prefix> <table> <depth> <override cap or empty>  -> a spec row on stdout
	local id="$1" prefix="$2" t="$3" depth="$4" ov="${5:-}" cap gre pre
	evict_cap_bytes "$t"; cap="$CAP_R"
	if [ -n "$ov" ]; then if [ "$cap" -lt 0 ] || [ "$ov" -lt "$cap" ]; then cap="$ov"; fi; fi
	idle_of "$t"
	g2r "${M[$t.glob]:-}"; gre="$G_R"; g2r "${M[$t.protect_glob]:-}"; pre="$G_R"
	printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$id" "$prefix" "$depth" "$gre" "$pre" "$cap" "${M[$t.age_days]:-0}" "${M[$t.keep]:-0}" "$IDLE_R"
}

# The children of a directory as units: mtime TAB size TAB path into $SCR/units. Mtimes come from one listing of the directories (4 levels)
# and files (2 levels); sizes from one walk of the whole directory, kept per child in the index.
children_units() { # <dir> <table>
	local dir="$1" t="$2" c m walk=0
	local -A CMT=() CSZ=()
	: >"$SCR/units"
	[ -d "$dir" ] || return 0
	while IFS=$'\t' read -r c m; do CMT["$c"]="$m"; done < <( { find "$dir" -mindepth 1 -maxdepth 4 -type d -printf '%T@\t%P\n'; find "$dir" -mindepth 1 -maxdepth 2 -type f -printf '%T@\t%P\n'; } 2>/dev/null | awk -F'\t' '{ c=$2; i=index(c,"/"); if (i) c=substr(c,1,i-1); m=int($1); if (m > mx[c]) mx[c]=m; seen[c]=1 } END { for (c in seen) print c "\t" mx[c] }')
	if [ "$FORCE" -eq 1 ] || [ $(( NOW - ${IDX_T[$dir]:-0} )) -ge "$TTL_S" ]; then walk=1; fi
	for c in "${!CMT[@]}"; do [ -n "${IDX_S[$dir/$c]:-}" ] || walk=1; done
	if [ "$walk" -eq 1 ]; then
		for c in "${!CMT[@]}"; do CSZ["$c"]=0; done
		while IFS=$'\t' read -r c m; do CSZ["$c"]="$m"; done < <(find "$dir" -type f -printf '%s\t%P\n' 2>/dev/null | awk -F'\t' '{ c=$2; i=index(c,"/"); if (i) c=substr(c,1,i-1); s[c]+=$1 } END { for (c in s) print c "\t" s[c] }')
		for c in "${!CMT[@]}"; do IDX_S["$dir/$c"]="${CSZ[$c]:-0}"; done
		IDX_T["$dir"]="$NOW"; IDX_DIRTY=1
	fi
	for c in "${!CMT[@]}"; do
		m="${CMT[$c]}"
		name_protected "$t" "$dir/$c" && m="$NOW"
		printf '%s\t%s\t%s\n' "$m" "${IDX_S[$dir/$c]:-0}" "$dir/$c"
	done | sort -n >"$SCR/units"
}

# One children-lru table: the unit is each immediate child, evicted whole. A child is never trimmed file by file (a cargo target is its own
# policy, cargo-units, below).
process_children() { # <name> <table> <override>
	local name="$1" t="$2" ov="${3:-}" dir="$CACHE/$1"
	[ -d "$dir" ] || return 0
	[ -n "${M[$t.subdir]:-}" ] && dir="$dir/${M[$t.subdir]}"
	[ -d "$dir" ] || return 0
	children_units "$dir" "$t"
	mapfile -t top <"$SCR/units"
	idle_of "$t"
	for line in ${top[@]+"${top[@]}"}; do   # what this pass may not touch: leased/excluded/live units and units modified within the idle window
		IFS=$'\t' read -r mt csz c <<<"$line"
		if name_protected "$t" "$c" || [ $(( NOW - mt )) -lt "$IDLE_R" ]; then PROT_B["$name"]=$(( ${PROT_B[$name]:-0} + csz )); PROT_N["$name"]=$(( ${PROT_N[$name]:-0} + 1 )); fi
	done
	spec_row "$name" "" "$t" 999 "$ov" >"$SCR/spec"
	select_evictions "$SCR/spec" <"$SCR/units"
	apply_evictions
}

# ---- cargo targets: whole units only ----------------------------------------------------------------------------------------------
# A cargo target is never trimmed file by file: cargo's fingerprints say an artifact is fresh while its file is gone, so a deleted rlib/rmeta
# breaks the next build ("extern location for <crate> does not exist") and races with a build that is running. The only safe units are a whole
# profile directory (the one that holds .fingerprint or .cargo-lock, see cargo_profiles: <target>/debug, <target>/release, ...) and, once it holds none, the whole owner directory.
# A unit is evicted only when its owner is not protected (a permanent worktree, a leased pool slot, an excluded name, a worktree that holds a
# machine slot right now), it was not modified for the table's idle time, and it can be renamed away (a running cargo or rustc keeps a file open
# there, so the rename fails and the unit is reported as kept).
SLOTS_DIR="${MACHINE_SLOTS_DIR:-$CACHE/slots}"
declare -A CARGO_PROT=() CARGO_WHY=()
cargo_protected() { # <owner> -> 0 when its cargo targets must not be touched; CARGO_WHY[<owner>] says why
	local o="$1" f w
	if [ -z "${CARGO_PROT[$o]:-}" ]; then
		CARGO_PROT["$o"]=0
		case "$EXCLUDE" in *" $o "*) CARGO_PROT["$o"]=1; CARGO_WHY["$o"]="excluded worktree" ;; esac
		if [ "${CARGO_PROT[$o]}" = 0 ]; then case " ${M[settings.permanent_worktrees]:-} " in *" $o "*) CARGO_PROT["$o"]=1; CARGO_WHY["$o"]="permanent worktree" ;; esac; fi
		if [ "${CARGO_PROT[$o]}" = 0 ] && [ -f "$LEASE_DIR/$o.lease" ]; then CARGO_PROT["$o"]=1; CARGO_WHY["$o"]="leased pool slot"; fi
		if [ "${CARGO_PROT[$o]}" = 0 ]; then   # <leased slot>-<topic> (cargo/pool-c2-unified-analysis): a target a leased slot's lane named after itself
			for f in "$LEASE_DIR"/*.lease; do
				[ -f "$f" ] || continue
				w="${f##*/}"; w="${w%.lease}"
				case "$o" in "$w"-*) CARGO_PROT["$o"]=1; CARGO_WHY["$o"]="named after leased pool slot $w"; break ;; esac
			done
		fi
		if [ "${CARGO_PROT[$o]}" = 0 ]; then
			for f in "$SLOTS_DIR"/*/slot.*/owner; do
				[ -f "$f" ] || continue
				w="$(sed -n 's/^worktree=//p' "$f" 2>/dev/null | tr -d '\r')"; w="${w%/}"
				if [ "${w##*/}" = "$o" ]; then CARGO_PROT["$o"]=1; CARGO_WHY["$o"]="holds a machine slot"; break; fi
			done
		fi
	fi
	[ "${CARGO_PROT[$o]}" = 1 ]
}
# The profile directories under <root> (at most 3 levels down), one per line: a directory that holds `.fingerprint` (cargo before 1.100) or
# `.cargo-lock` (every cargo; since 1.100 the build dir keeps its fingerprints in build/<package>/<hash>/fingerprint and has no .fingerprint,
# so a .fingerprint-only search found no unit at all and no cargo target was ever evicted). [-quit]: stop at the first.
cargo_profiles() { # <root> [-quit]
	find "$1" -maxdepth 4 \( -name '.evicting-*' -prune \) -o \( -type d -name .fingerprint -o -type f -name .cargo-lock \) -printf '%h\n' ${2:+-quit} 2>/dev/null
}
cargo_collect() { # <root dir> <owner> : appends "mtime size path owner" for every profile directory under <root> to $SCR/cunits
	local root="$1" owner="$2" u
	[ -d "$root" ] || return 0
	while IFS= read -r u; do
		[ -n "$u" ] || continue
		newest_mtime "$u"; path_size "$u"
		printf '%s\t%s\t%s\t%s\n' "$MT_R" "$SIZE_R" "$u" "$owner"
	done < <(cargo_profiles "$root" | sort -u) >>"$SCR/cunits"
}
cargo_remove() { # <dir> -> 0 removed, 1 in use (nothing changed): rename aside first, so an open file anywhere inside refuses it
	if command -v flock >/dev/null 2>&1 && [ -f "$1/.cargo-lock" ]; then flock -n "$1/.cargo-lock" true 2>/dev/null || return 1; fi
	unit_remove "$1"
}
# Evicts from $SCR/cunits (least recently modified first) for table <t>: age cap, then the per-owner cap, then the table cap. <id> labels the report.
cargo_run() { # <id> <table> <table cap override or empty> <per-owner cap bytes or -1>
	local id="$1" t="$2" ov="${3:-}" ownercap="${4:--1}" k n=0 total=0 cap age idle o m s p
	local -a MT=() SZ=() PA=() OW=() DK=()
	local -A OWN=() SHOWN=()
	[ -s "$SCR/cunits" ] || return 0
	cap_bytes "$t"; cap="$CAP_R"
	if [ -n "$ov" ]; then if [ "$cap" -lt 0 ] || [ "$ov" -lt "$cap" ]; then cap="$ov"; fi; fi
	idle_of "$t"; idle="$IDLE_R"; age="${M[$t.age_days]:-0}"
	while IFS=$'\t' read -r m s p o; do
		n=$((n + 1)); MT[n]="$m"; SZ[n]="$s"; PA[n]="$p"; OW[n]="$o"; DK[n]=0; total=$((total + s)); OWN["$o"]=$(( ${OWN[$o]:-0} + s ))
	done < <(sort -n "$SCR/cunits")
	BEFORE["$id"]=$(( ${BEFORE[$id]:-0} + total ))
	PROT_B["$id"]=0; PROT_N["$id"]=0   # this pass's count (the squeeze pass runs it again)
	for k in $(seq 1 "$n"); do
		if cargo_protected "${OW[k]}"; then
			DK[k]=-1
			if [ -z "${SHOWN[${OW[k]}]:-}" ]; then log "  protected (${CARGO_WHY[${OW[k]}]}): ${OW[k]}"; SHOWN["${OW[k]}"]=1; fi
		elif under_live_target "${PA[k]}"; then
			DK[k]=-1; log "  protected (a live build writes it): ${PA[k]}"
		elif [ $(( NOW - MT[k] )) -lt "$idle" ]; then DK[k]=-1; fi
		# counted for the OVER CAP line, which said "0 MB protected ... owned by no eviction tool" for a table a leased slot held whole
		if [ "${DK[k]}" = -1 ]; then PROT_B["$id"]=$(( ${PROT_B[$id]:-0} + SZ[k] )); PROT_N["$id"]=$(( ${PROT_N[$id]:-0} + 1 )); fi
	done
	if [ "$age" -gt 0 ]; then
		for k in $(seq 1 "$n"); do
			if [ "${DK[k]}" = 0 ] && [ $(( NOW - MT[k] )) -gt $(( age * 86400 )) ]; then DK[k]=1; total=$((total - SZ[k])); OWN["${OW[k]}"]=$(( ${OWN[${OW[k]}]} - SZ[k] )); fi
		done
	fi
	if [ "$ownercap" -ge 0 ]; then
		for k in $(seq 1 "$n"); do
			if [ "${DK[k]}" = 0 ] && [ "${OWN[${OW[k]}]}" -gt "$ownercap" ]; then DK[k]=1; total=$((total - SZ[k])); OWN["${OW[k]}"]=$(( ${OWN[${OW[k]}]} - SZ[k] )); fi
		done
	fi
	if [ "$cap" -ge 0 ]; then
		for k in $(seq 1 "$n"); do
			if [ "${DK[k]}" = 0 ] && [ "$total" -gt "$cap" ]; then DK[k]=1; total=$((total - SZ[k])); fi
		done
	fi
	for k in $(seq 1 "$n"); do
		[ "${DK[k]}" = 1 ] || continue
		mb "${SZ[k]}"
		if [ "$DRY" -eq 1 ]; then log "  would remove ${PA[k]} ($MB_R MB, whole cargo profile)"; NREMOVED["$id"]=$(( ${NREMOVED[$id]:-0} + 1 )); continue; fi
		if cargo_remove "${PA[k]}"; then
			log "  removed ${PA[k]} ($MB_R MB, whole cargo profile)"; index_drop "${PA[k]}"; NREMOVED["$id"]=$(( ${NREMOVED[$id]:-0} + 1 ))
		else
			log "  kept (in use): ${PA[k]} ($MB_R MB)"; KEPT_BUSY["$id"]=$(( ${KEPT_BUSY[$id]:-0} + 1 )); total=$((total + SZ[k]))
		fi
	done
	AFTER["$id"]=$(( ${AFTER[$id]:-0} + total ))
}
# The cache-root table: <cache>/cargo-targets/<owner>/... one owner directory per worktree.
process_cargo_cache() { # <name> <table> <override>
	local name="$1" t="$2" ov="${3:-}" dir="$CACHE/$1" c o sub=-1 left
	[ -d "$dir" ] || return 0
	: >"$SCR/cunits"
	[ "$DRY" -eq 1 ] || find "$dir" -maxdepth 4 -name '.evicting-*' -prune -exec rm -rf -- {} + 2>/dev/null   # an interrupted eviction's leftovers
	for c in "$dir"/*/; do c="${c%/}"; [ -d "$c" ] && cargo_collect "$c" "${c##*/}"; done
	if [ -n "${M[$t.sub_cap_gb]:-}" ]; then sub=$(( ${M[$t.sub_cap_gb]} * 1073741824 * SCALE / 100 ))
	elif [ -n "${M[$t.sub_cap_mb]:-}" ]; then sub=$(( ${M[$t.sub_cap_mb]} * 1048576 * SCALE / 100 )); fi
	BEFORE["$name"]=0; AFTER["$name"]=0; NREMOVED["$name"]=0
	cargo_run "$name" "$t" "$ov" "$sub"
	# an owner directory with no profile left goes whole, when its owner is unprotected and nothing in it changed lately
	idle_of "$t"
	for c in "$dir"/*/; do
		c="${c%/}"; o="${c##*/}"; [ -d "$c" ] || continue
		cargo_protected "$o" && continue
		under_live_target "$c" && continue
		left="$(cargo_profiles "$c" -quit)"
		[ -z "$left" ] || continue
		newest_mtime "$c"; [ $(( NOW - MT_R )) -ge "$IDLE_R" ] || continue
		if [ "$DRY" -eq 1 ]; then log "  would remove empty cargo owner $c"; continue; fi
		cargo_remove "$c" && { log "  removed empty cargo owner $c"; index_drop "$c"; }
	done
}
# A worktree table: <worktree>/<path> is one target directory (tools/analyze/target), capped per worktree by its own cap.
process_cargo_wt() { # <worktree> <table name>
	local wt="$1" t="worktree.$2" base="${1##*/}" root
	root="$wt/${M[$t.path]:-.}"; [ -d "$root" ] || return 0
	: >"$SCR/cunits"
	[ "$DRY" -eq 1 ] || find "$root" -maxdepth 3 -name '.evicting-*' -prune -exec rm -rf -- {} + 2>/dev/null
	cargo_collect "$root" "$base"
	cap_bytes "$t"
	cargo_run "wt:$base:$2" "$t" "" "$CAP_R"
}

truncate_logs() { # <dir> <max MB>
	local dir="$1" maxmb="$2" f
	[ -d "$dir" ] || return 0
	while IFS= read -r f; do
		[ -n "$f" ] || continue
		if [ "$DRY" -eq 1 ]; then log "  would truncate $f"; continue; fi
		case "$f" in
			*.log.1) rm -f "$f" ;;
			*.jsonl) tail -c 1048576 "$f" 2>/dev/null | sed 1d >"$f.tmp.$$" && mv -f "$f.tmp.$$" "$f" 2>/dev/null || rm -f "$f.tmp.$$" ;;
			*) # a log a daemon holds open as stderr: rotate it aside (the daemon's next start does the same at 1 MiB), else keep its tail
				if mv -f "$f" "$f.1" 2>/dev/null; then rm -f "$f.1"
				else tail -c 1048576 "$f" >"$f.tmp.$$" 2>/dev/null && mv -f "$f.tmp.$$" "$f" 2>/dev/null || rm -f "$f.tmp.$$"; fi ;;
		esac
		log "  truncated oversized log $f"
	done < <(find "$dir" -maxdepth 4 -type f \( -name '*.log' -o -name '*.log.1' -o -name '*.jsonl' \) -size +"$maxmb"M 2>/dev/null)
}

run_cache_tool() { # <table>
	local t="$1" bin cur="" exe gb
	[ "${DISK_TOOLS:-1}" = 0 ] && return 0
	[ "$DRY" -eq 1 ] && return 0
	case "${M[$t.tool]:-}" in
		dmbc-cache-gc)
			bin="${DMBC_BIN_DIR:-$CACHE/dmb-bin}"; read -r cur <"$bin/current" 2>/dev/null; cur="${cur%$'\r'}"
			[ -n "$cur" ] || return 0
			exe="$bin/v/$cur/dmbc.exe"; [ -f "$exe" ] || exe="$bin/v/$cur/dmbc"; [ -f "$exe" ] || return 0
			evict_cap_bytes "$t"; gb=$(( (CAP_R > 0 ? CAP_R : 16 * 1073741824) / 1073741824 )); [ "$gb" -ge 1 ] || gb=1
			# the compiler's own pass: pair stores, spilled bases, and the lowering cache against the same budget
			DMB_CACHE_BUDGET_GB="$gb" DMB_CACHE_MAX_AGE_DAYS="${M[$t.age_days]:-14}" timeout 120 "$exe" --cache-gc 2>&1 | tail -3 | sed 's/^/  dmbc: /' ;;
	esac
}

# ---- passes -----------------------------------------------------------------------------------------------------------------------
# Every file-level table of one root (the cache root, or one worktree) in ONE find per depth, ONE sort and ONE awk.
declare -A DEPTH_PATHS=()
run_file_group() { # <spec file> (DEPTH_PATHS filled by the caller: depth -> newline-joined directories)
	local d
	local -a paths
	: >"$SCR/listing"
	for d in "${!DEPTH_PATHS[@]}"; do
		mapfile -t paths <<<"${DEPTH_PATHS[$d]}"
		find "${paths[@]}" -maxdepth "$d" -type f -printf '%T@\t%s\t%p\n' 2>/dev/null >>"$SCR/listing"
	done
	DEPTH_PATHS=()
	[ -s "$SCR/listing" ] || return 0
	sed -E 's/^([0-9]+)\.[0-9]+/\1/' "$SCR/listing" | sort -n >"$SCR/listing.sorted"
	select_evictions "$1" <"$SCR/listing.sorted"
	apply_evictions
}
add_file_table() { # <id> <dir> <table> <default depth> <override> : appends a spec row to $SCR/group.spec when the directory exists
	local id="$1" dir="${2%/.}" t="$3" depth="${M[$3.depth]:-$4}"
	[ -d "$dir" ] || return 0
	spec_row "$id" "$dir" "$t" "$depth" "${5:-}" >>"$SCR/group.spec"
	DEPTH_PATHS["$depth"]+="${DEPTH_PATHS[$depth]:+$'\n'}$dir"
}

worktrees() { # -> WTS array
	local d n
	WTS=()
	for d in "$WT_ROOT"/*/; do
		d="${d%/}"; n="${d##*/}"
		[ -e "$d/.git" ] || continue
		case "$EXCLUDE" in *" $n "*) continue ;; esac
		WTS+=("$d")
	done
}

enforce_once() { # <squeeze percent, 0 for the first pass>
	local squeeze="$1" t wt base name ov live
	for name in "${CACHE_TABLES[@]}"; do   # directory-level tables first (a child over its sub cap runs a file pass of its own)
		t="cache.$name"
		case "${M[$t.policy]:-}" in children-lru|cargo-units) ;; *) continue ;; esac
		[ -d "$CACHE/$name" ] || continue
		[ "$squeeze" -gt 0 ] && [ "${M[$t.squeeze]:-yes}" = no ] && continue   # squeeze = no: only its own cap applies (a hot cache)
		ov=""; [ "$squeeze" -gt 0 ] && ov=$(( ${AFTER[$name]:-0} * squeeze / 100 ))
		[ "$squeeze" -eq 0 ] && run_cache_tool "$t"
		if [ "${M[$t.policy]}" = cargo-units ]; then process_cargo_cache "$name" "$t" "$ov"; else process_children "$name" "$t" "$ov"; fi
	done
	: >"$SCR/group.spec"; DEPTH_PATHS=()
	for name in "${CACHE_TABLES[@]}"; do
		t="cache.$name"
		if [ "${M[$t.policy]:-}" = state ]; then
			if [ "$squeeze" -eq 0 ] && [ -n "${M[$t.log_max_mb]:-}" ]; then truncate_logs "$CACHE/$name${M[$t.log_subdir]:+/${M[$t.log_subdir]}}" "${M[$t.log_max_mb]}"; fi
			continue
		fi
		case "${M[$t.policy]:-}" in children-lru|cargo-units) continue ;; esac
		[ -d "$CACHE/$name" ] || continue
		[ "$squeeze" -gt 0 ] && [ "${M[$t.squeeze]:-yes}" = no ] && continue   # squeeze = no: only its own cap applies (a hot cache)
		ov=""; [ "$squeeze" -gt 0 ] && ov=$(( ${AFTER[$name]:-0} * squeeze / 100 ))
		[ "$squeeze" -eq 0 ] && run_cache_tool "$t"
		# a glob table owns part of its directory: the whole directory's size before any eviction, for table_total
		if [ -n "${M[$t.glob]:-}" ] && [ -z "${DIRB[$name]:-}" ]; then path_size "$CACHE/$name"; DIRB["$name"]="$SIZE_R"; fi
		add_file_table "$name" "$CACHE/$name" "$t" 8 "$ov"
	done
	[ -s "$SCR/group.spec" ] && run_file_group "$SCR/group.spec"
	[ "$squeeze" -eq 0 ] || return 0
	worktrees
	for wt in "${WTS[@]}"; do
		base="${wt##*/}"; : >"$SCR/group.spec"
		# a path git tracks is never eligible: fail closed (skip the worktree) when git cannot list it
		if ! git -C "$wt" ls-files -z 2>/dev/null | awk -v RS='\0' -v p="$wt/" '{ print p $0 }' >"$SCR/tracked" || [ "${PIPESTATUS[0]}" -ne 0 ]; then
			log "  skipping $wt: git ls-files failed, so tracked files cannot be told apart"; continue
		fi
		TRACKED="$SCR/tracked"
		live=0; live_worktree "$wt" && live=1
		for name in "${WT_TABLES[@]}"; do
			t="worktree.$name"
			# a running game server writes its round logs and runs here: its world directory is never trimmed from under it
			if [ "$live" -eq 1 ]; then case "${M[$t.path]:-}" in data/logs|data/runs) log "  kept ${M[$t.path]} of $wt: a running DreamDaemon uses it as its world directory"; continue ;; esac; fi
			if [ "${M[$t.policy]:-}" = cargo-units ]; then process_cargo_wt "$wt" "$name"; continue; fi
			add_file_table "wt:$base:$name" "$wt/${M[$t.path]:-.}" "$t" 1 ""
		done
		[ -s "$SCR/group.spec" ] && run_file_group "$SCR/group.spec"
		TRACKED=""
	done
}

table_total() { # <name> -> TT_R: the whole directory after the pass (a table with a glob only owns part of it: the rest is as it was)
	local name="$1" t="cache.$1"
	TT_R="${AFTER[$name]:-0}"
	if [ -n "${M[$t.glob]:-}" ] && [ -d "$CACHE/$name" ]; then
		if [ -n "${DIRB[$name]:-}" ]; then SIZE_R="${DIRB[$name]}"; else path_size "$CACHE/$name"; fi
		TT_R=$(( SIZE_R - ${BEFORE[$name]:-0} + ${AFTER[$name]:-0} )); [ "$TT_R" -ge 0 ] || TT_R=0
	fi
}
cache_sum() { # -> SUM_R bytes: evictable tables after the pass, state tables as they are
	local name
	SUM_R=0
	for name in "${CACHE_TABLES[@]}"; do
		[ -d "$CACHE/$name" ] || continue
		if [ "${M[cache.$name.policy]:-}" = state ]; then path_size "$CACHE/$name"; SUM_R=$((SUM_R + SIZE_R)); else table_total "$name"; SUM_R=$((SUM_R + TT_R)); fi
	done
}

enforce() {
	parse_manifest; settings
	if [ "${DISK_BUDGET:-}" = off ]; then log "disk_budget: off"; return 0; fi
	mkdir -p "$STATE" 2>/dev/null
	if [ "$THROTTLE" -gt 0 ] && [ "$FORCE" -eq 0 ] && [ "$AGGR" -eq 0 ] && [ "$DRY" -eq 0 ] && [ -n "$(find "$STATE/enforce.stamp" -mmin -"$THROTTLE" 2>/dev/null)" ]; then return 0; fi
	below_normal_now   # past the throttle: this call does work, so it (and what it starts) runs below normal priority
	if [ "$DRY" -eq 0 ]; then
		# one enforcement at a time (tools/lib/lockfile.sh): a lock whose holder is dead goes at once; one with no owner record (an older copy of
		# this script took it) after 30 minutes
		take_lockfile "$STATE/enforce.lock" 0 1800 || { log "disk_budget: another enforcement is running"; return 0; }
		: >"$STATE/enforce.stamp"
	fi
	SCR="$(mktemp -d)"
	trap '[ "$DRY" -eq 1 ] || drop_lockfile "$STATE/enforce.lock"; rm -rf "$SCR"' EXIT   # backup: the normal path releases both at the end
	index_load
	free_gb; local free_before="$FREE_R" f
	# below the free-space target (target_free_gb, DISK_TARGET_GB): squeeze as under the floor, so the floor is never reached
	if [ "$AGGR" -eq 0 ] && [ "$FREE_KNOWN" -eq 1 ] && [ "$FREE_R" -lt "${DISK_TARGET_GB:-${M[settings.target_free_gb]:-0}}" ]; then
		AGGR=1; settings
		log "disk_budget: $FREE_R GB free is under the target of ${DISK_TARGET_GB:-${M[settings.target_free_gb]}} GB: aggressive"
	fi
	log "disk_budget: cache $CACHE, $free_before GB free (floor $FLOOR_GB GB), total cap $(( TOTAL_B / 1073741824 )) GB, scale ${SCALE}%$([ "$DRY" -eq 1 ] && echo ' (dry run)')"
	enforce_once 0
	# unknown entries under the cache root: not in the manifest, so disposable; removed once idle
	local c n t known unknown_n=0 unknown_b=0
	shopt -s nullglob dotglob
	for c in "$CACHE"/*; do
		n="${c##*/}"; known=0
		for t in "${CACHE_TABLES[@]}"; do [ "$t" = "$n" ] && known=1; done
		[ "$known" -eq 1 ] && continue
		# coordination state is never an unknown, whatever the manifest says; anything else that is not clearly a cache is only reported
		case "$n" in train|lane-pool|slots|dmb-bin|dmb-daemon|flakes.tsv|worktree-keep.txt|ports|test-durations|disk-budget) continue ;; esac
		local tagged=0; [ -f "$c/CACHEDIR.TAG" ] && tagged=1   # a build tool's own output (a stray cargo target): a cache by its own word
		case "$tagged:$n" in
			1:*|*:*.log|*:*.stamp|*:*.patch|*:*.jsonl|*:*.tmp|*:lane_*.sh|*:run-*|*:dm-*|*:dc-*|*:dmb-*|*:dmt-*|*:*fixture*|*:*-tests|*:shadow-*) ;;
			*) newest_mtime "$c"; path_size "$c"; mb "$SIZE_R"; log "  unknown $c ($MB_R MB) is not in tools/ci/disk_budget.toml and not clearly a cache: reported, not removed"; continue ;;
		esac
		newest_mtime "$c"; path_size "$c"; mb "$SIZE_R"
		if [ $(( NOW - MT_R )) -lt "$MIN_IDLE_S" ]; then log "  unknown $c ($MB_R MB) is busy; not removed"; continue; fi
		log "  $([ "$DRY" -eq 1 ] && echo 'would remove' || echo removed) unknown $c ($MB_R MB; not in tools/ci/disk_budget.toml)"
		unknown_n=$((unknown_n + 1)); unknown_b=$((unknown_b + SIZE_R))
		[ "$DRY" -eq 1 ] || { rm -rf -- "$c" 2>/dev/null; index_drop "$c"; }
	done
	shopt -u nullglob dotglob
	# the whole cache against its total: squeeze every evictable table in proportion to its size, least recently used first
	cache_sum
	if [ "$SUM_R" -gt "$TOTAL_B" ]; then
		# Tables marked squeeze = no keep to their own caps and are not shrunk to fit the total (their bytes still count): the squeeze
		# aims the rest at what is left of the total. Without this, leased cargo targets (never evictable) kept the sum over the total
		# on every pass, and each pass deleted every idle compiler-cache segment, so the next compile recomputed and rewrote ~1-2 GB.
		local pct sm kept=0 name
		for name in "${CACHE_TABLES[@]}"; do
			[ "${M[cache.$name.squeeze]:-yes}" = no ] && [ -d "$CACHE/$name" ] || continue
			table_total "$name"; kept=$((kept + TT_R))
		done
		if [ "$SUM_R" -gt "$kept" ] && [ "$TOTAL_B" -gt "$kept" ]; then pct=$(( (TOTAL_B - kept) * 100 / (SUM_R - kept) )); else pct=1; fi
		[ "$pct" -ge 1 ] || pct=1
		mb "$SUM_R"; sm="$MB_R"; mb "$TOTAL_B"
		log "  cache is $sm MB over its total cap of $MB_R MB: squeezing every table to ${pct}% of its size"
		enforce_once "$pct"
		cache_sum
		if [ "$SUM_R" -gt "$TOTAL_B" ]; then mb "$SUM_R"; sm="$MB_R"; mb "$TOTAL_B"; log "  STILL OVER the total cap: $sm MB of $MB_R MB (units in use are protected)"; fi
	fi
	# A glob table that lost files: its directory's cached walk is the size before this run. Record the size after it, or the next run within
	# the index TTL reports the old size (a dry run after an enforce that took analysis/ from 10.6 GB to 1 GB still said 10.5 GB over cap).
	if [ "$DRY" -eq 0 ]; then
		for name in "${!DIRB[@]}"; do
			[ "${NREMOVED[$name]:-0}" -gt 0 ] || continue
			table_total "$name"; IDX_T["$CACHE/$name"]="$NOW"; IDX_S["$CACHE/$name"]="$TT_R"; IDX_DIRTY=1
		done
	fi
	index_save
	log "disk_budget: per table (MB before -> after, removed units):"
	if [ "$QUIET" -eq 0 ]; then
		for f in "${!BEFORE[@]}"; do
			case "$f" in wt:*) continue ;; esac
			mb "${BEFORE[$f]:-0}"; local b="$MB_R"; mb "${AFTER[$f]:-0}"
			printf '  %-34s %8s -> %-8s removed %s%s\n' "$f" "$b" "$MB_R" "${NREMOVED[$f]:-0}" "$([ "${KEPT_BUSY[$f]:-0}" -gt 0 ] && echo "  (${KEPT_BUSY[$f]} in use, kept)")"
		done | sort
		over_report
	fi
	local wtb=0 wta=0 wtn=0 x y
	for f in "${!BEFORE[@]}"; do case "$f" in wt:*) wtb=$((wtb + BEFORE[$f])); wta=$((wta + ${AFTER[$f]:-0})); wtn=$((wtn + ${NREMOVED[$f]:-0})) ;; esac; done
	mb "$wtb"; x="$MB_R"; mb "$wta"; y="$MB_R"; mb "$unknown_b"
	log "  per-worktree growth dirs (all worktrees): $x -> $y MB, $wtn files removed; unknown cache entries removed: $unknown_n ($MB_R MB)"
	free_gb
	log "disk_budget: $FREE_R GB free now (was $free_before GB)"
	[ "$DRY" -eq 1 ] || drop_lockfile "$STATE/enforce.lock"
	rm -rf "$SCR"; trap - EXIT
}

over_report() { # every table still over its cap, and why: protected units, files a process holds open, or bytes another tool owns
	local name t tt cm pm xm
	for name in "${CACHE_TABLES[@]}"; do
		t="cache.$name"; [ -d "$CACHE/$name" ] || continue
		[ "${M[$t.policy]:-}" = state ] && continue
		cap_bytes "$t"; [ "$CAP_R" -ge 0 ] || continue
		table_total "$name"; tt="$TT_R"
		[ "$tt" -gt "$CAP_R" ] || continue
		mb "$tt"; xm="$MB_R"; mb "$CAP_R"; cm="$MB_R"; mb "${PROT_B[$name]:-0}"; pm="$MB_R"
		echo "  OVER CAP $name: $xm MB against $cm MB; protected (leased slot, excluded worktree, live key, or modified within the idle window): $pm MB in ${PROT_N[$name]:-0} unit(s); files a process holds open: ${KEPT_BUSY[$name]:-0}; the rest is owned by ${M[$t.tool]:-no eviction tool} and not evictable by this pass"
	done
}
status() {
	local name t s cs
	parse_manifest; settings
	FORCE=1   # a status that reports a cached size from before the last enforcement is worse than a slow one
	SCR="$(mktemp -d)"; trap 'rm -rf "$SCR"' EXIT
	index_load; free_gb
	echo "cache root $CACHE: $FREE_R GB free, floor $FLOOR_GB GB, total cap $(( TOTAL_B / 1073741824 )) GB"
	for name in "${CACHE_TABLES[@]}"; do
		[ -d "$CACHE/$name" ] || continue
		t="cache.$name"; cap_bytes "$t"; path_size "$CACHE/$name"; mb "$SIZE_R"; s="$MB_R"; cs="none"
		if [ "$CAP_R" -ge 0 ]; then mb "$CAP_R"; cs="$MB_R MB"; fi
		printf '  %-26s %8s MB  cap %s  [%s]\n' "$name" "$s" "$cs" "${M[$t.policy]:-}"
	done
	index_save
}

gate() { # <what>
	local what="${1:-heavy work}"
	parse_manifest; settings
	[ "${DISK_BUDGET:-}" = off ] && return 0
	free_gb
	# an unreadable free-space figure is not a breach
	if [ "$FREE_KNOWN" -eq 0 ]; then echo "disk_budget: WARNING cannot read the free space of $CACHE; not refusing $what" >&2; return 0; fi
	if [ "$FREE_R" -ge "$FLOOR_GB" ]; then
		# above the floor the enforcement is housekeeping: detached (unless --sync), at most once per throttle window
		if [ "$SYNC" -eq 1 ]; then ( enforce ) >/dev/null 2>&1 || echo "disk_budget: WARNING housekeeping enforce failed (rc=$?); not refusing $what" >&2
		else detach_process /dev/null bash "$HERE/disk_budget.sh" enforce --quiet --throttle "$([ "$THROTTLE" -gt 0 ] && echo "$THROTTLE" || echo 10)"; fi
		return 0
	fi
	# below the floor: enforce now, then aggressively, before deciding
	( enforce ) >/dev/null 2>&1 || echo "disk_budget: WARNING enforce failed (rc=$?); judging by the free space alone" >&2
	free_gb
	if [ "$FREE_KNOWN" -eq 1 ] && [ "$FREE_R" -lt "$FLOOR_GB" ]; then
		AGGR=1; FORCE=1; QUIET=1; settings
		( enforce ) >/dev/null 2>&1 || echo "disk_budget: WARNING aggressive enforce failed (rc=$?); judging by the free space alone" >&2
		free_gb
	fi
	if [ "$FREE_KNOWN" -eq 0 ]; then echo "disk_budget: WARNING cannot read the free space of $CACHE; not refusing $what" >&2; return 0; fi
	if [ "$FREE_R" -lt "$FLOOR_GB" ]; then
		cat >&2 <<EOF
disk_budget: REFUSED $what: only $FREE_R GB free on the disk of $CACHE (floor $FLOOR_GB GB, DISK_FLOOR_GB).
The cache was already trimmed to its aggressive budget (bash tools/disk_budget.sh status shows what is left). Free space first: release finished
lanes (bash tools/lane_pool.sh release <branch>), delete worktrees you no longer need, or empty the recycle bin; then retry. Do not delete files
under E:/fluff-cache by hand while builds run.
EOF
		return 4
	fi
	return 0
}

cmd="${1:-enforce}"; [ $# -gt 0 ] && shift
what=""
while [ $# -gt 0 ]; do
	case "$1" in
		--dry-run) DRY=1 ;;
		--force) FORCE=1 ;;
		--aggressive) AGGR=1; FORCE=1 ;;
		--quiet) QUIET=1 ;;
		--sync) SYNC=1 ;;
		--throttle) shift; THROTTLE="${1:?--throttle needs minutes}" ;;
		-*) echo "disk_budget: unknown option $1" >&2; exit 2 ;;
		*) what="$1" ;;
	esac
	shift
done
case "$cmd" in
	enforce) enforce ;;
	status) status ;;
	gate) # the gate refuses (exit 4) ONLY on a real floor breach; any other failure (lock busy, a failed enforce, a missing manifest) is a warning and exit 0
		( gate "$what" ); grc=$?
		case "$grc" in 0|4) exit "$grc" ;; *) echo "disk_budget: WARNING the gate failed internally (rc=$grc); not refusing $what" >&2; exit 0 ;; esac ;;
	*) echo "usage: disk_budget.sh enforce|status|gate <what> [--dry-run] [--force] [--aggressive] [--throttle MIN] [--quiet]" >&2; exit 2 ;;
esac

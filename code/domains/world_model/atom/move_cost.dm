// MOVE_COST: the per-step cost trace (defines: code/defines/engine/move_cost.dm).

/// TRUE while a client's step is being measured (client/Move() sets it around the move itself).
GLOBAL_VAR_INIT(move_cost_on, FALSE) //: num|null
/// Tick usage spent in each part of the step being measured (MOVE_COST_* slots).
GLOBAL_LIST_INIT(move_cost_parts, new /list(MOVE_COST_PART_COUNT)) //: list(num)
/// Steps measured, steps traced because of the sampling, steps traced because they were slow, and the dearest step so far (ms).
GLOBAL_VAR_INIT(move_cost_steps, 0) //: num|null
GLOBAL_VAR_INIT(move_cost_sampled, 0) //: num|null
GLOBAL_VAR_INIT(move_cost_slow, 0) //: num|null
GLOBAL_VAR_INIT(move_cost_worst_ms, 0) //: num|null
/// Total ms of every measured step.
GLOBAL_VAR_INIT(move_cost_total_ms, 0) //: num|null

/// Where the step began and ended (TICK_USAGE_REAL), for the keyLoop's account of what client/Move() spent before and after it (move_cost_outside()).
GLOBAL_VAR_INIT(move_cost_began_at, 0) //: num|null
GLOBAL_VAR_INIT(move_cost_ended_at, 0) //: num|null
/// Client moves whose work outside the step itself took MOVE_COST_SLOW_MS or more.
GLOBAL_VAR_INIT(move_cost_outside_slow, 0) //: num|null

/// The dearest single listener of the step being measured (ms, and what it was: "<kind> <notice> -> <handler> on <listener type>"), and the dearest of any step.
GLOBAL_VAR_INIT(move_cost_listener_ms, 0) //: num|null
GLOBAL_VAR_INIT(move_cost_listener_what, "") //: text|null
GLOBAL_VAR_INIT(move_cost_listener_worst_ms, 0) //: num|null
GLOBAL_VAR_INIT(move_cost_listener_worst_what, "") //: text|null
/// Listeners timed (a counter, for tests: it rises only while a step is being measured).
GLOBAL_VAR_INIT(move_cost_listeners_timed, 0) //: num|null

/// One listener of the step being measured finished: `started` is its MOVE_COST_BEGIN. The dearest of the step is kept for the SLOW line, which names it.
/proc/move_cost_listener(started as num, kind as text, notice_type /*: path|text */, handler /*: /datum/hook|/proc|text */, datum/listener) as null
	if(!started)
		return
	var/spent = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	GLOB.move_cost_listeners_timed++
	if(spent <= GLOB.move_cost_listener_ms)
		return
	GLOB.move_cost_listener_ms = spent
	var/named = handler
	if(istype(handler, /datum/hook))
		named = move_cost_hook_name(handler)
	GLOB.move_cost_listener_what = "[kind] [notice_type] -> [named] on [listener?.type]"

/// A hook named for the SLOW line: its capability key (an id), where it was declared and the handler procs of its parts. Built only for the dearest listener of a step.
/proc/move_cost_hook_name(datum/hook/H) as text
	var/list/handlers /*: list(text) */ = list()
	for(var/datum/entry/part as anything in H.entry?.children)
		if(part.kind == ENTRY_THEN)
			handlers += "[part.args["handler"]]"
	return "[H.cap_key || "entry"] ([H.origin || "no origin"]; [length(handlers) ? jointext(handlers, ", ") : "no handler"])"

/// A client's step begins: clears the parts and starts the clock. Returns the tick usage the step started at, for move_cost_end().
/proc/move_cost_begin() as num
	for(var/part in 1 to MOVE_COST_PART_COUNT)
		GLOB.move_cost_parts[part] = 0
	GLOB.move_cost_on = TRUE
	GLOB.move_cost_listener_ms = 0
	GLOB.move_cost_listener_what = ""
	GLOB.move_cost_began_at = TICK_USAGE_REAL
	GLOB.move_cost_ended_at = 0
	return GLOB.move_cost_began_at

/// A held key's turn (keyLoop(), which began at `entered`, a TICK_USAGE_REAL, and calls client/Move()) is over: when client/Move() spent MOVE_COST_SLOW_MS or more outside the
/// step it measures, before it (the checks, the move delay) or after it (the grabs, the cooldown), the line says which. The ledger charged that time to the input system's own
/// row, which showed 6-8 ms per player step the MOVE_COST line did not.
/proc/move_cost_outside(entered as num, mover /*: /atom/movable */) as null
	var/ended = TICK_USAGE_REAL
	var/began_at = GLOB.move_cost_began_at
	var/ended_at = GLOB.move_cost_ended_at
	GLOB.move_cost_began_at = 0
	GLOB.move_cost_ended_at = 0
	if(!began_at || !ended_at)
		return // no step was measured in this turn (nothing to move, or Move() refused before the step)
	var/before_ms = TICK_DELTA_TO_MS(began_at - entered)
	var/after_ms = TICK_DELTA_TO_MS(ended - ended_at)
	if(before_ms + after_ms < MOVE_COST_SLOW_MS)
		return
	GLOB.move_cost_outside_slow++
	move_cost_log(mover, "MOVE_COST: OUTSIDE the step for [mover]: client Move() spent [round(before_ms, 0.01)] ms before it (the checks, the move delay) and [round(after_ms, 0.01)] ms after it (grabs, cooldown); [GLOB.move_cost_outside_slow] such move(s) so far, tick usage now [round(TICK_USAGE_REAL, 1)]%")

/// The step ends (`started` from move_cost_begin()): it is counted, and traced when sampled or slow. `mover` is the mob, `from`/`to` where it was and is.
/// `marks_before` and `chunks_before` are refresh_marks_raised and gaze_chunks_entered at the start, `light_queue_before` the lights waiting.
/proc/move_cost_end(started as num, mob/mover, turf/from, marks_before as num, chunks_before as num, light_queue_before as num) as null
	GLOB.move_cost_on = FALSE
	GLOB.move_cost_ended_at = TICK_USAGE_REAL // before the trace lines below are made: they are not part of the step
	var/total_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	GLOB.move_cost_steps++
	GLOB.move_cost_total_ms += total_ms
	if(total_ms > GLOB.move_cost_worst_ms)
		GLOB.move_cost_worst_ms = total_ms
	if(GLOB.move_cost_listener_ms > GLOB.move_cost_listener_worst_ms)
		GLOB.move_cost_listener_worst_ms = GLOB.move_cost_listener_ms
		GLOB.move_cost_listener_worst_what = GLOB.move_cost_listener_what
	var/slow = total_ms >= MOVE_COST_SLOW_MS
	var/sampled = !(GLOB.move_cost_steps % MOVE_COST_SAMPLE_EVERY)
	if(!slow && !sampled)
		return
	if(slow)
		GLOB.move_cost_slow++
	else
		GLOB.move_cost_sampled++
	var/list/parts /*: list(num) */ = GLOB.move_cost_parts
	var/moved_ms = TICK_DELTA_TO_MS(parts[MOVE_COST_MOVED])
	var/inside_ms = 0
	for(var/part in MOVE_COST_LIGHTS to MOVE_COST_INSIDE_LAST)
		inside_ms += parts[part]
	inside_ms = TICK_DELTA_TO_MS(inside_ms)
	move_cost_log(mover, "MOVE_COST: [slow ? "SLOW " : ""]step [mover] [from ? "[from.x],[from.y],[from.z]" : "null"] -> [mover?.loc ? "[mover.x],[mover.y],[mover.z]" : "null"] took [round(total_ms, 0.01)] ms: move handlers [round(TICK_DELTA_TO_MS(parts[MOVE_COST_MOVE]), 0.01)] (pre_move, Exit/Enter/Crossed), Moved chain [round(moved_ms, 0.01)] (lights [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIGHTS]), 0.01)], proximity [round(TICK_DELTA_TO_MS(parts[MOVE_COST_PROXIMITY]), 0.01)], lifeform [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIFEFORM]), 0.01)], mob publish [round(TICK_DELTA_TO_MS(parts[MOVE_COST_MOB_PUBLISH]), 0.01)], eye/interest [round(TICK_DELTA_TO_MS(parts[MOVE_COST_EYE]), 0.01)] (proximity cell [round(TICK_DELTA_TO_MS(parts[MOVE_COST_EYE_CELL]), 0.01)], gaze hold [round(TICK_DELTA_TO_MS(parts[MOVE_COST_EYE_GAZE]), 0.01)], lighting screen [round(TICK_DELTA_TO_MS(parts[MOVE_COST_EYE_GLOW]), 0.01)]), notices [round(TICK_DELTA_TO_MS(parts[MOVE_COST_NOTICES]), 0.01)], loc readers [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LOC_READS]), 0.01)], loc draw [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LOC_DRAW]), 0.01)], hops [round(TICK_DELTA_TO_MS(parts[MOVE_COST_HOPS]), 0.01)], heat [round(TICK_DELTA_TO_MS(parts[MOVE_COST_HEAT]), 0.01)], interest anchors [round(TICK_DELTA_TO_MS(parts[MOVE_COST_INTEREST]), 0.01)], living tail [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIVING]), 0.01)] (loc publish [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIVING_PUBLISH]), 0.01)], air watch [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIVING_AIR]), 0.01)], footstep [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIVING_FOOT]), 0.01)], pulled [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIVING_PULL]), 0.01)], after [round(TICK_DELTA_TO_MS(parts[MOVE_COST_LIVING_AFTER]), 0.01)]), carbon/human tail [round(TICK_DELTA_TO_MS(parts[MOVE_COST_BODY]), 0.01)] (nutrition [round(TICK_DELTA_TO_MS(parts[MOVE_COST_BODY_NUTRITION]), 0.01)]), follow/cult [round(TICK_DELTA_TO_MS(parts[MOVE_COST_FOLLOW]), 0.01)], still unmarked [round(max(0, moved_ms - inside_ms), 0.01)]), rest of client Move [round(max(0, total_ms - moved_ms - TICK_DELTA_TO_MS(parts[MOVE_COST_MOVE])), 0.01)]; marks raised [GLOB.refresh_marks_raised - marks_before], chunks scanned [GLOB.gaze_chunks_entered - chunks_before], lights queued [SSlighting.pending_source_count() - light_queue_before], tick usage now [round(TICK_USAGE_REAL, 1)]%; slowest listener [GLOB.move_cost_listener_ms ? "[GLOB.move_cost_listener_what] [round(GLOB.move_cost_listener_ms, 0.01)] ms" : "none"]; steps [GLOB.move_cost_steps], mean [round(GLOB.move_cost_total_ms / GLOB.move_cost_steps, 0.01)] ms, worst [round(GLOB.move_cost_worst_ms, 0.01)] ms")

/// Trace lines waiting to be written, and whether a flush is armed (and since when, real ds: a flush armed on a mob that was deleted is armed again).
GLOBAL_LIST_EMPTY(move_cost_lines) //: list(text)
GLOBAL_VAR_INIT(move_cost_flush_armed_at, 0) //: num|null

/// A trace line: kept and written with its neighbours MOVE_COST_FLUSH_EVERY later, by a timer. Writing it in the step cost every step the log file's price
/// (3-5 ms, and 885 ms once, when the disk stalled: SLOW_TICK 2026-11-13 23:06:24, a key_step that was one log write), and a slow step is most steps.
/proc/move_cost_log(mob/mover, line as text) as null
	if(length(GLOB.move_cost_lines) < MOVE_COST_LINES_MAX)
		LAZYADD(GLOB.move_cost_lines, line)
	else
		GLOB.move_cost_dropped++
	if(mover && (!GLOB.move_cost_flush_armed_at || REALTIMEOFDAY - GLOB.move_cost_flush_armed_at > 6 * MOVE_COST_FLUSH_EVERY))
		GLOB.move_cost_flush_armed_at = max(REALTIMEOFDAY, 1)
		after(mover, MOVE_COST_FLUSH_EVERY, TYPE_PROC_REF(/mob, move_cost_flush), key = "move_cost_flush")

GLOBAL_VAR_INIT(move_cost_dropped, 0) //: num|null

/// The waiting trace lines, written as one.
/mob/proc/move_cost_flush() as null
	GLOB.move_cost_flush_armed_at = 0
	if(!length(GLOB.move_cost_lines))
		return
	var/text = jointext(GLOB.move_cost_lines, "\n")
	GLOB.move_cost_lines = list()
	if(GLOB.move_cost_dropped)
		text += "\nMOVE_COST: [GLOB.move_cost_dropped] line(s) dropped since the last flush (more than [MOVE_COST_LINES_MAX] waiting)"
		GLOB.move_cost_dropped = 0
	log_world(text)

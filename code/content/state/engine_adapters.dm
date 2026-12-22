// Actual downstream implementations of engine transport interfaces.

/// Ms the presentation lane spent in its background audit (the look-drift sweep and the staleness check, which only debug and test builds
/// compile) since the world began: the share of appearance_drain a production build does not have (a level's teardown logs it).
GLOBAL_VAR_INIT(presentation_audit_ms, 0) //: num
/// The world param `presentation-audit=off` (a test-build measurement run, data/region-evidence/run.sh): the presentation lane skips that audit, so a
/// run measures what a production build would (the strict test-end sweeps still run). Read once, when the globals are made, so no test sees it change.
GLOBAL_VAR_INIT(presentation_audit_off, presentation_audit_param()) //: num

/// Whether this world was started with `presentation-audit=off`; says so in the world log when it was.
/proc/presentation_audit_param()
	if(world.params?["presentation-audit"] != "off")
		return FALSE
	world.log << "presentation lane: the look-drift and staleness audit is off for this run (presentation-audit=off)"
	return TRUE

/// The presentation lane's draw pass: the refresh engine's queue, the filed draws nearest a viewer first (code/engine/change/draw_queue.dm), then the sweep
/// (code/engine/change/refresh.dm).
/datum/time_scheduler/drain_presentation()
	if(!refresh_drain(src))
		return FALSE
	if(!draw_drain(src))
		return FALSE
	if(GLOB.boot_drain_boost)
		boot_drain_boost_end()
	if(over_tick_limit()) // the sweep and the staleness check are background work: they wait for a tick with room
		return TRUE
	if(GLOB.presentation_audit_off)
		return TRUE
	// Background work in a tick with room: each part stops at the lane's share of the tick and resumes at the next drain, so the audit takes the room
	// it was given, not the rest of the tick (on the full map it took three quarters of every tick and starved the lane jobs, a level's teardown).
	var/audit_started = TICK_USAGE_REAL
	refresh_sweep_step(sched = src)
	if(!over_tick_limit())
		staleness_drain_step(src)
	GLOB.presentation_audit_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - audit_started)
	return TRUE

/// The boot's first draws are left to the presentation lane (boot_drain_deferred()): it takes most of each tick until both queues are empty.
/datum/time_scheduler/presentation_boosted()
	return GLOB.boot_drain_boost

/datum/native_watch/bind_native()
	return SSvg.bind_datum(src)

/datum/native_watch/unbind_native(handle as num)
	SSvg.unbind_datum(src, handle)

/datum/native_watch_provider/lookup(handle as num)
	return SSvg.entity_lookup(handle)

/atom/movable/place_starting_occupant(atom/holder)
	return forceMove(holder)

/datum/transfer_feedback_provider/send(mob/actor, datum/holder, datum/item, reason as text, raw = FALSE as num)
	if(raw)
		refuse(actor, reason)
	else if(ispath(reason, /datum/msg))
		act_message_t(actor, holder, reason, isitem(item) ? item : null)
	else if(istext(reason))
		refuse(actor, "[capitalize(reason)].")

/// The admin verb "List Activations": every activation on an entity with its source, scope and contributions.
ADMIN_VERB_AND_CONTEXT_MENU(e1_list_activations, R_DEBUG, "List Activations", "Every activation on a thing, with its source, scope and contributions.", ADMIN_CATEGORY_DEBUG, atom/target in world)
	to_chat(user, "<b>Activations of [target] ([target.type])</b><br>[replacetext(explain_activations(target) || "none", "\n", "<br>")]")

/mob/living/timer_clock()
	return CLOCK_BIO

/// A driver-built href that no native topic op answered goes to the downstream topic table.
/datum/input_adapter/compatibility_topic(datum/holder, mob/actor, list/href_list /*: list(text = text) */)
	return topic_dispatch(holder, actor, href_list)

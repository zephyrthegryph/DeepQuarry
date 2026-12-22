// Body effects: everything that used to be a /datum/modifier (MED-5).
//
// A body effect is a named, usually temporary, condition on a mob: a factor table for a while
// (entangled, grievous wounds, numbness, cloning sickness, ...), a persistent trait
// (colourblindness, tall), or something that does work every few seconds while it lasts
// (shields, auras, berserk, the technomancer's mends, horror symptoms). There is no datum per
// application:
//
//   - The effect's DEFINITION is a flyweight /datum/body_effect subtype (one shared instance
//     per type, body_effect_def()), declaring `factors`, texts, a stacking rule and hooks.
//     Definitions are shared: they never hold per-mob state.
//   - An APPLICATION is one keyed hold on STAT_BODY_EFFECT_COUNTS on the mob, keyed by the
//     definition's type, held by the mob itself; its value is the number of stacks.
//   - A timed application expires through after() on the mob's timer clock. For a living
//     mob that is CLOCK_BIO, so stasis slows or stops the countdown and suspension pauses it
//     (an entangled patient in a stasis bag is still entangled when they come out). A
//     definition with `world_clock` counts real time instead (the global world owner).
//   - Per-tick work is an behaviour on the mob: a definition with `tick_interval` gets
//     on_tick(L) on an after() cadence (same clock as its expiry) while it is on.
//   - Per-application state (the origin, a synced item, a counter) lives on the mob, keyed by
//     the definition's type: body_effect_origin(), body_effect_state()/set_body_effect_state().
//     It is dropped when the last stack ends.
//
// The application's own record (the /datum/body_effect_origin the mob owns under the type) holds the effect's factor table on the mob with a
// factors() entry, once per stack the count stat says: a change of the count or of the application's table moves the mob's stats before the writer's next line.
//
// API (on /mob/living):
//   apply_body_effect(type, duration, origin, suppress)  timed when duration > 0, held otherwise
//   remove_body_effect(type, silent)           ends every stack of `type` (and subtypes)
//   has_body_effect(type)                      any stack of `type` or a subtype
//   body_effect_stacks(type)                   stacks of exactly `type`
//   body_effect_remaining(type)                deciseconds until the last stack ends
//   body_effect_origin(type)                   whoever applied it (resolved), or null
//   body_effect_state(type) / set_body_effect_state(type, value)
//   clear_body_effects(silent)                 ends everything (rejuvenate, Destroy)

/datum/body_effect
	abstract_type = /datum/body_effect
	var/name as text|null
	var/desc as text|null
	/// Body factors applied (per stack) while the effect is on.
	var/alist/factors //: alist(num = num)
	var/on_created_text as text|null
	var/on_expired_text as text|null
	/// MESSAGE_TYPE_* the chat panel files on_created_text and on_expired_text under; null lets the panel sort them by span class.
	var/message_type as text|null
	/// Hidden from OOC listings.
	var/hidden = FALSE as num
	/// MODIFIER_STACK_EXTEND (reapplying refreshes to the longer duration), MODIFIER_STACK_FORBID
	/// (reapplying does nothing) or MODIFIER_STACK_ALLOWED (each application is a stack with its
	/// own timer).
	var/stacks = MODIFIER_STACK_EXTEND as num
	/// Overlay icon_state (icons/mob/modifier_effects.dmi) drawn on the mob while the effect is on.
	var/mob_overlay_state as text|null
	var/effect_color //: text|null
	/// Use icons/mob/modifier_effects_vr.dmi for the overlay.
	var/icon_override = FALSE as num
	/// A persistent trait of the character: recorded on the identity, so it follows cloning.
	var/genetic = FALSE as num
	/// The client sees the world tinted this colour (or colour matrix) while the effect is on.
	var/client_color //: num|text|list(num)|null
	/// Wire colour replacement list while the effect is on (colourblindness).
	var/list/wire_colors_replace //: list(text = text)
	/// A filter added to the mob while the effect is on (a filter parameter list).
	var/list/filter_parameters //: list(text|path = num|text)
	var/filter_priority = 1 as num
	/// Deciseconds. When set, on_tick(L) runs this often (on the effect's clock) while it is on.
	var/tick_interval = 0 as num
	/// Count duration and ticks in real time rather than the mob's (bio) clock. For effects
	/// that must keep running while the body is in stasis (stasis itself).
	var/world_clock = FALSE as num
	/// Ends (silently) when the mob dies. Checked on each tick and on death.
	var/end_on_death = FALSE as num
	/// An aura: ends when its origin is gone or further than this many tiles away. Checked
	/// every tick; set tick_interval with it.
	var/aura_max_distance = 0 as num

/// Called once when the first stack takes hold. Definitions are shared: keep no state here.
/datum/body_effect/proc/on_start(mob/living/L) as null
	return

/// Called once when the last stack ends. `expired` is TRUE when it ran out (not removed or cured).
/datum/body_effect/proc/on_end(mob/living/L, expired as num) as null
	return

/// Called every tick_interval while the effect is on, before on_tick(): the place to end the
/// effect when its conditions are gone (the item was taken off, the mob left the area).
/datum/body_effect/proc/on_check(mob/living/L) as null
	return

/// Called every tick_interval while the effect is on (after on_check(), if it is still on).
/datum/body_effect/proc/on_tick(mob/living/L) as null
	return

/// Override for special admission rules (robots excluded, ...). `suppress_output`: the caller
/// reapplies it repeatedly (a reagent), so failure messages would spam.
/datum/body_effect/proc/can_apply(mob/living/L, suppress_output = FALSE as num) as num
	return TRUE

/// The overlay colour on `L` (effect_color unless the application sets its own).
/datum/body_effect/proc/overlay_color(mob/living/L) as text
	return effect_color

/// Behaviour grants for the combat AI while the effect is on (a static list), or null.
/datum/body_effect/proc/get_granted_behaviors() as null
	return null

/datum/body_effect/proc/changes_icon_scale() as num
	return factors && (!isnull(factors[STAT_SCALE_MULT_X]) || !isnull(factors[STAT_SCALE_MULT_Y]))

/// The shared definition for `path`.
/proc/body_effect_def(path /*: path */) as /datum/body_effect
	READS_FROM()
	var/static/list/defs /*: list(path = /datum/body_effect) */ = list()
	var/datum/body_effect/def = defs[path]
	if(!def)
		if(!ispath(path, /datum/body_effect) || path == /datum/body_effect)
			CRASH("body_effect_def: [path] is not a body effect")
		def = new path
		defs[path] = def
	return def

/mob/living
	/// Next timed-stack serial (names only, never a timer id).
	/// Body effect type -> an owned /datum/body_effect_origin naming whoever applied it. Lazy.
	var/list/body_effect_origins //: list(text = /datum/body_effect_origin)

// Body effect type -> per-application state (anything the definition keeps): lazy state field body_effect_data (a list).

/// type -> stacks for every body effect on the mob (read only; empty list when none).
/mob/living/proc/body_effects() as /list /*returns: list(text = num)*/
	var/static/list/none = list()
	return stat_value(src, STAT_BODY_EFFECT_COUNTS) || none

/mob/living/proc/body_effect_stacks(path /*: path */) as num
	var/list/active = body_effects()
	return active[path] || 0

/mob/living/proc/has_body_effect(path /*: path */) as num
	for(var/key in body_effects())
		if(ispath(key, path))
			return TRUE
	return FALSE

/// The first active body effect type that is `path` or a subtype of it, or null.
/mob/living/proc/body_effect_of_type(path /*: path */) /*returns: path*/
	for(var/key in body_effects())
		if(ispath(key, path))
			return key
	return null

/// Whoever applied body effect `path` (the mob itself when nobody else did), or null when it
/// is gone or the effect is not on.
/mob/living/proc/body_effect_origin(path /*: path */) as /atom
	var/datum/body_effect_origin/O = body_effect_origins?[path]
	return O?.origin

/// Records whoever applied body effect `path`: an owned record holding a relation view, so the
/// origin reads null once it is deleted.
/mob/living/proc/set_body_effect_origin(path /*: path */, atom/origin) as null
	if(isnull(origin))
		if(body_effect_origins && (path in body_effect_origins))
			rel_add(src, nameof(body_effect_origins), null, path)
			if(!length(body_effect_origins))
				rel_clear(src, nameof(body_effect_origins))
		return
	var/datum/body_effect_origin/O = new
	O.set_path(path)
	rel_set(O, nameof(O.origin), origin)
	rel_set(O, nameof(O.holder), src)
	rel_add(src, nameof(body_effect_origins), O, path)

/mob/living/proc/body_effect_state(path /*: path */) /*returns: json|/datum|/mutable_appearance*/
	var/list/state /*: list(path = json|/datum|/mutable_appearance) */ = STATE_GET(src, body_effect, body_effect_data)
	return state?[path]

/mob/living/proc/set_body_effect_state(path /*: path */, value /*: json|/datum|/mutable_appearance */) as null
	var/list/state /*: list(path = json|/datum|/mutable_appearance) */ = STATE_GET(src, body_effect, body_effect_data)
	if(isnull(value))
		if(state)
			state -= path
			STATE_SET(src, body_effect, body_effect_data, length(state) ? state : null)
		return
	LAZYSET(state, path, value)
	STATE_SET(src, body_effect, body_effect_data, state)

/// Replaces the factor table of the running application of `path` (charge- or strength-dependent
/// effects). Pass a static alist; null means no factors. Swapping between static tables keeps
/// the recompute cheap: nothing changes when the same table is set again.
/mob/living/proc/set_body_effect_factors(path /*: path */, alist/new_factors) as null
	var/datum/body_effect_origin/application = body_effect_origins?[path]
	if(!application || !body_effect_stacks(path))
		return
	application.set_table_override(isnull(new_factors) ? alist() : new_factors)

/// Goes back to the definition's `factors` for `path`.
/mob/living/proc/reset_body_effect_factors(path /*: path */) as null
	var/datum/body_effect_origin/application = body_effect_origins?[path]
	application?.set_table_override(null)

/// The timer slot for body effect timer `name` ("[path]#[serial]" or "[path]#tick"): on the mob,
/// or, for a world-clock effect, on the global owner under a name that includes the mob.
/mob/living/proc/body_effect_slot(datum/body_effect/def, name as text) as text
	return def.world_clock ? "body_effect:[handle_text(handle_of(src))]:[name]" : "body_effect:[name]"

/// Schedules body effect timer `name` for `path` on the definition's clock (replacing one of that
/// name). The slot owns the timer: firing, cancelling and deletion end it.
/// `path` and anything after it are handed to `proc_ref` when it fires.
/mob/living/proc/body_effect_after(datum/body_effect/def, name as text, delay as num, proc_ref as text, path /*: path */, ...) as num
	PROC_SLOT(proc_ref)
	var/list/arguments = args.Copy(5)
	if(def.world_clock)
		return !!rx_after(null, delay, GLOBAL_PROC_REF(body_effect_world_timer), body_effect_slot(def, name), CLOCK_OWN, list(src, proc_ref, arguments), FALSE)
	return !!rx_after(src, delay, proc_ref, body_effect_slot(def, name), CLOCK_OWN, arguments, FALSE)

/mob/living/proc/body_effect_cancel(datum/body_effect/def, name as text) as null
	cancel_after(def.world_clock ? null : src, body_effect_slot(def, name))

/mob/living/proc/body_effect_pending(datum/body_effect/def, name as text) as num
	return after_pending(def.world_clock ? null : src, body_effect_slot(def, name))

/mob/living/proc/body_effect_timer_left(datum/body_effect/def, name as text) as num
	return after_left(def.world_clock ? null : src, body_effect_slot(def, name)) || 0

/// A new timed stack of `path`: its name, scheduled to expire after `duration`.
/mob/living/proc/body_effect_new_stack(datum/body_effect/def, path /*: path */, duration as num) as text
	var/serial = STATE_GET(src, body_effect, body_effect_serial) + 1
	STATE_SET(src, body_effect, body_effect_serial, serial)
	var/name = "[path]#[serial]"
	body_effect_after(def, name, duration, PROC_REF(body_effect_expired), path, name)
	return name

/// A world-clock body effect timer firing (weak: dropped if the mob is gone).
/// A world-clock body effect timer: proc_ref is body_effect_after()'s proc-ref slot, carried in the timer row.
/proc/body_effect_world_timer(mob/living/L, proc_ref /*: /proc|text */, list/arguments) as null
	if(QDELETED(L))
		return
	PLANNED_CALL(L, proc_ref)(arglist(arguments))

/// The names of the timed stacks of body effect `path`, oldest first (null when none). Each names a `body_effect` timer slot (body_effect_after());
/// the slot owns the timer. The table is the lazy state field body_effect_timers: body effect type -> list of names.
/mob/living/proc/body_effect_stack_names(path /*: path */) as /list /*returns: list(text)*/
	var/list/timers /*: list(path = list(text)) */ = STATE_GET(src, body_effect, body_effect_timers)
	return timers?[path]

/// Replaces the timed-stack names of `path` (null or empty drops the entry; the slot clears when no entry is left).
/mob/living/proc/body_effect_stack_set(path /*: path */, list/names /*: list(text) */) as null
	var/list/table = STATE_GET(src, body_effect, body_effect_timers)
	if(!length(names))
		if(table)
			table -= path
			if(!length(table))
				STATE_SET(src, body_effect, body_effect_timers, null)
		return
	if(!table)
		table = list()
		STATE_SET(src, body_effect, body_effect_timers, table)
	table[path] = names

/// Adds one timed-stack name to `path`.
/mob/living/proc/body_effect_stack_add(path /*: path */, name as text) as null
	var/list/names = body_effect_stack_names(path)
	if(!names)
		names = list()
		body_effect_stack_set(path, list(name))
		return
	names += name

/// Deciseconds until the last timed stack of `path` ends; 0 when none.
/mob/living/proc/body_effect_remaining(path /*: path */) as num
	. = 0
	var/list/timers = body_effect_stack_names(path)
	if(!length(timers))
		return
	var/datum/body_effect/def = body_effect_def(path)
	for(var/name in timers)
		. = max(., body_effect_timer_left(def, name))

/// Applies body effect `path`. `duration` in deciseconds of the effect's clock; 0 or null holds
/// it until removed. `origin`: whoever caused it (defaults to the mob). Returns TRUE when it took
/// hold or was refreshed.
/mob/living/proc/apply_body_effect(path /*: path */, duration as num, atom/origin, suppress_output = FALSE as num) as num
	var/datum/body_effect/def = body_effect_def(path)
	if(QDELETED(src))
		return FALSE
	var/current = body_effect_stacks(path)
	var/list/timers = body_effect_stack_names(path)
	if(current)
		switch(def.stacks)
			if(MODIFIER_STACK_FORBID)
				return FALSE
			if(MODIFIER_STACK_EXTEND)
				if(!length(timers))
					return TRUE // held: nothing to extend
				if(!duration)
					// A held application replaces the countdown.
					for(var/name in timers)
						body_effect_cancel(def, name)
					body_effect_stack_set(path, null)
					return TRUE
				if(body_effect_remaining(path) >= duration)
					return TRUE
				for(var/name in timers)
					body_effect_cancel(def, name)
				body_effect_stack_set(path, list(body_effect_new_stack(def, path, duration)))
				return TRUE
	else
		// The origin is readable from can_apply() and on_start().
		set_body_effect_origin(path, origin || src)
		if(!def.can_apply(src, suppress_output) || QDELETED(src))
			if(!body_effect_stacks(path))
				set_body_effect_origin(path, null)
			return FALSE
	var/stacks = (def.stacks == MODIFIER_STACK_ALLOWED) ? current + 1 : 1
	hold(src, STAT_BODY_EFFECT_COUNTS, stacks, src, key = path)
	PUBLISH_CHANGE(src, MOB_KEY_CONDITIONS)
	if(duration)
		body_effect_stack_add(path, body_effect_new_stack(def, path, duration))
	if(!current)
		if(def.on_created_text)
			to_chat(src, def.on_created_text, type = def.message_type)
		if(def.genetic)
			record_genetic_effect(path, TRUE)
		if(def.changes_icon_scale())
			update_transform()
		if(def.client_color)
			update_client_color()
		if(LAZYLEN(def.filter_parameters))
			add_filter("body_effect:[path]", def.filter_priority, def.filter_parameters)
		if(def.tick_interval)
			body_effect_after(def, "[path]#tick", def.tick_interval, PROC_REF(body_effect_tick), path)
		def.on_start(src)
	return TRUE

/// One tick of body effect `path`.
/mob/living/proc/body_effect_tick(path /*: path */) as null
	if(!body_effect_stacks(path))
		return
	var/datum/body_effect/def = body_effect_def(path)
	if(def.end_on_death && stat == DEAD)
		end_body_effect(path, TRUE)
		return
	if(def.aura_max_distance)
		var/atom/A = body_effect_origin(path)
		if(!istype(A) || exterior_dist(src, A) > def.aura_max_distance)
			end_body_effect(path, FALSE)
			return
	def.on_check(src)
	if(QDELETED(src) || !body_effect_stacks(path))
		return
	def.on_tick(src)
	if(QDELETED(src) || !body_effect_stacks(path) || body_effect_pending(def, "[path]#tick"))
		return
	body_effect_after(def, "[path]#tick", def.tick_interval, PROC_REF(body_effect_tick), path)

/// The timed stack called `stack` of `path` ran out (the one whose timer fired, whatever order the stacks were added in). A stack that was already
/// removed or ended with the effect has no name left: a late timer for it does nothing. Stacks that hold until removed keep the effect on.
/mob/living/proc/body_effect_expired(path /*: path */, stack) as null
	var/list/timers = body_effect_stack_names(path)
	if(!(stack in timers))
		return
	timers -= stack
	if(!length(timers))
		body_effect_stack_set(path, null)
	var/current = body_effect_stacks(path)
	if(current > 1)
		hold(src, STAT_BODY_EFFECT_COUNTS, current - 1, src, key = path)
		return
	end_body_effect(path, FALSE, TRUE)

/// Ends every stack of `path` (and of its subtypes).
/mob/living/proc/remove_body_effect(path /*: path */, silent = FALSE as num) as num
	. = FALSE
	for(var/key in body_effects().Copy())
		if(ispath(key, path))
			end_body_effect(key, silent)
			. = TRUE

/// Ends one stack of `path` (or of the first subtype found); the effect ends with its last stack.
/mob/living/proc/remove_body_effect_stack(path /*: path */, silent = FALSE as num) as num
	var/key = body_effect_of_type(path)
	if(!key)
		return FALSE
	var/current = body_effect_stacks(key)
	if(current <= 1)
		end_body_effect(key, silent)
		return TRUE
	var/list/timers = body_effect_stack_names(key)
	if(length(timers))
		var/removed = timers[1]
		body_effect_cancel(body_effect_def(key), removed)
		timers -= removed
		if(!length(timers))
			body_effect_stack_set(key, null)
	hold(src, STAT_BODY_EFFECT_COUNTS, current - 1, src, key = key)
	return TRUE

/// `expired`: the last timed stack ran out (as opposed to removal or a cure).
/mob/living/proc/end_body_effect(path /*: path */, silent as num, expired = FALSE as num) as null
	var/datum/body_effect/def = body_effect_def(path)
	for(var/name in body_effect_stack_names(path))
		body_effect_cancel(def, name)
	body_effect_stack_set(path, null)
	body_effect_cancel(def, "[path]#tick")
	if(!release(src, STAT_BODY_EFFECT_COUNTS, src, path))
		return
	PUBLISH_CHANGE(src, MOB_KEY_CONDITIONS)
	if(def.on_expired_text && !silent)
		to_chat(src, def.on_expired_text, type = def.message_type)
	// A persistent trait leaves the character only when deliberately removed from a living
	// body, not when the body dies or is deleted.
	if(def.genetic && !QDELETED(src) && stat != DEAD)
		record_genetic_effect(path, FALSE)
	if(!QDELETED(src))
		def.on_end(src, expired)
	set_body_effect_origin(path, null)
	set_body_effect_state(path, null)
	if(QDELETED(src))
		return
	if(def.changes_icon_scale())
		update_transform()
	if(def.client_color)
		update_client_color()
	if(LAZYLEN(def.filter_parameters))
		remove_filter("body_effect:[path]")

/mob/living/proc/clear_body_effects(silent = FALSE as num) as null
	for(var/key in body_effects().Copy())
		end_body_effect(key, silent)
	STATE_SET(src, body_effect, body_effect_timers, null)

/// Ends the effects that don't outlast death (end_on_death). Called from death().
/mob/living/proc/end_body_effects_on_death() as null
	for(var/key in body_effects().Copy())
		var/datum/body_effect/def = body_effect_def(key)
		if(def.end_on_death)
			end_body_effect(key, TRUE)

/// The filter a body effect added to the mob (for animate()), or null.
/mob/living/proc/body_effect_filter(path /*: path */) /*returns: /filter|null*/
	return get_filter("body_effect:[path]")

/// OOC listing lines ("name: factor lines") for visible body effects.
/mob/living/proc/describe_body_effects() as /list /*returns: list(text)*/
	. = list()
	for(var/path in body_effects())
		var/datum/body_effect/def = body_effect_def(path)
		if(def.hidden)
			continue
		. += "[def.name || path]: [jointext(body_factor_describe(def.factors), ", ")]"

/// The wire colour replacement list of the first body effect that sets one, or null.
/mob/living/proc/body_effect_wire_colors() as /list /*returns: list(text = text)*/
	for(var/path in body_effects())
		var/datum/body_effect/def = body_effect_def(path)
		if(!isnull(def.wire_colors_replace))
			return def.wire_colors_replace
	return null

/// Client colours of every body effect that sets one (a list; a matrix is one entry).
/mob/living/proc/body_effect_client_colors() as /list /*returns: list(list(num)|null|num|text)*/
	. = list()
	for(var/path in body_effects())
		var/datum/body_effect/def = body_effect_def(path)
		if(!isnull(def.client_color))
			. += list(def.client_color)

/// Overlay images for every body effect with a mob_overlay_state (update_modifier_visuals()).
/mob/living/proc/body_effect_overlays(reset_color = FALSE as num) as /list /*returns: list(/image)*/
	. = null
	for(var/path in body_effects())
		var/datum/body_effect/def = body_effect_def(path)
		if(!def.mob_overlay_state)
			continue
		var/image/I = image(icon = def.icon_override ? 'icons/mob/modifier_effects_vr.dmi' : 'icons/mob/modifier_effects.dmi', icon_state = def.mob_overlay_state)
		I.color = def.overlay_color(src)
		if(reset_color)
			I.appearance_flags = RESET_COLOR
		LAZYADD(., I)

/// One application of a body effect to a mob: who applied it, and the factor table it holds on the mob. Owned by the mob's body_effect_origins, keyed by type.
/datum/body_effect_origin
	/// A relation view: null once the origin is deleted.
	var/atom/origin
	/// The effect type this application is of.
	var/path //: path|null
	/// The mob it is on: a relation view the factors() entry contributes to.
	var/mob/living/holder
	/// The table the running application set (set_body_effect_factors()) in place of the definition's `factors`: an empty alist is "no factors", null is "the definition's".
	var/alist/table_override //: alist(num|text = num)

/// The application's table, once per stack the mob holds of it (STAT_BODY_EFFECT_COUNTS, read through the relation), held on the mob as rows of this record.
CAPABILITIES(/datum/body_effect_origin)
	ref_one(nameof(origin), /atom)
	ref_one(nameof(holder), /mob/living)
	factors(PROC_REF(effect_table), stacks = PROC_REF(effect_stacks), rel = nameof(holder), reads = list("holder.body_effect_counts"))

/datum/body_effect_origin/proc/effect_stacks(datum/act/eval/A) as num
	return holder ? holder.body_effect_stacks(path) : 0

/datum/body_effect_origin/proc/effect_table(datum/act/eval/A) as /list /*returns: alist(num|text = num)*/
	if(!path)
		return null
	return isnull(table_override) ? body_effect_def(path).factors : table_override

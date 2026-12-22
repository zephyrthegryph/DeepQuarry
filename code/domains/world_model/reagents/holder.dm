/datum/reagents
	/// Empty holders share GLOB.reagents_empty_list here and in reagent_by_id; own_reagent_lists() before writing.
	/// Owned per-holder reagent instances (untyped: the lint reads a registry-typed list as SHARED;
	/// these instances are private copies, not the registered definitions).
	var/list/reagent_list //: list(/datum/reagent)
	/// Associative lookup: reagent id → /datum/reagent datum. Kept in sync with reagent_list.
	/// Provides O(1) access for has_reagent, get_reagent_amount, get_reagent, get_data, add_reagent (existing check), del_reagent, remove_reagent.
	var/tmp/list/datum/reagent/reagent_by_id //: list(text = /datum/reagent)
	/// How much it holds; written only by update_total(). Tracked: a look that shows a fill level watches the holder (look.watch(reagents)).
	var/total_volume = 0 as num
	/// The colour of the mix (get_color()), kept by update_total() for an object's holder: the colour a fill level is drawn in. A mob's holder
	/// changes with every metabolism tick and draws nothing from it, so it keeps the default.
	var/tint = "#ffffffff" as text
	/// The id of the reagent there is most of (get_master_reagent_id()), kept by update_total() for an object's holder, as `tint` is: what names and
	/// dresses a glass of it.
	var/master_id as text|null
	var/maximum_volume = 100 as num //: num
	var/tmp/atom/my_atom = null
	/// The temperature (K) the contents of a holder with no object of its own carry (the basin a filter catches a pour in): the temperature of what was poured into it.
	var/tmp/carried_temperature //: num
	/// Nesting depth of begin_batch()/end_batch(). While positive, removals
	/// defer their reaction check and change notification to end_batch().
	var/tmp/batch_depth = 0 as num
	/// A removal happened inside the current batch.
	var/tmp/batch_changed = FALSE as num


CAPABILITIES(/datum/reagents)
	owns_many(nameof(reagent_list), on_lost = PROC_REF(reagent_lost))
	ref_one(nameof(my_atom))


/datum/reagents/New(max = 100 as num, atom/A = null)
	..()
	reagent_list = GLOB.reagents_empty_list // ALLOW(ownership): the shared empty sentinel, never written (own_reagent_lists() first)
	reagent_by_id = reagent_list
	maximum_volume = max
	rel_set(src, nameof(my_atom), A)

// The id index is a plain lookup over the reagents reagent_list owns (never owned itself:
// a reagent has one owner). Its members die through reagent_list; del_reagent() keeps it in sync.

// The id index points at every reagent reagent_list owns, and each reagent's `holder` points
// back here: left set after owns_many deletes the members, the deleted holder and its deleted
// reagents keep each other alive (every reagent of a spent holder hard-deleted; REF SEARCH found
// them only in reagent_by_id). Point it at the shared empty sentinel so late lookups still work.
/datum/reagents/on_destroy(force as num)
	set_reagent_by_id(GLOB.reagents_empty_list)
	..()

/// owns_many(on_lost =): a reagent left reagent_list by a route other than del_reagent() (deleted
/// on its own): the id index lets go of it too, or the live holder keeps the deleted reagent forever.
/datum/reagents/proc/reagent_lost(datum/reagent/R) as null
	if(!R || reagent_by_id?[R.id] != R)
		return
	for(var/datum/reagent/other as anything in reagent_list)
		if(other != R && other.id == R.id)
			set_reagent_by_id_at(R.id, other)
			return
	remove_reagent_by_id(R.id)

/* Internal procs */

/datum/reagents/proc/get_free_space() as num // Returns free space.
	return maximum_volume - total_volume

/datum/reagents/proc/get_master_reagent() as /datum/reagent // Returns reference to the reagent with the biggest volume.
	var/the_reagent = null
	var/the_volume = 0

	for(var/datum/reagent/A in reagent_list)
		if(A.volume > the_volume)
			the_volume = A.volume
			the_reagent = A

	return the_reagent

/datum/reagents/proc/get_master_reagent_name() as text // Returns the name of the reagent with the biggest volume.
	var/the_name = null
	var/the_volume = 0
	for(var/datum/reagent/A in reagent_list)
		if(A.volume > the_volume)
			the_volume = A.volume
			the_name = A.name

	return the_name

/datum/reagents/proc/get_master_reagent_id() as text // Returns the id of the reagent with the biggest volume.
	var/the_id = null
	var/the_volume = 0
	for(var/datum/reagent/A in reagent_list)
		if(A.volume > the_volume)
			the_volume = A.volume
			the_id = A.id

	return the_id

/datum/reagents/proc/update_total() as null // Updates volume.
	var/total = 0
	var/list/depleted /*: list(/datum/reagent) */
	for(var/datum/reagent/R in reagent_list)
		if(R.volume < MINIMUM_CHEMICAL_VOLUME)
			LAZYADD(depleted, R)
		else
			total += R.volume
	// Deleted after the walk: del_reagent() runs update_total() itself, and that pass takes every other depleted reagent out too.
	for(var/datum/reagent/R as anything in depleted)
		if(QDELETED(R) || R.holder != src)
			continue
		if(isliving(my_atom))
			R.on_mob_end_metabolize(my_atom, src)
		del_reagent(R.id)
	set_total_volume(total)
	if(!ismob(my_atom))
		set_tint(get_color())
		set_master_id(get_master_reagent_id())
	// The holder's heat capacity changed with its contents (H3).
	if(!isnull(my_atom?.heat_body) && !ismob(my_atom))
		my_atom.heat_capacity_changed()
		if(istype(my_atom, /obj/item/reagent_containers))
			var/obj/item/reagent_containers/C = my_atom
			C.watch_reaction_bands() // the contents changed: so did the temperatures that matter to them
	return

/// update_total() for a holder that held nothing before `R` (one reagent, at or above the minimum volume) went in: the total, colour and master are
/// that reagent's, so nothing is walked or summed. The same writes update_total() makes.
/datum/reagents/proc/settle_first_reagent(datum/reagent/R) as null
	set_total_volume(R.volume)
	if(!ismob(my_atom))
		set_tint(R.color)
		set_master_id(R.id)
	if(!isnull(my_atom?.heat_body) && !ismob(my_atom))
		my_atom.heat_capacity_changed()


/// Heat capacity of the contents, J/K: each reagent's volume x specific heat.
/datum/reagents/proc/heat_capacity() as num
	. = 0
	for(var/datum/reagent/R as anything in reagent_list)
		. += R.volume * R.specific_heat

/// The contents' temperature: the holding atom's.
/datum/reagents/proc/get_temperature() as num
	return my_atom ? my_atom.get_temperature() : T20C

/// Returns TRUE if this holder type tracks and passes belly-reagent state when processing reactions.
/// Distilling holders override this to return FALSE.
/datum/reagents/proc/supports_belly_reagents() as num
	return TRUE

/// Called after handle_reactions() finishes processing, if reactions occurred.
/// Base implementation publishes /datum/notice/reagents_holder_reacted (when something listens).
/// Subtypes that do not want this notice (e.g. distilling) override to do nothing.
/datum/reagents/proc/on_reactions_handled(list/effect_reactions) as null
	if(!notice_wanted(src, /datum/notice/reagents_holder_reacted))
		return
	var/datum/notice/reagents_holder_reacted/N = notice_take(/datum/notice/reagents_holder_reacted)
	N.rules = effect_reactions
	notice_publish(src, N)

/// Settles the holder's reagents: every transformation of its regime that holds goes until none does (code/library/transformations/transformation_settle.dm).
/// Returns how many transformations fired.
/datum/reagents/proc/handle_reactions() as num
	if(QDELETED(my_atom))
		return FALSE
	if(my_atom.flags & NOREACT)
		return FALSE
	if(reagent_by_id[REAGENT_ID_ICE] || reagent_by_id[REAGENT_ID_WATER])
		phase_step() // ice that is warm melts and water that is cold freezes before anything else reacts (code/domains/world_model/reagents/freezing.dm)
	var/list/effect_reactions /*: list(/datum/xform) */ = xform_settle_reagents(src)
	update_total()
	on_reactions_handled(effect_reactions)
	return effect_reactions.len

/* Holder-to-chemical */

/// Adds `amount` units of `id`.
/datum/reagents/proc/add_reagent(id as text, amount as num, data = null, safety = 0 as num, was_from_belly as num, can_dialysis = TRUE as num) as num
#ifdef UNIT_TESTS
	if(GLOB.reagent_fill_counts)
		GLOB.reagent_fill_counts[src]++
#endif
	if(!isnum(amount) || amount <= 0)
		return 0

	if(length(reagent_list)) // an empty holder has nothing to settle: its total, tint and master are already those of nothing (a container filled at construction starts empty)
		update_total()
	amount = min(amount, get_free_space()) // negative while the holder is over capacity (its maximum was lowered under its contents)
	if(amount <= 0)
		return 0

	// O(1) lookup: check if this reagent already exists in the holder
	var/datum/reagent/current = reagent_by_id[id]
	if(current)
		if(current.id == REAGENT_ID_BLOOD)
			// Blood from a different species is incompatible — do not merge, fall through
			if(LAZYLEN(data) && !isnull(data["species"]) && !isnull(current.data["species"]) && data["species"] != current.data["species"])
				current = null // treat as absent so a new entry is added below

	if(current)
		if(was_from_belly)
			current.from_belly = was_from_belly
		if(!can_dialysis)
			current.dialysis_returnable = FALSE // a stack stays non-returnable once any of it went in that way; a returnable top-up does not undo that
		current.set_volume(current.volume + amount)
		if(!isnull(data)) // For all we know, it could be zero or empty string and meaningful
			current.mix_data(data, amount)
		update_total()
		if(!safety)
			handle_reactions()
		if(my_atom)
			my_atom.on_reagent_change()
		return 1

	var/datum/reagent/D = SSchemistry.ready().chemical_reagents[id]
	if(D)
		BOOT_PHASE_BEGIN(bp_new)
		var/datum/reagent/R = new D.type()
		BOOT_PHASE_END(bp_new, "add_reagent: new reagent datum", my_atom)
		BOOT_PHASE_BEGIN(bp_link)
		var/was_empty = !length(reagent_list)
		own_reagent_lists()
		rel_add(src, nameof(reagent_list), R)
		// Only update reagent_by_id if no entry exists yet for this id.
		// Blood incompatibility may create multiple datums with the same id; the first one
		// keeps the O(1) slot and the extras remain accessible only via reagent_list iteration.
		if(!reagent_by_id[id])
			set_reagent_by_id_at(id, R)
		rel_set(R, nameof(R.holder), src)
		R.dialysis_returnable = can_dialysis
		R.set_volume(amount)
		R.initialize_data(data)
		SetViruses(R,data)
		if(was_from_belly)
			R.from_belly = was_from_belly
		BOOT_PHASE_END(bp_link, "add_reagent: link and fill the new reagent", my_atom)
		BOOT_PHASE_BEGIN(bp_total)
		if(was_empty && R.volume >= MINIMUM_CHEMICAL_VOLUME)
			settle_first_reagent(R) // the holder held nothing: its total is this one reagent's volume, no walk of the list
		else
			update_total()
		BOOT_PHASE_END(bp_total, "add_reagent: update_total", my_atom)
		BOOT_PHASE_BEGIN(bp_react)
		if(!safety)
			handle_reactions()
		BOOT_PHASE_END(bp_react, "add_reagent: handle_reactions", my_atom)
		BOOT_PHASE_BEGIN(bp_changed)
		if(my_atom)
			my_atom.on_reagent_change()
		BOOT_PHASE_END(bp_changed, "add_reagent: on_reagent_change", my_atom)
		return 1
	else
		stack_trace("[my_atom] attempted to add a reagent called '[id]' which doesn't exist.")
	return 0

/// Start a run of removals (metabolism) that should react and notify once.
/datum/reagents/proc/begin_batch() as null
	batch_depth++

/// Close a batch. The outermost close runs the deferred reaction check and
/// change notification once, if anything was removed. Reactions still run, so
/// depleting an inhibitor mid-batch is honoured.
/datum/reagents/proc/end_batch() as null
	if(--batch_depth > 0)
		return
	batch_depth = 0
	if(!batch_changed)
		return
	batch_changed = FALSE
	handle_reactions()
	if(my_atom)
		my_atom.on_reagent_change()

/datum/reagents/proc/remove_reagent(id /*: /datum/reagent|path|text */, amount as num, safety = 0 as num) as num
	if(!isnum(amount))
		return 0
	var/datum/reagent/current = reagent_by_id[id]
	if(current)
		current.set_volume(current.volume - amount) // It can go negative, but it doesn't matter
		update_total() // Because this proc will delete it then
		if(batch_depth)
			batch_changed = TRUE
			return 1
		if(!safety)
			handle_reactions()
		if(my_atom)
			my_atom.on_reagent_change()
		return 1
	return 0

/datum/reagents/proc/del_reagent(id as text) as num
	var/datum/reagent/current = reagent_by_id[id]
	if(current)
		rel_take(src, nameof(reagent_list), member = current) // qdel'd below, after the index is fixed up
		// If another datum with the same id remains (e.g. second blood species entry),
		// promote it into reagent_by_id so O(1) lookups still work for that id.
		var/datum/reagent/replacement = null
		for(var/datum/reagent/R as anything in reagent_list)
			if(R.id == id)
				replacement = R
				break
		if(replacement)
			set_reagent_by_id_at(id, replacement)
		else
			remove_reagent_by_id(id)
		if(!length(reagent_list))
			reagent_list = GLOB.reagents_empty_list // ALLOW(ownership): the shared empty sentinel, never written (own_reagent_lists() first)
			set_reagent_by_id(reagent_list)
		spent(current)
		update_total()
		if(my_atom)
			my_atom.on_reagent_change()
		return 0

/datum/reagents/proc/has_reagent(id as text, amount = 0 as num) as num
	// Walked over the owned reagents (a relation), not through the id index: a draw that shows what a container holds follows each volume.
	for(var/datum/reagent/current as anything in reagent_list)
		if(current.id == id)
			return current.volume >= amount ? 1 : 0
	return 0

/datum/reagents/proc/has_any_reagent(list/check_reagents /*: list(text = num) */) as num
	for(var/id in check_reagents)
		var/datum/reagent/current = reagent_by_id[id]
		if(current)
			return current.volume >= check_reagents[id] ? 1 : 0
	return 0

/datum/reagents/proc/has_all_reagents(list/check_reagents) as num
	//this only works if check_reagents has no duplicate entries... hopefully okay since it expects an associative list
	var/missing = length(check_reagents)
	for(var/id in check_reagents)
		var/datum/reagent/current = reagent_by_id[id]
		if(current && current.volume >= check_reagents[id])
			missing--
	return !missing

/datum/reagents/proc/clear_reagents() as null
	for(var/datum/reagent/current in reagent_list)
		del_reagent(current.id)
	return

/datum/reagents/proc/get_reagent_amount(id as text) as num
	for(var/datum/reagent/current as anything in reagent_list)
		if(current.id == id)
			return current.volume
	return 0

/datum/reagents/proc/get_data(id as text) /*returns: num|text|list(text = json|path|/datum|list(/datum))*/
	var/datum/reagent/current = reagent_by_id[id]
	if(current)
		return current.get_data()
	return 0

/datum/reagents/proc/get_reagents() /*returns: text|list(text)*/
	. = list()
	for(var/datum/reagent/current in reagent_list)
		. += "[current.id] ([current.volume])"
	return english_list(., "EMPTY", "", ", ", ", ")

/* Holder-to-holder and similar procs */

/datum/reagents/proc/remove_any(amount = 1 as num) as num // Removes up to [amount] of reagents from [src]. Returns actual amount removed.
	amount = min(amount, total_volume)

	if(!amount)
		return

	var/part = amount / total_volume

	for(var/datum/reagent/current in reagent_list)
		var/amount_to_remove = current.volume * part
		remove_reagent(current.id, amount_to_remove, 1)

	update_total()
	handle_reactions()
	return amount

/datum/reagents/proc/trans_to_holder(datum/reagents/target, amount = 1 as num, multiplier = 1 as num, copy = 0 as num, can_dialysis = TRUE as num) as num // Transfers [amount] reagents from [src] to [target], multiplying them by [multiplier]. Returns actual amount removed from [src] (not amount transferred to [target]).
	if(!target || !istype(target))
		return

	if(multiplier)
		amount = max(0, min(amount, total_volume, target.get_free_space() / multiplier))
	else
		amount = max(0, min(amount, total_volume))

	if(!amount)
		return

	// A funnel with a filter on the container being poured into: the liquid goes through the filter first.
	var/obj/item/chem_filter/gate = target.inflow_filter()
	if(gate)
		return trans_through_filter(target, gate, amount, multiplier, copy, can_dialysis)
	return transfer_contents(target, amount, multiplier, copy, can_dialysis)

/// The move of trans_to_holder() once the amount is settled and no filter is in the way: `amount` of everything, in proportion.
/datum/reagents/proc/transfer_contents(datum/reagents/target, amount as num, multiplier as num, copy as num, can_dialysis as num) as num
	var/part = amount / total_volume

	var/target_is_belly = isbelly(target.my_atom) // Sending reagents into bellies turns them into belly reagents
	var/source_temperature = content_temperature() // what is poured brings its temperature with it (receive_heat())
	var/target_temperature = target.content_temperature()
	var/carried_capacity = 0

	for(var/datum/reagent/current in reagent_list)
		var/amount_to_transfer = current.volume * part
		// A reagent that is not dialysis-returnable (it went into a patient by a drip, a dropper or a smoke) leaves a mob's holder for good when it is drawn out
		// into anything else: dialysis clears it, it is not poured back, so it is neither copied into the container nor kept in the source.
		if(current.dialysis_returnable || (!current.dialysis_returnable && ismob(target))) //Prevents duplication of reagents.
			target.add_reagent(current.id, amount_to_transfer * multiplier, current.get_data(), safety = 1, was_from_belly = (current.from_belly || target_is_belly), can_dialysis = can_dialysis) // We don't react until everything is in place
			carried_capacity += amount_to_transfer * multiplier * current.specific_heat
		if(!copy)
			remove_reagent(current.id, amount_to_transfer, 1)
	target.receive_heat(source_temperature, target_temperature, carried_capacity, my_atom)

	if(!copy)
		handle_reactions()
	target.handle_reactions()
	return amount

/// The temperature of the contents of this holder, K: its object's (a mob's blood and a turf have none that is theirs to mix), or what a holder with no object carries; null when neither.
/datum/reagents/proc/content_temperature() as num
	if(my_atom && !ismob(my_atom) && !isturf(my_atom))
		return my_atom.get_temperature()
	return carried_temperature

/// Reagents with `carried_capacity` J/K of heat capacity at `source_temperature` were just poured in, the holder having been at `own_temperature` before: it settles at the
/// heat-capacity-weighted mix of the two, by add_heat() on its object (the heat system moves it from there). A holder with no object of its own just carries the temperature on.
/// Nothing is mixed into a mob's blood, a belly or a turf, or when either temperature is unknown.
/datum/reagents/proc/receive_heat(source_temperature as num, own_temperature /*: num */, carried_capacity as num, atom/source) as null
	if(isnull(source_temperature) || !(carried_capacity > 0))
		return
	if(!my_atom)
		carried_temperature = source_temperature
		return
	if(isnull(own_temperature) || !isobj(my_atom) || isbelly(my_atom) || abs(source_temperature - own_temperature) < 0.05)
		return
	var/joules = carried_capacity * (source_temperature - own_temperature)
	my_atom.add_heat(joules)
	if(GLOB.chem_trace)
		log_world("CHEM: [round(carried_capacity / REAGENT_SPECIFIC_HEAT_WATER, 0.1)]u (water-equivalent) poured from [source || "a holder"] at [round(source_temperature - T0C, 0.1)] C into [my_atom] at [round(own_temperature - T0C, 0.1)] C: [round(joules)] J, now [round(my_atom.get_temperature() - T0C, 0.1)] C")

/// The filter at the mouth of the container this holder is in (a funnel with a filter in it), or null.
/datum/reagents/proc/inflow_filter() as /obj/item/chem_filter
	if(!istype(my_atom, /obj/item/reagent_containers/glass))
		return null
	var/obj/item/reagent_containers/glass/vessel = my_atom
	return vessel.funnel_filter()

/// trans_to_holder() through `gate`: the liquid lands in an open basin first, the filter takes what it takes out of it, and what is left goes into `target`.
/// Returns the amount that left this holder.
/datum/reagents/proc/trans_through_filter(datum/reagents/target, obj/item/chem_filter/gate, amount as num, multiplier as num, copy as num, can_dialysis as num) as num
	var/datum/reagents/basin = new /datum/reagents(max(amount * max(multiplier, 1), 1))
	var/moved = trans_to_holder(basin, amount, multiplier, copy, can_dialysis)
	if(!moved)
		return moved
	gate.filter_mixture(basin, target.my_atom)
	basin.transfer_contents(target, basin.total_volume, 1, FALSE, can_dialysis)
	return moved

/* Holder-to-atom and similar procs */

//The general proc for applying reagents to things. This proc assumes the reagents are being applied externally,
//not directly injected into the contents. It first calls touch, then the appropriate trans_to_*() or splash_mob().
//If for some reason touch effects are bypassed (e.g. injecting stuff directly into a reagent container or person),
//call the appropriate trans_to_*() proc.
/datum/reagents/proc/trans_to(atom/target, amount = 1 as num, multiplier = 1 as num, copy = 0 as num, force_open_container = FALSE as num, mob/user = null) as num
	touch(target, amount * multiplier, user) //First, handle mere touch effects

	if(ismob(target))
		return splash_mob(target, amount * multiplier, copy) //Touch effects handled by splash_mob
	if(isturf(target))
		return trans_to_turf(target, amount, multiplier, copy)
	if(isobj(target) && (target.is_open_container() || force_open_container) && !isbelly(target.loc))
		return trans_to_obj(target, amount, multiplier, copy, user)
	return 0

//Splashing reagents is messier than trans_to, the target's loc gets some of the reagents as well.
/datum/reagents/proc/splash(atom/target, amount = 1 as num, multiplier = 1 as num, copy = 0 as num, min_spill=0 as num, max_spill=60 as num, mob/user = null) as null
	var/spill = 0
	if(!isturf(target) && target.loc)
		spill = amount*(rand(min_spill, max_spill)/100)
		amount -= spill
	if(spill)
		splash(target.loc, spill, multiplier, copy, min_spill, max_spill, user)

	if(!trans_to(target, amount, multiplier, copy, user = user))
		touch(target, amount, user)

/// Draws `amount` of the reagent `id` (a contaminant as much as any other: each is a reagent of its own) out of the mixture into a new holder, which carries the
/// temperature of this one (every pour that goes by way of a portion, trans_id_to() and trans_type_to() among them, brings its heat the way trans_to_holder() does). Null
/// when there is none of it.
/datum/reagents/proc/draw_portion(id as text, amount as num) as /datum/reagents
	amount = min(amount, get_reagent_amount(id))
	if(amount <= 0)
		return null
	var/datum/reagents/portion = new /datum/reagents(amount)
	portion.carried_temperature = content_temperature()
	portion.add_reagent(id, amount, get_data(id), safety = 1)
	remove_reagent(id, amount, safety = 1)
	handle_reactions()
	if(GLOB.chem_trace)
		log_world("CHEM: drew [round(amount, 0.001)]u of [id] out of [my_atom]")
	return portion

/datum/reagents/proc/trans_type_to(target /*: /atom|/datum/reagents|/obj/item/reagent_containers/glass/beaker/large */, rtype as text, amount = 1 as num) as num
	if (!target)
		return

	if (istype(target, /atom))
		var/atom/A = target
		if (!A.reagents || !atom_rules_of(A).simulated)
			return

	var/datum/reagents/F = draw_portion(rtype, amount)
	if(!F)
		return

	if (istype(target, /atom))
		return F.trans_to(target, F.total_volume) // Let this proc check the atom's type
	else if (istype(target, /datum/reagents))
		return F.trans_to_holder(target, F.total_volume)

/datum/reagents/proc/trans_id_to(atom/target, id as text, amount = 1 as num, force_open_container = FALSE as num) as num
	if (!target || !target.reagents)
		return

	var/datum/reagents/F = draw_portion(id, amount)
	if(!F)
		return

	return F.trans_to(target, F.total_volume, force_open_container = force_open_container) // Let this proc check the atom's type

// When applying reagents to an atom externally, touch() is called to trigger any on-touch effects of the reagent.
// This does not handle transferring reagents to things.
// For example, splashing someone with water will get them wet and extinguish them if they are on fire,
// even if they are wearing an impermeable suit that prevents the reagents from contacting the skin.
/datum/reagents/proc/touch(atom/target, amount as num, mob/user = null) as null
	if(ismob(target))
		touch_mob(target, amount)
	if(isturf(target))
		touch_turf(target, amount)
	if(isobj(target))
		touch_obj(target, amount, user)
	return

/datum/reagents/proc/touch_mob(mob/target) as null
	if(!target || !istype(target))
		return
	if(target.is_incorporeal()) // I really cannot imagine any scenario in which you would want reagent touch clouds to affect phased shadekin, so putting it here instead of higher up.
		return

	for(var/datum/reagent/current in reagent_list)
		current.touch_mob(target, current.volume)

	update_total()

/datum/reagents/proc/touch_turf(turf/target, amount as num) as null
	if(!target || !istype(target))
		return

	for(var/datum/reagent/current in reagent_list)
		current.touch_turf(target, amount)

	update_total()

/datum/reagents/proc/touch_obj(obj/target, amount as num, mob/user = null) as null
	if(!target || !istype(target))
		return

	for(var/datum/reagent/current in reagent_list)
		current.touch_obj(target, amount, user)

	update_total()

// Attempts to place a reagent on the mob's skin.
// Reagents are not guaranteed to transfer to the target.
// Do not call this directly, call trans_to() instead.
/datum/reagents/proc/splash_mob(mob/target, amount = 1 as num, copy = 0 as num) as num
	var/perm = 1
	if(isliving(target)) //will we ever even need to tranfer reagents to non-living mobs?
		var/mob/living/L = target
		if(ishuman(L))
			var/mob/living/carbon/human/H = L
			if(H.check_shields(0, null, null, null, "the spray") == 1)		//If they block the spray, it does nothing.
				amount = 0
		perm = L.reagent_permeability()
	return trans_to_mob(target, amount, CHEM_TOUCH, perm, copy)

/datum/reagents/proc/trans_to_mob(mob/target, amount = 1 as num, type = CHEM_BLOOD as num, multiplier = 1 as num, copy = 0 as num, can_dialysis = TRUE as num) as num // Transfer after checking into which holder...
	if(!target || !istype(target))
		return
	if(iscarbon(target))
		if(isbelly(target.loc) && target.stat == DEAD)
			var/datum/reagents/R = new /datum/reagents(amount)
			. = trans_to_holder(R, amount, multiplier, copy)
			R.touch_mob(target)
			return
		var/mob/living/carbon/C = target
		if(type == CHEM_BLOOD)
			var/datum/reagents/R = C.reagents
			return trans_to_holder(R, amount, multiplier, copy, can_dialysis)
		if(type == CHEM_INGEST)
			var/datum/reagents/R = C.ingested
			return C.ingest(src, R, amount, multiplier, copy, can_dialysis)
		if(type == CHEM_TOUCH)
			var/datum/reagents/R = C.touching
			return trans_to_holder(R, amount, multiplier, copy, can_dialysis)
	else
		var/datum/reagents/R = new /datum/reagents(amount)
		. = trans_to_holder(R, amount, multiplier, copy, can_dialysis)
		R.touch_mob(target)

/datum/reagents/proc/trans_to_turf(turf/target, amount = 1 as num, multiplier = 1 as num, copy = 0 as num) as num // Turfs don't have any reagents (at least, for now). Just touch it.
	if(!target)
		return

	var/datum/reagents/R = new /datum/reagents(amount * multiplier)
	. = trans_to_holder(R, amount, multiplier, copy)
	R.touch_turf(target, amount)
	return

/datum/reagents/proc/trans_to_obj(obj/target, amount = 1 as num, multiplier = 1 as num, copy = 0 as num, mob/user = null) as num // Objects may or may not; if they do, it's probably a beaker or something and we need to transfer properly; otherwise, just touch.
	if(!target)
		return

	if(!target.reagents)
		var/datum/reagents/R = new /datum/reagents(amount * multiplier)
		. = trans_to_holder(R, amount, multiplier, copy)
		R.touch_obj(target, amount, user)
		return

	return trans_to_holder(target.reagents, amount, multiplier, copy)

/* Atom reagent creation - use it all the time */

/atom/proc/create_reagents(max_vol as num, reagents_type /*: path */ = /datum/reagents) as null
	if(!ispath(reagents_type))
		reagents_type = /datum/reagents
	rel_set(src, nameof(reagents), new reagents_type(max_vol, src))

// Aurora Cooking Port
/datum/reagents/proc/get_reagent(id as text) as /datum/reagent // Returns reference to reagent matching passed ID
	return reagent_by_id[id]

//Spreads the contents of this reagent holder all over the vicinity of the target turf.
/datum/reagents/proc/splash_area(turf/epicentre, range = 3 as num, portion = 1.0 as num, multiplier = 1 as num, copy = 0 as num) as null
	var/list/things /*: list(/atom) */ = dview(range, epicentre, INVISIBILITY_LIGHTING)
	var/list/turfs /*: list(/turf) */ = list()
	for (var/turf/T in things)
		turfs += T
	if (!turfs.len)
		return//Nowhere to splash to, somehow
	//Create a temporary holder to hold all the amount that will be spread
	var/datum/reagents/R = new /datum/reagents(total_volume * portion * multiplier)
	trans_to_holder(R, total_volume * portion, multiplier, copy)
	//The exact amount that will be given to each turf
	var/turfportion = R.total_volume / turfs.len
	for (var/turf/T in turfs)
		var/datum/reagents/TR = new /datum/reagents(turfportion)
		R.trans_to_holder(TR, turfportion, 1, 0)
		TR.splash_turf(T)
	spent(R)

//Spreads the contents of this reagent holder all over the target turf, dividing among things in it.
//50% is divided between mobs, 20% between objects, and whatever is left on the turf itself
/datum/reagents/proc/splash_turf(turf/T, amount = null as num, multiplier = 1 as num, copy = 0 as num) as null
	if (isnull(amount))
		amount = total_volume
	else
		amount = min(amount, total_volume)
	if (amount <= 0)
		return
	var/list/mobs /*: list(/mob) */ = list()
	for (var/mob/M in turf_contents_of_type(T, /mob))
		mobs += M
	var/list/objs /*: list(/obj) */ = list()
	for (var/obj/O in turf_contents_of_type(T, /obj))
		objs += O
	if (objs.len)
		var/objportion = (amount * 0.2) / objs.len
		for(var/obj/O as anything in objs)
			trans_to(O, objportion, multiplier, copy)
	amount = min(amount, total_volume)
	if (mobs.len)
		var/mobportion = (amount * 0.5) / mobs.len
		for(var/mob/M as anything in mobs)
			trans_to(M, mobportion, multiplier, copy)
	trans_to(T, total_volume, multiplier, copy)
	if (total_volume <= 0)
		spent(src)

/**
 * Calls [/datum/reagent/proc/on_update] on every reagent in this holder
 *
 * Arguments:
 * * atom/A - passed to on_update
 */
/datum/reagents/proc/conditional_update(atom/A) as null
	var/list/cached_reagents /*: list(/datum/reagent) */ = reagent_list
	for(var/datum/reagent/reagent as anything in cached_reagents)
		reagent.on_update(A)
	update_total()

// Get the cooling power value for machinery that uses reagents for coolant. It's up to the machines themselves to cap and translate this value in a useful way.
/datum/reagents/proc/machine_cooling_power() as num
	var/cooling_power = 0
	for(var/datum/reagent/R in reagent_list)
		cooling_power += R.coolant_modifier * R.volume
	return cooling_power

/// The one empty list every empty holder points reagent_list and reagent_by_id at.
/// Never write to it: call own_reagent_lists() first.
GLOBAL_LIST_EMPTY(reagents_empty_list) //: list(/datum/reagent)

/// Copy-on-write: give this holder its own lists before adding a reagent.
/datum/reagents/proc/own_reagent_lists() as null
	var/list/empty = GLOB.reagents_empty_list
	if(reagent_list == empty || !reagent_list)
		reagent_list = list() // ALLOW(ownership): a private empty list before rel_add() (never the shared sentinel)
	if(reagent_by_id == empty || !reagent_by_id)
		set_reagent_by_id(list())

/// Puts an already-created reagent datum (drawn blood, for instance) into this holder.
/// The caller still calls update_total() and friends.
/datum/reagents/proc/adopt_reagent(datum/reagent/R) as null
	own_reagent_lists()
	own_move(R, src, nameof(reagent_list))
	if(!reagent_by_id[R.id])
		set_reagent_by_id_at(R.id, R)

/// Fills an empty holder with a starting template (reagents(): an ordered id -> amount list, no data, a set no transformation takes, fitting the
/// volume): the result add_reagent() gives for each in turn, with the total, colour and change notice worked out once instead of after every add.
/datum/reagents/proc/fill_from_template(list/template) as null
	var/list/defs = SSchemistry.ready().chemical_reagents
	own_reagent_lists()
	for(var/id in template)
		var/datum/reagent/D = defs[id]
		if(!D)
			stack_trace("[my_atom] attempted to add a reagent called '[id]' which doesn't exist.")
			continue
		var/datum/reagent/R = new D.type()
		rel_add(src, nameof(reagent_list), R)
		if(!reagent_by_id[id])
			set_reagent_by_id_at(id, R)
		rel_set(R, nameof(R.holder), src)
		R.set_volume(num_or_null(template[id]))
		R.initialize_data(null)
	update_total()
	if(my_atom)
		my_atom.on_reagent_change()

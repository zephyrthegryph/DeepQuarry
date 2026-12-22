/atom
	///any atom that uses integrity and can be damaged must set this to true, otherwise the integrity procs will throw an error

	var/max_integrity = 500 as num

	var/resistance_flags = NONE as num // INDESTRUCTIBLE | LAVA_PROOF | FIRE_PROOF | ON_FIRE | UNACIDABLE | ACID_PROOF

/// The essential proc to call when an atom must receive damage of any kind.
/atom/proc/take_damage(damage_amount as num, damage_type = BRUTE as num|text, damage_flag = "" as text, sound_effect = TRUE as num, attack_dir as num, armour_penetration = 0 as num) as num
	if(!atom_rules_of(src).uses_integrity)
		CRASH("[src] had /atom/proc/take_damage() called on it without it being a type that has uses_integrity = TRUE!")
	if(QDELETED(src))
		// Hitscan projectiles and explosions can already have queued a second hit
		// when the first one deletes their target. The target is gone; there is no
		// state left to damage and turning that race into a runtime only adds lag.
		return
	if(get_integrity() <= 0)
		// Already at zero integrity: destruction has already fired (or another
		// damage source reached here first this same tick). Further damage is a
		// harmless no-op — update_integrity() clamps at 0 and the `previous > 0`
		// gate below ensures atom_destruction() only ever runs on the crossing, so
		// nothing here needs to run again. This used to CRASH, which spammed
		// runtimes whenever a sustained hotspot / explosion / rapid melee landed a
		// second hit on the tick an atom broke (e.g. furniture burning down in a
		// fire — ~11 runtimes/round on Southern Cross). Matches upstream /tg/, which
		// has no such assert. See take_damage_on_destroyed_atom_no_crash.
		return
	if(sound_effect)
		play_attack_sound(damage_amount, damage_type, damage_flag)
	if(resistance_flags & INDESTRUCTIBLE)
		return
	damage_amount = run_atom_armor(damage_amount, damage_type, damage_flag, attack_dir, armour_penetration)
	if(damage_amount < DAMAGE_PRECISION)
		return

	. = damage_amount

	var/previous_atom_integrity = get_integrity()

	update_integrity(previous_atom_integrity - damage_amount)
	PUBLISH(src, atom_take_damage, damage_amount = damage_amount, damage_type = damage_type, damage_flag = damage_flag, sound_effect = sound_effect, attack_dir = attack_dir, aurmor_penetration = armour_penetration)
	contract_report_station_damage(src, previous_atom_integrity - get_integrity())
	var/material_severity = (isobj(src) && max_integrity > 0) ? 1 - get_integrity() / max_integrity : null

	settle_integrity_crossings(previous_atom_integrity, damage_flag)
	// The material service is admitted after the crossings, and only for an object the hit left standing: a blast admitted one for every
	// object it was about to destroy (about a third of the 498 services a station blast created), and the destruction deleted it at once.
	if(!isnull(material_severity) && !QDELETED(src))
		var/obj/damaged_object = src
		damaged_object.material_service_event(MATERIAL_EVENT_DAMAGE, material_severity)

/// The one damage path's break/destroy default, bound to nothing: every atom that uses integrity gets it from take_damage().
/// Breaks when integrity falls to integrity_failure (a fraction of max_integrity; 0 declares no breaking point), then destroys at 0,
/// each only on the crossing, so one hit that does both breaks first. Per-object rule bindings exist only for types that declare extra rules.
/atom/proc/settle_integrity_crossings(previous_atom_integrity as num, damage_flag as num|text) as null
	var/integrity_failure = atom_rules_of(src).integrity_failure
	var/integrity_failure_amount = integrity_failure * max_integrity
	//BREAKING FIRST
	if(integrity_failure && previous_atom_integrity > integrity_failure_amount && get_integrity() <= integrity_failure_amount)
		atom_break(damage_flag)

	//DESTROYING SECOND
	if(get_integrity() <= 0 && previous_atom_integrity > 0)
		atom_destruction(damage_flag)

///the sound played when the atom is damaged.
/atom/proc/play_attack_sound(damage_amount as num, damage_type = BRUTE as num|text, damage_flag = 0 as num|text) as null
	switch(damage_type)
		if(BRUTE)
			if(damage_amount)
				play_sfx(src, SFX_ITEMS_WEAPONS_SMASH)
			else
				play_sfx(src, SFX_ITEMS_WEAPONS_TAP)
		if(BURN)
			play_sfx(src.loc, SFX_ITEMS_TOOLS_WELDER)

/// Handles the integrity of an atom changing. This must be called instead of changing integrity directly.
/atom/proc/update_integrity(new_value as num) as num
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!atom_rules_of(src).uses_integrity)
		CRASH("/atom/proc/update_integrity() was called on [src] when it doesn't use integrity!")
	var/old_value = get_integrity()
	new_value = max(0, new_value)
	if(old_value == new_value)
		return
	STATE_SET(src, atom_misc, atom_integrity, new_value == max_integrity ? null : new_value) // an intact atom holds nothing
	on_update_integrity(old_value, new_value)
	rules_publish(src, RULE_KEY_INTEGRITY)
	PUBLISH_CHANGE(src, ATOM_INTEGRITY_KEY)
	return new_value

/// Returns the atom's current integrity. Use this instead of reading atom_integrity (a lazy field, unset while the atom is intact).
/atom/proc/get_integrity() as num
	var/held = STATE_PEEK(src, atom_misc, atom_integrity)
	return isnull(held) ? max_integrity : held
READS_AS(/atom/proc/get_integrity, ATOM_INTEGRITY_KEY)

/// How much integrity the atom is missing (0 when intact). A condition may read it: it stands for ATOM_INTEGRITY_KEY.
/atom/proc/get_integrity_damage() as num
	return max(0, max_integrity - get_integrity())
READS_AS(/atom/proc/get_integrity_damage, ATOM_INTEGRITY_KEY)

/// Repairs the atom by repair_amount, clamped to max_integrity. Fires atom_fix() when crossing
/// back above the integrity_failure threshold. Returns the new integrity.
/atom/proc/repair_damage(repair_amount as num) as num
	if(!atom_rules_of(src).uses_integrity)
		CRASH("/atom/proc/repair_damage() was called on [src] when it doesn't use integrity!")
	if(repair_amount <= 0)
		return get_integrity()
	var/integrity_failure = atom_rules_of(src).integrity_failure
	var/integrity_failure_amount = integrity_failure * max_integrity
	var/previous_atom_integrity = get_integrity()
	update_integrity(min(max_integrity, get_integrity() + repair_amount))
	contract_report_station_repair(src, get_integrity() - previous_atom_integrity)
	if(integrity_failure && previous_atom_integrity <= integrity_failure_amount && get_integrity() > integrity_failure_amount)
		atom_fix()
	return get_integrity()

/// Handle updates to your atom's integrity
/atom/proc/on_update_integrity(old_value as num, new_value as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_CALL_PARENT(TRUE)
	if(shielding_of(src).announce_bands)
		announce_damage_band(old_value, new_value)

/// Called after the atom takes damage and integrity is below integrity_failure level
/atom/proc/atom_break(damage_flag as num|text) as num
	SHOULD_CALL_PARENT(TRUE)
	PUBLISH_CHANGE(src, INTEGRITY_KEY_BROKEN) // the integrity state (G8): readers of "broken" re-run
	PUBLISH(src, atom_broken, damage_flag = damage_flag) // on_notice(/datum/notice/atom_broken, ...) is how a type reacts to breaking

/// Called when integrity is repaired above the breaking point having been broken before
/atom/proc/atom_fix() as num
	SHOULD_CALL_PARENT(TRUE)
	PUBLISH_CHANGE(src, INTEGRITY_KEY_BROKEN)

///what happens when the atom's integrity reaches zero.
/atom/proc/atom_destruction(damage_flag as num|text) as null
	SHOULD_CALL_PARENT(TRUE)

/// The damage left of a hit after this atom's own mitigation (damage.md §4):
/// innate armour (get_armor(): the deterministic soak against `damage_flag`,
/// after `armour_penetration`), then material response (impact_factor()) for
/// the hit's DAMAGE_* kind. The kind comes from the packet being delivered
/// (receive_damage() sets GLOB.incoming_damage_kind), else from the flag.
/atom/proc/run_atom_armor(damage_amount as num, damage_type as num|text, damage_flag = 0 as num|text, attack_dir as num, armour_penetration = 0 as num) as num
	var/kind = GLOB.incoming_damage_kind || damage_kind_for_flag(damage_flag)
	GLOB.incoming_damage_kind = 0
	if(!atom_rules_of(src).uses_integrity)
		CRASH("/atom/proc/run_atom_armor was called on [src] without being implemented as a type that uses integrity!")
	if(damage_flag == MELEE && damage_amount < shielding_of(src).deflection)
		return 0
	if(damage_type != BRUTE && damage_type != BURN)
		return 0
	if(damage_flag)
		damage_amount = get_armor().soak_key(damage_flag, damage_amount, armour_penetration)
	damage_amount *= impact_factor(kind)
	return round(damage_amount, DAMAGE_PRECISION)

/// DAMAGE_* kind of the packet receive_damage() is delivering through
/// take_damage(), read and cleared by run_atom_armor(). 0 outside a delivery.
GLOBAL_VAR_INIT(incoming_damage_kind, 0) //: num|null

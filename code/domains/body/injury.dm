// Harm in, healing in, and the questions everyone else asks.
// See doc/body_architecture.md §2, §3, §5.

/// INJURY_* -> INJURY_CATEGORY_*.
/proc/injury_category(kind as num) as num
	var/static/list/categories /*: list(num) */ = list(
		INJURY_CATEGORY_PHYSICAL,  // blunt
		INJURY_CATEGORY_PHYSICAL,  // cut
		INJURY_CATEGORY_PHYSICAL,  // pierce
		INJURY_CATEGORY_THERMAL,   // burn
		INJURY_CATEGORY_THERMAL,   // frostbite
		INJURY_CATEGORY_THERMAL,   // corrosive
		INJURY_CATEGORY_THERMAL,   // electric
		INJURY_CATEGORY_TOXIC,     // toxin
		INJURY_CATEGORY_GENETIC,   // radiation
		INJURY_CATEGORY_GENETIC,   // cellular
		INJURY_CATEGORY_NEURAL,    // neural
		INJURY_CATEGORY_PAIN,      // pain
		INJURY_CATEGORY_PHYSICAL,  // digestion
	)
	return categories[kind]

/proc/injury_kind_name(kind as num) as text
	var/static/list/names /*: list(text) */ = list("blunt trauma", "laceration", "puncture", "burn", "frostbite", "chemical burn", "electrical burn", "poisoning", "radiation", "cellular damage", "neural damage", "pain", "digestion")
	return names[kind]

/// Short name of an armour kind (INJURY_* or ARMOR_BLAST): "blunt", "blast".
/proc/armor_kind_name(kind as num) as text
	var/static/list/names /*: list(text) */ = list("blunt", "cut", "pierce", "burn", "frostbite", "corrosive", "electric", "toxin", "radiation", "cellular", "neural", "pain", "digestion", "blast")
	return (kind >= 1 && kind <= ARMOR_KIND_COUNT) ? names[kind] : "unknown"

/// Is `kind` located on a body part (vs systemic)?
/proc/injury_is_located(kind as num) as num
	switch(kind)
		if(INJURY_BLUNT, INJURY_CUT, INJURY_PIERCE, INJURY_BURN, INJURY_FROSTBITE, INJURY_CORROSIVE, INJURY_ELECTRIC, INJURY_DIGESTION)
			return TRUE
	return FALSE


// --- Harm in ---------------------------------------------------------------------

/// The single entry point for harming a living mob, and the single mitigation
/// pipeline. Returns the amount actually applied after every mitigation.
/// `zone` is the target: a BP_* zone, a limb, an internal organ (organ
/// injuries become lesions; see the plan's receive_injury) or a robot
/// component; null = spread / systemic.
///
/// Mitigation runs in this order:
///   1. Armour for the hit part and kind (only for hits from outside the body,
///      INJURE_ARMORED). `armor_pen` points of it are ignored. Armour can turn
///      the edge of a cut or pierce, landing it as blunt trauma.
///   2. Energy shields (/datum/notice/living_shield_injury: shields drain a cell for
///      what they absorb).
///   3. Resistance factors: the overall incoming stat x the category's (modifiers,
///      forms, species baselines, traits, reagents).
///   4. The body's species / part multiplier (immunities, prosthetics).
/// INJURE_IGNORE_RESISTANCE skips stages 2-4. Every stage is recorded when
/// the mob's injury trace is on or something listens to
/// /datum/notice/living_injury_explained (see explain_injury_stages()).
/// Hot path: allocates nothing unless a listener or the trace needs it, and
/// only marks the vitals dirty instead of recomputing them.
/mob/living/proc/injure(kind as num, amount as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, datum/source = null, armor_pen = 0 as num, affliction /*: path */ = null, flags = NONE as num) as num
	if(amount <= 0 || !body || kind < 1 || kind > INJURY_KIND_COUNT)
		return 0
	if(in_godmode(src))
		return 0
	// A hook on the mob refuses the injury (a stasis field) or changes its amount in flight (a cluster that soaks it): doc section 8.
	var/datum/act/injure/hit = ACT_ATTEMPT(src, injure, kind, amount, zone, source, flags)
	if(ACT_REFUSED_BY(hit))
		return 0
	amount = ACT_FINAL(hit, amount, amount)
	act_done(hit)
	var/list/explain /*: list(list(num|text)) */ = (STATE_GET(src, living_misc, injury_trace) || WANTS(src, /datum/notice/living_injury_explained)) ? list() : null
	var/incoming_kind = kind
	var/before = amount

	// 1. Armour for the hit part and kind: the armour datum's deterministic
	// soak, which can also turn an edge or point (the force lands as blunt trauma).
	if(flags & INJURE_ARMORED)
		var/list/soaked /*: list(null|num) */ = injury_armor_set(zone).soak(kind, amount, armor_pen, armor_factor(kind))
		amount = soaked[ARMOR_SOAK_AMOUNT]
		kind = soaked[ARMOR_SOAK_KIND]
		var/armor = soaked[ARMOR_SOAK_PROTECTION]
		if(armor > 0 && !(flags & INJURE_SILENT))
			armor_feedback(armor, zone)
		if(explain)
			explain += list(list(INJURY_STAGE_ARMOR, before, amount, "[armor]% [armor_kind_name(incoming_kind)] armour[kind != incoming_kind ? ", deflected to [injury_kind_name(kind)]" : ""]"))

	if(!(flags & INJURE_IGNORE_RESISTANCE) && amount > 0)
		// 2. Energy shields.
		if(WANTS(src, /datum/notice/living_shield_injury))
			before = amount
			var/list/amount_ref /*: list(num) */ = list(amount)
			PUBLISH(src, living_shield_injury, kind = kind, amount_ref = amount_ref, zone = zone, source_ = source, flags = flags)
			amount = max(0, amount_ref[1])
			if(explain)
				explain += list(list(INJURY_STAGE_SHIELD, before, amount, "energy shield"))
		// 3. Resistance factors.
		before = amount
		var/resistance = incoming_injury_factor(injury_category(kind))
		amount *= resistance
		if(explain)
			explain += list(list(INJURY_STAGE_FACTORS, before, amount, "x[round(resistance, 0.01)] incoming factors"))
		// 4. Species / part multiplier.
		before = amount
		var/multiplier = body.injury_multiplier(kind, body.resolve_zone(zone))
		amount *= multiplier
		if(explain)
			explain += list(list(INJURY_STAGE_BODY, before, amount, "x[round(multiplier, 0.01)] species and part"))

	if(explain)
		explain_injury_stages(incoming_kind, kind, explain, zone, source, flags)
	if(amount <= 0)
		return 0
	. = body.receive_injury(kind, amount, zone, source, affliction, flags)
	if(!.)
		return
	flag_hud_update(HEALTH_HUD)
	PUBLISH_CHANGE(src, MOB_KEY_HEALTH)
	if(!(flags & (INJURE_SILENT | INJURE_CONTINUOUS)))
		flash_weak_pain()
	body.on_status_changed()
	PUBLISH(src, living_injured, kind = kind, applied = ., zone = zone, source_ = source, flags = flags)

/// Apply several kinds at once: alist(INJURY_BLUNT = 10, INJURY_BURN = 5).
/// (alist, because DM forbids numeric keys in a plain list literal.)
/mob/living/proc/injure_many(alist/amounts /*: alist(num = num) */, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, datum/source = null, armor_pen = 0 as num, flags = NONE as num) as num
	. = 0
	for(var/kind in amounts)
		. += injure(kind, amounts[kind], zone, source, armor_pen, null, flags)

/// A hit from a weapon, projectile or thrown object: its declared injury kind,
/// or its `injury_kinds` split for a mixed hit. Armour applies (INJURE_ARMORED)
/// with the weapon's armour penetration unless `armor_pen` is given. Returns
/// the amount applied.
/mob/living/proc/injure_by(obj/item/weapon, amount as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, armor_pen = null as num, flags = NONE as num) as num
	if(!weapon)
		return 0
	if(isnull(armor_pen))
		armor_pen = combat_of(weapon).armor_penetration
	return injure_split(combat_of(weapon).injury_kind, combat_of(weapon).injury_kinds, amount, zone, weapon, armor_pen, flags | INJURE_ARMORED)

/// `amount` as `kind`, or shared out over `kinds` (INJURY_* -> share) for a
/// mixed hit. Returns the amount applied.
/mob/living/proc/injure_split(kind as num, alist/kinds, amount as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, datum/source = null, armor_pen = 0 as num, flags = NONE as num) as num
	if(!length(kinds))
		return injure(kind, amount, zone, source, armor_pen, null, flags)
	. = 0
	for(var/split_kind in kinds)
		. += injure(split_kind, amount * kinds[split_kind], zone, source, armor_pen, null, flags)

/// Records one injure() call's mitigation stages: sends
/// /datum/notice/living_injury_explained and, while the injury trace is on, logs the
/// breakdown and shows it to the admins tracing this mob.
/// `stages` is a list of list(INJURY_STAGE_*, amount_in, amount_out, detail).
/mob/living/proc/explain_injury_stages(incoming_kind as num, kind as num, list/stages /*: list(list(num|text)) */, zone /*: text|/obj/item/organ|/datum/robot_component|null */, datum/source, flags as num) as null
	PUBLISH(src, living_injury_explained, incoming_kind = incoming_kind, landed_kind = kind, stages = stages, zone = zone, source_ = source, flags = flags)
	var/list/tracers = STATE_GET(src, living_misc, injury_trace)
	if(!tracers)
		return
	var/list/parts /*: list(text) */ = list()
	for(var/list/stage as anything in stages)
		parts += "[stage[1]] [round(stage[2], 0.01)]->[round(stage[3], 0.01)] ([stage[4]])"
	var/line = "INJURY TRACE [key_name(src)]: [injury_kind_name(incoming_kind)] at [zone || "body"] from [source || "nothing"]: [jointext(parts, "; ")]"
	log_attack(line)
	for(var/client/C in tracers)
		to_chat(C, span_notice(line))

// Clients tracing this mob's injury mitigation (admin verb), or null: lazy state field injury_trace (a list).


// --- Armour --------------------------------------------------------------------

/// The key in a worn / natural `armor` list ("melee", "bullet", ...) that
/// resists an armour kind (INJURY_* or ARMOR_BLAST), or null when no armour
/// resists it (frostbite, cellular, neural, digestion).
/// THE armour lookup: armour points against `kind` (INJURY_* or ARMOR_BLAST)
/// at `zone` (a BP_* zone, a limb or an organ; null = averaged over the body).
/// Worn / natural armour (injury_armor_set()) plus the armour stat of that kind.
/mob/living/proc/injury_armor(kind as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null) as num
	return armor_factor(kind) + injury_armor_set(zone).value(injury_armor_key(kind))

/// The worn / natural armour (/datum/armor) covering `zone`, before body
/// factors: what injure()'s armour stage soaks with. Defaults to the mob's own
/// innate armour (get_armor()); humans read the worn protection cache.
/mob/living/proc/injury_armor_set(zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null) as /datum/armor
	return get_armor()

/// Armour points the body factors add against `kind`: the armour stat of that kind.
/mob/living/proc/armor_factor(kind as num) as num
	switch(kind)
		if(INJURY_BLUNT)
			return armor_blunt
		if(INJURY_CUT)
			return armor_cut
		if(INJURY_PIERCE)
			return armor_pierce
		if(INJURY_BURN)
			return armor_burn
		if(INJURY_FROSTBITE)
			return armor_frostbite
		if(INJURY_CORROSIVE)
			return armor_corrosive
		if(INJURY_ELECTRIC)
			return armor_electric
		if(INJURY_TOXIN)
			return armor_toxin
		if(INJURY_RADIATION)
			return armor_radiation
		if(INJURY_CELLULAR)
			return armor_cellular
		if(INJURY_NEURAL)
			return armor_neural
		if(INJURY_PAIN)
			return armor_pain
		if(INJURY_DIGESTION)
			return armor_digestion
		if(ARMOR_BLAST)
			return armor_blast
	return 0

/// Effective armour percent (0..100) against `kind` at `zone` after
/// `armor_pen` points of penetration. Deterministic: the value callers use to
/// scale secondary effects (stuns, embeds) of a hit whose harm goes through
/// injure().
/mob/living/proc/armor_against(kind as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, armor_pen = 0 as num) as num
	if(armor_pen >= 100)
		return 0
	return clamp(injury_armor(kind, zone) - armor_pen, 0, 100)

/// Tell the victim their armour did something.
/mob/living/proc/armor_feedback(armor as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */) as null
	if(armor <= 0)
		return
	var/where = istext(zone) ? " to your [parse_zone(zone)]" : ""
	if(armor >= 100)
		to_chat(src, span_danger("Your armor absorbs the blow[where]!"))
	else
		to_chat(src, span_danger("Your armor softens the blow[where]!"))


// --- Healing in ------------------------------------------------------------------

/// Instant treatment by mechanism: the only way to heal. `target` is a zone,
/// a limb, an internal organ or a robot component (null = whole body).
/// Natural regeneration is TREAT_REGENERATION; admin, magic and species
/// restoration is TREAT_RESTORATION (every biology, full repair). Returns the
/// amount treated.
/mob/living/proc/mend(tag as text, amount as num, target /*: text|/obj/item/organ */ = null) as num
	if(!body || amount <= 0)
		return 0
	amount *= src.healing_received
	. = body.mend(tag, amount, target)
	if(.)
		flag_hud_update(HEALTH_HUD)
		PUBLISH_CHANGE(src, MOB_KEY_HEALTH)

/// B14 / P2-S12: the one writer that takes radiation OUT of a mob — acute
/// dose and accumulated dose together (anti-radiation treatment, restoration).
/// Returns the acute dose removed.
/mob/proc/purge_radiation(amount as num) as num
	if(amount <= 0 || (!radiation && !accumulated_rads()))
		return 0
	var/before = radiation
	set_radiation(max(radiation - amount, 0))
	set_accumulated_rads(max(accumulated_rads() - amount, 0))
	radiation_changed()
	return before - radiation

/// P2-S12: the one writer that puts acute radiation INTO a mob. Callers apply
/// their own protection first. Clamped to RADIATION_CAP. Returns the dose added.
/mob/proc/add_radiation(amount as num) as num
	if(amount <= 0)
		return 0
	var/before = radiation
	set_radiation(min(radiation + amount, RADIATION_CAP))
	if(radiation != before)
		radiation_changed()
	return radiation - before

/// P2-S12: natural decay owned by the radiation model: acute dose falls by
/// `amount` and `to_accumulated` of it settles into the long-term dose.
/mob/proc/decay_radiation(amount as num, to_accumulated = 0 as num) as null
	set_radiation(max(radiation - amount, 0))
	set_accumulated_rads(clamp(accumulated_rads() + to_accumulated, 0, RADIATION_CAP))
	radiation_changed()

/// P2-S12: clear all radiation (restoration, rejuvenate, changeling panacea).
/mob/proc/clear_radiation() as null
	if(!radiation && !accumulated_rads())
		return
	set_radiation(0)
	set_accumulated_rads(0)
	radiation_changed()

/// The dose changed (every radiation writer above calls it): the radiation step and the medical metric triggers hear it.
/mob/proc/radiation_changed() as null
	PUBLISH_CHANGE(src, MOB_KEY_RADIATION)

/mob/living/radiation_changed()
	body?.invalidate(BODY_DIRTY_METRICS)
	..()

/// Clear every affliction and restore the body plan's parts. Admin heal,
/// rejuvenate, resleeve.
/mob/living/proc/fully_heal() as null
	body?.clear_afflictions()
	body?.restore()
	flag_hud_update(HEALTH_HUD)
	PUBLISH_CHANGE(src, MOB_KEY_HEALTH)


// --- Questions ----------------------------------------------------------------------

/// 0..1 fraction of wellness left. HUDs, AI flee thresholds, boss phases,
/// belly health bars, stat panels.
/mob/living/settle_for_reads()
	. = ..()
	body?.settle()

/mob/living/proc/vitality() as num
	return body ? body.get_vitality() : 1

/// Down from injury (unconscious from injury, or would be).
/mob/living/proc/is_critical() as num
	return stat == UNCONSCIOUS && has_trait(src, TRAIT_CRITICAL_CONDITION)

/// Toughness including body factors.
/mob/living/proc/get_endurance() as num
	return (endurance + src.endurance_flat) * src.endurance_mult

/// Injury load in a category (INJURY_CATEGORY_*).
/mob/living/proc/injury_load(category as num) as num
	return body ? body.injury_load(category) : 0

/// Any injury at all?
/mob/living/proc/is_injured() as num
	return body?.is_injured()

/mob/living/proc/current_pain() as num
	return body ? body.get_pain() : 0

/mob/living/proc/find_affliction(affliction_type /*: path */, location /*: /obj/item/organ|/datum/robot_component|null */ = null) as /datum/affliction
	return body?.find_affliction(affliction_type, location)

/mob/living/proc/has_affliction(affliction_type /*: path */) as num
	return body?.has_affliction(affliction_type)

/mob/living/proc/get_afflictions() as /list /*returns: list(/datum/affliction)*/
	return body?.afflictions || list()


// --- Weapon vocabulary ------------------------------------------------------------------

/// The obj_integrity damage type (BRUTE / BURN) an injury kind does to
/// objects and structures, or null when it can't harm them (pain, toxins,
/// electricity, radiation...). The one place object damage is derived.
/proc/injury_kind_obj_damage_type(kind as num) as text
	READS_FROM() // a scalar enum mapping; it reads no entity state
	switch(kind)
		if(INJURY_BLUNT, INJURY_CUT, INJURY_PIERCE)
			return BRUTE
		if(INJURY_BURN, INJURY_CORROSIVE)
			return BURN
	return null

/// The obj_integrity damage type this item does to objects (see injury_kind_obj_damage_type()).
/obj/item/proc/obj_damage_type() as text
	return injury_kind_obj_damage_type(combat_of(src).injury_kind)

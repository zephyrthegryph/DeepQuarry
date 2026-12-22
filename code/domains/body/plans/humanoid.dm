// Humanoid body plan: /mob/living/carbon/human — organic, full-body
// prosthetic (FBP), nanoform and plant alike. Parts are the mob's organs;
// each part's biology comes from the organ, so a human with a robotic arm is
// organic at the chest and synthetic at the arm.
//
// Located injuries (blunt/cut/pierce/burn/…) are resolved by the limb
// (/obj/item/organ/external/proc/receive_injury → wound afflictions).
// Injuries aimed at an internal organ become lesions on it
// (receive_organ_injury, kind → lesion through one static table).
// Systemic injuries become systemic afflictions (toxic poisoning, genetic
// damage, acute pain) or brain lesions (neural). Lack of oxygen is not an
// injury: the humanoid physiology (code/modules/body/physiology.dm) computes
// it and grows tissue hypoxia from the oxygen debt.

/mob/living/carbon/human
	body_type = /datum/body/humanoid

/datum/body/humanoid
	owner = null //: /mob/living/carbon/human|null
	plan_flag = BODY_PLAN_HUMANOID
	physiology_type = /datum/physiology/humanoid
	// Limb and organ state changes outside the body (surgery, organ procs),
	// and brainless bodies must still die.
	always_evaluate = TRUE

/datum/body/humanoid/proc/human() as /mob/living/carbon/human
	return owner

/// A humanoid body is a human's (the plan of /mob/living/carbon/human): its parts serve that human.
/datum/body/humanoid/part_owner()
	return human()

// --- Parts & biology ---------------------------------------------------------------

/datum/body/humanoid/resolve_zone(zone /*: text|/obj/item/organ|/datum/robot_component|null */) /*returns: /obj/item/organ|null */
	if(!zone)
		return null
	if(istype(zone, /obj/item/organ))
		var/obj/item/organ/O = zone
		return O.owner == owner ? O : null
	var/mob/living/carbon/human/H = owner
	var/obj/item/organ/O = H.get_organ(check_zone(zone))
	if(O)
		return O
	return H.organ_in(zone)

/datum/body/humanoid/biology_of(location /*: /obj/item/organ|/obj/item/organ/external */)
	var/obj/item/organ/O = location
	if(istype(O))
		return O.biology()
	// C10: systemic biology is the torso's biology, read from the body, so a
	// full-body prosthesis is synthetic and an assisted torso is not.
	var/mob/living/carbon/human/H = owner
	var/obj/item/organ/torso = H.organs_by_name?[BP_TORSO]
	if(torso)
		return torso.biology()
	// No torso yet (mid species setup): the chassis model is the only record.
	return H.synthetic ? BIOLOGY_SYNTHETIC : BIOLOGY_ORGANIC

/datum/body/humanoid/injury_multiplier(kind as num, location /*: /obj/item/organ/external */)
	var/mob/living/carbon/human/H = owner
	. = H.species ? H.species.injury_multiplier(kind, H) : 1
	if(H.nif)
		var/category = injury_category(kind)
		if(category == INJURY_CATEGORY_PHYSICAL && H.nif.flag_check(NIF_C_BRUTEARMOR, NIF_FLAGS_COMBAT))
			. *= 0.7
		else if(category == INJURY_CATEGORY_THERMAL && H.nif.flag_check(NIF_C_BURNARMOR, NIF_FLAGS_COMBAT))
			. *= 0.7
	if(kind == INJURY_BURN && (H.has_mutation(COLD_RESISTANCE)))
		. = 0
	. *= part_multiplier(kind, location)

/// The part's own multiplier: a limb's brute_mod for physical injury and
/// burn_mod for thermal injury (prosthetic models, species limbs).
/datum/body/humanoid/proc/part_multiplier(kind as num, obj/item/organ/external/E) as num
	if(!istype(E))
		return 1
	switch(injury_category(kind))
		if(INJURY_CATEGORY_PHYSICAL)
			return E.brute_mod
		if(INJURY_CATEGORY_THERMAL)
			return E.burn_mod
	return 1

/datum/body/humanoid/chem_heal_strength()
	var/mob/living/carbon/human/H = owner
	return H.species?.chem_strength_heal || 1

/// Natural regeneration (TREAT_REGENERATION): a living, fed body heals on
/// its own, twice as fast asleep. Scaled by the server's regeneration config.
/datum/body/humanoid/regeneration_level()
	var/mob/living/carbon/human/H = owner
	if(H.is_dead() || nutrition_of(H) < REGENERATION_STARVING_NUTRITION)
		return 0
	. = REGENERATION_BASE_LEVEL * CONFIG_GET(number/organ_regeneration_multiplier)
	if(nutrition_of(H) < REGENERATION_HUNGRY_NUTRITION)
		. *= REGENERATION_HUNGRY_MULT
	if(H.has_status(STAT_SLEEPING))
		. *= REGENERATION_SLEEP_MULT
	. *= owner.healing


// --- Injury resolution -----------------------------------------------------------------

/datum/body/humanoid/receive_injury(kind as num, amount as num, target /*: text|/obj/item/organ|/datum/robot_component|null */, datum/source, affliction_type /*: path */, flags as num)
	var/mob/living/carbon/human/H = owner
	var/obj/item/organ/part = resolve_zone(target)
	if(!part && istype(target, /obj/item/organ))
		return 0 // aimed at an organ this body no longer has
	if(!part && istext(target) && (check_zone(target) in BP_ALL))
		return 0 // aimed at a limb zone whose limb is gone: nothing there to hurt (a hit with no zone is the one that spreads)
	if(istype(part, /obj/item/organ/internal))
		return receive_organ_injury(kind, amount, part, source, affliction_type, flags)

	if(injury_is_located(kind))
		if(istype(part, /obj/item/organ/external))
			var/obj/item/organ/external/E = part
			if(affliction_type)
				var/datum/affliction/A = afflict(affliction_type, E)
				return A ? A.receive_injury(amount, kind, source) : 0
			return E.receive_injury(kind, amount, source, flags)
		return spread_located_injury(kind, amount, source, flags)

	var/systemic_biology = biology_of(null)
	switch(kind)
		if(INJURY_TOXIN)
			if((H.species.flags & NO_POISON) || systemic_biology == BIOLOGY_SYNTHETIC)
				return 0
			return systemic_injury(affliction_type || /datum/affliction/toxic_poisoning, amount, kind, source)
		if(INJURY_CELLULAR)
			if((H.species.flags & NO_DNA) || systemic_biology == BIOLOGY_SYNTHETIC)
				return 0
			. = systemic_injury(affliction_type || /datum/affliction/genetic_damage, amount, kind, source)
			if(.)
				H.genetic_damage_mutations(.)
			return
		if(INJURY_PAIN)
			if(!H.feels_pain())
				return 0
			return systemic_injury(affliction_type || /datum/affliction/acute_pain, amount, kind, source)
		if(INJURY_NEURAL)
			if(!H.should_have_organ(O_BRAIN))
				return 0
			var/obj/item/organ/internal/brain/B = H.organ_in(O_BRAIN)
			if(!B)
				return 0
			// Neural injury is brain tissue damage: a brain lesion.
			return receive_organ_injury(kind, amount, B, source, affliction_type, flags)
		if(INJURY_RADIATION)
			if(systemic_biology == BIOLOGY_SYNTHETIC)
				return 0
			return H.add_radiation(amount)
	return 0

/// Lesion kind an injury of `kind` makes on an internal organ (null = the
/// organ can't be hurt that way). Indexed by INJURY_*.
/proc/organ_lesion_for_injury(kind as num) /*returns: path*/
	var/static/list/lesion_by_kind /*: list(null|path) */ = list(
		/datum/affliction/lesion/contusion,       // blunt
		/datum/affliction/lesion/laceration,      // cut
		/datum/affliction/lesion/perforation,     // pierce (solid organs tear instead)
		/datum/affliction/lesion/contusion,       // burn
		/datum/affliction/lesion/ischemic_injury, // frostbite
		/datum/affliction/lesion/toxic_injury,    // corrosive
		/datum/affliction/lesion/contusion,       // electric
		/datum/affliction/lesion/toxic_injury,    // toxin
		/datum/affliction/lesion/toxic_injury,    // radiation
		/datum/affliction/lesion/toxic_injury,    // cellular
		/datum/affliction/lesion/contusion,       // neural
		null,                                     // pain
		/datum/affliction/lesion/toxic_injury,    // digestion
	)
	return lesion_by_kind[kind]

/// Injury aimed at an internal organ: a lesion. A lesion typepath as the
/// affliction picks the kind; any other affliction takes hold on the organ
/// alongside the default lesion for `kind`.
/datum/body/humanoid/proc/receive_organ_injury(kind as num, amount as num, obj/item/organ/internal/O, datum/source, affliction_type /*: path */, flags as num) as num
	var/lesion_type
	if(ispath(affliction_type, /datum/affliction/lesion))
		lesion_type = affliction_type
	else
		if(affliction_type)
			afflict(affliction_type, O)
		lesion_type = organ_lesion_for_injury(kind)
	if(!lesion_type)
		return 0
	return O.apply_lesion_damage(amount, lesion_type, flags & (INJURE_SILENT | INJURE_CONTINUOUS))

/datum/body/humanoid/proc/systemic_injury(affliction_type /*: path */, amount as num, kind as num, datum/source) as num
	var/datum/affliction/A = afflict(affliction_type)
	return A ? A.receive_injury(amount, kind, source) : 0

/// Located injury with no zone: spread across damageable limbs in random
/// order, like the old take_overall_damage(). Each limb applies its own part
/// multiplier (resistance-ignoring injuries skip it).
/datum/body/humanoid/proc/spread_located_injury(kind as num, amount as num, datum/source, flags as num) as num
	var/mob/living/carbon/human/H = owner
	var/list/parts /*: list(/obj/item/organ/external) */ = H.get_damageable_organs()
	. = 0
	while(length(parts) && amount > 0)
		var/obj/item/organ/external/E = pick_n_take(parts)
		var/multiplier = (flags & INJURE_IGNORE_RESISTANCE) ? 1 : part_multiplier(kind, E)
		if(multiplier <= 0)
			continue
		var/applied = E.receive_injury(kind, amount * multiplier, source, flags)
		. += applied
		amount -= applied / multiplier


// --- Vitals ------------------------------------------------------------------------------

/datum/body/humanoid/recompute_vitals()
	set_dirty(dirty & (~BODY_DIRTY_VITALS))
	var/worst_part = worst_vital_part_fraction()
	set_pain(compute_pain())
	set_consciousness(compute_consciousness(worst_part))
	set_vitality(compute_vitality(worst_part))

/// Pain: afflictions plus the raw wound load of limbs that can feel it, less
/// analgesia.
/datum/body/humanoid/proc/compute_pain() as num
	var/mob/living/carbon/human/H = owner
	if(!H.feels_pain())
		return 0
	var/raw_pain = 0
	for(var/datum/affliction/A as anything in afflictions)
		raw_pain += A.pain_contribution()
	for(var/obj/item/organ/external/E as anything in H.organs)
		if(E.is_robotic() || !E.organ_can_feel_pain())
			continue
		raw_pain += PAIN_PER_LIMB_DAMAGE * (E.get_trauma() + E.get_burn())
		if(E.is_broken())
			raw_pain += PAIN_BROKEN_BONE
		else if(E.is_dislocated())
			raw_pain += PAIN_DISLOCATION
	raw_pain *= H.species.trauma_mod
	if(H.has_status(STAT_SLURRING))
		raw_pain -= PAIN_SLURRING_RELIEF
	raw_pain += owner.pain
	return max(0, raw_pain - owner.analgesia)

/// Consciousness: 100 less affliction penalties and pain above tolerance.
/// Patients who feel no pain drop out when a vital part fails structurally.
/datum/body/humanoid/proc/compute_consciousness(worst_part as num) as num
	var/mob/living/carbon/human/H = owner
	. = 100 - owner.sedation
	for(var/datum/affliction/A as anything in afflictions)
		. -= A.consciousness_penalty()
	if(H.feels_pain())
		. -= max(0, pain - pain_tolerance())
	else if(worst_part >= VITAL_PART_CRIT_MULT)
		. = min(., CONSCIOUSNESS_THRESHOLD)

/// Vitality readout: the worst of vital-organ failure, vital-part
/// destruction, injury afflictions and lost consciousness.
/datum/body/humanoid/proc/compute_vitality(worst_part as num) as num
	var/mob/living/carbon/human/H = owner
	var/danger = worst_part / VITAL_PART_LETHAL_MULT
	for(var/obj/item/organ/internal/O as anything in H.internal_organ_list())
		if(O.vital && O.max_damage)
			danger = max(danger, O.damage / O.max_damage)
	// Only afflictions that are injuries count toward the readout; side
	// effects, interactions and GM flavour issues don't make you "hurt".
	for(var/datum/affliction/A as anything in afflictions)
		if(A.injury_category && !length(A.caused_by_chems))
			danger = max(danger, VITALITY_AFFLICTION_WEIGHT * A.severity / AFFLICTION_SEVERITY_TERMINAL)
	danger = max(danger, VITALITY_CONSCIOUSNESS_WEIGHT * clamp((100 - consciousness) / 100, 0, 1))
	return clamp(1 - danger, 0, 1)

/datum/body/humanoid/proc/pain_tolerance() as num
	var/mob/living/carbon/human/H = owner
	return H.species.total_health * PAIN_TOLERANCE_FRACTION * (H.species.crit_mod || 1)

/// Highest (trauma + burn) / max_damage across vital body parts.
/datum/body/humanoid/proc/worst_vital_part_fraction() as num
	. = 0
	var/mob/living/carbon/human/H = owner
	for(var/obj/item/organ/external/E as anything in H.organs)
		if(E.vital && E.max_damage)
			. = max(., (E.get_trauma() + E.get_burn()) / E.max_damage)

/datum/body/humanoid/is_lethal()
	var/mob/living/carbon/human/H = owner
	if(H.should_have_organ(O_BRAIN) && (!H.has_brain() || H.is_brain_dead()))
		return TRUE
	return worst_vital_part_fraction() >= VITAL_PART_LETHAL_MULT

/datum/body/humanoid/restore()
	var/mob/living/carbon/human/H = owner
	H.restore_all_organs()


// --- Human helpers ------------------------------------------------------------------------

/mob/living/carbon/human/proc/feels_pain() as num
	return can_feel_pain() || (HAS_SYNTHETIC_BIOLOGY(src) && synth_cosmetic_pain)

/// Visible limb mutation tracks genetic damage.
/mob/living/carbon/human/proc/genetic_damage_mutations(amount as num) as null
	var/cellular = injury_load(INJURY_CATEGORY_GENETIC)
	if(amount > 0 && prob(min(80, cellular + 10)))
		var/list/obj/item/organ/external/candidates = list()
		for(var/obj/item/organ/external/O in organs)
			if(!(O.status & ORGAN_MUTATED))
				candidates += O
		if(length(candidates))
			var/obj/item/organ/external/O = pick(candidates)
			O.mutate()
			to_chat(src, span_notice("Something is not right with your [O.name]..."))

/// Species immunities (mitigation stage 4). The NO_* flags are checked live
/// because traits can grant flags after setup. Graded species resistances are
/// body factors (factor_baseline STAT_INCOMING_*, stage 3).
/datum/species/proc/injury_multiplier(kind as num, mob/living/carbon/human/H) as num
	switch(kind)
		if(INJURY_TOXIN)
			if(flags & NO_POISON)
				return 0
		if(INJURY_CELLULAR)
			if(flags & NO_DNA)
				return 0
		if(INJURY_PAIN)
			if(flags & NO_PAIN)
				return 0
	return 1

// --- Body factors ---------------------------------------------------------------------------

/// The species' sources: its baseline, the tables traits and perks granted it, and the NO_PAIN grant. Read when the species changes, a trait grants or revokes
/// a table, or a flag of the species flips.
/datum/body/humanoid/sync_species_factors()
	var/mob/living/carbon/human/H = owner
	var/datum/species/S = H.species
	set_factor_source(FACTOR_SOURCE_SPECIES, S?.factor_baseline)
	var/list/kept /*: list(text) */ = list()
	for(var/alist/table as anything in S?.granted_factors)
		var/key = "[FACTOR_SOURCE_GRANT][length(kept) + 1]"
		kept += key
		set_factor_source(key, table)
	drop_factor_sources(FACTOR_SOURCE_GRANT, kept)
	// P2-S4: the NO_PAIN species flag is a grant of STAT_PAIN_IMMUNITY, so every
	// can_feel_pain() caller (and any factor reader) sees it the same way.
	var/static/alist/no_pain_grant /*: alist(num = num) */ = alist(STAT_PAIN_IMMUNITY = 1)
	set_factor_source(FACTOR_SOURCE_NO_PAIN, (S && (S.flags & NO_PAIN)) ? no_pain_grant : null)
	sync_worn_factors() // the species' item_slowdown_mod scales what the carried items add

/// The current form's table (a form is worn until another replaces it).
/datum/body/humanoid/sync_form_factors()
	var/mob/living/carbon/human/H = owner
	var/datum/form/F = H.current_form()
	set_factor_source(FACTOR_SOURCE_FORM, F?.factors)

/// Equipment worn outside the hands (the worn slots, BODY_SLOT_WORN, code/modules/body/slots.dm: the same set the worn protection cache reads): one source per
/// item that has a table.
/datum/body/humanoid/sync_worn_factors()
	var/mob/living/carbon/human/H = owner
	var/list/kept /*: list(text) */ = list()
	var/mod = H.species?.item_slowdown_mod
	if(isnull(mod))
		mod = 1
	var/obj/item/stored = H.get_equipped_item(SLOT_ID_SUIT_STORAGE) // worn, but never encumbering
	for(var/obj/item/I as anything in H.body_slot_items(BODY_SLOT_WORN))
		if(!worn_of(I).worn_factors)
			continue
		var/alist/table = worn_of(I).worn_factors
		if(table[STAT_ITEM_ENCUMBRANCE])
			table = alist()
			for(var/stat in worn_of(I).worn_factors)
				table[stat] = worn_of(I).worn_factors[stat]
			table[STAT_ITEM_ENCUMBRANCE] = (I == stored) ? 0 : worn_encumbrance(worn_of(I).worn_factors[STAT_ITEM_ENCUMBRANCE], mod)
		var/key = "[FACTOR_SOURCE_WORN][handle_text(handle_of(I))]"
		kept += key
		set_factor_source(key, table)
	// A held item adds its encumbrance only when it slows the carrier.
	for(var/hand in list(SLOT_ID_HAND_L, SLOT_ID_HAND_R))
		var/obj/item/held = H.get_equipped_item(hand)
		if(!istype(held) || held.worn_factor(STAT_ITEM_ENCUMBRANCE) <= 0)
			continue
		var/key = "[FACTOR_SOURCE_WORN][handle_text(handle_of(held))]"
		kept += key
		set_factor_source(key, alist(STAT_ITEM_ENCUMBRANCE = held.worn_factor(STAT_ITEM_ENCUMBRANCE) * mod))
	drop_factor_sources(FACTOR_SOURCE_WORN, kept)

/// What a worn item's encumbrance `value` adds to its wearer whose species scales item slowdown by `mod` (HIGHER = SLOWER). A slowdown is scaled by the
/// mod, a speed-up is left alone; the negative-mod branches are for admin-edited species.
/proc/worn_encumbrance(value as num, mod as num) as num
	if(value > 0 && mod > 0)
		return value * mod
	if(mod < 0 && value < 0)
		return -(value * mod)
	if(mod < 0 && value > 0)
		return value + mod // adding a negative: a 5 slowdown rigsuit gives 5 - X, not 5 * X
	return value

/// The species' analgesic sensitivity (chem_strength_pain) scales every
/// reagent's analgesia: the extra share is a part of the reagent's dose record.
/datum/body/humanoid/strength_table(alist/table)
	var/mob/living/carbon/human/H = owner
	var/strength = H.species?.chem_strength_pain
	var/analgesia = table[STAT_ANALGESIA]
	if(analgesia && !isnull(strength) && strength != 1)
		return alist(STAT_ANALGESIA = analgesia * (strength - 1))
	return null

/// Grant a factor table (a trait's or perk's) to this species instance.
/datum/species/proc/grant_factors(alist/table /*: alist(num = num) */) as null
	if(!length(table))
		return
	LAZYINITLIST(granted_factors)
	set_granted_factors_at(++granted_factors.len, table)

/datum/species/proc/revoke_factors(alist/table /*: alist(num = num) */) as null
	if(!granted_factors)
		return
	remove_granted_factors(list(table))
	UNSETEMPTY(granted_factors)

/// The species' own value of a factor (baseline plus traits), without any
/// other source. Feral movement compresses everything above it.
/datum/species/proc/baseline_factor(id as num) as num
	var/list/tables = list(factor_baseline)
	for(var/alist/table as anything in granted_factors)
		tables += list(table)
	return stat_fold_tables(id, tables)

/// Life() applies humanoid unconsciousness itself (with its blinding / crit
/// HUD bookkeeping); evaluate_status only handles death here.
/datum/body/humanoid/update_consciousness()
	return

/// Humanoid load: limb wounds for physical/thermal, brain integrity for
/// neural, affliction severity for everything else.
/datum/body/humanoid/injury_load(category as num)
	var/mob/living/carbon/human/H = owner
	switch(category)
		if(INJURY_CATEGORY_PHYSICAL)
			. = 0
			for(var/obj/item/organ/external/E as anything in H.organs)
				. += E.get_trauma()
			return
		if(INJURY_CATEGORY_THERMAL)
			. = 0
			for(var/obj/item/organ/external/E as anything in H.organs)
				. += E.get_burn()
			return
		if(INJURY_CATEGORY_NEURAL)
			var/obj/item/organ/internal/brain/B = H.organ_in(O_BRAIN)
			return B ? B.damage : (H.should_have_organ(O_BRAIN) ? 200 : 0)
	return ..()

/datum/body/humanoid/is_injured()
	return ..() || injury_load(INJURY_CATEGORY_PHYSICAL) || injury_load(INJURY_CATEGORY_THERMAL)


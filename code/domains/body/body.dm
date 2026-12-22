// /datum/body — every /mob/living has exactly one. It owns the mob's
// afflictions, turns injuries into afflictions, applies treatment, computes
// vitals and decides consciousness and death.
//
// Subtypes are body PLANS (humanoid / simple / robot / ai); see
// doc/body_architecture.md. The mob picks its plan with `body_type`.
//
// Invalidation: one bitfield, `dirty` (BODY_DIRTY_*). Anything that changes
// what the body would compute calls invalidate(); the work runs once, on the
// next tick or the next query.

/mob/living
	/// The mob's body. Created in Initialize(); never null on a live mob.
	var/datum/body/body
	/// Body plan used for this mob type.
	var/body_type = /datum/body/simple //: path /datum/body
	/// Toughness: how much injury load this mob can carry (simple plan), or
	/// the reference scale for its vitality readouts (other plans). Tuned per
	/// subtype. Body factors adjust it (STAT_ENDURANCE_FLAT / STAT_ENDURANCE_MULT).
	var/endurance = DEFAULT_ENDURANCE as num
	/// What the mob's body is made of when it has no per-part biology (simple
	/// mobs, bots). Humanoids resolve biology per organ instead.
	var/biology = BIOLOGY_ORGANIC as num

/// Systemic biology (BIOLOGY_* flags). Non-living mobs have no body: organic.
/mob/proc/biology() as num
	return BIOLOGY_ORGANIC

/// Systemic biology, read from the body: the ONLY answer to "is this mob a
/// machine?" (P2-S1). Simple plans answer from the `biology` var; the humanoid
/// plan answers from the torso.
/mob/living/biology()
	return body ? body.biology_of(null) : biology

/// Any reagent holder owned by this mob changed: the treatment snapshot and
/// the chem-caused afflictions are stale. The factors follow the doses at once
/// (settle_reagent_factors(): each factor reagent has a dose record that reads its volume).
/mob/living/on_reagent_change(changetype /*: num */)
	. = ..()
	if(!body)
		return
	body.reagent_change_pending = TRUE
	var/domains = BODY_DIRTY_TREATMENT | BODY_DIRTY_CHEMS
	var/already_dirty = (body.dirty & domains) == domains
	body.invalidate(domains)
	// invalidate() wakes the owner only for a newly dirtied domain. These two are consumed lazily by whatever reads them (a mob nothing reads for
	// may carry them for good), and a reagent change still wakes the life steps that metabolise, feed and age the doses.
	if(already_dirty)
		PUBLISH_CHANGE(src, MOB_KEY_HEALTH)
	// The factors follow a reagent the moment its holder changes: the volumes are read and the dose records follow now.
	body.settle_reagent_factors()

/datum/body
	/// The mob this body belongs to.
	var/mob/living/owner
	/// Every affliction on this body, flat. Lazy.
	var/list/afflictions //: list(/datum/affliction)
	/// Affliction type -> list of the afflictions' slots (afflictions_of_type() reads them back). Lazy; kept in sync with `afflictions`.
	var/list/afflictions_by_type //: list(path = list(null|num)|null|num)
	/// Part (organ / robot component) slot -> list of the slots of the afflictions located on it (afflictions_at() reads them back).
	/// Lazy; systemic afflictions (null location) are not indexed.
	var/alist/afflictions_by_location //: alist(num = list(/datum/affliction))

	// --- Cached vitals (recomputed by recompute_vitals, read by queries) ---
	/// Pain after analgesia.
	var/pain = 0 as num
	/// 100 = fully alert; <= CONSCIOUSNESS_THRESHOLD = unconscious.
	var/consciousness = 100 as num
	/// 0..1 fraction of wellness left.
	var/vitality = 1 as num
	/// BODY_DIRTY_* domains awaiting recomputation.
	var/dirty = BODY_DIRTY_ALL as num
	/// BODY_PLAN_* flag for this plan (see /datum/affliction/var/body_plans).
	var/plan_flag = BODY_PLAN_SIMPLE as num
	/// Re-evaluate every tick even with no afflictions (humanoids: limb and
	/// organ state changes outside the body, and brainless bodies must die).
	var/always_evaluate = FALSE as num

	// --- Treatment snapshot (rebuilt when BODY_DIRTY_TREATMENT is set) ---
	/// TREAT_* -> level this tick. Null when nothing treats the body.
	var/list/treatment_snapshot //: list(text = num)
	/// Reagent ID -> total volume across the mob's holders. Null when empty.
	var/list/reagent_volumes //: list(text = num)
	/// Reagent ID -> product of every affliction's interferes_with factor for
	/// it (drug-interaction markers). Null when nothing interferes.
	var/list/reagent_interference //: list(text = num)
	/// clock_now(CLOCK_BIO) when regeneration was last read into the snapshot, or null.
	var/tmp/regeneration_read_at as num|null

	// --- Metabolism ---
	/// Stored food energy, [0, owner's max_nutrition]. Written only by the owner's set_nutrition(); read nutrition_of(owner).
	var/food_energy = 0 as num
	/// How fast the body burns it (a species sets it; DEFAULT_HUNGER_FACTOR otherwise).
	var/hunger_rate = DEFAULT_HUNGER_FACTOR as num

/datum/body/New(mob/living/new_owner)
	..()
	rel_set(src, nameof(owner), new_owner)
	food_energy = new_owner ? new_owner.starting_nutrition() : 0
	if(physiology_type)
		rel_set(src, nameof(physiology), new physiology_type(src))

/// Afflictions leave through remove_affliction(), so their on_removed()
/// hooks and signals run, then are deleted.

// each affliction is removed (symptoms end) before it is deleted. When the owner itself is being
// deleted there is nobody to resolve symptoms on, wake or signal (audit C24): the afflictions are
// only unlinked.
/datum/body/on_destroy(force as num)
	var/owner_leaving = !owner || QDELETED(owner)
	for(var/datum/affliction/A as anything in afflictions?.Copy())
		if(owner_leaving)
			unlink_affliction(A)
		else
			remove_affliction(A)
		destroyed(A)
	..()

/// Mark `domains` (BODY_DIRTY_*) stale.
/datum/body/proc/invalidate(domains as num) as null
	// The physiology reads organs.
	if(domains & BODY_DIRTY_ORGANS)
		domains |= BODY_DIRTY_PHYSIOLOGY
	var/gained = domains & ~dirty
	set_dirty(dirty | domains)
	// Only a newly dirtied domain wakes the owner: bits already dirty have woken it and are
	// still waiting to be consumed.
	if(gained && owner)
		PUBLISH_CHANGE(owner, MOB_KEY_HEALTH)

// --- Affliction bookkeeping -------------------------------------------------

/// The only way an affliction joins a body. `location` is the part it sits
/// on (organ / robot component) or null for systemic afflictions.
/datum/body/proc/add_affliction(datum/affliction/A, location /*: /obj/item/organ|/datum/robot_component|null */ = null) as num
	if(!A || A.body == src)
		return FALSE
	rel_set(A, nameof(A.body), src)
	rel_set(A, nameof(A.owner), owner)
	rel_set(A, nameof(A.location), location)
	// The body owns its afflictions. One carried in from elsewhere (an organ's
	// detached_afflictions) is detached from that holder first.
	var/datum/previous_holder = owner_of(A)
	if(previous_holder && previous_holder != src)
		own_take_member(previous_holder, A.own_slot, A)
	rel_add(src, nameof(afflictions), A)
	LAZYADDASSOCLIST(afflictions_by_type, A.type, SLOT(A))
	if(location)
		if(!afflictions_by_location)
			set_afflictions_by_location(alist()) // keyed by the location's slot, a number: an alist
		LAZYADDASSOCLIST(afflictions_by_location, slot_of(location), SLOT(A))
	// Interference markers live on afflictions: the snapshot folds them in.
	invalidate(BODY_DIRTY_VITALS | BODY_DIRTY_TREATMENT)
	A.on_added()
	PUBLISH(owner, body_afflictions_changed, affliction = A, added = TRUE)
	return TRUE

/// The only way an affliction leaves a body (cure, organ removal, heal-all).
/datum/body/proc/remove_affliction(datum/affliction/A) as num
	if(!A || A.body != src)
		return FALSE
	// Detached, not deleted: the caller deletes it or hands it on (detach_part()).
	own_take_member(src, nameof(afflictions), A)
	LAZYREMOVEASSOC(afflictions_by_type, A.type, SLOT_KNOWN(A))
	if(A.location)
		LAZYREMOVEASSOC(afflictions_by_location, slot_known(A.location), SLOT_KNOWN(A))
	invalidate(BODY_DIRTY_VITALS | BODY_DIRTY_TREATMENT)
	A.on_removed()
	rel_clear(A, nameof(A.body))
	rel_clear(A, nameof(A.owner))
	PUBLISH(owner, body_afflictions_changed, affliction = A, added = FALSE)
	return TRUE

/// Teardown only: drop `A` from the indexes with no hooks, invalidation, wake or signal. For a
/// body whose owner is being deleted (on_destroy()).
/datum/body/proc/unlink_affliction(datum/affliction/A) as num
	if(!A || A.body != src)
		return FALSE
	own_take_member(src, nameof(afflictions), A)
	LAZYREMOVEASSOC(afflictions_by_type, A.type, SLOT_KNOWN(A))
	if(A.location)
		LAZYREMOVEASSOC(afflictions_by_location, slot_known(A.location), SLOT_KNOWN(A))
	A.set_active_symptoms(null)
	rel_clear(A, nameof(A.body))
	rel_clear(A, nameof(A.owner))
	return TRUE

/// First affliction of exactly `affliction_type` (optionally at `location`).
/datum/body/proc/find_affliction(affliction_type /*: path */, location /*: /obj/item/organ|/datum/robot_component|null */ = null) as /datum/affliction
	for(var/datum/affliction/A as anything in afflictions_of_type(affliction_type))
		if(!location || A.location == location)
			return A
	return null

/// The afflictions of exactly `affliction_type`, as a new list.
/datum/body/proc/afflictions_of_type(affliction_type /*: path */) as /list /*returns: list(/datum)*/
	return slot_datums(afflictions_by_type?[affliction_type])

/datum/body/proc/has_affliction(affliction_type /*: path */) as num
	return length(afflictions_by_type?[affliction_type]) > 0

/// Every affliction that is `affliction_type` or a subtype of it.
/datum/body/proc/afflictions_of(affliction_type /*: path */) as /list /*returns: list(/datum/affliction)*/
	. = list()
	for(var/datum/affliction/A as anything in afflictions)
		if(istype(A, affliction_type))
			. += A

/// Afflictions located on `location` (a copy: safe to modify the body while
/// iterating it). O(1) lookup through afflictions_by_location.
/datum/body/proc/afflictions_at(location /*: /obj/item/organ|/datum/robot_component|null */) /*returns: list(/datum/affliction)*/
	if(!location)
		. = list()
		for(var/datum/affliction/A as anything in afflictions)
			if(!A.location)
				. += A
		return
	return slot_datums(afflictions_by_location?[slot_known(location)])

/// Find-or-create: the canonical way code gives a body an affliction.
/// Idempotent per (type, location). Returns the affliction.
/datum/body/proc/afflict(affliction_type /*: path */, location /*: /obj/item/organ|/datum/robot_component|null */ = null, severity = 0 as num) as /datum/affliction
	if(!ispath(affliction_type, /datum/affliction))
		return null
	var/datum/affliction/proto = proto_of(affliction_type)
	// C9: a whole-body condition exists once, wherever its causes put it.
	var/list/same_type = afflictions_of_type(affliction_type)
	var/datum/affliction/A = proto.systemic_singleton ? (length(same_type) ? same_type[1] : null) : find_affliction(affliction_type, location)
	if(A)
		if(severity)
			A.adjust_severity(severity)
		return A
	if(!proto.can_afflict(src, location))
		return null
	A = new affliction_type(location)
	add_affliction(A, location)
	// C22: an explicit severity wins; otherwise the type's initial_severity, through the setter.
	if(severity)
		A.set_severity(severity)
	else if(A.initial_severity)
		A.set_severity(A.initial_severity)
	return A

/// Remove every affliction: admin heal, resleeve, rejuvenate.
/datum/body/proc/clear_afflictions() as null
	physiology?.set_debt(0)
	for(var/datum/affliction/A as anything in afflictions?.Copy())
		A.cure()

// --- Biology ----------------------------------------------------------------

/// Biology of a part (or of the whole body when `location` is null).
/datum/body/proc/biology_of(location /*: /obj/item/organ|/datum/robot_component|null */) as num
	return owner.biology

// --- Injury / treatment entry points (overridden per plan) ----------------------

/// Multiplier applied to an injury of `kind` at `location` before armour:
/// species / biology immunities and the part's own multiplier. 0 = immune.
/datum/body/proc/injury_multiplier(kind as num, location /*: /obj/item/organ/external */) as num
	return 1

/// Resolve a mitigated injury into afflictions. Returns the amount applied.
/// `target` is a zone, a limb, an internal organ or a robot component.
/datum/body/proc/receive_injury(kind as num, amount as num, target /*: text|/obj/item/organ|/datum/robot_component|null */, datum/source, affliction_type /*: path */, flags as num) as num
	return 0

/// Resolve the part a target (zone / organ / component) refers to on this plan.
/datum/body/proc/resolve_zone(zone /*: text|num|/obj/item/organ|/datum/robot_component|null */) as /datum /*returns: /obj/item/organ|/datum/robot_component|null */
	return null

/// Instant treatment by mechanism: the ONLY heal path. Every affliction (at
/// `target`, if given) whose treatment_rate(tag) is non-zero receives
/// `amount` × rate through receive_tagged_treatment(). Budgeted afflictions
/// (limb wounds) share one `amount` between them. Returns the amount treated.
/datum/body/proc/mend(tag as text, amount as num, target /*: text|/obj/item/organ */ = null) as num
	if(amount <= 0 || !LAZYLEN(afflictions))
		return 0
	var/list/candidates /*: list(/datum/affliction) */ = afflictions
	if(target)
		var/location = resolve_zone(target)
		if(!location)
			return 0
		candidates = afflictions_at(location)
		if(!length(candidates))
			return 0
	var/tag_biology = treatment_tag_biology(tag)
	var/budget = amount
	. = 0
	for(var/datum/affliction/A as anything in candidates.Copy())
		if(A.body != src)
			continue // cured by an earlier treatment's cascade
		var/rate = A.treatment_rate(tag)
		if(!rate || !(biology_of(A.location) & tag_biology))
			continue
		if(!A.shares_mend_budget)
			. += A.receive_tagged_treatment(tag, amount * rate, FALSE)
			continue
		if(budget <= 0)
			continue
		var/treated = A.receive_tagged_treatment(tag, budget * rate, FALSE)
		budget -= treated / rate
		. += treated
	if(.)
		on_status_changed()

// --- Treatment snapshot ------------------------------------------------------------

/// Continuous treatment levels this tick, TREAT_* -> level (null = none).
/// Built once per tick (and again only if reagents change): reagents at their
/// dose scale × drug interference × species chem strength, plus natural
/// regeneration.
/datum/body/proc/treatment_levels() as /list /*returns: list(text = num)*/
	if(dirty & BODY_DIRTY_TREATMENT)
		build_treatment_snapshot()
	refresh_regeneration()
	return treatment_snapshot

/// Natural regeneration depends on sleep and nutrition, which change without touching the
/// reagent snapshot. It is re-read at most once per biological instant (clock_now(CLOCK_BIO),
/// which stasis stops) and patched into the snapshot, so ticking bodies no longer rebuild the
/// whole treatment snapshot every cycle (audit C11).
/datum/body/proc/refresh_regeneration() as null
	var/now = owner ? clock_now(owner, CLOCK_BIO) : 0
	if(now == regeneration_read_at)
		return
	regeneration_read_at = now
	var/regeneration = regeneration_level()
	if(regeneration > 0)
		set_treatment_snapshot_at(TREAT_REGENERATION, regeneration)
	else if(treatment_snapshot)
		remove_treatment_snapshot(TREAT_REGENERATION)
		UNSETEMPTY(treatment_snapshot)

/// Total volume of `reagent_id` across the mob's holders (snapshot).
/datum/body/proc/reagent_volume(reagent_id as text) as num
	if(dirty & BODY_DIRTY_TREATMENT)
		build_treatment_snapshot()
	return reagent_volumes?[reagent_id] || 0

/// Product of every `interferes_with[reagent_id]` factor on the body's
/// afflictions (drug-interaction markers). 1.0 when nothing interferes.
/datum/body/proc/reagent_cure_modifier(reagent_id as text) as num
	if(dirty & BODY_DIRTY_TREATMENT)
		build_treatment_snapshot()
	var/factor = reagent_interference?[reagent_id]
	return isnull(factor) ? 1.0 : factor

/datum/body/proc/build_treatment_snapshot() as null
	set_dirty(dirty & (~BODY_DIRTY_TREATMENT))
	set_treatment_snapshot(null)
	set_reagent_interference(null)
	refresh_reagent_volumes()

	for(var/datum/affliction/A as anything in afflictions)
		for(var/reagent_id in A.interferes_with)
			LAZYINITLIST(reagent_interference)
			var/current = reagent_interference[reagent_id]
			set_reagent_interference_at(reagent_id, (isnull(current) ? 1 : current) * A.interferes_with[reagent_id])

	if(reagent_volumes)
		var/strength = chem_heal_strength()
		var/list/table /*: list(text = list(text = num)) */ = GLOBAL_TABLE_GET(reagent_tag_table)
		for(var/reagent_id in reagent_volumes)
			var/list/tags /*: list(text = num) */ = table[reagent_id]
			if(!tags)
				continue
			if(!reagent_acts_on(reagent_id, owner))
				continue
			var/scale = chem_dose_scale(reagent_volumes[reagent_id])
			if(scale <= 0)
				continue
			var/interference = reagent_interference?[reagent_id]
			if(!isnull(interference))
				scale *= interference
			scale *= strength
			for(var/tag in tags)
				LAZYINITLIST(treatment_snapshot)
				set_treatment_snapshot_at(tag, min(treatment_snapshot[tag] + tags[tag] * scale, CHEM_DOSE_CAP))

	// Regeneration is patched in on read (refresh_regeneration()); force a re-read.
	regeneration_read_at = null
	sync_reagent_doses()

/// Reagent ID -> volume across every holder the mob metabolises from, or
/// null when there are none. `reuse` (the previous result) is emptied and refilled
/// instead of allocating a new list each metabolism tick.
/datum/body/proc/collect_reagent_volumes(list/reuse /*: list(text = num) */) as /list /*returns: list(text = num)*/
	reuse?.Cut()
	var/list/volumes = reuse
	if(iscarbon(owner))
		// A carbon's `reagents` IS its bloodstream: count it once.
		var/mob/living/carbon/C = owner
		volumes = add_holder_volumes(volumes, C.bloodstr)
		volumes = add_holder_volumes(volumes, C.ingested)
		// B1: topicals on the skin treat too (a salve works where it sits).
		volumes = add_holder_volumes(volumes, C.touching)
		if(owner.reagents != C.bloodstr)
			volumes = add_holder_volumes(volumes, owner.reagents)
	else
		volumes = add_holder_volumes(volumes, owner.reagents)
	return length(volumes) ? volumes : null

/datum/body/proc/add_holder_volumes(list/volumes /*: list(text = num) */, datum/reagents/holder) as /list /*returns: list(text = num)*/
	if(!holder?.total_volume)
		return volumes
	for(var/datum/reagent/R as anything in holder.reagent_list)
		LAZYINITLIST(volumes)
		volumes[R.id] += R.volume
	return volumes

/// Species / trait potency of reagent-driven treatment.
/datum/body/proc/chem_heal_strength() as num
	return 1

/// Natural regeneration level (TREAT_REGENERATION). Plans that heal on their
/// own override this; 0 = none.
/datum/body/proc/regeneration_level() as num
	return 0

// --- Life ---------------------------------------------------------------------------

/// Called once per Life tick. Healthy bodies return immediately.
/datum/body/proc/life_tick() as null
	if(factor_effects_due())
		tick_factor_effects()
	if(!always_evaluate && !LAZYLEN(afflictions) && !(dirty & BODY_DIRTY_VITALS))
		return
	// A cycle the stasis clock paused: afflictions hold still (advance_stasis()).
	if(stasis_paused)
		return
	for(var/datum/affliction/A as anything in afflictions?.Copy())
		if(A.body == src)
			A.tick()
	recompute_vitals()
	evaluate_status()

/// Something changed outside the tick (injury, treatment): mark the vitals
/// stale and run the cheap death check now, so death isn't a tick late. The
/// full recompute runs on the next tick or query.
/datum/body/proc/on_status_changed() as null
	invalidate(BODY_DIRTY_VITALS)
	check_death()

/// Recompute the cached vitals if something invalidated them.
/datum/body/proc/ensure_vitals() as null
	if(dirty & BODY_DIRTY_VITALS)
		recompute_vitals()

/// Brings every cache a question reads up to date (the owner's settle_for_reads()).
/datum/body/proc/settle() as null
	ensure_vitals()

/datum/body/proc/recompute_vitals() as null
	set_dirty(dirty & (~BODY_DIRTY_VITALS))
	set_pain(0)
	set_consciousness(100)
	set_vitality(1)

/// TRUE when a hook on the owner takes the status question over: the body is held alive (a dormant nanoform core) and neither death nor
/// unconsciousness is asked. A question, not a change: the action ends refused for whoever listens for that.
/datum/body/proc/status_held() as num
	var/datum/act/body_status/question = ACT_ATTEMPT(owner, body_status)
	if(ACT_REFUSED_BY(question))
		return TRUE
	act_cancel(question)
	return FALSE

/// Apply death / consciousness from the cached vitals.
/datum/body/proc/evaluate_status() as null
	if(owner.is_dead() || in_godmode(owner))
		return
	if(status_held())
		if(has_trait(owner, TRAIT_CRITICAL_CONDITION))
			remove_trait(owner, TRAIT_CRITICAL_CONDITION, STAT_TRAIT)
		return
	if(is_lethal())
		owner.death()
		return
	update_consciousness()

/// Death only; no consciousness. Returns TRUE if the mob died.
/datum/body/proc/check_death() as num
	if(owner.is_dead() || in_godmode(owner))
		return FALSE
	if(!is_lethal())
		return FALSE
	if(status_held())
		return FALSE
	owner.death()
	return TRUE

/// Are this body's injuries lethal? A question about damage, not about stat: the mob may still be
/// alive (death is applied on the next status check) or already dead. Ask the mob's vital-state
/// predicates (is_dead(), is_dying(), vital_band(); code/domains/body/vital_state.dm) for stat.
/datum/body/proc/is_lethal() as num
	return FALSE

/datum/body/proc/is_unconscious() as num
	if(status_held())
		return FALSE
	ensure_vitals()
	return consciousness <= CONSCIOUSNESS_THRESHOLD

/// Apply unconsciousness from vitals. Plans without consciousness (simple)
/// override to do nothing.
/datum/body/proc/update_consciousness() as null
	if(is_unconscious())
		if(!has_trait(owner, TRAIT_CRITICAL_CONDITION))
			add_trait(owner, TRAIT_CRITICAL_CONDITION, STAT_TRAIT)
		owner.status_at_least(STAT_PARALYZED, 3)
		owner.status_at_least(STAT_SLEEPING, 3)
		owner.set_stat(UNCONSCIOUS)
	else if(has_trait(owner, TRAIT_CRITICAL_CONDITION))
		remove_trait(owner, TRAIT_CRITICAL_CONDITION, STAT_TRAIT)

// --- Queries ----------------------------------------------------------------------------

/// Total load (points) of afflictions in an injury category. Load plans
/// return points; severity plans return summed severity.
/datum/body/proc/injury_load(category as num) as num
	. = 0
	for(var/datum/affliction/A as anything in afflictions)
		if(A.injury_category == category)
			. += A.load_value()

/datum/body/proc/is_injured() as num
	for(var/datum/affliction/A as anything in afflictions)
		if(A.injury_category)
			return TRUE
	return FALSE

/datum/body/proc/get_vitality() as num
	ensure_vitals()
	return vitality

/datum/body/proc/get_pain() as num
	ensure_vitals()
	return pain

/datum/body/proc/get_consciousness() as num
	ensure_vitals()
	return consciousness

// The one revive path. A dead mob becomes alive only through return_from_death(); death goes
// through the sealed /mob/proc/death() pipeline (code/modules/mob/death.dm). /mob/living/set_stat()
// refuses DEAD -> alive anywhere else, and tools/ci/check_grep.sh rejects the hand-rolled
// list swaps (dead_mob_list -=, living_mob_list +=, timeofdeath = 0).

/// Can this mob come back? Returns null when it can, or the reason it can't (a short string).
/// REVIVE_IGNORE_WINDOW skips the revival window (brain decay, brain stem, husk, vital organs);
/// lethal injuries always refuse.
/mob/living/proc/can_return_from_death(flags = NONE as num) as text
	if(QDELETED(src))
		return "deleted"
	if(stat != DEAD)
		return "not dead"
	if(body?.is_lethal())
		return "lethal injuries"
	if(!(flags & REVIVE_IGNORE_WINDOW))
		var/window = revival_window_refusal()
		if(window)
			return window
	return null

/// Why the revival window is closed for this mob, or null if it is open. Subtypes with a brain
/// or other time-limited organs override.
/mob/living/proc/revival_window_refusal() as text
	return null

/mob/living/carbon/human/revival_window_refusal()
	if(should_have_organ(O_BRAIN))
		var/obj/item/organ/internal/brain/brain = organ_in(O_BRAIN)
		if(!brain)
			return "no brain"
		if(istype(brain)) // Some species have 'brains' that aren't brains and have no decay timer.
			if(brain.is_brain_dead())
				return "brain dead"
			if(brain.defib_window_left() <= 0)
				return "brain decayed"
	if(HUSK in mutations)
		return "husked"
	if(!STATE_GET(src, human_misc, can_defib))
		return "brain stem"
	var/bad_vital_organ = check_vital_organs()
	if(bad_vital_organ)
		return "[bad_vital_organ] failed"
	return null

/// Deciseconds of biological time left to revive this dead mob, or null when nothing limits it.
/mob/living/proc/revival_window_left() as num
	return null

/mob/living/carbon/human/revival_window_left()
	var/obj/item/organ/internal/brain/brain = organ_in(O_BRAIN)
	return istype(brain) ? brain.defib_window_left() : null

/// The defib window stops running down (and starts recovering) at revival (audit D10).
/mob/living/carbon/human/on_revived(reason as text, datum/source)
	. = ..()
	var/obj/item/organ/selected_organ = organ_in(O_BRAIN)
	if(istype(selected_organ, /obj/item/organ/internal/brain))
		var/obj/item/organ/internal/brain/brain = selected_organ
		brain.sync_defib_window()

/// REVIVE_RESTORE: rebuild what would refuse a revival. The base mob has nothing to rebuild.
/mob/living/proc/restore_for_revival() as null
	log_game("REVIVE RESTORE: [key_name(src)] ([type]) rebuilt for revival.")

/// Humans: replace missing vital organs, clear brain death, decay, husking and brain-stem damage.
/mob/living/carbon/human/restore_for_revival()
	..()
	for(var/organ_tag in species.has_organ)
		var/organ_type = species.has_organ[organ_tag]
		var/obj/item/organ/prototype /*: path /obj/item/organ */ = organ_type
		if(!initial(prototype.vital) || organ_in(organ_tag))
			continue
		// Born inside us, the organ places itself (ledger attach hook); set_organ_tag() rekeys
		// its slot and our caches when the species files it under a non-default tag.
		var/obj/item/organ/O = new organ_type(src, 1)
		if(O.organ_tag != organ_tag)
			O.set_organ_tag(organ_tag)
		log_game("REVIVE RESTORE: [key_name(src)] regrew missing vital organ [organ_tag].")
	restore_all_organs()
	for(var/obj/item/organ/internal/I in internal_organ_list())
		I.rejuvenate()
	var/obj/item/organ/selected_organ = organ_in(O_BRAIN)
	if(istype(selected_organ, /obj/item/organ/internal/brain))
		var/obj/item/organ/internal/brain/brain = selected_organ
		brain.set_status(brain.status & ~ORGAN_DEAD)
		brain.set_damage(0)
		brain.reset_defib_window()
	remove_mutation(HUSK)
	set_status_flags(status_flags & ~DISFIGURED)
	STATE_SET(src, human_misc, can_defib, TRUE)

/// Vore reform: the stored body comes back fully restored, never refused. Rebuild what would
/// refuse (REVIVE_RESTORE), revive through the one path, then heal to rejuvenate level.
/mob/living/carbon/human/proc/reform_restore(reason as text, datum/source) as null
	if(stat == DEAD)
		var/revived = return_from_death(reason, source, REVIVE_RESTORE | REVIVE_IGNORE_WINDOW | REVIVE_HEAL)
		if(revived != TRUE)
			stack_trace("reform of [key_name(src)] refused despite REVIVE_RESTORE: [revived]")
	rejuvenate()

/// The only way a dead mob becomes alive. Returns TRUE on success, or the refusal reason (a
/// string) from can_return_from_death(). `reason` is logged; `source` is what did it (defib,
/// spell, admin, reagent). `flags` are REVIVE_* (code/defines/content/vital_state.dm).
/mob/living/proc/return_from_death(reason as text, datum/source, flags = NONE as num) as num|text
	// 0. A refusal has no side effects: what no healing could change is refused before any is done.
	var/early_refusal = QDELETED(src) ? "deleted" : (stat != DEAD ? "not dead" : null)
	if(early_refusal)
		log_game("REVIVE REFUSED: [key_name(src)] by [source ? "[source] ([source.type])" : "nothing"] ([reason]): [early_refusal].")
		return early_refusal

	// 1. Rebuild and heal first when asked.
	if((flags & REVIVE_RESTORE) && stat == DEAD && !QDELETED(src))
		restore_for_revival()
	if(flags & (REVIVE_HEAL | REVIVE_RESTORE))
		fully_heal()

	// 2. Eligibility.
	var/refusal = can_return_from_death(flags)
	if(refusal)
		log_game("REVIVE REFUSED: [key_name(src)] by [source ? "[source] ([source.type])" : "nothing"] ([reason]): [refusal].")
		return refusal

	// 3. Lists and time of death.
	registry_leave(REGISTRY_DEAD_MOBS, src)
	registry_join(REGISTRY_LIVING_MOBS, src)
	if(!(flags & REVIVE_KEEP_TIMEOFDEATH))
		COOLDOWN_RESET(src, timeofdeath)
		STATE_SET(src, living_misc, tod, null)
	STATE_SET(src, breath_hazard, failed_last_breath, 0)

	// 4. The one stat transition back.
	STATE_SET(src, living_misc, revival_in_progress, TRUE)
	set_stat((flags & REVIVE_UNCONSCIOUS) ? UNCONSCIOUS : CONSCIOUS)
	STATE_SET(src, living_misc, revival_in_progress, FALSE)
	body?.on_status_changed()

	// 5. Undo what death() did to the senses and screen.
	sight = initial(sight)
	see_in_dark = initial(see_in_dark)
	see_invisible = initial(see_invisible)
	ai_brain?.go_wake()
	reload_fullscreen()
	reset_perspective()
	update_canmove()
	flag_hud_update(HEALTH_HUD)
	flag_hud_update(STATUS_HUD)
	flag_hud_update(LIFE_HUD)

	// 6. Subtype contributions, then everything else.
	on_revived(reason, source)
	// The HUD and sight redraw by themselves: set_stat() published nameof(stat), flag_hud_update() MOB_KEY_HUD_FLAGS.
	// set_stat() publishes the stat key, which wakes every Life step (LIFE_WAKE_KEYS).
	PUBLISH(src, living_revived, source_ = source, revive_reason = reason)
	log_game("REVIVE: [key_name(src)] by [source ? "[source] ([source.type])" : "nothing"] ([reason]) at [AREACOORD(src)].")
	return TRUE

/// Subtype contributions to coming back: undo what on_death() did (verbs, density, glow, camera
/// and cult vision). The mob is already alive and listed as living.
/mob/living/proc/on_revived(reason as text, datum/source) as null
	SHOULD_CALL_PARENT(TRUE)
	GLOB.cultnet.updateVisibility(src, 0)

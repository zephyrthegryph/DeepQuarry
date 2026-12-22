///////////////////// Simple Animal /////////////////////
/mob/living/simple_mob
	var/swallowTime = (3 SECONDS) as num		//How long it takes to eat its prey in 1/10 of a second. The default is 3 seconds.
	var/list/prey_excludes = null /* For excluding people from being eaten (a relation list: a deleted mob leaves it). */ //: list(path)

/mob/living/simple_mob/insidePanel() //On-demand belly loading.
	if(vore_active && !voremob_loaded)
		init_vore(TRUE)
	..()

// Simple nom proc for if you get ckey'd into a simple_mob mob! Avoids grabs.
/mob/living/simple_mob/proc/animal_nom(mob/living/T) as null
	set name = "Animal Nom"
	set desc = "Since you can't grab, you get a verb!"

	if(vore_active && !voremob_loaded) // On-demand belly loading.
		init_vore(TRUE)

	if(stat != CONSCIOUS)
		return
	// Verbs are horrifying. They don't call overrides. So we're stuck with this.
	if(istype(src, /mob/living/simple_mob/animal/passive/mouse) && !T.ckey)
		// Mice can't eat logged out players!
		return
	/*if(client && IsAdvancedToolUser()) Mob QOL, not everything can be grabbed and nobody wants wiseguy gotchas for trying.
		to_chat(src, span_warning("Put your hands to good use instead!"))
		return
	*/
	feed_grabbed_to_self(src,T)

/mob/living/simple_mob/perform_the_nom(mob/living/user, mob/living/prey, mob/living/pred, obj/belly/belly, delay_time as num)
	if(vore_active && !voremob_loaded && pred == src) //Only init your own bellies.
		init_vore(TRUE)
		belly = vore_selected_of(src)
	return ..()

/mob/living/simple_mob/begin_instant_nom(mob/living/user, mob/living/prey, mob/living/pred, obj/belly/belly)
	if(vore_active && !voremob_loaded && pred == src) //Only init your own bellies.
		init_vore(TRUE)
		belly = vore_selected_of(src)
	return ..()

// The vore toggles a player flips on an animal beside them (the toggle_animal_digestion / toggle_animal_gurgle ops of /mob/living/simple_mob,
// listed in the Inspect tab's actions once the animal's bellies are loaded). They were verbs init_vore() granted, run on the animal by whoever
// stood next to it (`set src in oview(1)`).

/// Whether the animal offers its vore toggles to `A.actor`: its bellies are loaded (init_vore()), and the actor is someone else.
/mob/living/simple_mob/proc/vore_toggles_offered(datum/act/op/A) as num
	return A.actor != src && vore_active && voremob_loaded && !nature_of(src).no_vore

/// Requirement: the animal has a selected belly to set.
/mob/living/simple_mob/proc/vore_toggle_belly_ready(datum/act/op/A) as text
	return vore_selected_of(src) ? null : span_warning("[src] isn't vore capable.")

/mob/living/simple_mob/proc/toggle_digestion_op(datum/act/op/A) as num
	log_input("Input: [key_name(A.actor)] toggled the digestion of [src] ([type]).")
	toggle_digestion_for(A.actor)
	return OP_OK

/mob/living/simple_mob/proc/toggle_fancygurgle_op(datum/act/op/A) as num
	var/obj/belly/B = vore_selected_of(src)
	B.set_fancy_vore(!B.fancy_vore)
	to_chat(A.actor, "[src] is now using [B.fancy_vore ? "Fancy" : "Classic"] vore sounds.")
	return OP_OK

/mob/living/simple_mob/proc/toggle_digestion_for(mob/living/carbon/human/user) as null
	return toggle_digestion_stage(user, null, null)

/mob/living/simple_mob/proc/toggle_digestion_stage(mob/living/carbon/human/user, enable_answer, disable_answer) as null
	if(!istype(user) || user.stat) return

	if(!vore_selected_of(src))
		to_chat(user, span_warning("[src] isn't planning on eating anything much less digesting it."))
		return

	if(vore_selected_of(src).digest_mode == DM_HOLD)
		if(isnull(enable_answer))
			open_request(src, /datum/prompt/choice/animal_digestion/enable, PROC_REF(animal_digestion_answered), answerer = user, question = "Enabling digestion on [name] will cause it to digest all stomach contents. Using this to break OOC prefs is against the rules. Digestion will reset after 20 minutes.", title = "Enabling [name]'s Digestion", enable_answer = enable_answer, disable_answer = disable_answer)
			return
		if(enable_answer == "Enable")
			vore_selected_of(src).set_digest_mode(DM_DIGEST)
			after(vore_selected_of(src), 20 MINUTES, TYPE_PROC_REF(/obj/belly, reset_digest_mode), with = list(vore_default_mode))
	else
		if(isnull(disable_answer))
			open_request(src, /datum/prompt/choice/animal_digestion/disable, PROC_REF(animal_digestion_answered), answerer = user, question = "This mob is currently set to process all stomach contents. Do you want to disable this?", title = "Disabling [name]'s Digestion", enable_answer = enable_answer, disable_answer = disable_answer)
			return
		if(disable_answer == "Disable")
			vore_selected_of(src).set_digest_mode(DM_HOLD)

/mob/living/simple_mob/hit_with_item(obj/item/O, mob/user, attack_modifier as num)
	if(istype(O, /obj/item/newspaper) && !(ckey || (ai_brain && ai_brain.hostile && mob_rules_of(src).faction != mob_rules_of(user).faction)) && isturf(user.loc))
		//legacy `.retaliate` is dead — every brain mob fights back on
		// provocation. Gate stays on brain presence + the existing coin flip.
		if(ai_brain && prob(vore_pounce_chance/2)) // This is a gamble!
			user.status_at_least(STAT_WEAKENED, 5) //They get tackled anyway whether they're edible or not.
			act_message(user, src, others = span_danger("%U% swats %T% with [O] and promptly gets tackled!"))
			if(will_eat(user))
				ai_busy_begin()
				animal_nom(user)
				ai_busy_end()
			//legacy give_target call on attack/feed removed; brain handles auto-targeting.
		else
			act_message(user, src, others = span_info("%U% swats %T% with [O]!"))
			release_vore_contents()
			for(var/mob/living/L in living_mobs(0)) //add everyone on the tile to the do-not-eat list for a while
				if(!(LAZYFIND(prey_excludes, L))) // Unless they're already on it, just to avoid fuckery.
					rel_add(src, nameof(prey_excludes), L)
					after(src, 5 MINUTES, PROC_REF(removeMobFromPreyExcludes), with = list(L))
	else if(istype(O, /obj/item/healthanalyzer))
		var/healthpercent = round(vitality() * 100)
		to_chat(user, span_notice("[src] seems to be [healthpercent]% healthy."))
	else
		..()

/mob/living/simple_mob/proc/removeMobFromPreyExcludes(mob/living/L) as null
	// The timer skips a deleted L: prey_excludes is a relation list, so it already left.
	rel_remove(src, nameof(prey_excludes), L)

/// Requirement: enough nutrition to regenerate on.
/mob/living/simple_mob/proc/hungry_enough_to_heal(datum/act/op/A) as text
	return read_once(nutrition_of(src)) >= 10 ? null : span_warning("You are too hungry to regenerate health.")

/mob/living/simple_mob/proc/nutrition_heal_question(datum/act/op/A) as text
	var/endurance_now = get_endurance()
	return "Input the amount of health to regenerate at the rate of 10 nutrition per second per hitpoint. Current health: [round(vitality() * endurance_now)] / [endurance_now]"

/// The hitpoints one heal restores: the answer, at most what is missing (read after the question was answered) and at most what the nutrition pays for.
/mob/living/simple_mob/proc/nutrition_heal_amount(datum/act/op/A) as num
	var/heal_amount = A.step_value("amount")
	var/missing = round((1 - vitality()) * get_endurance())
	heal_amount = CLAMP(heal_amount, 1, max(1, missing))
	return CLAMP(heal_amount, 1, nutrition_of(src) / 10)

/// A second per hitpoint.
/mob/living/simple_mob/proc/nutrition_heal_time(datum/act/op/A) as num
	return 10 * nutrition_heal_amount(A)

/mob/living/simple_mob/proc/nutrition_heal_done(datum/act/op/A) as num
	var/heal_amount = nutrition_heal_amount(A)
	adjust_nutrition(-(10 * heal_amount))
	// Spend the budget mechanism by mechanism, in the old brute > burn > oxy > tox > clone order.
	// Plating/wiring cover synthetic bodies; the body ignores tags that don't match its biology.
	for(var/treat_tag in list(TREAT_TISSUE_REPAIR, TREAT_PLATING_REPAIR, TREAT_BURN_CARE, TREAT_WIRING_REPAIR, TREAT_OXYGENATION, TREAT_ANTITOXIN, TREAT_GENETIC_REPAIR))
		if(heal_amount <= 0)
			break
		heal_amount -= mend(treat_tag, heal_amount)
	return OP_OK

/// Both cached branch answers survive a mode change while a digestion question is pending.
/datum/prompt/choice/animal_digestion
	timeout = 0
	buttons = TRUE
	var/enable_answer //: num|null
	var/disable_answer //: num|null
	var/enabling = FALSE as num

/datum/prompt/choice/animal_digestion/enable
	choices = list("Enable", "Cancel")
	enabling = TRUE

/datum/prompt/choice/animal_digestion/disable
	choices = list("Disable", "Cancel")

/mob/living/simple_mob/proc/animal_digestion_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = animal_digestion_apply(A)
	SStgui.update_uis(src)
	return .

/mob/living/simple_mob/proc/animal_digestion_apply(datum/act/request/A) as null
	var/datum/prompt/choice/animal_digestion/ask = A.answer
	var/enable_answer = ask.enable_answer
	var/disable_answer = ask.disable_answer
	if(ask.enabling)
		enable_answer = ask.value
	else
		disable_answer = ask.value
	return toggle_digestion_stage(ask.answerer, enable_answer, disable_answer)

/datum/prompt/number/animal_nutrition_heal
	title = "Regenerate health."
	timeout = 0
	default = 1
	min_value = 1
	max_value = INFINITY

// One cycle of the predator's effects upon the contents of its belly (digestion,
// transformation, ...), for `seconds` of real time. A keyed after() ("belly_cycle") runs it only while the
// belly is occupied (belly_slot.dm).
/obj/belly/proc/belly_cycle(seconds = BELLY_BASELINE_TICK / (1 SECONDS) as num) as num
	recent_sound = FALSE
	cycle_sloshed = FALSE

	// Every mode's per-cycle amount is a rate per BELLY_BASELINE_TICK; scale it by the
	// time this cycle covers, so turbo or late cycles give the same totals over time.
	var/delta_factor = seconds ? ((seconds SECONDS) / BELLY_BASELINE_TICK) : 1

	if(!follow_owner())
		return

	HandleBellyReagents()	// reagent belly stuff, here to jam it into subsystems and avoid too much cpu usage
	update_belly_surrounding() // Updates belly_surrounding list for indirect vore usage
	// VERY early exit
	if(!contents_count(src))
		if(vore_previewing_of(owner) == src)
			HandleBellyReagentEffects()
		return

	if(autotransfer_enabled)
		run_autotransfer()

	var/play_sound //Potential sound to play at the end to avoid code duplication.
	var/to_update = FALSE //Did anything update worthy happen?

/////////////////////////// Exit Early ////////////////////////////
	var/list/touchable_atoms /*: list(/atom) */ = contents - items_preserved
	for(var/mob/observer/G in touchable_atoms) // don't bother trying to process ghosts.
		touchable_atoms -= G
	var/datum/digest_mode/DM = GLOB.digest_modes["[digest_mode]"]
	if(!DM)
		log_runtime("Digest mode [digest_mode] didn't exist in the digest_modes list!!")
		return FALSE
	if(digest_mode == DM_EGG)
		prey_loop() //Apparently on Egg mode the sound loop never played before? Just slapping this here to fix that
		if(DM.handle_atoms(src, contents))
			updateVRPanels()
		return
	if(!length(touchable_atoms) && !LAZYLEN(belly_surrounding)) // Needed to not exit early for indirect vorefx
		return

/////////////////////////// Sound Selections ///////////////////////////
	var/digestion_noise_chance = 0
	var/sound/prey_digest
	var/sound/pred_digest
	if(!fancy_vore)
		prey_digest = sound(get_sfx(SFX_CLASSIC_DIGESTION_SOUNDS))
		pred_digest = sound(get_sfx(SFX_CLASSIC_DIGESTION_SOUNDS))
	else
		prey_digest = sound(get_sfx(SFX_FANCY_DIGEST_PREY))
		pred_digest = sound(get_sfx(SFX_FANCY_DIGEST_PRED))

///////////////////// Early Non-Mode Handling /////////////////////

	if(DM.handle_atoms(src, touchable_atoms))
		updateVRPanels()
		return

	var/list/touchable_mobs = null

	var/list/hta_returns /*: list(text = list(/mob/living)|num) */ = handle_touchable_atoms(touchable_atoms, delta_factor)
	if(islist(hta_returns))
		if(hta_returns["digestion_noise_chance"])
			digestion_noise_chance = hta_returns["digestion_noise_chance"]
		if(hta_returns["touchable_mobs"])
			touchable_mobs = hta_returns["touchable_mobs"]
		if(hta_returns["to_update"])
			to_update = hta_returns["to_update"]

	if(!digestion_noise_chance)
		digestion_noise_chance = DM.noise_chance

	touchable_atoms -= items_preserved
	HandleBellyReagentEffects(touchable_atoms)

/////////////////////////// Make any noise ///////////////////////////
	if(digestion_noise_chance && prob(digestion_noise_chance))
		for(var/mob/M in contents)
			if(M && TRUE)
				SEND_SOUND(M, prey_digest)
		play_sound = pred_digest

	if(!LAZYLEN(belly_surrounding)) //Changed to belly_surrounding from touchable_mobs so indirect vore viewers get this too
		if(to_update)
			updateVRPanels()
		if(play_sound)
			play_external_belly_sound(play_sound)
		return

///////////////////// Prey Loop Refresh/hack //////////////////////
	prey_loop()

///////////////////// Time to actually process mobs /////////////////////

	for(var/mob/living/L as anything in touchable_mobs)
		if(!istype(L))
			stack_trace("Touchable mobs had a nonmob: [L]")
			continue
		// The mode's consent requirements (vore_consent.dm): a prey whose prefs refuse it is held.
		if(DM.consent_refusal(src, L))
			continue
		var/list/returns = DM.process_mob(src, L, delta_factor)
		if(istype(returns) && returns["to_update"])
			to_update = TRUE
		if(istype(returns) && returns["soundToPlay"] && !play_sound)
			play_sound = returns["soundToPlay"]

	if(play_sound)
		play_external_belly_sound(play_sound)

	if(emote_active)
		send_belly_emotes()

	if(to_update)
		updateVRPanels()

/// Keep the belly inside its owner (an AI's belly follows its hologram). FALSE when the
/// owner is gone and the belly deleted itself.
/obj/belly/proc/follow_owner() as num
	if(loc == owner)
		return TRUE
	if(isAI(owner))
		var/mob/living/silicon/ai/AI = owner
		if(AI.holo && LAZYACCESS(AI.holo.masters, AI))
			if(loc != LAZYACCESS(AI.holo.masters, AI))
				forceMove(owner)
	else
		if(istype(owner))
			forceMove(owner)
		else
			spent(src)
			return FALSE
	return TRUE

/// Count prey cycles and move whatever has waited long enough to the transfer bellies.
/obj/belly/proc/run_autotransfer() as null
	var/list/autotransferables /*: list(/atom/movable) */ = list()
	var/list/transfer_bellies /*: list(text = list(/obj/belly)) */ = compile_autotransfer_bellies()
	if(!transfer_bellies)
		return
	for(var/atom/movable/M in contents)
		if(!M || !STATE_PEEK(M, movable_misc, autotransferable))
			continue
		// If the prey can't pass the filter of at least one transfer location, skip it
		if(ismob(M) && !(autotransfer_filter(M, autotransfer_secondary_whitelist, autotransfer_secondary_blacklist) || autotransfer_filter(M, autotransfer_whitelist, autotransfer_blacklist))) continue
		if(isitem(M) && !(autotransfer_filter(M, autotransfer_secondary_whitelist_items, autotransfer_secondary_blacklist_items) || autotransfer_filter(M, autotransfer_whitelist_items, autotransfer_blacklist_items))) continue
		assign_belly_cycles(M, get_belly_cycles(M) + 1)
		if(get_belly_cycles(M) < autotransferwait / 60)
			continue
		autotransferables += M
	if(LAZYLEN(autotransferables) >= autotransfer_min_amount)
		var/tally = 0
		for(var/atom/movable/M in autotransferables)
			if(check_autotransfer(M, transfer_bellies))
				tally++
			if(autotransfer_max_amount > 0 && tally >= autotransfer_max_amount)
				break
		for(var/obj/belly/transfer_belly in (transfer_bellies["primary"] + transfer_bellies["secondary"]))
			transfer_belly.handle_visual_update()

/// Play a digestion sound to hearers outside the belly who allow it.
/obj/belly/proc/play_external_belly_sound(sound/play_sound) as null
	for(var/mob/M in exterior_hearers(VORE_SOUND_RANGE, get_turf(owner))) //so we don't fill the whole room with the sound effect
		if(isturf(M.loc) || (M.loc != src)) //to avoid people on the inside getting the outside sounds and their direct sounds + built in sound pref check
			M.playsound_local(get_turf(owner), play_sound, vol = sound_volume, vary = 1, falloff = VORE_SOUND_FALLOFF, frequency = noise_freq)

/// The periodic belly emote to each occupant, from the current mode's emote list.
/obj/belly/proc/send_belly_emotes() as null
	// emote_lists can be = ""
	var/list/EL /*: list(text) */
	if(islist(emote_lists))
		EL = emote_lists[digest_mode]

	if((LAZYLEN(EL) || LAZYLEN(emote_lists[DM_HOLD_ABSORBED]) || (digest_mode == DM_DIGEST && LAZYLEN(emote_lists[DM_HOLD])) || (digest_mode == DM_SELECT && (LAZYLEN(emote_lists[DM_HOLD])||LAZYLEN(emote_lists[DM_DIGEST])||LAZYLEN(emote_lists[DM_ABSORB])) )) && COOLDOWN_FINISHED(src, next_emote))
		COOLDOWN_START(src, next_emote, (emote_time SECONDS))
		for(var/mob/living/M in contents)
			if(M.absorbed)
				EL = emote_lists[DM_HOLD_ABSORBED]
				if(LAZYLEN(EL))
					to_chat(M, span_vnotice(belly_format_string(EL, M, use_absorbed_count = TRUE)))
			else
				if (digest_mode == DM_SELECT)
					var/datum/digest_mode/selective/DM_S = GLOB.digest_modes[DM_SELECT]
					EL = emote_lists[DM_S.get_selective_mode(src, M)]
				else if(digest_mode == DM_DIGEST && !pref_allowed(M, owner, PREF_DIGEST, PREF_ROLE_PREY))
					EL = emote_lists[DM_HOLD]					// Use Hold's emote list if we're indigestible

				if(LAZYLEN(EL))
					to_chat(M, span_vnotice(belly_format_string(EL, M)))

/obj/belly/proc/handle_touchable_atoms(list/touchable_atoms /*: list(/atom) */, delta_factor = 1 as num) as /list /*returns: list(text = list(/mob/living)|num)*/
	var/did_an_item = FALSE // Only do one item per cycle.
	var/to_update = FALSE
	var/digestion_noise_chance = 0
	var/list/touchable_mobs /*: list(/mob/living) */ = list()

	for(var/A in touchable_atoms)
		//Handle eaten mobs
		if(isliving(A))
			var/mob/living/L = A
			touchable_mobs += L

			if(L.absorbed && !issilicon(L))
				L.status_at_least(STAT_WEAKENED, 5)

			//Thickbelly flag
			if((mode_flags & DM_FLAG_THICKBELLY) && !STATE_GET(L, mob_misc, muffled))
				STATE_SET(L, mob_misc, muffled, TRUE)
			//Fix muffled sometimes being sticky.
			else if(!(mode_flags & DM_FLAG_THICKBELLY) && STATE_GET(L, mob_misc, muffled))
				STATE_SET(L, mob_misc, muffled, FALSE)

			//Force psay
			if((mode_flags & DM_FLAG_FORCEPSAY) && !mob_rules_of(L).forced_psay && L.absorbed)
				L.set_forced_psay(TRUE)
			//Fix forcepsay sometimes being sticky.
			else if(!(mode_flags & DM_FLAG_FORCEPSAY) && mob_rules_of(L).forced_psay)
				L.set_forced_psay(FALSE)

			// Wet flag
			if(mode_flags & DM_FLAG_WETTENS)
				L.set_wet_stacks(20)

			//Handle 'human'
			if(ishuman(L))
				var/mob/living/carbon/human/H = L

				//Numbing flag
				if(mode_flags & DM_FLAG_NUMBING)
					if(H.bloodstr.get_reagent_amount(REAGENT_ID_NUMBENZYME) < 2)
						H.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,4)

				//Worn items flag
				if((mode_flags & DM_FLAG_AFFECTWORN) && vore_consents(PREF_AFFECT_WORN, owner, H))
					for(var/slot in slots)
						var/obj/item/I = H.get_equipped_item(slot)
						if(I && I.canremove)
							touchable_atoms |= I

				//Stripping flag
				if((mode_flags & DM_FLAG_STRIPPING) && vore_consents(PREF_STRIP, owner, H)) //Stripping pref check
					for(var/slot in slots)
						var/obj/item/I = H.get_equipped_item(slot)
						if(!I || I.flags & NOSTRIP)
							continue
						if(H.unEquip(I, force = FALSE))
							handle_digesting_item(I, delta_factor = delta_factor)
							digestion_noise_chance = 25
							to_update = TRUE
							break // Digest off one by one, not all at once

	for(var/A in touchable_atoms) //List updated for worn items.
		//Handle stray items
		if(isitem(A))
			if(item_digest_mode == IM_DIGEST_PARALLEL)
				var/touchable_amount = touchable_atoms.len
				did_an_item = handle_digesting_item(A, touchable_amount, delta_factor)
			else if(!did_an_item)
				did_an_item = handle_digesting_item(A, 1, delta_factor)
			if(did_an_item)
				to_update = TRUE

			//Less often than with normal digestion
			if((item_digest_mode == IM_DIGEST_FOOD || item_digest_mode == IM_DIGEST || item_digest_mode == IM_DIGEST_PARALLEL) && prob(25))
				// This is a little weird, but the point of it is that we don't want to repeat code
				// but we also want the prob(25) chance to run for -every- item we look at, not just once
				// More gurgles the better~
				digestion_noise_chance = 25
			continue

		//get rid of things like blood drops and gibs that end up in there
		else if(istype(A, /obj/effect/decal/cleanable))
			dissolved(A, src)

	return list("to_update" = to_update, "touchable_mobs" = touchable_mobs, "digestion_noise_chance" = digestion_noise_chance)

/obj/belly/proc/prey_loop() as null
	for(var/mob/living/M in belly_surrounding) //contents changed to belly_surrounding to loop sound for indirect viewers too
		//We don't bother executing any other code if the prey doesn't want to hear the noises.
		// We don't want the sounds to overlap, but we do want them to steadily replay.
		// We also don't want the sounds to play if the pred hasn't marked this belly as fleshy, or doesn't
		// have the right sounds to play.
		if(is_wet && wet_loop && (COOLDOWN_FINISHED(cooldowns_view(M), next_preyloop))) //Removed isbelly(M.loc) as some viewers might be indirectly in the belly
			M.stop_sound_channel(CHANNEL_PREYLOOP)
			var/sound/preyloop = sound('sound/vore/sunesound/prey/loop.ogg')
			M.playsound_local(get_turf(src), preyloop, 80, 0, channel = CHANNEL_PREYLOOP, frequency = noise_freq)
			STATE_SET(M, cooldowns, next_preyloop, world.time + (52 SECONDS))

/obj/belly/proc/handle_digesting_item(obj/item/I, touchable_amount as num, delta_factor = 1 as num) as num
	var/did_an_item = FALSE
	// We always contaminate IDs.
	if(contaminates || istype(I, /obj/item/card/id))
		I.gurgle_contaminate(src, contamination_flavor, contamination_color)

	switch(item_digest_mode)
		if(IM_HOLD)
			rel_add(src, nameof(items_preserved), I)
		if(IM_DIGEST_FOOD)
			if(istype(I,/obj/item/reagent_containers/food) || istype(I, /obj/item/organ))
				var/obj/item/organ/R = I
				if(istype(R) && R.is_robotic())
					rel_add(src, nameof(items_preserved), I)
				else
					did_an_item = digest_item(I, touchable_amount, delta_factor)
			else
				rel_add(src, nameof(items_preserved), I)
		if(IM_DIGEST,IM_DIGEST_PARALLEL)
			did_an_item = digest_item(I, touchable_amount, delta_factor)
	return did_an_item

/obj/belly/proc/handle_digestion_death(mob/living/M, instant = FALSE as num) as null
	if(!instant && slow_digestion) // Gradual corpse digestion
		if(!STATE_GET(M, vore_fx, digestion_in_progress))
			STATE_SET(M, vore_fx, digestion_in_progress, TRUE)
			if(M.vore_digestion_load() < M.get_endurance() + (ishuman(M) ? 136 : 36))
				to_chat(M, span_vnotice("(Your predator has enabled gradual body digestion. Stick around for a second round of churning to reach the true finisher.)"))
		// Corpse is finished once its accumulated injury load reaches twice its endurance (simplemobs etc).
		if(M.vore_digestion_load() >= M.get_endurance() * 2)
			if(ishuman(M))
				if(M.vore_digestion_load() >= (M.get_endurance() * 2) + 100) //Spacemans can go much deeper.
					if(slow_brutal)
						var/mob/living/carbon/human/P = M
						var/vitals_only = TRUE
						for(var/obj/item/organ/external/E in P.organs)
							if(!E.vital)
								vitals_only = FALSE
								if(!LAZYLEN(E.children))
									for(var/obj/item/implant/I as anything in E.implants)
										dissolved(I, M)
									E.droplimb(TRUE, DROPLIMB_EDGE)
									dissolved(E, M)
									break
							continue
						if(vitals_only)
							STATE_SET(M, vore_fx, digestion_in_progress, FALSE)
					else
						STATE_SET(M, vore_fx, digestion_in_progress, FALSE)
			else
				STATE_SET(M, vore_fx, digestion_in_progress, FALSE)
		if(STATE_GET(M, vore_fx, digestion_in_progress))
			return
	var/digest_alert_owner = span_vnotice(belly_format_string(digest_messages_owner, M))
	var/digest_alert_prey = span_vnotice(belly_format_string(digest_messages_prey, M))
	var/compensation = M.get_endurance() / 5 //Dead body bonus.
	if(ishuman(M))
		compensation += M.oxygen_debt() //How much of the prey's damage was caused by passive crit oxyloss to compensate the lost nutrition.

	//Send messages
	to_chat(owner, digest_alert_owner)
	to_chat(M, digest_alert_prey)

	if(M.ckey)
		GLOB.prey_digested_roundstat++

	STATE_SET(owner, living_misc, churn_count, STATE_GET(owner, living_misc, churn_count) + 1)
	owner.handle_special_unlocks()

	var/personal_nutrition_modifier = M.get_digestion_nutrition_modifier()
	var/pred_digestion_efficiency = owner.get_digestion_efficiency_modifier()

	if(ishuman(M) && (mode_flags & DM_FLAG_SPARELIMB) && M.vore_prefs.digest_leave_remains)
		var/mob/living/carbon/human/H = M
		var/list/detachable_limbs /*: list(/obj/item/organ/external) */ = H.get_modular_limbs(return_first_found = FALSE, validate_proc = /obj/item/organ/external/proc/can_remove_modular_limb)
		for(var/obj/item/organ/external/E in detachable_limbs)
			if(H.species.name != SPECIES_PROTEAN)
				E.removed(H)
				E.dropInto(src)
	if((mode_flags & DM_FLAG_LEAVEREMAINS) && M.vore_prefs.digest_leave_remains)
		handle_remains_leaving(M)
	digestion_death(M)
	if(show_liquids && reagent_mode_flags & DM_FLAG_REAGENTSDIGEST && reagents.total_volume < reagents.maximum_volume) // digestion producing reagents
		owner_adjust_nutrition((nutrition_percent / 100) * compensation * 3 * personal_nutrition_modifier)
		GenerateBellyReagents_digested()
	else
		owner_adjust_nutrition((nutrition_percent / 100) * compensation * 4.5 * personal_nutrition_modifier * pred_digestion_efficiency)

/obj/belly/proc/steal_nutrition(mob/living/L, delta_factor = 1 as num) as null
	if(nutrition_of(L) <= 110)
		if(drainmode == DR_SLEEP && ishuman(L)) //Slowly put prey to sleep
			if(L.status_units(STAT_TIREDNESS) <= 105)
				L.status_set(STAT_TIREDNESS, (L.status_units(STAT_TIREDNESS) + 6 * delta_factor))
			if(L.status_units(STAT_TIREDNESS) <= 90 && L.status_units(STAT_TIREDNESS) >= 75)
				to_chat(L, span_warning("You are about to fall unconscious!"))
				to_chat(owner, span_warning("[L] is about to fall unconscious!"))
		if(drainmode == DR_FAKE && ishuman(L)) //Slowly bring prey to the edge of sleep without crossing it
			if(L.status_units(STAT_TIREDNESS) <= 93)
				L.status_set(STAT_TIREDNESS, (L.status_units(STAT_TIREDNESS) + 6 * delta_factor))
		if(drainmode == DR_WEIGHT && ishuman(L)) //Slowly drain your prey's weight and add it to your own
			if(STATE_GET(L, bodyweight, weight) > 70)
				STATE_SET(L, bodyweight, weight, STATE_GET(L, bodyweight, weight) - ((0.01 * STATE_GET(L, bodyweight, weight_loss) * delta_factor)))
				STATE_SET(owner, bodyweight, weight, STATE_GET(owner, bodyweight, weight) + ((0.01 * STATE_GET(L, bodyweight, weight_loss) * delta_factor))) //intentionally dependant on the prey's weight loss ratio rather than the preds weight gain to keep them in pace with one another.
	if(nutrition_of(L) >= 100)
		// Multiplicative drain: prey loses 5% of nutrition per baseline tick. Convert
		// to a per-tick rate raised to delta_factor so a faster subsystem drains the
		// equivalent fraction per real second instead of a flat 5% per (shorter) tick.
		// At delta_factor == 1 this is exactly the original 0.95 multiplier.
		var/keep_fraction = 0.95 ** delta_factor
		var/oldnutrition = (nutrition_of(L) * (1 - keep_fraction))
		L.set_nutrition((nutrition_of(L) * keep_fraction))
		if(show_liquids && reagent_mode_flags & DM_FLAG_REAGENTSDRAIN && reagents.total_volume < reagents.maximum_volume)   // draining reagent production //Added to this proc now since it's used for draining
			owner_adjust_nutrition(oldnutrition * 0.75) //keeping the price static, due to how much nutrition can flunctuate
			GenerateBellyReagents_absorbing() //Dont need unique proc so far
		else
			owner_adjust_nutrition(oldnutrition)

/obj/belly/proc/updateVRPanels() as null
	for(var/mob/living/M in belly_surrounding) //Changed to belly_surrounding from contents so updates happen for indirect viewers too
		if(M.client)
			M.updateVRPanel()
	if(owner.client)
		owner.updateVRPanel()

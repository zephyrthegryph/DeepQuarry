/mob/living/carbon/human/proc/monkeyize() as null
	if (transforming)
		return
	for(var/obj/item/W in contents_of(src))
		if (W==get_equipped_item(SLOT_ID_UNIFORM)) // will be torn
			continue
		drop_from_inventory(W)
	regenerate_icons()
	set_transforming(1)
	set_canmove(0)
	status_set(STAT_STUNNED, 1)
	set_icon(null)
	set_invisibility(INVISIBILITY_ABSTRACT)
	for(var/t in organs)
		ended_with(t, src)
	var/atom/movable/overlay/animation = new /atom/movable/overlay( loc )
	animation.set_icon_state("blank")
	animation.set_icon('icons/mob/mob.dmi')
	rel_set(animation, nameof(animation.master), src)
	flick("h2monkey", animation)
	after(src, 4.8 SECONDS, PROC_REF(monkeyize_1), with = list(animation))


/mob/living/carbon/human/proc/monkeyize_1(atom/movable/overlay/animation) as /mob/living/carbon/human

	set_transforming(0)
	status_set(STAT_STUNNED, 0)
	update_canmove()
	set_invisibility(initial(invisibility))

	if(!species.primitive_form) //If the creature in question has no primitive set, this is going to be messy.
		gib()
		return

	for(var/obj/item/W in contents_of(src))
		drop_from_inventory(W)
	set_species(species.primitive_form)

	to_chat(src, span_infoplain(span_bold("You are now [species.name]. ")))
	spent(animation)

	return src

/mob/new_player/AIize(move = TRUE as num)
	set_spawning(1)
	return ..()

/mob/living/carbon/human/AIize(move = TRUE as num) // 'move' argument needs defining here too because BYOND is dumb
	if (transforming)
		return
	for(var/t in organs)
		ended_with(t, src)

	var/mob/living/silicon/ai/O = ..(move)
	if(O)
		// migrated flavor_texts
		var/list/_flavor_texts /*: list(text = text) */ = O.client?.prefs?.read_preference(/datum/preference/flavor_texts)
		O.bio.flavor_text = text_or_null(LAZYACCESS(_flavor_texts, "general"))
		return O

	return ..(move)

/mob/living/carbon/AIize(move = TRUE as num)
	if (transforming)
		return
	for(var/obj/item/W in contents_of(src))
		drop_from_inventory(W)
	set_transforming(1)
	set_canmove(0)
	set_icon(null)
	set_invisibility(INVISIBILITY_ABSTRACT)
	return ..()

/mob/proc/AIize(move = TRUE as num) as /mob/living/silicon/ai
	if(client)
		src << sound(null, repeat = 0, wait = 0, volume = 85, channel = 1) // stop the jams for AIs

	var/newloc = loc
	if(move)
		var/obj/loc_landmark
		for(var/obj/effect/landmark/start/sloc in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
			if (sloc.name != JOB_AI)
				continue
			if ((locate_on(sloc.loc, /mob/living)) || (locate_on(sloc.loc, /obj/structure/AIcore)))
				continue
			loc_landmark = sloc
		if (!loc_landmark)
			for(var/obj/effect/landmark/tripai in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
				if (tripai.name == "tripai")
					if((locate_on(tripai.loc, /mob/living)) || (locate_on(tripai.loc, /obj/structure/AIcore)))
						continue
					loc_landmark = tripai
		if (!loc_landmark)
			to_chat(src, "Oh god sorry we can't find an unoccupied AI spawn location, so we're spawning you on top of someone.")
			for(var/obj/effect/landmark/start/sloc in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
				if (sloc.name == JOB_AI)
					loc_landmark = sloc

		newloc = loc_landmark.loc

	var/mob/living/silicon/ai/O = new (newloc, FALSE, using_map.default_law_type, null, 1)//No MMI but safety is in effect.
	O.set_invisibility(INVISIBILITY_NONE)
	O.set_aiRestorePowerRoutine(0)

	if(isliving(src))
		if(move_player(src, O, "AIized"))
			rel_set(O.mind, nameof(/datum/mind::original_character), O)
	else
		bind_player(O, key) // admin-made AI from an observer: first assignment

	//Languages
	add_language(LANGUAGE_ROBOT_TALK, 1)
	add_language(LANGUAGE_GALCOM, 1)
	add_language(LANGUAGE_SOL_COMMON, 1)
	add_language(LANGUAGE_UNATHI, 1)
	add_language(LANGUAGE_SIIK, 1)
	add_language(LANGUAGE_AKHANI, 1)
	add_language(LANGUAGE_SKRELLIAN, 1)
	add_language(LANGUAGE_TRADEBAND, 1)
	add_language(LANGUAGE_GUTTER, 1)
	add_language(LANGUAGE_EAL, 1)
	add_language(LANGUAGE_SCHECHI, 1)
	add_language(LANGUAGE_SIGN, 1)
	add_language(LANGUAGE_TERMINUS, 1)
	add_language(LANGUAGE_ZADDAT, 0)

	// Lorefolks say it may be so.
	if(O.client && O.client.prefs)
		// migrated alternate_languages
		var/list/_alt_languages /*: list(text) */ = O.client.prefs.read_preference(/datum/preference/alternate_languages)
		if(LANGUAGE_ROOTGLOBAL in _alt_languages)
			O.add_language(LANGUAGE_ROOTGLOBAL, 1)
		if(LANGUAGE_ROOTLOCAL in _alt_languages)
			O.add_language(LANGUAGE_ROOTLOCAL, 1)
// Hivemind is now available
		if(LANGUAGE_HIVEMIND in _alt_languages)
			O.add_language(LANGUAGE_HIVEMIND, 1)

	O.on_mob_init()

	O.add_ai_verbs()

	O.rename_self("ai",1)
	expire(0)	// Deleting now would end this proc before O is returned
	return O

//human -> robot
/mob/living/carbon/human/proc/Robotize() as /mob/living/silicon/robot
	if (transforming)
		return
	for(var/obj/item/W in contents_of(src))
		drop_from_inventory(W)
	regenerate_icons()
	set_transforming(1)
	set_canmove(0)
	set_icon(null)
	set_invisibility(INVISIBILITY_ABSTRACT)
	for(var/t in organs)
		ended_with(t, src)

	var/mob/living/silicon/robot/O = new /mob/living/silicon/robot(loc)

	O.set_gender(gender)
	O.set_invisibility(INVISIBILITY_NONE)

	if(move_player(src, O, "robotized"))
		if(O.mind.assigned_role == JOB_CYBORG)
			rel_set(O.mind, nameof(/datum/mind::original_character), O)
		else if(O.mind.special_role)
			O.mind.store_memory("In case you look at this after being borged, the objectives are only here until I find a way to make them not show up for you, as I can't simply delete them without screwing up round-end reporting. --NeoFite")

	O.forceMove(loc)
	O.set_job(JOB_CYBORG)
	if(O.mind && O.mind.assigned_role == JOB_CYBORG)
		if(O.mind.role_alt_title == JOB_ALT_ROBOT)
			rel_set(O, nameof(O.mmi), new /obj/item/mmi/digital/posibrain(O))
		else if(O.mind.role_alt_title == JOB_ALT_DRONE)
			rel_set(O, nameof(O.mmi), new /obj/item/mmi/digital/robot(O))
		else
			rel_set(O, nameof(O.mmi), new /obj/item/mmi(O))

		O.mmi.take_identity(src) // the MMI holds the character by reference; the mind is in the borg

	if(O.client && O.client.prefs)
		// migrated alternate_languages/size_multiplier/fuzzy/custom_speech_bubble
		var/datum/preferences/B = O.client.prefs
		for(var/language in B.read_preference(/datum/preference/alternate_languages))
			O.add_language(language)
		O.resize(B.read_preference(/datum/preference/numeric/human/size_multiplier), animate = TRUE, ignore_prefs = TRUE)
		O.set_fuzzy(num_or_null(B.read_preference(/datum/preference/toggle/human/fuzzy)))
		O.bio.custom_speech_bubble = text_or_null(B.read_preference(/datum/preference/text/human/custom_speech_bubble))


	expire(0)	// Deleting now would end this proc before O is returned
	return O

//human -> alien
/mob/living/carbon/human/proc/Alienize() as null
	if (transforming)
		return
	for(var/obj/item/W in contents_of(src))
		drop_from_inventory(W)
	regenerate_icons()
	set_transforming(1)
	set_canmove(0)
	set_icon(null)
	set_invisibility(INVISIBILITY_ABSTRACT)
	for(var/t in organs)
		ended_with(t, src)

	var/alien_caste = pick("Hunter","Sentinel","Drone")
	var/mob/living/carbon/human/new_xeno = create_new_xenomorph(alien_caste,loc)

	new_xeno.set_use_stance(I_HURT)
	move_player(src, new_xeno, "alienized")

	to_chat(new_xeno, span_infoplain(span_bold("You are now an alien.")))
	replaced_by(src, new_xeno)
	return


/mob/living/carbon/human/proc/corgize() as null
	if (transforming)
		return
	for(var/obj/item/W in contents_of(src))
		drop_from_inventory(W)
	regenerate_icons()
	set_transforming(1)
	set_canmove(0)
	set_icon(null)
	set_invisibility(INVISIBILITY_ABSTRACT)
	for(var/t in organs)	//this really should not be necessary
		ended_with(t, src)

	var/mob/living/simple_mob/animal/passive/dog/corgi/new_corgi = new /mob/living/simple_mob/animal/passive/dog/corgi (loc)
	new_corgi.set_use_stance(I_HURT)
	move_player(src, new_corgi, "corgized")

	to_chat(new_corgi, span_infoplain(span_bold("You are now a Corgi. Yap Yap!")))
	replaced_by(src, new_corgi)
	return

/mob/living/carbon/human/Animalize(mob/user)

	var/list/mobtypes /*: list(path) */ = typesof(/mob/living/simple_mob)
	open_request(src, /datum/prompt/choice, PROC_REF(animalize_type_chosen), answerer = user, title = "Choose a type", question = "Which type of mob should [src] turn into?", choices = mobtypes, rights = R_SPAWN, timeout = 0)

/mob/living/carbon/human/proc/animalize_type_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/user = A.request.answerer
	var/mobpath = A.answer.value
	if(!safe_animal(mobpath))
		to_chat(user, span_red("Sorry but this mob type is currently unavailable."))
		return

	if(transforming)
		return
	for(var/obj/item/W in contents_of(src))
		drop_from_inventory(W)

	regenerate_icons()
	set_transforming(1)
	set_canmove(0)
	set_icon(null)
	set_invisibility(INVISIBILITY_ABSTRACT)

	for(var/t in organs)
		ended_with(t, src)

	var/mob/new_mob = new mobpath(src.loc)

	move_player(src, new_mob, "animalized by [key_name(user)]")
	new_mob.set_use_stance(I_HURT)


	to_chat(new_mob, "You suddenly feel more... animalistic.")
	expire(0)
	return

/mob/proc/Animalize(mob/user) as null

	var/list/mobtypes /*: list(path) */ = typesof(/mob/living/simple_mob)
	open_request(src, /datum/prompt/choice, PROC_REF(mob_animalize_type_chosen), answerer = user, title = "Choose a type", question = "Which type of mob should [src] turn into?", choices = mobtypes, rights = R_SPAWN, timeout = 0)

/mob/proc/mob_animalize_type_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/user = A.request.answerer
	var/mobpath = A.answer.value
	if(!safe_animal(mobpath))
		to_chat(user, span_red("Sorry but this mob type is currently unavailable."))
		return

	var/mob/new_mob = new mobpath(src.loc)

	if(isliving(src))
		move_player(src, new_mob, "animalized by [key_name(user)]")
	else
		bind_player(new_mob, key) // admin tool on an observer: first assignment
	new_mob.set_use_stance(I_HURT)
	to_chat(new_mob, "You feel more... animalistic")

	replaced_by(src, new_mob)

/* Certain mob types have problems and should not be allowed to be controlled by players.
 *
 * This proc is here to force coders to manually place their mob in this list, hopefully tested.
 * This also gives a place to explain -why- players shouldnt be turn into certain mobs and hopefully someone can fix them.
 */
/proc/safe_animal(MP) as num

//Bad mobs! - Remember to add a comment explaining what's wrong with the mob
	if(!MP)
		return 0	//Sanity, this should never happen.

/*
	if(ispath(MP, /mob/living/simple_mob/space_worm))
		return 0 //Unfinished. Very buggy, they seem to just spawn additional space worms everywhere and eating your own tail results in new worms spawning.
*/

//Good mobs!
	if(ispath(MP, /mob/living/simple_mob/animal/passive/cat))
		return 1
	if(ispath(MP, /mob/living/simple_mob/animal/passive/dog))
		return 1
	if(ispath(MP, /mob/living/simple_mob/animal/passive/crab))
		return 1
	if(ispath(MP, /mob/living/simple_mob/animal/space/carp))
		return 1
	if(ispath(MP, /mob/living/simple_mob/construct))
		return 1
	if(ispath(MP, /mob/living/simple_mob/tomato))
		return 1
	if(ispath(MP, /mob/living/simple_mob/animal/passive/mouse))
		return 1 //It is impossible to pull up the player panel for mice (Fixed! - Nodrak)
	if(ispath(MP, /mob/living/simple_mob/animal/space/bear))
		return 1 //Bears will auto-attack mobs, even if they're player controlled (Fixed! - Nodrak)
	if(ispath(MP, /mob/living/simple_mob/animal/passive/bird/parrot))
		return 1 //Parrots are no longer unfinished! -Nodrak

	//Not in here? Must be untested!
	return 0

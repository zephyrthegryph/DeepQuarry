
/mob/living/proc/can_ventcrawl() as num
	if(!client)
		return FALSE
	if(!(/mob/living/proc/ventcrawl in verbs))
		to_chat(src, span_warning("You don't possess the ability to ventcrawl!"))
		return FALSE
	if(src?.pulling_target())
		to_chat(src, span_warning("You cannot bring \the [src?.pulling_target()] into the vent with you!"))
		return FALSE
	if(incapacitated())
		to_chat(src, span_warning("You cannot ventcrawl in your current state!"))
		return FALSE
	if(src?.buckled_to())
		to_chat(src, span_warning("You cannot ventcrawl while src?.buckled_to()!"))
		return FALSE
	if(nature_of(src).restrict_vore_ventcrawl)
		var/foundstuff = FALSE
		for(var/obj/belly/B in vore_organs)
			if(contents_count(B))
				foundstuff = TRUE
				break
		if(foundstuff)
			to_chat(src, span_warning("You cannot ventcrawl while full!"))
			return FALSE
	return ventcrawl_carry()

/mob/living/Login()
	. = ..()
	//login during ventcrawl
	if(STATE_GET(src, vent_crawl, is_ventcrawling) && istype(loc, /obj/machinery/atmospherics)) //attach us back into the pipes
		remove_ventcrawl()
		add_ventcrawl(loc)
		client_screen_add(client, GLOB.global_hud.centermarker)

/mob/living/simple_mob/slime/xenobio/can_ventcrawl()
	if(victim)
		to_chat(src, span_warning("You cannot ventcrawl while feeding."))
		return FALSE
	. = ..()

/mob/living/proc/is_allowed_vent_crawl_item(obj/carried_item) as num
	if(isanimal(src))
		var/mob/living/simple_mob/S = src
		if(carried_item == S.myid)
			return TRUE
	//Try to find it in our allowed list (istype includes subtypes)
	var/listed = FALSE
	var/list/vent_allow = TYPE_TABLE_COPY(src, ventcrawl_get_item_whitelist)
	if(islist(STATE_GET(src, mob_misc, ventcraw_item_admin_allow))) // If mob has a list varedited onto it, we allow anything in this list as well
		vent_allow += STATE_GET(src, mob_misc, ventcraw_item_admin_allow)
	for(var/test_type in vent_allow)
		if(istype(carried_item,test_type))
			listed = TRUE
			break

	//Only allow it if it's "IN" the mob, not equipped on/being held. //Disabled, as it's very annoying that, for example, Pun Pun has no way to ventcrawl with his suit if given the verb, since the list of allowed items is ignored for worn items.
	if(listed/* && !inventory_slot_id(carried_item)*/)
		return TRUE

/mob/living/carbon/is_allowed_vent_crawl_item(obj/item/carried_item)
	if(has_internal_organ(carried_item))
		return TRUE
	return ..()

/mob/living/carbon/human/is_allowed_vent_crawl_item(obj/item/carried_item)
	if(carried_item in organs)
		return TRUE
	if(species.name == SPECIES_REPLICANT_CREW)
		if(istype(carried_item, /obj/item/clothing/under))
			return TRUE //Allow them to not vent crawl naked
		if(istype(carried_item, /obj/item))
			var/obj/item/I = carried_item
			if(I.w_class <= ITEMSIZE_SMALL)
				return TRUE //Allow them to carry items that fit in pockets
	return ..()

/mob/living/proc/ventcrawl_carry() as num
	for(var/atom/A in contents)
		if(!is_allowed_vent_crawl_item(A))
			to_chat(src, span_warning("You can't carry \the [A] while ventcrawling!"))
			return FALSE
	return TRUE

TYPE_TABLE_DECLARE(/mob/living, ventcrawl_get_item_whitelist, list( \
		VENTCRAWL_BASE_WHITELIST, \
		VENTCRAWL_VORE_WHITELIST, \
		VENTCRAWL_SMALLITEM_WHITELIST \
		))

/// The pipes within reach to crawl into.
/mob/proc/ventcrawl_pipes_in_range() as /list /*returns: list(/obj/machinery/atmospherics/unary)*/
	var/list/pipes /*: list(/obj/machinery/atmospherics/unary) */ = list()
	for(var/obj/machinery/atmospherics/unary/U in exterior_range(1))
		if(is_type_in_list(U, GLOB.ventcrawl_machinery) && Adjacent(U) && !is_welded(U))
			pipes |= U
	return pipes

/// The pipe to crawl into; with several to pick from it asks, and the answer goes on through ventcrawl_pipe_answered() (null meanwhile).
/mob/proc/start_ventcrawl() as /atom
	var/atom/pipe
	var/list/pipes /*: list(/obj/machinery/atmospherics/unary) */ = ventcrawl_pipes_in_range()
	if(!pipes || !pipes.len)
		to_chat(src, "There are no pipes that you can ventcrawl into within range!")
		return
	if(pipes.len == 1)
		pipe = pipes[1]
	else
		open_request(src, /datum/prompt/choice, TYPE_PROC_REF(/mob/living, ventcrawl_pipe_answered), answerer = src, question = "Crawl Through Vent", title = "Pick a pipe", choices = pipes, timeout = 0)
		return
	if(canmove && pipe)
		return pipe

/// The mob picked one of several pipes to crawl into.
/mob/living/proc/ventcrawl_pipe_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/atom/pipe = A.answer.value
	if(!(pipe in ventcrawl_pipes_in_range()))
		return
	if(canmove && pipe)
		handle_ventcrawl(pipe)

/mob/living/carbon/alien/ventcrawl_carry()
	return TRUE


/mob/living/proc/ventcrawl_time(datum/act/op/A) as num
	return A.arg("time")

/mob/living/proc/ventcrawl_in_done(datum/act/op/A) as null
	var/obj/machinery/atmospherics/unary/vent_found = A.arg("vent")
	if(QDELETED(vent_found) || !can_ventcrawl())
		return

	act_message(src, null, MSG_SELF(span_infoplain("You climb into the ventilation system.")), \
		MSG_OTHERS(span_infoplain(span_bold("%U% scrambles into the ventilation ducts!"))))

	forceMove(vent_found)
	add_ventcrawl(vent_found)

/mob/living/proc/handle_ventcrawl(atom/clicked_on) as null
	if(!can_ventcrawl() || op_claimed(src))
		return

	var/obj/machinery/atmospherics/unary/vent_found
	if(clicked_on && Adjacent(clicked_on))
		vent_found = clicked_on
		if(!istype(vent_found) || !vent_found.can_crawl_through())
			vent_found = null

	if(!vent_found)
		for(var/obj/machinery/atmospherics/machine in exterior_range(1,src))
			if(is_type_in_list(machine, GLOB.ventcrawl_machinery))
				vent_found = machine

			if(!vent_found || !vent_found.can_crawl_through())
				vent_found = null

			if(vent_found)
				break

	if(vent_found)

		if(vent_found.network && (vent_found.network.normal_members.len || vent_found.network.line_members.len))
			to_chat(src, "You begin climbing into the ventilation system...")
			if(vent_found.air_contents && !issilicon(src))

				switch(vent_found.air_contents.return_temperature())
					if(0 to BODYTEMP_COLD_DAMAGE_LIMIT)
						to_chat(src, span_danger("You feel a painful freeze coming from the vent!"), type = MESSAGE_TYPE_WARNING)
					if(BODYTEMP_COLD_DAMAGE_LIMIT to T0C)
						to_chat(src, span_warning("You feel an icy chill coming from the vent."))
					if(T0C + 40 to BODYTEMP_HEAT_DAMAGE_LIMIT)
						to_chat(src, span_warning("You feel a hot wash coming from the vent."))
					if(BODYTEMP_HEAT_DAMAGE_LIMIT to INFINITY)
						to_chat(src, span_danger("You feel a searing heat coming from the vent!"), type = MESSAGE_TYPE_WARNING)

				switch(vent_found.air_contents.return_pressure())
					if(0 to HAZARD_LOW_PRESSURE)
						to_chat(src, span_danger("You feel a rushing draw pulling you into the vent!"), type = MESSAGE_TYPE_WARNING)
					if(HAZARD_LOW_PRESSURE to WARNING_LOW_PRESSURE)
						to_chat(src, span_warning("You feel a strong drag pulling you into the vent."))
					if(WARNING_HIGH_PRESSURE to HAZARD_HIGH_PRESSURE)
						to_chat(src, span_warning("You feel a strong current pushing you away from the vent."))
					if(HAZARD_HIGH_PRESSURE to (HAZARD_HIGH_PRESSURE*2))
						to_chat(src, span_danger("You feel a roaring wind pushing you away from the vent!"), type = MESSAGE_TYPE_WARNING)
					if((HAZARD_HIGH_PRESSURE*2) to INFINITY) // A little too crazy to enter
						to_chat(src, span_danger("You're pushed away by the extreme pressure in the vent!"), type = MESSAGE_TYPE_WARNING)
						return

			// Handle animation delay
			fade_towards(vent_found, mob_rules_of(src).vent_crawl_time)
			perform_op(src, src, "ventcrawl_in", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("vent" = vent_found, "time" = mob_rules_of(src).vent_crawl_time))
		else
			to_chat(src, "This vent is not connected to anything.")

	else
		to_chat(src, "You must be standing on or beside an air vent to enter it.")

/mob/living/proc/add_ventcrawl(obj/machinery/atmospherics/starting_machine) as null
	STATE_SET(src, vent_crawl, is_ventcrawling, TRUE)
	var/datum/pipe_network/network = starting_machine.return_network(starting_machine)
	if(!network)
		return
	var/list/shown = STATE_GET(src, living_misc, pipes_shown)
	if(!shown)
		shown = list()
		STATE_SET(src, living_misc, pipes_shown, shown)
	for(var/datum/pipeline/pipeline in network.line_members)
		for(var/obj/machinery/atmospherics/A in (pipeline.members || pipeline.edges))
			if(!A.pipe_image)
				A.pipe_image = image(A, A.loc, dir = A.dir)
				A.pipe_image.plane = PLANE_LIGHTING_ABOVE
			shown += A.pipe_image
			if(client)
				client_images_add(client, A.pipe_image)
	if(client)
		client_screen_add(client, GLOB.global_hud.centermarker)

/mob/living/proc/remove_ventcrawl() as null
	STATE_SET(src, vent_crawl, is_ventcrawling, FALSE)
	if(client)
		for(var/image/current_image in STATE_GET(src, living_misc, pipes_shown))
			client_images_remove(client, current_image)
		client_screen_remove(client, GLOB.global_hud.centermarker)
		reset_perspective(src)

	STATE_SET(src, living_misc, pipes_shown, null)


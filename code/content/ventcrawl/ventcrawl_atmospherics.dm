/obj/machinery/atmospherics/var/image/pipe_image

// ventcrawlers inside are put out when the contents phase of its destruction runs (machine_internals spills, stock.dm); its pipe image comes off players' clients.
/obj/machinery/atmospherics/internals_spill(atom/movable/thing)
	var/mob/living/M = thing
	var/turf/T = get_turf(src)
	if(!istype(M))
		return
	M.remove_ventcrawl() //ventcrawling is serious business
	if(T)
		ledger_force_move(M, T, LEDGER_MOVE_FORCED | LEDGER_MOVE_DESTROYING)
	else
		M.moveToNullspace() // destroyed in nullspace: the ventcrawler is put out to nullspace, not deleted with the pipe

/// The pipe image (owned) leaves every ventcrawler's screen before teardown deletes it.
/obj/machinery/atmospherics/lifecycle_dematerialize()
	if(pipe_image)
		for(var/mob/living/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			if(M.client)
				client_images_remove(M.client, pipe_image)
				var/list/shown = STATE_GET(M, living_misc, pipes_shown)
				if(shown)
					shown -= pipe_image
	return ..()

/obj/machinery/atmospherics/Entered(atom/movable/Obj)
	if(isliving(Obj))
		var/mob/living/L = Obj
		STATE_SET(L, vent_crawl, ventcrawl_layer, layer)
	. = ..()

/obj/machinery/atmospherics/relaymove(mob/living/user, direction as num)
	if(user.loc != src || !(direction & initialize_directions) || !IS_CARDINAL(direction)) //can't go in a way we aren't connecting to
		return
	ventcrawl_to(user,findConnecting(direction, STATE_GET(user, vent_crawl, ventcrawl_layer)),direction)

/obj/machinery/atmospherics/proc/ventcrawl_to(mob/living/user, obj/machinery/atmospherics/target_move, direction as num) as null
	if(target_move)
		if(is_type_in_list(target_move, GLOB.ventcrawl_machinery) && target_move.can_crawl_through())
			user.remove_ventcrawl()
			user.forceMove(target_move.loc) //handles entering and so on
			act_message(user, null, MSG_SELF("You climb out the ventilation system."), MSG_OTHERS("You hear something squeezing through the ducts."))
		else if(target_move.can_crawl_through())
			if(target_move.return_network(target_move) != return_network(src))
				user.remove_ventcrawl()
				user.add_ventcrawl(target_move)
			user.forceMove(target_move)
			user.reset_perspective(target_move) //if we don't do this, Byond only updates the eye every tick - required for smooth movement
			if(COOLDOWN_FINISHED(cooldowns_view(user), next_play_vent))
				STATE_SET(user, cooldowns, next_play_vent, world.time + (3 SECONDS))
				var/turf/T = get_turf(src)
				SSmotiontracker.ping(T,40) // Teshari rattler
				play_sfx(T, SFX_MACHINES_VENTCRAWL)
				var/message = pick(
					prob(90);"* clunk *",
					prob(90);"* thud *",
					prob(90);"* clatter *",
					prob(1);"* " + span_giganteus("ඞ") + " *"
				)
				T.runechat_message(message)

	else
		if((direction & initialize_directions) || is_type_in_list(src, GLOB.ventcrawl_machinery) && src.can_crawl_through()) //if we move in a way the pipe can connect, but doesn't - or we're in a vent
			user.remove_ventcrawl()
			user.forceMove(src.loc)
			act_message(user, null, MSG_SELF("You climb out the ventilation system."), MSG_OTHERS("You hear something squeezing through the pipes."))
	user.setMoveCooldown(1)

/obj/machinery/atmospherics/proc/can_crawl_through() as num
	return 1

/obj/machinery/atmospherics/unary/can_crawl_through()
	if(is_welded(src))
		return 0

	. = ..()

/obj/machinery/atmospherics/proc/findConnecting(direction as num) as /obj/machinery/atmospherics
	for(var/obj/machinery/atmospherics/target in pipe_step(src,direction))
		if(target.initialize_directions & get_dir(target,src))
			if(isConnectable(target) && target.isConnectable(src))
				return target

/obj/machinery/atmospherics/proc/isConnectable(obj/machinery/atmospherics/target) as num
	return (target == node1 || target == node2)

/obj/machinery/atmospherics/pipe/manifold/isConnectable(obj/machinery/atmospherics/target)
	return (target == node3 || ..())

/obj/machinery/atmospherics/trinary/isConnectable(obj/machinery/atmospherics/target)
	return (target == node3 || ..())

/obj/machinery/atmospherics/pipe/manifold4w/isConnectable(obj/machinery/atmospherics/target)
	return (target == node3 || target == node4 || ..())

/obj/machinery/atmospherics/tvalve/isConnectable(obj/machinery/atmospherics/target)
	return (target == node3 || ..())

/obj/machinery/atmospherics/pipe/cap/isConnectable(obj/machinery/atmospherics/target)
	return (target == node || ..())

/obj/machinery/atmospherics/portables_connector/isConnectable(obj/machinery/atmospherics/target)
	return (target == node || ..())

/obj/machinery/atmospherics/unary/isConnectable(obj/machinery/atmospherics/target)
	return (target == node || ..())


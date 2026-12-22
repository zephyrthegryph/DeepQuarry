/// The name of the observer's following var (the reverse-index key follower_list() reads).
#define OBSERVER_FOLLOWING_VAR "following"

/mob/observer
	name = "observer"
	desc = "This shouldn't appear"
	density = FALSE
	vis_flags = NONE
	var/mob/living/body_backup = null //add reforming
	/// The movable this observer follows (and orbits): a reference, cleared when the target is deleted. Read with following_target().
	var/atom/movable/following

CAPABILITIES(/mob/observer)
	ref_one(nameof(following), /atom/movable)
	owns_one(nameof(body_backup), /mob/living)
	every(OBSERVER_UPKEEP_INTERVAL, then(PROC_REF(upkeep_step)))

/// The movable this observer follows, or null.
/mob/observer/proc/following_target() as /atom/movable
	return following

/// The observers following this mob. Asked on every step of every mob, so it reads the observers (a handful) and what each follows, instead of walking the
/// reverse relation index of the mob (every organ, item and body part naming it: tens of rows for a walking human).
/mob/proc/follower_list() as /list /*returns: list(/mob/observer/dead)*/
	. = list()
	for(var/mob/observer/dead/watcher as anything in REGISTRY_MEMBERS(REGISTRY_OBSERVERS))
		if(watcher.following_target() == src)
			. += watcher

/mob/observer/dead
	name = "ghost"
	desc = "It's a g-g-g-g-ghooooost!" //jinkies!
	icon = 'icons/mob/ghost.dmi'
	icon_state = "ghost"
	stat = DEAD
	canmove = FALSE
	blinded = FALSE
	anchored = TRUE	//  don't get pushed around
	var/list/visibleChunks = list() /* ALLOW(instance_list): d: per-mob visibleChunks, filled at runtime; mobs are few */ //: list(/datum/chunk)
	var/datum/visualnet/ghost/visualnet
	var/static_visibility_range = 16 as num

	var/can_reenter_corpse //: num|null
	var/started_as_observer as num|null //This variable is set to 1 when you enter the game as an observer.
							//If you died in the game and are a ghsot - this will remain as null.
							//Note that this is not a reliable way to determine if admins started as observers, since they change mobs a lot.
	var/has_enabled_antagHUD = FALSE as num
	var/medHUD = FALSE as num
	var/secHUD = FALSE as num
	var/antagHUD = FALSE as num
	universal_speak = TRUE
	var/admin_ghosted = FALSE as num
	var/anonsay = FALSE as num
	var/ghostvision = TRUE as num //is the ghost able to see things humans can't?
	var/lighting_alpha = 255 as num
	incorporeal_move = TRUE
	/// If set to TRUE, the ghost is able to whisper. Usually only set if a cultist drags them through the veil.
	var/is_manifest = FALSE as num
	COOLDOWN_DECLARE(invisible_toggle_cooldown)
	var/ghost_sprite = null //: text|null
	/// If TRUE, the ghost can be interacted with by the corporeal world (ghost traps, photon pack, etc)
	var/interact_with_world = TRUE as num
	COOLDOWN_DECLARE(revive_notification_cooldown) // world.time of last notification, used to avoid spamming players from defibs or cloners.
	var/selecting_ghostrole = FALSE as num

	invisibility = INVISIBILITY_OBSERVER
	layer = BELOW_MOB_LAYER
	plane = PLANE_GHOSTS
	alpha = 127
	sight = SEE_TURFS | SEE_MOBS | SEE_OBJS | SEE_SELF | SEE_BLACKNESS
	see_invisible = SEE_INVISIBLE_OBSERVER

// A ghost takes the body it leaves as a param, not as its loc or a positional argument: the body is only read from (its look, name, mind and
// place), never held, so the param is keep = FALSE and the ghost keeps no reference to it once it is placed.
//	make(/mob/observer/dead, at = body, from_body = body)
/mob/observer/dead
	/// The body this ghost was made from: read by copy_from_body() and place_ghost(), then dropped (keep = FALSE).
	var/mob/from_body

// Its CAPABILITIES entries param(from_body, apply = copy_from_body, early = TRUE) and setup(place_ghost, with_params = TRUE) are in code/modules/communicator/exonet_log_panel.dm.
/// Its from_body param (apply, early: before the Initialize() chain, where the old override copied it): the ghost looks, is named and is gendered like the body it leaves, and keeps a reference to the body's mind
/// (the mind is not transferred).
/mob/observer/dead/proc/copy_from_body(mob/M) as null
	if(!M)
		return
	appearance = M
	lighting_copy_strip() // the body's flat light, blocker and glow overlays and render_target are the body's, not its look
	set_invisibility(initial(invisibility))
	set_layer(initial(layer))
	set_plane(initial(plane))
	set_alpha(initial(alpha))
	set_gender(M.gender)
	if(M.mind && M.mind.name)
		name = M.mind.name
	else if(M.real_name)
		name = M.real_name
	else if(gender == MALE)
		name = capitalize(pick(GLOB.first_names_male)) + " " + capitalize(pick(GLOB.last_names))
	else
		name = capitalize(pick(GLOB.first_names_female)) + " " + capitalize(pick(GLOB.last_names))
	rel_set(src, nameof(mind), M.mind)
	set_default_pixel_x(M.default_pixel_x)
	set_default_pixel_y(M.default_pixel_y)

/// Its setup hook (with_params: the body is still held): the ghost is placed where its body is (else at a latejoin spot, else nullspace) and bobs.
/mob/observer/dead/proc/place_ghost() as null
	see_in_dark = world.view //I mean. I don't even know if byond has occlusion culling... but...
	var/turf/T
	if(from_body)
		T = get_turf(from_body) //Where is the body located?
	if(!T && REGISTRY_COUNT(REGISTRY_LATEJOIN))
		T = get_turf(pick(REGISTRY_MEMBERS(REGISTRY_LATEJOIN))) //Safety in case we cannot find the body's position
	if(T)
		forceMove(T, just_spawned = TRUE)
	else
		moveToNullspace()
		to_chat(src, span_danger("Could not locate an observer spawn point. Use the Teleport verb to jump to the station map."), type = MESSAGE_TYPE_WARNING)
	if(!name) //To prevent nameless ghosts
		name = capitalize(pick(GLOB.first_names_male)) + " " + capitalize(pick(GLOB.last_names))
	set_real_name(name)
	animate(src, pixel_y = 2, time = 10, loop = -1)
	animate(pixel_y = default_pixel_y, time = 10, loop = -1)

/// Its setup hook (setup() in the ghost's CAPABILITIES): it joins the ghost visibility net.
/mob/observer/dead/proc/join_ghostnet() as null
	rel_set(src, nameof(visualnet), GLOB.ghostnet)

/mob/observer/dead/proc/checkStatic() as num
	return !(check_rights_for(src.client, R_ADMIN|R_FUN|R_EVENT|R_SERVER) || (client && client.buildmode) || isbelly(loc))

/mob/observer/dead/Moved(atom/old_loc, direction as num, forced as num)
	. = ..()
	if(isbelly(loc) && !isbelly(old_loc))
		visualnet.addVisibility()
	if(visualnet && checkStatic())
		visualnet.visibility(src, client)


/mob/observer/dead/proc/topic_track(datum/act/op/A, href_track /*: /mob */) as num
	var/mob/target = href_track
	if(target)
		ManualFollow(target)
	return TRUE

/mob/observer/dead/proc/topic_reenter(datum/act/op/A) as num
	reenter_corpse()
	return TRUE

/// Old attackby: a tome makes the ghost manifest.
/mob/observer/dead/proc/observer_tome_manifest(datum/act/op/A) as num
	var/mob/user = A.actor
	manifest(user)
	return TRUE

/mob/observer/dead/CanPass(atom/movable/mover, turf/target)
	return TRUE

/mob/observer/dead/set_stat(new_stat)
	if(new_stat != DEAD)
		CRASH("It is best if observers stay dead, thank you.")

/// The examine portrait: the shared portrait cache's picture (rendered off the tick; until it lands the examine shows the plain icon).
/mob/observer/dead/examine_icon()
	var/datum/portrait/P = portrait_request(src, SOUTH)
	if(P?.picture)
		set_cached_examine_icon(src, P.picture, 200 SECONDS) // the stat panel's Examine tab reads it
	return P?.picture

/mob/observer/dead/examine(mob/user)
	. = ..()

	if(is_admin(user))
		. += "\t>" + span_admin("[ADMIN_FULLMONTY(src)]")

/*
Transfer_mind is there to check if mob is being deleted/not going to have a body.
Works together with spawning an observer, noted above.
*/

/mob/observer/dead/upkeep()
	..()
	if(!loc || !client)
		return

	PUBLISH(src, mob_handle_vision) // a ghost's sight listeners (remote view) follow its upkeep
	check_area()	//RS Port #658

//RS Port #658 Start
/mob/observer/dead/proc/check_area() as null
	if(check_rights_for(client, R_HOLDER))
		return
	if(!isturf(loc))
		return
	var/area/A = get_area(src)
	if(A.flag_check(AREA_BLOCK_GHOSTS) && !isbelly(loc))
		to_chat(src, span_warning("Ghosts can't enter this location."))
		return_to_spawn()

/mob/observer/dead/proc/return_to_spawn() as null
	if(src?.following_target())
		stop_following()
	var/obj/O = locate("landmark*Observer-Start")
	if(istype(O))
		to_chat(src, span_notice("Now teleporting."))
		forceMove(O.loc)
//RS Port #658 End

/mob/proc/ghostize(can_reenter_corpse = TRUE as num, aghost = FALSE as num) /*returns: num|/mob/observer/dead*/
	reset_perspective(src) // End any remoteview we're in
	if(key)
		if(ishuman(src))
			var/mob/living/carbon/human/H = src
			if(H.vr_holder() && !can_reenter_corpse)
				H.exit_vr()
				return 0
		var/mob/observer/dead/ghost = make(/mob/observer/dead, at = src, from_body = src, admin_ghosted = aghost)
		ghost.set_can_reenter_corpse(can_reenter_corpse)
		ghost.set_timeofdeath(src.timeofdeath)
		bind_player(ghost, key)
		if(istype(loc, /obj/structure/morgue))
			var/obj/structure/morgue/M = loc
			M.update()
		else if(istype(loc, /obj/structure/closet/body_bag))
			var/obj/structure/closet/body_bag/B = loc
			B.update()
		if(ghost.client)
			ghost.client.time_died_as_mouse = ghost.timeofdeath
		return ghost

/*
This is the proc mobs get to turn into a ghost. Forked from ghostize due to compatibility issues.
*/
/mob/living/verb/ghost() as null
	set hidden = TRUE // the escape menu's Ghost button runs it by name (client/escape_menu.dm)
	set name = "Ghost"
	set desc = "Relinquish your life and enter the land of the dead."

	if(stat == DEAD && !STATE_GET(src, mob_misc, forbid_seeing_deadchat))
		announce_ghost_joinleave(ghostize(1))
	else
		if(check_rights_for(src.client, R_ADMIN|R_SERVER|R_MOD)) //No need to sanity check for client and holder here as that is part of check_rights
			open_request(src, /datum/prompt/choice, PROC_REF(ghost_choice_made), answerer = src, title = "Are you sure you want to ghost?", question = "You have the ability to Admin-Ghost. The regular Ghost verb will announce your presence to dead chat. Both variants will allow you to return to your body using 'aghost'.\n\nWhat do you wish to do?", choices = list("Admin Ghost", "Ghost", "Stay in body"), buttons = TRUE, timeout = 0)
		else
			open_request(src, /datum/prompt/choice, PROC_REF(ghost_choice_made), answerer = src, title = "Are you sure you want to ghost?", question = "Are you -sure- you want to ghost?\n(You are alive, or otherwise have the potential to become alive. Don't abuse ghost unless you are inside a cryopod or equivalent! You can't change your mind so choose wisely!)", choices = list("Stay in body", "Ghost"), buttons = TRUE, timeout = 0)

/mob/living/proc/ghost_choice_made(datum/act/request/A) as null
	if(!A.answer)
		return
	var/response = A.answer.value
	if(response == "Admin Ghost")
		if(!src.client)
			return
		SSadmin_verbs.dynamic_invoke_verb(client, /datum/admin_verb/admin_ghost)
	if(response != "Ghost")
		return
	set_resting(1)
	var/turf/location = get_turf(src)
	var/special_role = check_special_role()
	if(!istype(loc,/obj/machinery/cryopod))
		log_and_message_admins("has ghosted outside cryo[special_role ? " as [special_role]" : ""]. (<A href='byond://?_src_=holder;[HREF_TOKEN_PLACEHOLDER];adminplayerobservecoodjump=1;X=[location.x];Y=[location.y];Z=[location.z]'>JMP</a>)",src)
	else if(special_role)
		log_and_message_admins("has ghosted in cryo as [special_role]. (<A href='byond://?_src_=holder;[HREF_TOKEN_PLACEHOLDER];adminplayerobservecoodjump=1;X=[location.x];Y=[location.y];Z=[location.z]'>JMP</a>)",src)
	var/mob/observer/dead/ghost = ghostize(0)	// 0 parameter is so we can never re-enter our body, "Charlie, you can never come baaaack~" :3
	if(ghost)
		STAMP(ghost, timeofdeath, CLOCK_WORLD) 	// Because the living mob won't have a time of death and we want the respawn timer to work properly.
		ghost.set_respawn_timer()
		announce_ghost_joinleave(ghost)

/mob/observer/dead/can_use_hands()	return 0
/mob/observer/dead/is_active()		return 0

/mob/observer/dead/get_status_tab_items()
	. = ..()
	if(SSemergency_shuttle)
		var/eta_status = SSemergency_shuttle.get_status_panel_eta()
		if(eta_status)
			. += ""
			. += "[eta_status]"

/mob/observer/dead/proc/reenter_corpse() as num
	if(!client)	return
	if(!(mind && mind.current && can_reenter_corpse))
		to_chat(src, span_warning("You have no body."))
		return
	if(mind.current.key && copytext(mind.current.key,1,2)!="@")	//makes sure we don't accidentally kick any clients
		to_chat(src, span_warning("Another consciousness is in your body... it is resisting you."))
		return
	if(GLOB.prevent_respawns.Find(mind.name))
		to_chat(src, span_warning("You already quit this round as this character, sorry!"))
		return
	if(STATE_GET(mind.current, mob_misc, ajourn) && mind.current.stat != DEAD) //check if the corpse is astral-journeying (it's client ghosted using a cultist rune).
		var/found_rune
		for(var/obj/effect/rune/R in mind.current.loc)   //whilst corpse is alive, we can only reenter the body if it's on the rune
			if(R && R.word1 == GLOB.cultwords["hell"] && R.word2 == GLOB.cultwords["travel"] && R.word3 == GLOB.cultwords["self"]) // Found an astral journey rune.
				found_rune = 1
				break
		if(!found_rune)
			to_chat(src, span_warning("The astral cord that ties your body and your spirit has been severed. You are likely to wander the realm beyond until your body is finally dead and thus reunited with you."))
			return
	STATE_SET(mind.current, mob_misc, ajourn, 0)
	bind_player(mind.current, key)
	STATE_REF_SET(mind.current, mob_misc, teleop, null)
	if(istype(mind.current.loc, /obj/structure/morgue))
		var/obj/structure/morgue/M = mind.current.loc
		M.update(1)
	else if(istype(mind.current.loc, /obj/structure/closet/body_bag))
		var/obj/structure/closet/body_bag/B = mind.current.loc
		B.update(1)
	if(!admin_ghosted)
		announce_ghost_joinleave(mind, 0, "They now occupy their body again.")
	if(admin_ghosted)
		log_and_message_admins("Admin [key_name(src)] re-entered their body.", src)
	return 1

/mob/observer/dead/proc/toggle_medHUD() as null
	set_medHUD(!medHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_HEALTH, medHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_STATUS_OOC, medHUD)
	to_chat(src, span_boldnotice("Medical HUD [medHUD ? "Enabled" : "Disabled"]"))

/mob/observer/dead/proc/toggle_secHUD() as null
	set_secHUD(!secHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_ID, secHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_WANTED, secHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_IMPTRACK, secHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_IMPLOYAL, secHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_IMPCHEM, secHUD)
	to_chat(src, span_boldnotice("Security HUD [secHUD ? "Enabled" : "Disabled"]"))

/mob/observer/dead/proc/toggle_antagHUD() as null
	if(!CONFIG_GET(flag/antag_hud_allowed) && !check_rights_for(client, R_HOLDER))
		to_chat(src, span_filter_notice(span_red("Admins have disabled this for this round.")))
		return
	if(jobban_isbanned(src, JOB_ANTAGHUD))
		to_chat(src, span_filter_notice(span_red(span_bold("You have been banned from using this feature"))))
		return
	if(CONFIG_GET(flag/antag_hud_restricted) && !has_enabled_antagHUD && !check_rights_for(client, R_HOLDER))
		open_request(src, /datum/prompt/yes_no, PROC_REF(antag_hud_confirmed), answerer = src, title = "Are you sure you want to turn this feature on?", question = "If you turn this on, you will not be able to take any part in the round.", timeout = 0)
		return
	toggle_antag_hud_now()

/mob/observer/dead/proc/antag_hud_confirmed(datum/act/request/A) as null
	if(!A.answer || !A.answer.value)
		return
	set_can_reenter_corpse(FALSE)
	set_respawn_timer(RESPAWN_NEVER) // Foreeeever
	toggle_antag_hud_now()

/mob/observer/dead/proc/toggle_antag_hud_now() as null
	if(!has_enabled_antagHUD && !check_rights_for(client, R_HOLDER))
		set_has_enabled_antagHUD(TRUE)

	set_antagHUD(!antagHUD)
	hud_used?.plane_holder?.set_vis(VIS_CH_SPECIAL, antagHUD)
	to_chat(src, span_boldnotice("AntagHUD [antagHUD ? "Enabled" : "Disabled"]"))

/mob/observer/dead/proc/jumpable_areas() as /list /*returns: list(text = /area)*/
	var/list/areas /*: list(text = /area) */ = return_sorted_areas()
	if(check_rights_for(client, R_HOLDER))
		return areas

	for(var/key in areas)
		var/area/A = areas[key]
		if(A.z in using_map?.secret_levels)
			areas -= key
		if(A.z in using_map?.hidden_levels)
			areas -= key

	return areas

/mob/observer/dead/proc/jumpable_mobs() as /list /*returns: list(text = /atom)*/
	var/list/mobs /*: list(text = /atom) */ = getmobs()
	if(check_rights_for(client, R_HOLDER))
		return mobs

	for(var/key in mobs)
		var/mobz = get_z(mobs[key])
		if(mobz in using_map?.secret_levels)
			mobs -= key
		if(mobz in using_map?.hidden_levels)
			mobs -= key

	return mobs

/mob/observer/dead/proc/dead_tele() as null
	if(!isobserver(src))
		to_chat(src, span_filter_notice("Not when you're not dead!"))
		return

	open_request(src, /datum/prompt/choice, PROC_REF(dead_tele_chosen), answerer = src, title = "Ghost Teleport", question = "Select an area:", choices = jumpable_areas(), timeout = 0)

/mob/observer/dead/proc/dead_tele_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	dead_tele_to(return_sorted_areas()[A.answer.value])

/mob/observer/dead/proc/dead_tele_to(area/A) as null
	if(!A)
		return

	if(!isobserver(src))
		to_chat(src, "Not when you're not dead!")
		return

	src.forceMove(pick(get_area_turfs(A)))
	src.on_mob_jump()

/mob/observer/dead/proc/follow() as null
	if(!isobserver(src))
		to_chat(src, "Not when you're not dead!")
		return

	var/list/possible_mobs = jumpable_mobs()
	open_request(src, /datum/prompt/choice, PROC_REF(follow_target_chosen), answerer = src, title = "Ghost Follow", question = "Select a mob:", choices = possible_mobs, timeout = 0)

/mob/observer/dead/proc/follow_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/prompt = A.answer
	follow_mob(prompt.choices[A.answer.value])

/mob/observer/dead/proc/follow_mob(mob/M) as null
	if(!M)
		return
	if(!isobserver(src))
		to_chat(src, "Not when you're not dead!")
		return

	ManualFollow(M)

/mob/observer/dead/forceMove(atom/destination, direction as num, movetime as num, just_spawned = FALSE as num) // pass movetime through
	if(check_rights_for(client, R_HOLDER))
		return ..()

	if(get_z(destination) in using_map?.secret_levels)
		to_chat(src,span_warning("Sorry, that z-level does not allow ghosts."))
		if(src?.following_target())
			stop_following()
		return

	//RS Port #658 Start
	var/area/A = get_area(destination)
	if(A?.flag_check(AREA_BLOCK_GHOSTS) && !isbelly(destination) && !admin_ghosted && !just_spawned)
		to_chat(src,span_warning("Sorry, that area does not allow ghosts."))
		if(src?.following_target())
			stop_following()
		return
	//RS Port #658 End
	return ..()

/mob/observer/dead/Move(atom/newloc, direct = 0 as num, movetime as num)
	if(check_rights_for(client, R_HOLDER))
		return ..()

	if(get_z(newloc) in using_map?.secret_levels)
		to_chat(src,span_warning("Sorry, that z-level does not allow ghosts."))
		if(src?.following_target())
			stop_following()
		return

	return ..()

// This is the ghost's follow verb with an argument
/mob/observer/dead/proc/ManualFollow(atom/movable/target) as null
	if(!target)
		return

	var/turf/targetloc = get_turf(target)
	if(check_holy(targetloc))
		to_chat(src, span_warning("You cannot follow a mob standing on holy grounds!"))
		return
	if(get_z(target) in using_map?.secret_levels)
		to_chat(src, span_warning("Sorry, that target is in an area that ghosts aren't allowed to go."))
		return

	var/icon/I = icon(target.icon,target.icon_state,target.dir)

	var/orbitsize = (I.Width()+I.Height())*0.5
	orbitsize -= (orbitsize/world.icon_size)*(world.icon_size*0.25)

	var/rot_seg

	/* We don't have this pref yet
	switch(ghost_orbit)
		if(GHOST_ORBIT_TRIANGLE)
			rot_seg = 3
		if(GHOST_ORBIT_SQUARE)
			rot_seg = 4
		if(GHOST_ORBIT_PENTAGON)
			rot_seg = 5
		if(GHOST_ORBIT_HEXAGON)
			rot_seg = 6
		else //Circular
			rot_seg = 36 //360/10 bby, smooth enough aproximation of a circle
	*/

	rel_set(src, nameof(following), target) // replaces any previous follow
	orbit(target, orbitsize, FALSE, 20, rot_seg)

/mob/observer/dead/orbit()
	set_dir(2) //reset dir so the right directional sprites show up
	return ..()

/mob/observer/dead/orbit_ended(atom/center)
	. = ..()
	//restart our floating animation after orbit is done.
	set_pixel_y(default_pixel_y)
	set_pixel_x(default_pixel_x)
	transform = null
	animate(src, pixel_y = 2, time = 10, loop = -1)
	animate(pixel_y = default_pixel_y, time = 10, loop = -1)

/mob/observer/dead/proc/stop_following() as null
	rel_set(src, nameof(following), null)
	stop_orbit()

/mob/proc/update_following() as /turf
	. = get_turf(src)
	if(!REGISTRY_COUNT(REGISTRY_OBSERVERS))
		return
	for(var/mob/observer/dead/M in src?.follower_list())
		if(!.)
			M.stop_following()
		else if(M.loc != .)
			M.forceMove(., movetime = MOVE_GLIDE_CALC(glide_size, moving_diagonally)) // pass movespeed

REGISTRY_MEMBERSHIP(/mob/observer/dead, REGISTRY_OBSERVERS)

// its exonet address is released before phase 4 deletes the owned exonet.
/mob/observer/dead/on_destroy(force as num)
	exonet?.remove_address()
	..()

// a ghost leaves the ghost visualnet and its chunks; one with a client is re-ghosted.
/mob/observer/dead/on_destroy(force as num)
	visualnet.addVisibility(src, src.client)
	stop_following()
	for(var/datum/chunk/ghost/ghost_chunks in visibleChunks)
		ghost_chunks.remove(src)
	// deal with weird behavior on qdelled ghosts
	if(client) //qdelling a ghost with a client = make a new ghost i guess
		ghostize()
	if(key)
		bind_player(src, null)
	..()

/mob/Moved(atom/old_loc, direction as num, forced = FALSE as num)
	. = ..()
	MOVE_COST_BEGIN(follow_started)
	update_following()
	MOVE_COST_END(MOVE_COST_FOLLOW, follow_started)

/// Observer upkeep, run by the observer_upkeep behaviour every OBSERVER_UPKEEP_INTERVAL
/// (code/modules/mob/living/life/life_membership.dm). Living mobs do the same in their upkeep system.
/mob/observer/proc/upkeep() as null
	// to catch teleports etc which directly set loc
	update_following()

/mob/proc/check_holy(turf/T) as num
	return FALSE

/mob/observer/dead/check_holy(turf/T)
	if(check_rights_for(src.client, R_ADMIN|R_FUN|R_EVENT))
		return FALSE

	return (T && T.holy) && (is_manifest || (mind in antag_cult().current_antagonists))

/mob/observer/dead/proc/jumptomob() as null //Moves the ghost instead of just changing the ghosts's eye -Nodrak
	if(!isobserver(src)) //Make sure they're an observer!
		return

	var/list/possible_mobs = jumpable_mobs()
	open_request(src, /datum/prompt/choice, PROC_REF(jump_target_chosen), answerer = src, title = "Ghost Jump", question = "Select a mob:", choices = possible_mobs, timeout = 0)

/mob/observer/dead/proc/jump_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/prompt = A.answer
	if(!isobserver(src)) //Make sure they're an observer!
		return

	var/target = prompt.choices[A.answer.value]
	if (!target)//Make sure we actually have a target
		return
	else
		var/mob/M = target //Destination mob
		var/turf/T = get_turf(M) //Turf of the destination mob

		if(T && isturf(T))	//Make sure the turf exists, then move the source to that destination.
			forceMove(T)
			stop_following()
		else
			to_chat(src, span_filter_notice("This mob is not located in the game world."))

/mob/observer/dead/memory()
	set hidden = 1
	to_chat(src, span_filter_notice(span_red("You are dead! You have no mind to store memory!")))

/mob/observer/dead/add_memory(msg as text)
	to_chat(src, span_filter_notice(span_red("You are dead! You have no mind to store memory!")))

/mob/observer/dead/Post_Incorpmove()
	if(src?.following_target()) //This wasn't here before. It meant that we would do stop_following repeatedly every movement we made...Resulting in a DOS on our client.
		stop_following()

/mob/observer/dead/proc/analyze_air() as null
	if(!isobserver(src)) return

	// Shamelessly copied from the Gas Analyzers
	if (!( istype(src.loc, /turf) ))
		return

	var/datum/gas_mixture/environment = src.loc.return_air()

	var/pressure = environment.return_pressure()
	var/total_moles = environment.total_moles()
	var/list/gas_analyzing /*: list(text) */ = list()
	gas_analyzing += span_bold("Results:")
	if(abs(pressure - ONE_ATMOSPHERE) < 10)
		gas_analyzing += "Pressure: [round(pressure,0.1)] kPa"
	else
		gas_analyzing += span_red("Pressure: [round(pressure,0.1)] kPa")
	if(total_moles)
		// XGM env.gas[g] iteration → LINDA env.gases[/datum/gas/X][MOLES].
		var/list/gases = environment.get_gases()
		for(var/g in gases)
			var/_moles = gases[g]
			gas_analyzing += "[GLOB.meta_gas_info[g][META_GAS_NAME]]: [round((_moles / total_moles) * 100)]% ([round(_moles, 0.01)] moles)"
		gas_analyzing += "Temperature: [round(environment.return_temperature()-T0C,0.1)]&deg;C ([round(environment.return_temperature(),0.1)]K)"
		gas_analyzing += "Heat Capacity: [round(environment.heat_capacity(),0.1)]"
	to_chat(src, span_notice("[jointext(gas_analyzing, "<br>")]"))
/*
/mob/observer/dead/verb/check_radiation()
	set name = "Check Radiation"
	set category = VERB_CAT_GHOST_GAME

	var/turf/t = get_turf(src)
	if(t)
		var/rads = SSradiation.get_rads_at_turf(t)
		to_chat(src, span_notice("Radiation level: [rads ? rads : "0"] Bq."))
*/
/mob/observer/dead/proc/view_manfiest() as null
	var/datum/tgui_module/crew_manifest/self_deleting/S = new(src)
	S.tgui_interact(src)

//This is called when a ghost is drag clicked to something.
/// The native drop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm). An admin ghost dragging a ghost
/// onto a body offers to put it in; anything else is the native drop.
/mob/observer/dead/proc/drop_input(datum/act/input/A) as num|text
	var/mob/user = A.actor
	if(!user || !A.over)
		return TRUE
	if(isobserver(user) && user.client && check_rights_for(user.client, R_HOLDER) && isliving(A.over))
		if(admin_holder_of(user.client).cmd_ghost_drag(src, A.over, user))
			return TRUE
	return INPUT_FALLTHROUGH

//Used for drawing on walls with blood puddles as a spooky ghost.
/mob/observer/dead/proc/bloody_doodle() as null
	if(!CONFIG_GET(flag/cult_ghostwriter))
		to_chat(src, span_filter_notice(span_red("That verb is not currently permitted.")))
		return

	if (!src.stat)
		return

	var/ghosts_can_write
	if(ticker_mode().name == "cult")
		if(length(antag_cult().current_antagonists) > CONFIG_GET(number/cult_ghostwriter_req_cultists))
			ghosts_can_write = 1

	if(!ghosts_can_write && !admin_can(client, R_ADMIN|R_EVENT|R_FUN)) //Let's allow for admins to write in blood for events and the such.
		to_chat(src, span_filter_notice(span_red("The veil is not thin enough for you to do that.")))
		return

	var/list/choices /*: list(/obj/effect/decal/cleanable/blood) */ = list()
	for(var/obj/effect/decal/cleanable/blood/B in exterior_seen(1,src))
		if(B.amount > 0)
			choices += B

	if(!choices.len)
		to_chat(src, span_warning("There is no blood to use nearby."))
		return

	var/datum/ghost_doodle_review/review = new
	rel_set(review, nameof(review.ghost), src)
	review.choices = choices
	review.start()

/// A ghost writing in blood: which blood, which tile, then the message.
/datum/ghost_doodle_review
	parent_type = /datum/prompt_workflow
	var/mob/observer/dead/ghost
	var/list/choices //: list(/obj/effect/decal/cleanable/blood)
	var/obj/effect/decal/cleanable/blood/blood
	var/blood_selected = FALSE as num
	var/direction //: text|null

CAPABILITIES(/datum/ghost_doodle_review)
	ref_one(nameof(ghost), /mob/observer/dead)
	ref_one(nameof(blood), /obj/effect/decal/cleanable/blood)

/datum/prompt/choice/ghost_doodle
	timeout = 0

/datum/prompt/choice/ghost_doodle/begin()
	var/datum/ghost_doodle_review/review = owner
	if(review.why_not())
		request_end(src, REQ_CANCELLED, null)
		return
	return ..()

/datum/prompt/choice/ghost_doodle/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/selected = value
	if(isdatum(selected) && QDELETED(selected))
		return "gone"
	var/datum/ghost_doodle_review/review = owner
	return review.why_not()

/datum/prompt/text/ghost_doodle
	title = "Blood writing"
	timeout = 0
	max_len = 50
	// Old text max_length50 falls within MAX_NAME_LEN52, so it strips name tokens.
	name_text = TRUE
	default = ""

/datum/prompt/text/ghost_doodle/begin()
	var/datum/ghost_doodle_review/review = owner
	if(review.why_not())
		request_end(src, REQ_CANCELLED, null)
		return
	return ..()

/datum/prompt/text/ghost_doodle/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/ghost_doodle_review/review = owner
	return review.why_not()

/datum/ghost_doodle_review/proc/why_not() as text
	return QDELETED(ghost) || (blood_selected && QDELETED(blood)) ? "gone" : null

/datum/ghost_doodle_review/proc/start() as null
	if(why_not())
		retire()
		return
	run_review_step(PROC_REF(start_step))

/datum/ghost_doodle_review/proc/run_review_step(step as text, datum/act/request/A) as null
	PROC_SLOT(step)
	var/datum/result/result = safe_call(step, A)
	if(!result.ok)
		stack_trace("bloody doodle step [step]: [result.error]")
		retire()

/datum/ghost_doodle_review/proc/start_step() as null
	open_request(src, /datum/prompt/choice/ghost_doodle, PROC_REF(blood_picked), answerer = ghost, title = "Blood Choice", question = "What blood would you like to use?", choices = choices)

/datum/ghost_doodle_review/proc/blood_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(blood_picked_step), A)

/datum/ghost_doodle_review/proc/blood_picked_step(datum/act/request/A) as null
	if(!A.answer)
		retire()
		return
	rel_set(src, nameof(blood), A.request.value)
	blood_selected = TRUE
	if(QDELETED(blood))
		retire()
		return
	open_request(src, /datum/prompt/choice/ghost_doodle, PROC_REF(direction_picked), answerer = ghost, title = "Tile selection", question = "Which way?", choices = list("Here","North","South","East","West"))

/datum/ghost_doodle_review/proc/direction_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(direction_picked_step), A)

/datum/ghost_doodle_review/proc/direction_picked_step(datum/act/request/A) as null
	if(!A.answer)
		retire()
		return
	direction = text_or_null(A.request.value)
	open_request(src, /datum/prompt/text/ghost_doodle, PROC_REF(message_written), answerer = ghost, question = "Write a message. It cannot be longer than 50 characters.")

/datum/ghost_doodle_review/proc/message_written(datum/act/request/A) as null
	run_review_step(PROC_REF(message_written_step), A)

/datum/ghost_doodle_review/proc/message_written_step(datum/act/request/A) as null
	if(A.answer && !why_not())
		ghost.bloody_doodle_written(blood, direction, A.request.value)
	retire()

/mob/observer/dead/proc/bloody_doodle_written(obj/effect/decal/cleanable/blood/choice, direction as text, message as text) as null
	var/turf/simulated/T = src.loc
	if (direction != "Here")
		T = get_step(T,text2dir(direction))

	if (!istype(T))
		to_chat(src, span_warning("You cannot doodle there."))
		return

	if(!choice || choice.amount == 0 || !(src.Adjacent(choice)))
		return

	var/doodle_color = (choice.basecolor) ? choice.basecolor : "#A10808"

	var/num_doodles = 0
	for (var/obj/effect/decal/cleanable/blood/writing/W in turf_contents_of_type(T, /obj/effect/decal/cleanable/blood/writing))
		num_doodles++
	if (num_doodles > 4)
		to_chat(src, span_warning("There is no space to write on!"))
		return

	var/max_length = 50

	if (message)

		if (length(message) > max_length)
			message += "-"
			to_chat(src, span_warning("You ran out of blood to write with!"))

		var/obj/effect/decal/cleanable/blood/writing/W = new(T)
		W.set_basecolor(doodle_color)
		W.message = message
		W.add_hiddenprint(src)
		W.visible_message(span_filter_notice(span_red("Invisible fingers crudely paint something in blood on [T]...")))

/mob/observer/dead/_pointed(atom/pointed_at)
	if(!..())
		return FALSE

	act_message(src, pointed_at, others = span_deadsay(span_bold("%U%") + " points to %T%."))

/mob/observer/dead/proc/manifest(mob/user) as null
	set_is_manifest(TRUE)
	// Allows them to use the 'toggle_visibility' verb
	// Allows them to use the 'ghost  whisper' verb
	to_chat(src, span_filter_notice(span_purple("As you are now in the realm of the living, you can whisper to the living with the " + span_bold("Spectral Whisper") + " verb, inside the IC tab.")))
	if(!user)
		act_message(src, null, others = span_deadsay("The ghost of %U% is dragged back in to our plane of reality!"))
		toggle_ghost_visibility(TRUE)
		return
	if(plane != PLANE_WORLD)
		act_message(user, src, MSG_SELF(span_warning("You drag %T% to our plane of reality!")), \
			MSG_OTHERS(span_warning("%U% drags ghost, %T%, to our plane of reality!")))
		toggle_ghost_visibility(TRUE)
	else
		act_message(user, null, MSG_SELF(span_warning("You get the feeling that the ghost can't become any more visible.")), \
			MSG_OTHERS(span_warning("%U% just tried to smash %THEIR% book into that ghost!  It's not very effective.")))

/mob/observer/dead/proc/toggle_icon(icon as text) as null
	if(!client)
		return

	var/iconRemoved = 0
	for(var/image/I in client.images)
		if(I.icon_state == icon)
			iconRemoved = 1
			spent(I)

	if(!iconRemoved)
		var/image/J = image('icons/mob/mob.dmi', loc = src, icon_state = icon)
		client_images_add(client, J)

/mob/observer/dead/proc/toggle_interactions() as null
	toggle_ghost_interactions()

/mob/observer/dead/proc/toggle_ghost_interactions() as null
	if(is_manifest)
		to_chat(src, span_info("You are currently manifested into the world and can not toggle this!"))
		return

	set_interact_with_world(!interact_with_world)
	to_chat(src, span_info("You will [interact_with_world ? "now" : "no longer"] be able to be interacted with by the corporeal world!"))

/mob/observer/dead/proc/toggle_visibility() as null
	toggle_ghost_visibility()

/mob/observer/dead/proc/toggle_ghost_visibility(forced = FALSE as num) as null
	if(!is_manifest)
		to_chat(src, span_filter_notice("You are not strong enough to pierce the veil..."))
		return
	if(!forced && plane == PLANE_GHOSTS && !COOLDOWN_FINISHED(src, invisible_toggle_cooldown))
		to_chat(src, span_filter_notice("You must gather strength before you can turn visible again..."))
		return

	if(plane == PLANE_WORLD)
		COOLDOWN_START(src, invisible_toggle_cooldown, 60 SECONDS)
		act_message(src, null, MSG_SELF(span_info("You are now invisible.")), MSG_OTHERS(span_emote("It fades from sight...")))
	else
		to_chat(src, span_info("You are now visible!"))

	set_plane((plane == PLANE_GHOSTS) ? PLANE_WORLD : PLANE_GHOSTS)
	set_invisibility((plane == PLANE_WORLD) ? INVISIBILITY_NONE : INVISIBILITY_OBSERVER)

	// Give the ghost a cult icon which should be visible only to itself
	toggle_icon("cult")

/mob/observer/dead/proc/toggle_anonsay() as null
	set_anonsay(!src.anonsay)
	if(anonsay)
		to_chat(src, span_info("Your key won't be shown when you speak in dead chat."))
	else
		to_chat(src, span_info("Your key will be publicly visible again."))

/mob/observer/dead/canface()
	return 1

/mob/observer/dead/proc/can_admin_interact() as num
	return check_rights_for(src.client, R_ADMIN|R_EVENT|R_DEBUG)

/mob/observer/dead/proc/toggle_ghostsee() as null
	set_ghostvision(!ghostvision)
	updateghostsight()
	to_chat(src, span_filter_notice("You [ghostvision ? "now" : "no longer"] have ghost vision."))

/mob/observer/dead
	var/static/list/darkness_names = list("normal darkness levels", "30% darkness removed", "70% darkness removed", "no darkness") //: list(text)
	var/static/list/darkness_levels = list(255, 178, 76, 0) //: list(num)


/mob/observer/dead/proc/toggle_darkness() as null
	var/index = darkness_levels.Find(lighting_alpha)
	if(!index || index >= darkness_levels.len)
		index = 1
	else
		index++

	set_lighting_alpha(darkness_levels[index])
	updateghostsight()
	to_chat(src, span_filter_notice("Your vision now has [darkness_names[index]]."))

/mob/observer/dead/proc/updateghostsight() as null
	hud_used?.plane_holder?.set_desired_alpha(VIS_LIGHTING, lighting_alpha)
	hud_used?.plane_holder?.set_vis(VIS_LIGHTING, lighting_alpha)
	hud_used?.plane_holder?.set_vis(VIS_GHOSTS, ghostvision)

/mob/observer/dead/MayRespawn(feedback = FALSE as num)
	if(!client)
		return FALSE
	if(mind && mind.current && mind.current.stat != DEAD && can_reenter_corpse)
		if(feedback)
			to_chat(src, span_warning("Your non-dead body prevents you from respawning."))
		return FALSE
	if(CONFIG_GET(flag/antag_hud_restricted) && has_enabled_antagHUD == 1)
		if(feedback)
			to_chat(src, span_warning("antagHUD restrictions prevent you from respawning."))
		return FALSE
	return TRUE

/proc/extra_ghost_link(atom/target, atom/ghost) as text
	if(isobserver(target))
		var/mob/observer/dead/dead = target
		if(dead.mind && dead.mind.current)
			return "|<a href='byond://?src=[REF(ghost)];track=[REF(dead.mind.current)]'>body</a>"
		return
	if(ismob(target))
		var/mob/M = target
		var/mob/observer/eye/eyeobj = M?.active_eye()
		if(M.client && eyeobj)
			return "|<a href='byond://?src=[REF(ghost)];track=[REF(eyeobj)]'>eye</a>"

/proc/ghost_follow_link(atom/target, atom/ghost) as text
	if((!target) || (!ghost)) return
	. = "<a href='byond://?src=[REF(ghost)];track=[REF(target)]'>follow</a>"
	. += extra_ghost_link(target, ghost)

//Culted Ghosts

/// Only a ghost that has been pulled past the veil (hit with a tome) can whisper to the living.
/mob/observer/dead/proc/ghost_whisper_ready(datum/act/op/A) as text
	return is_manifest ? null : span_danger("You have not been pulled past the veil! You can not whisper to the living.")

/// Who a ghost can whisper to: the living it can see, by name.
/mob/observer/dead/proc/ghost_whisper_targets(datum/act/op/A) as /list /*returns: list(text = /mob/living)*/
	var/list/options /*: list(text = /mob/living) */ = list()
	for(var/mob/living/Ms in exterior_seen(src))
		options[Ms.name] = Ms
	return options

/mob/observer/dead/proc/ghost_whisper_op(datum/act/op/A) as null
	var/mob/living/M = ghost_whisper_targets(A)[A.step_value("target")]
	var/msg = A.step_value("message")
	if(!istype(M) || QDELETED(M) || !msg)
		return
	log_talk("(SPECWHISP to [key_name(M)]): [msg]", LOG_WHISPER)
	to_chat(M, span_warning(" You hear a strange, unidentifiable voice in your head... [span_purple("[msg]")]"))
	to_chat(src, span_warning(" You said: '[msg]' to [M]."))

/mob/observer/dead/proc/choose_ghost_sprite() as null
	ask_ghost_sprite(icon_state)

/// Picks a sprite (shown at once), then asks to keep it; a no picks again, a cancel puts the old one back.
/mob/observer/dead/proc/ask_ghost_sprite(previous_state as text) as null
	open_request(src, /datum/prompt/choice/ghost_sprite, PROC_REF(ghost_sprite_chosen), answerer = src, choices = GLOB.possible_ghost_sprites, previous = previous_state)

/datum/prompt/choice/ghost_sprite
	title = "Ghost Sprite"
	question = "What would you like to use for your ghost sprite?"
	timeout = 0
	/// The icon_state before the first pick.
	var/previous //: text|null

/datum/prompt/choice/ghost_sprite_confirm
	title = "Ghost Sprite"
	question = "Look at your sprite. Is this what you wish to use?"
	buttons = TRUE
	choices = list("No", "Yes")
	timeout = 0
	var/previous //: text|null
	var/picked_sprite //: text|null

/mob/observer/dead/proc/ghost_sprite_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/ghost_sprite/prompt = A.answer
	set_icon('icons/mob/ghost.dmi')
	set_icon_state(GLOB.possible_ghost_sprites[A.answer.value])
	open_request(src, /datum/prompt/choice/ghost_sprite_confirm, PROC_REF(ghost_sprite_confirmed), answerer = src, previous = prompt.previous, picked_sprite = A.answer.value)

/mob/observer/dead/proc/ghost_sprite_confirmed(datum/act/request/A) as null
	var/datum/prompt/choice/ghost_sprite_confirm/prompt = A.request
	if(!A.answer)
		if(A.request.outcome == REQ_CANCELLED && isnull(A.request.value) && !QDELETED(A.request.answerer))
			set_icon_state(prompt.previous)
		return
	if(A.answer.value == "No")
		set_icon_state(prompt.previous)
		ask_ghost_sprite(prompt.previous)
		return
	ghost_sprite = GLOB.possible_ghost_sprites[prompt.picked_sprite]
	if(ghost_sprite == "blank")
		log_and_message_admins("[key_name(src)] has set their ghost sprite to invisible.", src)

/mob/observer/dead/is_blind()
	return FALSE

/mob/observer/dead/is_deaf()
	return FALSE

/mob/observer/dead/proc/paialert() as null
	var/time_till_respawn = time_till_respawn()
	if(time_till_respawn == RESPAWN_NEVER) // Special case, never allowed to respawn
		to_chat(src, span_warning("Respawning is not allowed!"))
		return
	else if(time_till_respawn) // Nonzero time to respawn
		to_chat(src, span_warning("You can't do that yet! You died too recently. You need to wait another [round(time_till_respawn/10/60, 0.1)] minutes."))
		return

	if(jobban_isbanned(src, "pAI"))
		to_chat(src,span_warning("You cannot alert pAI cards when you are banned from playing as a pAI."))
		return

	if(!(src.client.prefs?.read_preference(/datum/preference/numeric/human/be_special) & BE_PAI)) // migrated
		to_chat(src,span_warning("You have 'Be pAI' disabled in your character prefs."))
		return

	open_request(src, /datum/prompt/choice, PROC_REF(pai_alert_confirmed), answerer = src, title = "Confirmation", question = "Would you like to submit yourself to the recruitment list too?", choices = list("No", "Yes"), buttons = TRUE, timeout = 0)

/mob/observer/dead/proc/pai_alert_confirmed(datum/act/request/A) as null
	if(A.answer?.value != "Yes")
		return

	to_chat(src,span_notice("Flashing the displays of [pai_card_ping()] unoccupied PAIs."))

/mob/observer/dead/proc/pai_card_ping() as num
	var/count = 0
	for(var/obj/item/paicard/p in REGISTRY_MEMBERS(REGISTRY_PAI_CARDS))
		var/obj/item/paicard/PP = p
		if(PP.pai)
			continue
		count++
		PP.setEmotion(PAI_EMOTION_GHOST_ALERT)
		PP.alertUpdate()
		after(PP, 1 MINUTE, TYPE_PROC_REF(/obj/item/paicard, clear_invite_overlay))
	return count

/mob/observer/dead/speech_bubble_appearance()
	return "ghost"

// Lets a ghost know someone's trying to bring them back, and for them to get into their body.
// Mostly the same as TG's sans the hud element, since we don't have TG huds.
/mob/observer/dead/proc/notify_revive(message as text, sound /*: /file */, flashwindow = TRUE as num, atom/source) as null
	if(!COOLDOWN_FINISHED(src, revive_notification_cooldown))
		return
	COOLDOWN_START(src, revive_notification_cooldown, 2 MINUTES)

	if(flashwindow)
		window_flash(client)
	if(message)
		to_chat(src, span_ghostalert(span_huge("[message]")))
		if(source)
			throw_alert("[handle_text(handle_of(source))]_notify_revive", /atom/movable/screen/alert/notify_cloning, new_master = source)
	to_chat(src, span_ghostalert("<a href='byond://?src=[REF(src)];reenter=1'>(Click to re-enter)</a>"))
	if(sound)
		SEND_SOUND(src, sound(sound))

/mob/observer/dead/proc/respawn() as null
	src.abandon_mob()

/mob/observer/dead/proc/backup_ping() as null
	if(!mind)
		to_chat(src,span_warning("Your ghost is missing game values that allow this functionality, sorry."))
		return
	var/datum/transcore_db/db = SStranscore.db_by_mind_name(mind.name)
	if(db)
		var/datum/transhuman/mind_record/record = db.backed_up[src.mind.name]
		if(!(record.dead_state == MR_DEAD))
			if(ELAPSED(src, timeofdeath, CLOCK_WORLD) > 5 MINUTES)	//Allows notify transcore to be used if you have an entry but for some reason weren't marked as dead
				record.set_dead_state(MR_DEAD)				//Such as if you got scanned but didn't take an implant. It's a little funky, but I mean, you got scanned
				db.notify(record)						//So you probably will want to let someone know if you die.
				STAMP(record, last_notification, CLOCK_WORLD)
				to_chat(src, span_notice("New notification has been sent."))
			else
				to_chat(src, span_warning("Your backup is not past-due yet."))
		else if(ELAPSED(record, last_notification, CLOCK_WORLD) < 5 MINUTES)
			to_chat(src, span_warning("Too little time has passed since your last notification."))
		else
			db.notify(record)
			STAMP(record, last_notification, CLOCK_WORLD)
			to_chat(src, span_notice("New notification has been sent."))
	else
		to_chat(src,span_warning("No backup record could be found, sorry."))
// Revert Removal
/mob/observer/dead/proc/backup_delay() as null
	if(!mind)
		to_chat(src,span_warning("Your ghost is missing game values that allow this functionality, sorry."))
		return
	var/datum/transcore_db/db = SStranscore.db_by_mind_name(mind.name)
	if(db)
		var/datum/transhuman/mind_record/record = db.backed_up[src.mind.name]
		if(record.dead_state == MR_DEAD || !(record.do_notify))
			to_chat(src, span_warning("The notification has already happened or been delayed."))
		else
			record.do_notify = FALSE
			to_chat(src, span_notice("Overdue mind backup notification delayed successfully."))
	else
		to_chat(src,span_warning("No backup record could be found, sorry."))

/mob/observer/dead/proc/findghostpod() as null //Moves the ghost instead of just changing the ghosts's eye -Nodrak
	if(!isobserver(src)) //Make sure they're an observer!
		return

	if(selecting_ghostrole)
		return

	var/datum/tgui_module/ghost_spawn_menu/menu = new(src)
	menu.tgui_interact(src)

/mob/observer/dead/proc/findautoresleever() as null
	if(!isobserver(src)) //Make sure they're an observer!
		return

	// Set up an assorted list of auto-resleevers using their area name as the key, (as there should only ever be one per area)
	var/list/autoresleevers /*: list(text = /obj/machinery/transhuman/autoresleever) */ = list()
	for(var/obj/machinery/transhuman/autoresleever/A in REGISTRY_MEMBERS(REGISTRY_AUTORESLEEVERS))
		if(A.spawntype)
			continue
		else
			var/area/resleever_area = get_area(A)
			autoresleevers[resleever_area.name] = A

	var/obj/machinery/transhuman/autoresleever/chosen_resleever = null
	if(length(autoresleevers) > 1)
		// Prompt user to choose which one they wanna go to
		open_request(src, /datum/prompt/choice, PROC_REF(autoresleever_chosen), answerer = src, title = "Choose Auto-Resleever", question = "There are multiple auto-resleevers available! Choose one.", choices = autoresleevers, timeout = 0)
		return
	else
		// If there's less than one, just choose whatever one is available (if any)
		chosen_resleever = autoresleevers[pick(autoresleevers)]
	go_to_autoresleever(chosen_resleever)

/mob/observer/dead/proc/autoresleever_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return autoresleever_choice_apply(A)

/mob/observer/dead/proc/autoresleever_choice_apply(datum/act/request/A) as null
	var/datum/prompt/choice/ask = A.answer
	go_to_autoresleever(ask.choices[ask.value])

/mob/observer/dead/proc/go_to_autoresleever(obj/machinery/transhuman/autoresleever/chosen_resleever) as null
	if(!chosen_resleever)
		to_chat(src, span_warning("There appears to be no auto-resleevers available."))
		return
	var/L = get_turf(chosen_resleever)
	if(!L)
		to_chat(src, span_warning("There appears to be something wrong with this auto-resleever, try again."))
		return

	forceMove(L)

/mob/observer
	low_priority = TRUE


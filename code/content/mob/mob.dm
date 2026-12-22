// Mob registries (code/datums/registry_declarations.dm). Every mob is in
// REGISTRY_MOBS while materialized; REGISTRY_LIVING_MOBS / REGISTRY_DEAD_MOBS
// follow its stat and REGISTRY_PLAYERS its client (Login/Logout). All of them
// drop a mob by themselves when it is deleted.
REGISTRY_MEMBERSHIP(/mob, REGISTRY_MOBS)
REGISTRY_MEMBERSHIP(/mob, REGISTRY_LIVING_MOBS)
REGISTRY_MEMBERSHIP(/mob, REGISTRY_DEAD_MOBS)
REGISTRY_MEMBERSHIP(/mob, REGISTRY_PLAYERS)

REGISTRY_MEMBERSHIP(/mob, REGISTRY_ENTOPIC_USERS)

REGISTRY_MEMBERSHIP(/mob/living, REGISTRY_FORCED_AMBIANCE)

/mob/on_materialize()
	. = ..()
	registry_join(stat == DEAD ? REGISTRY_DEAD_MOBS : REGISTRY_LIVING_MOBS, src) // ALLOW(decl): registry picked by stat


/mob/on_destroy(force as num)//This makes sure that mobs withGLOB.clients/keys are not just deleted from the game.
	publish_mob_chunk(src, FALSE)
	if(client)
		stack_trace("Mob with client has been deleted.")

	persistent_client?.set_mob(null)

	unset_machine()
	clear_fullscreen()
	// The screen objects are ours (rel_set by the HUD setup) and go in teardown.
	if(client)
		client_screen_clear(client)
	if(mind && mind.current == src)
		spellremove(src)
	if(!istype(src,/mob/observer))
		ghostize(FALSE)
	for(var/key in alerts) //clear out alerts
		clear_alert(key)
	if(src?.pulling_target())
		stop_pulling() //TG does this on atom/movable but our stop_pulling proc is here so whatever

	// Our bellies go with us through the declared ownership policy.
	for(var/mob/observer/dead/M in src?.follower_list())
		M.stop_following()
	motiontracker_unsubscribe(TRUE) // Force unsubscribe
	// mind.current / mind.original_character are relation views: they clear as we go.
	..()
	update_client_z(null)
	//return QDEL_HINT_HARDDEL_NOW

/// The area it starts in (preset): what the gravity checks read before it ever enters an area.
/mob/proc/start_lastarea(target) as /area
	return get_area(src)

/// Its own keyboard input to start with (the focus relation's starting occupant).
/mob/proc/start_focus(current /*: /datum|path|null */, mapload as num) as /mob
	return src

/// Called from base of /mob/Initialise : (mob)
ACTION(world_mob_created, mob/mob, FIXED, notice = /datum/notice/world_mob_created)

/// The world hears of it, then its size, mob chunk and creation log, once its Initialize() chain has returned (a setup() hook of /mob): a rolled size_multiplier or icon scale (rolls()) is in place by then.
/mob/proc/finish_mob_setup() as null
	PUBLISH(WORLD_NOTICE_BUS, world_mob_created, mob = src)
	update_transform() // Some mobs may start bigger or smaller than normal.
	publish_mob_chunk(src, TRUE)
	log_mob_tag(src, "TAG: [tag] CREATED: [key_name(src)] \[[type]\]")
	//return QDEL_HINT_HARDDEL_NOW Just keep track of mob references. They delete SO much faster now.

/mob/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)

	if(!client && !teleop())	return

	if (type)
		if((type & VISIBLE_MESSAGE) && (is_blind() || has_status(STAT_PARALYZED)) )//Vision related
			if (!( alt ))
				return
			else
				msg = alt
				type = alt_type
		if ((type & AUDIBLE_MESSAGE) && is_deaf())//Hearing related
			if (!( alt ))
				return
			else
				msg = alt
				type = alt_type
				if ((type & VISIBLE_MESSAGE) && (sdisabilities & BLIND))
					return
	// Added voice muffling for Issue 41.
	if(stat == UNCONSCIOUS || has_status(STAT_SLEEPING))
		to_chat(src, span_filter_notice(span_italics("... You can almost hear someone talking ...")))
	else
		if(teleop())
			to_chat(teleop(), create_text_tag("body", "BODY:", teleop().client) + "[msg]", type = chat_type)
		else
			to_chat(src, msg, type = chat_type)
	return

// Show a message to all mobs and objects in sight of this one
// This would be for visible actions by the src mob
// message is the message output to anyone who can see e.g. "[src] does something!"
// self_message (optional) is what the src mob sees  e.g. "You do something!"
// blind_message (optional) is what blind people will hear e.g. "You hear something!"
/mob/visible_message(message as text, self_message as num|text, blind_message as text, list/exclude_mobs /*: list(/mob) */ = null, range = world.view as num, runemessage as text, chat_type as text)
	if(self_message)
		if(LAZYLEN(exclude_mobs))
			exclude_mobs |= src
		else
			exclude_mobs = list(src)
		show_message(self_message, 1, blind_message, 2, chat_type)
	if(isnull(runemessage))
		runemessage = -1
	. = ..(message, blind_message, exclude_mobs, range, runemessage, chat_type) // Really not ideal that atom/visible_message has different arg numbering :(

// Returns an amount of power drawn from the object (-1 if it's not viable).
// If drain_check is set it will not actually drain power, just return a value.
// If surge is set, it will destroy/damage the recipient and not return any power.
// Not sure where to define this, so it can sit here for the rest of time.
/atom/proc/drain_power(drain_check as num,surge as num, amount = 0 as num) as num
	return -1

// used for petrification machines
/proc/get_ultimate_mob(atom/source) as /mob
	READS_FROM(source)
	var/mob/ultimate_mob
	var/atom/to_check = source.loc
	var/n = 0
	while (to_check && !isturf(to_check) && n++ < 16)
		if (ismob(to_check))
			ultimate_mob = to_check
			to_check = to_check.loc
	return ultimate_mob

// Show a message to all mobs and objects in earshot of this one
// This would be for audible actions by the src mob
// message is the message output to anyone who can hear.
// self_message (optional) is what the src mob hears.
// deaf_message (optional) is what deaf people will see.
// hearing_distance (optional) is the range, how many tiles away the message can be heard.
/mob/audible_message(message as text, deaf_message as text, hearing_distance as num, self_message as text, radio_message as text, runemessage as text, chat_type as text)

	var/range = hearing_distance || world.view
	var/list/hear = get_mobs_and_objs_in_view_fast(get_turf(src),range,remote_ghosts = FALSE)

	var/list/hearing_mobs = hear["mobs"]
	var/list/hearing_objs = hear["objs"]

	if(isnull(runemessage))
		runemessage = -1 // Symmetry with mob/audible_message, despite the fact this one doesn't call parent. Maybe it should!

	if(radio_message)
		for(var/obj/O as anything in hearing_objs)
			O.hear_talk(src, list(new /datum/multilingual_say_piece(GLOB.all_languages["Noise"], radio_message)), null)
	else
		for(var/obj/O as anything in hearing_objs)
			O.show_message(message, AUDIBLE_MESSAGE, deaf_message, VISIBLE_MESSAGE)

	for(var/mob/M as anything in hearing_mobs)
		var/msg = message
		if(self_message && M==src)
			msg = self_message
		M.show_message(msg, AUDIBLE_MESSAGE, deaf_message, VISIBLE_MESSAGE, chat_type)
		if(runemessage != -1)
			M.create_chat_message(src, "[runemessage || message]", FALSE, list("emote"), audible = FALSE)

/// `who` was the last to push, drag or grab this mob: remembered when it is a carbon, else the old assailant is forgotten (LAssailant is a weak slot).
/mob/proc/note_assailant(mob/living/who) as null
	if(iscarbon(who))
		STATE_REF_SET(src, attacker, LAssailant, who)
	else
		STATE_REF_SET(src, attacker, LAssailant, null)

/// The last mob/living/carbon to push, drag or grab this mob (slimes recognise a friend by it): a weak lazy state field, null once it is gone.
/mob/proc/assailant() as /mob/living
	return STATE_REF(src, attacker, LAssailant)

/// The mob this clientless mob's player is controlling remotely (an aghost, an AI's eye, a VR avatar), so it is not treated as SSD even though its client is
/// null: a weak lazy state field, null once that mob is gone. The controller may be the mob itself.
/mob/proc/teleop() as /mob
	return STATE_REF(src, mob_misc, teleop)

/mob/proc/findname(msg) /*returns: num|/mob*/
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if (M.real_name == text("[]", msg))
			return M
	return 0

#define UNBUCKLED 0
#define PARTIALLY_BUCKLED 1
#define FULLY_BUCKLED 2
/mob/proc/buckled() as num
	// Preliminary work for a future buckle rewrite,
	// where one might be fully restrained (like an elecrical chair), or merely secured (shuttle chair, keeping you safe but not otherwise restrained from acting)
	if(!src?.buckled_to())
		return UNBUCKLED
	return restrained() ? FULLY_BUCKLED : PARTIALLY_BUCKLED

/mob/proc/is_blind() as num
	return ((sdisabilities & BLIND) || blinded || incapacitated(INCAPACITATION_KNOCKOUT))

/mob/proc/is_deaf() as num
	return ((sdisabilities & DEAF) || has_status(STAT_DEAFENED) || incapacitated(INCAPACITATION_KNOCKOUT))

/mob/proc/is_paralyzed() as num
	return status_units(STAT_PARALYZED)

/mob/proc/is_physically_disabled() as num
	return incapacitated(INCAPACITATION_DISABLED)

/mob/proc/cannot_stand() as num
	return incapacitated(INCAPACITATION_KNOCKDOWN)

/mob/proc/incapacitated(incapacitation_flags = INCAPACITATION_DEFAULT as num) as num
	if((incapacitation_flags & INCAPACITATION_STUNNED) && has_status(STAT_STUNNED))
		return 1

	if((incapacitation_flags & INCAPACITATION_FORCELYING) && (has_status(STAT_WEAKENED) || resting))
		return 1

	if((incapacitation_flags & INCAPACITATION_KNOCKOUT) && (stat || has_status(STAT_SLEEPING)))
		return 1

	if((incapacitation_flags & INCAPACITATION_RESTRAINED) && restrained())
		return 1

	if((incapacitation_flags & (INCAPACITATION_BUCKLED_PARTIALLY|INCAPACITATION_BUCKLED_FULLY)))
		var/buckling = buckled()
		if(buckling >= PARTIALLY_BUCKLED && (incapacitation_flags & INCAPACITATION_BUCKLED_PARTIALLY))
			return 1
		if(buckling == FULLY_BUCKLED && (incapacitation_flags & INCAPACITATION_BUCKLED_FULLY))
			return 1

	return 0

#undef UNBUCKLED
#undef PARTIALLY_BUCKLED
#undef FULLY_BUCKLED

/mob/proc/restrained() as num
	return

/// From base of /mob/proc/reset_perspective() : ()
ACTION(mob_reset_perspective, FIXED, notice = /datum/notice/mob_reset_perspective)

/**
 * Reset the attached clients perspective (viewpoint)
 *
 * reset_perspective() set eye to common default : mob on turf, loc otherwise. If the client mob is inside an object with REMOTEVIEW_ON_ENTER, it will restart that object's remote view.
 * reset_perspective(thing) set the eye to the thing (if it's equal to current default reset to mob perspective). This ignores REMOTEVIEW_ON_ENTER, and forces focus to the mob.
 */
/mob/proc/reset_perspective(atom/new_eye) as num
	SHOULD_CALL_PARENT(TRUE)
	if(!client)
		return
	if(!isnull(new_eye) && QDELETED(new_eye))
		new_eye = src // Something has gone terribly wrong

	if(new_eye)
		if(ismovable(new_eye))
			//Set the new eye unless it's us
			if(new_eye != src)
				client.perspective = EYE_PERSPECTIVE
				client.set_eye(new_eye)
			else
				client.set_eye(client.mob)
				client.perspective = MOB_PERSPECTIVE

		else if(isturf(new_eye))
			//Set to the turf unless it's our current turf
			if(new_eye != loc)
				client.perspective = EYE_PERSPECTIVE
				client.set_eye(new_eye)
			else
				client.set_eye(client.mob)
				client.perspective = MOB_PERSPECTIVE
		else
			return TRUE //no setting eye to stupid things like areas or whatever
	else
		//If we return focus to our own mob, but we are still inside something with an inherent remote view. Restart it.
		if(restore_remote_views())
			return TRUE
		//Reset to common defaults: mob if on turf, otherwise current loc. Fallback to mob if we are in nullspace.
		if(isturf(loc) || isnull(loc))
			client.set_eye(client.mob)
			client.perspective = MOB_PERSPECTIVE
		else
			client.perspective = EYE_PERSPECTIVE
			client.set_eye(loc)
	/// Signal sent after the eye has been successfully updated, with the client existing.
	PUBLISH(src, mob_reset_perspective)
	return TRUE

/// Reapplies remote views based on object type and flags. Returns true if the view was assigned.
/mob/proc/restore_remote_views() as num
	if(!loc) // Nullspace during respawn
		return FALSE
	if(QDELETED(loc) || QDELETED(src)) // location or ourselves is qdeleted, don't restart remote viewing during destroy
		return FALSE
	if(isturf(loc)) // Cannot be remote if it was a turf, also obj and turf flags overlap so stepping into space triggers remoteview endlessly.
		return FALSE
	// Check if we actually need to drop our current remote view component, as this is expensive to do, and leads to more difficult to understand error prone logic
	var/datum/remote_view/remote_comp = remote_view
	if(remote_comp?.looking_at_target_already(loc))
		return FALSE
	if(isitem(loc) || isbelly(loc) || ismecha(loc)) // Requires more careful handling than structures because they are held by mobs
		begin_remote_view(/datum/remote_view/mob_holding_item, loc, null, /datum/remote_view_config/inside_object)
		return TRUE
	if(loc.flags & REMOTEVIEW_ON_ENTER) // Handle atoms that begin a remote view upon entering them.
		begin_remote_view(/datum/remote_view, loc, null, /datum/remote_view_config/inside_object)
		return TRUE
	return FALSE

/mob/proc/ret_grab(list/L, flag as num) as /list /*returns: list(/mob|null)*/
	return

/mob/verb/memory() as null
	set name = "Notes"
	set desc = "View notes stored for this round only."
	set hidden = TRUE
	if(mind)
		mind.show_memory(src)
	else
		to_chat(src, "The game appears to have misplaced your mind datum, so we can't show you your notes.")

/// Adds a note to the round's notes (the Notes window's Add Note does the same).
/mob/proc/add_memory(msg as text) as null
	msg = sanitize(msg)

	if(mind)
		mind.store_memory(msg)
	else
		to_chat(src, "The game appears to have misplaced your mind datum, so we can't show you your notes.")

/mob/proc/store_memory(msg as message, popup, sane = 1 as num) as null
	msg = copytext(msg, 1, MAX_MESSAGE_LEN)

	if (sane)
		msg = sanitize(msg)

	if (length(memory) == 0)
		set_memory(memory + msg)
	else
		set_memory(memory + ("<BR>[msg]"))

	if (popup)
		memory()

/mob/proc/update_flavor_text() as null
	set src in usr
	if(usr != src)
		to_chat(src, "No.")
	open_request(src, /datum/prompt/text, PROC_REF(flavor_text_entered), answerer = src, timeout = 0, title = "Flavor Text", question = "Set the flavor text in your 'examine' verb.", default = html_decode(bio.flavor_text), max_len = MAX_MESSAGE_LEN, multiline = TRUE)

/mob/proc/flavor_text_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	return flavor_text_apply(A.answer.value)

/mob/proc/flavor_text_apply(new_text as text) as null
	bio.flavor_text = new_text

/mob/proc/warn_flavor_changed() as null
	if(bio.flavor_text && bio.flavor_text != "") // don't spam people that don't use it!
		to_chat(src, span_filter_notice("<h2 class='alert'>OOC Warning:</h2>"))
		to_chat(src, span_filter_notice(span_warning("Your flavor text is likely out of date! <a href='byond://?src=[REF(src)];flavor_change=1'>Change</a>")))

/// Flavor text as players read it: "||" pairs hide spoilers, the chat's emphasis markers (GLOB.speech_toppings) style the rest, line breaks kept.
/// The character setup's live preview renders the same rules (tgui/kit FormattedText).
/proc/render_flavor(text as text) as text
	var/list/parts /*: list(text) */ = splittext(text, "||")
	. = ""
	for(var/i in 1 to length(parts))
		var/part = encode_html_emphasis(parts[i])
		. += (i % 2) ? part : span_spoiler(part)
	. = replacetext(., "\n", "<BR>")

/mob/proc/print_flavor_text() as text
	if (bio.flavor_text && bio.flavor_text != "")
		var/msg = replacetext(bio.flavor_text, "\n", " ")
		if(length(msg) <= 40)
			return span_notice(render_flavor(msg))
		else
			// Shortened before rendering, so a cut never splits a tag; a marker left open just shows as typed.
			return span_notice("[render_flavor(copytext(msg, 1, 37))]... <a href='byond://?src=[REF(src)];flavor_more=1'>More...</a>")

/mob/proc/set_respawn_timer(time as num) as null
	// Try to figure out what time to use

	// Special cases, can never respawn
	var/forbidden = FALSE
	if(time == RESPAWN_NEVER || ticker_mode()?.deny_respawn || !CONFIG_GET(flag/abandon_allowed) || !CONFIG_GET(flag/respawn))
		forbidden = TRUE
		time = 0

	// Special case for observing before game start
	else if(round_game_state() <= GAME_STATE_SETTING_UP)
		time = 1 MINUTE

	// Wasn't given a time, use the config time
	else if(!time)
		time = CONFIG_GET(number/respawn_time)

	var/keytouse = ckey
	// Try harder to find a key to use
	if(!keytouse && key)
		keytouse = ckey(key)
	else if(!keytouse && mind?.key)
		keytouse = ckey(mind.key)

	SSmobs.set_respawn_wait(keytouse, time, forbidden)

/mob/observer/dead/set_respawn_timer()
	if(CONFIG_GET(flag/antag_hud_restricted) && has_enabled_antagHUD)
		..(RESPAWN_NEVER)
	else
		return // Don't set it, no need

/mob/verb/abandon_mob() as null
	set name = "Return to Menu"
	set hidden = TRUE // the Menu page
	if(istype(src, /mob/new_player))
		to_chat(src, span_boldnotice("You are already in the lobby!"))
		return

	if(stat != DEAD || !SSticker)
		to_chat(src, span_boldnotice("You must be dead to use this!"))
		return

	// Final chance to abort "respawning"
	if(mind && timeofdeath) // They had spawned before
		open_request(src, /datum/prompt/choice/abandon_mob, PROC_REF(abandon_mob_confirmed), answerer = src)
		return
	abandon_mob_finish(FALSE)

/// Leaving for the lobby: only while still dead.
/datum/prompt/choice/abandon_mob
	title = "Confirmation"
	question = "Returning to the menu will prevent your character from being revived in-round. Are you sure?"
	choices = list("No, wait", "Yes, leave")
	buttons = TRUE
	timeout = 0

/datum/prompt/choice/abandon_mob/recheck_extra()
	return answerer.stat == DEAD ? null : "not dead"

/// Quitting the round on the way out; no still returns to the lobby.
/datum/prompt/choice/abandon_mob/quit_round
	title = "Quit This Round"
	question = "Do you want to Quit This Round before you return to lobby? This will properly remove you from manifest, as well as prevent resleeving. BEWARE: Pressing 'NO' will STILL return you to lobby!"
	choices = list("Quit Round", "No")

/mob/proc/abandon_mob_confirmed(datum/act/request/A) as null
	if(A.answer?.value != "Yes, leave")
		return
	if(mind?.assigned_role)
		open_request(src, /datum/prompt/choice/abandon_mob/quit_round, PROC_REF(abandon_mob_quit_answered), answerer = src)
		return
	abandon_mob_finish(FALSE)

/mob/proc/abandon_mob_quit_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	abandon_mob_finish(A.answer.value == "Quit Round")

/// Quits the round for this mob's mind: its objectives end, resleeving is given up, its job is freed and its records and manifest entry go. One
/// action for the ghost's Quit This Round and for the lobby return.
/mob/proc/quit_round_release() as null
	if(!mind)
		return
	//Update any existing objectives involving this mob.
	for(var/datum/objective/O in REGISTRY_MEMBERS(REGISTRY_OBJECTIVES))
		if(O.target == mind)
			if(O.owner && O.owner.current)
				to_chat(O.owner.current,span_warning("You get the feeling your target is no longer within your reach..."))
			spent(O)

	//Resleeving cleanup
	SStranscore.leave_round(src)

	//Job slot cleanup
	SSjob.free_role(mind.assigned_role)

	//Their objectives cleanup
	if(length(mind.objectives))
		// each dying objective leaves mind.objectives on its own (works for the OWN or pair declaration)
		for(var/datum/objective/O as anything in mind.objectives.Copy())
			spent(O)
		mind.set_special_role(null)

	//Cut the PDA manifest (ugh)
	if(GLOB.PDA_Manifest.len)
		GLOB.PDA_Manifest.Cut()
	for(var/datum/data/record/R in GLOB.data_core.medical)
		if((R.fields["name"] == real_name))
			spent(R)
	for(var/datum/data/record/T in GLOB.data_core.security)
		if((T.fields["name"] == real_name))
			spent(T)
	for(var/datum/data/record/G in GLOB.data_core.general)
		if((G.fields["name"] == real_name))
			spent(G)

	//This removes them from being 'active' list on join screen
	mind.set_assigned_role(null)
	to_chat(src,span_notice("Your job has been free'd up, and you can rejoin as another character or quit. Thanks for properly quitting round, it helps the server!"))

/// Leaves the body for the lobby; `quit_round` also frees the job and removes the records.
/mob/proc/abandon_mob_finish(quit_round as num) as null
	if(quit_round && mind)
		quit_round_release()

	// Beyond this point, you're going to respawn

	if(!client)
		log_game("[key] AM failed due to disconnect.")
		return
	client_screen_clear(client)
	client_screen_add(client, GLOB.click_catcher)
	if(!client)
		log_game("[key] AM failed due to disconnect.")
		return

	announce_ghost_joinleave(client, 0)

	var/mob/new_player/M = new /mob/new_player()
	if(!client)
		log_game("[key] AM failed due to disconnect.")
		spent(M)
		bind_player(M, null)
		return

	M.has_respawned = TRUE //When we returned to main menu, send respawn message
	bind_player(M, key)

	if(M.mind)
		M.mind.reset()
	return

/client/verb/changes() as null
	set name = "Changelog"
	set hidden = TRUE // the Menu page

	if(!GLOB.changelog_tgui)
		rel_set(GLOB, nameof(GLOB.changelog_tgui), new /datum/changelog())
	GLOB.changelog_tgui.tgui_interact(usr)

	if(prefs?.read_preference(/datum/preference/text/lastchangelog) != GLOB.changelog_hash)
		prefs.write_preference_by_type(/datum/preference/text/lastchangelog, GLOB.changelog_hash)

/mob/verb/observe() as null
	set name = "Observe"
	set hidden = TRUE // the Menu page and the lobby
	var/is_admin = 0

	if(check_rights_for(client, R_ADMIN|R_EVENT))
		is_admin = 1
	else if(stat != DEAD || isnewplayer(src))
		to_chat(src, span_filter_notice("[span_blue("You must be observing to use this!")]"))
		return

	if(is_admin && stat == DEAD)
		is_admin = 0

	var/list/targets /*: list(text = /atom) */ = list()

	targets += observe_list_format(REGISTRY_MEMBERS(REGISTRY_NUKE_DISKS))
	targets += observe_list_format(REGISTRY_MEMBERS(REGISTRY_SINGULARITIES))
	targets += getmobs()
	targets += observe_list_format(sort_names(REGISTRY_MEMBERS(REGISTRY_MECHAS)))
	targets += observe_list_format(shuttles_ships().Copy())

	client.perspective = EYE_PERSPECTIVE

	var/ok = "[is_admin ? "Admin Observe" : "Observe"]"
	open_request(src, /datum/prompt/choice/observe_target, PROC_REF(observe_target_chosen), answerer = src, question = "Select something to [ok]:", choices = targets, is_admin = is_admin)

/datum/prompt/choice/observe_target
	title = "Select Target"
	timeout = 0
	var/is_admin = FALSE as num

/mob/proc/observe_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return observe_target_apply(A)

/mob/proc/observe_target_apply(datum/act/request/A) as null
	var/datum/prompt/choice/observe_target/ask = A.answer
	var/is_admin = ask.is_admin
	var/mob/mob_eye = ask.choices[ask.value]

	if(client && mob_eye)
		begin_remote_view(/datum/remote_view, mob_eye)
		if(is_admin)
			client.adminobs = TRUE
			if(mob_eye == client.mob || !is_remote_viewing())
				client.adminobs = FALSE

/mob/verb/cancel_camera() as null
	set name = "Cancel Camera View"
	set hidden = TRUE // the Menu page
	reset_perspective()


/mob/proc/topic_flavor_more(datum/act/op/A) as num
	var/mob/user = A.actor
	// The whole text, in chat where the shortened one was.
	to_chat(user, examine_block(span_infoplain(span_notice(render_flavor(bio.flavor_text)))))
	return TRUE

/mob/proc/topic_flavor_change(datum/act/op/A, href_flavor_change as text) as num
	update_flavor_text()
	return TRUE

///Proc that checks to see if we DO damage via pulling or not.
/mob/proc/pull_damage() as num
	return FALSE

///Proc that says if it's POSSIBLE to be damaged via pulling or not.
/mob/proc/pull_can_damage() as num
	return FALSE

/// Release the pulling end even when it belongs to a wheelchair. A mob also
/// announces letting go of a person through its existing verb.
/atom/movable/proc/release_pull() as null
	link_break(src, LK_PULLING)

/mob/release_pull()
	stop_pulling()

/mob/verb/stop_pulling() as null

	set name = "Stop Pulling"
	set hidden = TRUE

	var/atom/movable/pulling = src?.pulling_target()
	if(pulling)
		if(ishuman(pulling))
			var/mob/living/carbon/human/H = pulling
			act_message(src, H, MSG_SELF(span_notice("You let go of %T%.")), MSG_OTHERS(span_warning("%U% lets go of %T%.")), exclude = list(H))
			if(!H.stat)
				to_chat(H, span_warning("\The [src] lets go of you."))
		// pull_released() clears the pull HUD icon.
		link_break(src, LK_PULLING, pulling)

/mob/proc/start_pulling(atom/movable/AM) as num

	if ( !AM || src==AM || !isturf(loc) )	//if there's no person pulling OR the person is pulling themself OR the object being pulled is inside something: abort!
		return

	if (AM.anchored)
		to_chat(src, span_warning("It won't budge!"))
		return

	if(lying)
		return

	var/mob/M = AM
	if(ismob(AM))

		if(!movement_of(src).pull_mobs || !movement_of(src).pull_size)
			to_chat(src, span_warning("They won't budge!"))
			return

		if((get_effective_size(FALSE) < M.get_effective_size(TRUE)) && (movement_of(src).pull_mobs != MOB_PULL_LARGER))
			to_chat(src, span_warning("[M] is too large for you to move!"))
			return

		if((get_effective_size(FALSE) == M.get_effective_size(TRUE)) && (movement_of(src).pull_mobs == MOB_PULL_SMALLER))
			to_chat(src, span_warning("[M] is too heavy for you to move!"))
			return

		// If your size is larger than theirs and you have some
		// kind of mob pull value AT ALL, you will be able to pull
		// them, so don't bother checking that explicitly.

		if(LAZYLEN(M?.grabbed_by_list()))
			// Only start pulling when nobody else has a grab on them
			. = 1
			for(var/obj/item/grab/G in M?.grabbed_by_list())
				if(G?.grab_assailant() != src)
					. = 0
				else
					spent(G)
			if(!.)
				to_chat(src, span_warning("Somebody has a grip on them!"))
				return

		M.note_assailant(src)

		if(movement_of(M).no_pull_when_living && !(M.stat == DEAD)) //If it's now allowed to be pulled when living, and it's not dead yet, deny.
			to_chat(src, span_warning("\The [M] won't let you just pull them!"))
			return

	else if(isobj(AM))
		var/obj/I = AM
		if(!movement_of(src).pull_size || movement_of(src).pull_size < I.w_class)
			to_chat(src, span_warning("It won't budge!"))
			return

	var/pulling_old = src?.pulling_target()
	if(pulling_old)
		stop_pulling()
		// Are we pulling the same thing twice? Just stop pulling.
		if(pulling_old == AM)
			return

	// pull_link() raises the pull HUD icon and the status channel. The pair takes one puller per pulled, so it also drops AM's previous puller, if any.
	if(!pull_link(AM))
		return

	if(ishuman(AM))
		var/mob/living/carbon/human/H = AM
		if(H.lying) // If they're on the ground we're probably dragging their arms to move them
			act_message(src, H, MSG_SELF(span_notice("You lean down and grip %T%'s arms.")), MSG_OTHERS(span_warning("%U% leans down and grips %T%'s arms.")), exclude = list(H))
			if(!H.stat)
				to_chat(H, span_warning("\The [src] leans down and grips your arms."))
		else //Otherwise we're probably just holding their arm to lead them somewhere
			act_message(src, H, MSG_SELF(span_notice("You grip %T%'s arm.")), MSG_OTHERS(span_warning("%U% grips %T%'s arm.")), exclude = list(H))
			if(!H.stat)
				to_chat(H, span_warning("\The [src] grips your arm."))
		play_sfx(loc, SFX_WEAPONS_THUDSWOOSH, 0.5, vary = FALSE, extrarange = 0) //Quieter than hugging/grabbing but we still want some audio feedback

		if(H.pull_can_damage())
			to_chat(src, span_danger(span_large("Pulling \the [H] in their current condition could easily worsen their injuries.")), type = MESSAGE_TYPE_WARNING)

// We have pulled something before, so we should be able to safely continue pulling it. This proc is only for portals!
/// src pulls AM (a mob, or a wheelchair pulling its pusher): the pull link (LK_PULLING / LK_PULLED_BY) and what pulling does to the puller's HUD and the pulled's
/// momentum. FALSE when the link was refused.
/atom/movable/proc/pull_link(atom/movable/AM) as num
	if(!link_make(src, LK_PULLING, AM))
		return FALSE
	if(ismob(src))
		var/mob/M = src
		PUBLISH_CHANGE(M, MOB_KEY_STATUS)
		if(hud_of(M)?.pullin)
			hud_of(M)?.pullin?.icon_state = "pull1"
	if(ismob(AM))
		var/mob/pulled = AM
		STATE_SET(pulled, mob_misc, inertia_dir, 0)
	return TRUE

/// links(holds_while) of the pull pair: it stands while the two are within a tile of each other.
/atom/movable/proc/link_stays_in_pull_range(atom/movable/pulled) as num
	return link_in_range(pulled, 1)

/// The pull link broke: the puller's HUD icon drops.
/atom/movable/proc/pull_released(atom/movable/was_pulled) as null
	if(!ismob(src))
		return
	var/mob/M = src
	PUBLISH_CHANGE(M, MOB_KEY_STATUS)
	if(hud_of(M)?.pullin)
		hud_of(M)?.pullin?.icon_state = "pull0"

/mob/proc/continue_pulling(atom/movable/AM) as null

	if ( !AM || src==AM || !isturf(loc) )	//if there's no person pulling OR the person is pulling themself OR the object being pulled is inside something: abort!
		return

	if (AM.anchored)
		return

	// pull_link() raises the pull HUD icon only the first time this pair links -- re-affirm the inertia reset
	// unconditionally here since continue_pulling() exists specifically for
	// discontinuous jumps (portals, multi-z, redgates) where it matters every time.
	pull_link(AM)
	if(ismob(AM))
		var/mob/pulled = AM
		STATE_SET(pulled, mob_misc, inertia_dir, 0)

/mob/proc/can_use_hands() as num
	return

/mob/proc/is_active() as num
	return (0 >= stat)

/// Vital-state predicate: is this mob dead (stat)? See code/domains/body/vital_state.dm.
/mob/proc/is_dead() as num
	return stat == DEAD

/// Vital-state predicate: is this mob alive (not DEAD)?
/mob/proc/is_alive() as num
	return stat != DEAD

/mob/proc/is_ready() as num
	return client && !!mind

/mob/proc/get_gender() /*returns: num|text|path*/
	return gender

/mob/proc/name_gender() /*returns: num|text|path*/
	return gender

/mob/proc/see(message as text) as num
	if(!is_active())
		return 0
	to_chat(src,message)
	return 1

/mob/proc/show_viewers(message as text) as null
	for(var/mob/M in exterior_viewers())
		M.see(message)

/// Adds this list to the output to the stat browser
/mob/proc/get_status_tab_items() as /list /*returns: list(text)*/
	. = list()

/// Gets all relevant proc holders for the browser statpenl
/mob/proc/get_proc_holders() as /list /*returns: list(/datum)*/
	. = list()
	//if(mind)
		//. += get_spells_for_statpanel(mind.spell_list)
	//. += get_spells_for_statpanel(mob_spell_list)

/mob/proc/update_misc_tabs() as null
	STATE_SET(src, mob_misc, misc_tabs, null) //Reset misc_tabs every Stat() to prevent old shit sticking around

// facing verbs
/mob/proc/canface() as num
	if(stat)							return 0
	if(anchored)						return 0
	if(transforming)						return 0
	return 1

// Not sure what to call this. Used to check if humans are wearing an AI-controlled exosuit and hence don't need to fall over yet.
/mob/proc/can_stand_overridden() as num
	return 0

//Updates canmove, lying and icons. Could perhaps do with a rename but I can't think of anything to describe it.
/mob/proc/update_canmove() as num
	return canmove

/mob/proc/facedir(ndir as num) as num
	if(!canface())
		DEBUG_INPUT("Denying Facedir for [src] (moving=[client?.moving])")
		return 0
	// Only explicit turn verbs enter here. A conflicting Alt lock would
	// otherwise silently redirect this turn inside set_dir().
	var/locked = STATE_GET(src, mob_misc, facing_dir)
	if(locked && locked != ndir)
		STATE_SET(src, mob_misc, facing_dir, null)
	set_dir(ndir)
	var/obj/buckled = src?.buckled_to()
	if(buckled && buckle_of(buckled).movable)
		buckled.set_dir(ndir)
	// Keep the normal cost for an idle turn, leave an active step's deadline alone.
	if(checkMoveCooldown() && !(isturf(loc) && (isspace(loc) || lastarea?.get_gravity() == 0)))
		setMoveCooldown(movement_delay())
	return 1

/mob/verb/eastface() as num
	set hidden = 1
	return facedir(client.client_dir(EAST))

/mob/verb/westface() as num
	set hidden = 1
	return facedir(client.client_dir(WEST))

/mob/verb/northface() as num
	set hidden = 1
	return facedir(client.client_dir(NORTH))

/mob/verb/southface() as num
	set hidden = 1
	return facedir(client.client_dir(SOUTH))

//This might need a rename but it should replace the can this mob use things check
/mob/proc/IsAdvancedToolUser() as num
	return 0

/mob/proc/Resting(amount as num) as null
	STATE_SET(src, mob_misc, facing_dir, null)
	set_resting(max(max(resting,amount),0))
	update_canmove()
	return

/mob/proc/SetResting(amount as num) as null
	set_resting(max(amount,0))
	update_canmove()
	return

/mob/proc/AdjustResting(amount as num) as null
	set_resting(max(resting + amount,0))
	update_canmove()
	return

/mob/proc/AdjustLosebreath(amount as num) as null
	set_losebreath(CLAMP(losebreath() + amount, 0, 25))

/mob/proc/SetLosebreath(amount as num) as null
	set_losebreath(CLAMP(amount, 0, 25))

/mob/proc/get_species() as text
	return ""

/mob/proc/flash_weak_pain() as null
	flick("weak_pain",hud_used?.pain)

/mob/proc/get_visible_implants(class = 0 as num) as /list /*returns: list(/obj/item)*/
	var/list/visible_implants /*: list(/obj/item) */ = list()
	for(var/obj/item/O in embedded)
		if(O.w_class > class)
			visible_implants += O
	return visible_implants

/mob/proc/embedded_needs_process() as num
	return (LAZYLEN(embedded) > 0)

/// What pulling an embedded object out costs the body it was in (a human's limb and blood, a robot's wiring); `U` is the one pulling.
/mob/proc/yank_out_tear(obj/item/selection, mob/U) as null
	return

/mob/proc/yank_out_done(datum/act/op/A) as num
	var/mob/U = A.actor
	var/obj/item/selection = A.arg("selection")
	var/self = A.arg("self")
	var/mob/S = src
	var/list/valid_objects /*: list(/obj/item) */
	if(!selection || !S || !U)
		return

	if(self)
		act_message(src, null, MSG_SELF(span_boldwarning("You rip [selection] out of your body.")), \
			MSG_OTHERS(span_boldwarning("%U% rips [selection] out of their body.")))
	else
		act_message(src, U, MSG_SELF(span_boldwarning("%T% rips [selection] out of your body.")), \
			MSG_OTHERS(span_boldwarning("%T% rips [selection] out of %U%'s body.")))
	valid_objects = get_visible_implants(0)
	if(valid_objects.len == 1) //Yanking out last object - removing verb.
		clear_alert("embeddedobject")

	yank_out_tear(selection, U)

	selection.forceMove(get_turf(src))
	U.put_in_hands(selection)

	for(var/obj/item/O in pinned)
		if(O == selection)
			rel_remove(src, nameof(pinned), O)
		if(!LAZYLEN(pinned))
			set_anchored(FALSE)
	return 1

/// The preamble of the verbs that work on a body (pulling out an object, popping a joint): the doer is a living mob out of its click
/// cooldown, awake and unrestrained. Starts the cooldown; returns TRUE (after telling the doer why) when the doer may not.
/mob/proc/body_work_refused(mob/doer) as num
	if(!isliving(doer) || !doer.checkClickCooldown())
		return TRUE
	doer.setClickCooldown(2 SECONDS)

	if(doer.stat != CONSCIOUS)
		to_chat(doer, span_filter_notice("You are unconcious and cannot do that!"))
		return TRUE

	if(doer.restrained())
		to_chat(doer, span_filter_notice("You are restrained and cannot do that!"))
		return TRUE
	return FALSE

/// The Yank out object menu entry shows on a mob with something stuck in it that is large enough to pull out.
/mob/proc/yank_out_ready(datum/act/op/A) /*returns: path*/
	if(!length(get_visible_implants(0)))
		return MSG(req_silent)
	return null

/mob/proc/yank_out_chosen(datum/act/op/A) as num
	yank_out_object(A.actor)
	return OP_OK

/// Remove an embedded item at the cost of bleeding and pain.
/mob/proc/yank_out_object(mob/U) as null
	if(body_work_refused(U))
		return

	var/mob/S = src
	var/list/valid_objects /*: list(/obj/item) */ = list()
	var/self = null

	if(S == U)
		self = 1 // Removing object from yourself.

	valid_objects = get_visible_implants(0)
	if(!valid_objects.len)
		if(self)
			to_chat(src, span_filter_notice("You have nothing stuck in your body that is large enough to remove."))
		else
			to_chat(U, span_filter_notice("[src] has nothing stuck in their wounds that is large enough to remove."))
		return

	open_request(src, /datum/prompt/choice/yank_object, PROC_REF(yank_object_chosen), answerer = U, choices = valid_objects, self = self)

/// Which embedded object to pull out: the answerer must still be next to the body.
/datum/prompt/choice/yank_object
	value = null //: /obj/item|null
	title = "Embedded objects"
	question = "What do you want to yank out?"
	timeout = 0
	ask_flags = ASK_ADJACENT | ASK_CAPABLE
	var/self //: num|null

/datum/prompt/choice/yank_object/recheck_extra()
	if(!isnull(value))
		var/obj/item/selected = value
		if(!istype(selected) || QDELETED(selected))
			return "gone"

/mob/proc/yank_object_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return yank_object_apply(A)

/mob/proc/yank_object_apply(datum/act/request/A) as null
	var/datum/prompt/choice/yank_object/ask = A.answer
	var/mob/U = ask.answerer
	var/obj/item/selection = ask.value
	var/self = ask.self
	var/mob/S = src
	if(!(selection in get_visible_implants(0)))
		return
	if(self)
		to_chat(src, span_warning("You attempt to get a good grip on [selection] in your body."))
	else
		to_chat(U, span_warning("You attempt to get a good grip on [selection] in [S]'s body."))

	perform_op(U, src, "yank_out", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("selection" = selection, "self" = self))

//Check for brain worms in head.
/mob/proc/has_brain_worms() as /mob/living/simple_mob/animal/borer

	for(var/mob/living/simple_mob/animal/borer/I in contents)
		return I
	return null


/mob/verb/face_direction() as null

	set name = "Face Direction"
	set hidden = TRUE
	set src = usr

	set_face_dir()

	if(!STATE_GET(src, mob_misc, facing_dir))
		to_chat(src, span_filter_notice("You are now not facing anything."))
	else
		to_chat(src, span_filter_notice("You are now facing [dir2text(STATE_GET(src, mob_misc, facing_dir))]."))

/mob/proc/set_face_dir(newdir as num) as null
	var/locked = STATE_GET(src, mob_misc, facing_dir)
	if(locked && (!newdir || newdir == locked))
		STATE_SET(src, mob_misc, facing_dir, null)
		return
	if(!newdir)
		newdir = dir
	// set_dir consults the current lock, so replace it before turning.
	STATE_SET(src, mob_misc, facing_dir, newdir)
	set_dir(newdir)

/mob/set_dir()
	var/locked = STATE_GET(src, mob_misc, facing_dir)
	if(locked)
		if(!canface() || lying || src?.buckled_to() || restrained())
			STATE_SET(src, mob_misc, facing_dir, null)
		else
			if(dir != locked)
				return ..(locked)
			return
	return ..()

/mob/verb/northfaceperm() as null
	set hidden = 1
	set_face_dir(client.client_dir(NORTH))

/mob/verb/southfaceperm() as null
	set hidden = 1
	set_face_dir(client.client_dir(SOUTH))

/mob/verb/eastfaceperm() as null
	set hidden = 1
	set_face_dir(client.client_dir(EAST))

/mob/verb/westfaceperm() as null
	set hidden = 1
	set_face_dir(client.client_dir(WEST))

// Begin VOREstation edit
/mob/verb/shiftnorth() as num
	set hidden = TRUE
	if(!canface())
		return FALSE
	if(pixel_y <= (default_pixel_y + 16))
		set_pixel_y(pixel_y + 1)
		set_is_shifted(TRUE)

/mob/verb/shiftsouth() as num
	set hidden = TRUE
	if(!canface())
		return FALSE
	if(pixel_y >= (default_pixel_y - 16))
		set_pixel_y(pixel_y - 1)
		set_is_shifted(TRUE)

/mob/verb/shiftwest() as num
	set hidden = TRUE
	if(!canface())
		return FALSE
	if(pixel_x >= (default_pixel_x - 16))
		set_pixel_x(pixel_x - 1)
		set_is_shifted(TRUE)

/mob/verb/shifteast() as num
	set hidden = TRUE
	if(!canface())
		return FALSE
	if(pixel_x <= (default_pixel_x + 16))
		set_pixel_x(pixel_x + 1)
		set_is_shifted(TRUE)

/mob/verb/planeup() as num
	set hidden = TRUE
	if(!canface())
		return FALSE
	if(plane >= MOB_PLANE + 3)	//Don't bother going too high!
		return
	if(layer == MOB_LAYER)	//Become higher
		set_layer(ABOVE_MOB_LAYER)
	set_plane(plane + 1)		//Increase the plane
	if(plane == MOB_PLANE)	//Return to normal
		set_layer(MOB_LAYER)
	set_is_shifted(TRUE)

/mob/verb/planedown() as num
	set hidden = TRUE
	if(!canface())
		return FALSE
	if(plane <= MOB_PLANE - 3)	//Don't bother going too low!
		return
	if(layer == MOB_LAYER)	//Become lower
		set_layer(BELOW_MOB_LAYER)
	set_plane(plane - 1)		//Decrease the plane
	if(plane == MOB_PLANE)	//Return to normal
		set_layer(MOB_LAYER)
	set_is_shifted(TRUE)

// End VOREstation edit

/mob/proc/adjustEarDamage() as null
	return

/mob/proc/setEarDamage() as null
	return

// Set client view distance (size of client's screen). Returns TRUE if anything changed.
/mob/proc/set_viewsize(new_view = world.view) as num
	if (client && new_view != client.view)
		client.view = new_view
		client.attempt_auto_fit_viewport()
		gaze_update(client) // the view reaches other chunks
		return TRUE
	return FALSE

//Throwing stuff

/mob/proc/toggle_throw_mode() as null
	if (STATE_GET(src, mob_misc, in_throw_mode))
		throw_mode_off()
	else
		throw_mode_on()

/mob/proc/throw_mode_off() as null
	STATE_SET(src, mob_misc, in_throw_mode, 0)
	if(hud_used?.throw_icon && !issilicon(src)) //in case we don't have the HUD and we use the hotkey. Silicon use this for something else. Do not overwrite their HUD icon
		hud_used?.throw_icon?.icon_state = "act_throw_off"

/mob/proc/throw_mode_on() as null
	STATE_SET(src, mob_misc, in_throw_mode, 1)
	if(hud_used?.throw_icon && !issilicon(src)) // Silicon use this for something else. Do not overwrite their HUD icon
		hud_used?.throw_icon?.icon_state = "act_throw_on"

/mob/verb/spacebar_throw_on() as null
	set name = ".throwon"
	set hidden = TRUE
	set instant = TRUE
	throw_mode_on()

/mob/verb/spacebar_throw_off() as null
	set name = ".throwoff"
	set hidden = TRUE
	set instant = TRUE
	throw_mode_off()

/mob/proc/is_muzzled() as num
	return 0

/mob/proc/amend_exploitable(obj/item/I) as null
	if(istype(I))
		var/exploitmsg = html_decode("\n" + "Has " + I.name + ".")
		bio.exploit_record = bio.exploit_record + (exploitmsg)

/client/proc/check_has_body_select() as num
	return mob && mob.hud_used && istype(hud_of(mob)?.zone_sel, /atom/movable/screen/zone_sel)

/client/verb/body_toggle_head() as null
	set name = "body-toggle-head"
	set hidden = 1
	toggle_zone_sel(list(BP_HEAD, O_EYES, O_MOUTH))

/client/verb/body_r_arm() as null
	set name = "body-r-arm"
	set hidden = 1
	toggle_zone_sel(list(BP_R_ARM,BP_R_HAND))

/client/verb/body_l_arm() as null
	set name = "body-l-arm"
	set hidden = 1
	toggle_zone_sel(list(BP_L_ARM,BP_L_HAND))

/client/verb/body_chest() as null
	set name = "body-chest"
	set hidden = 1
	toggle_zone_sel(list(BP_TORSO))

/client/verb/body_groin() as null
	set name = "body-groin"
	set hidden = 1
	toggle_zone_sel(list(BP_GROIN))

/client/verb/body_r_leg() as null
	set name = "body-r-leg"
	set hidden = 1
	toggle_zone_sel(list(BP_R_LEG,BP_R_FOOT))

/client/verb/body_l_leg() as null
	set name = "body-l-leg"
	set hidden = 1
	toggle_zone_sel(list(BP_L_LEG,BP_L_FOOT))

/client/proc/toggle_zone_sel(list/zones /*: list(text) */) as null
	if(!check_has_body_select())
		return
	var/atom/movable/screen/zone_sel/selector = hud_of(mob)?.zone_sel
	selector.set_selected_zone(next_in_list(hud_of(mob)?.zone_sel?.selecting,zones))

// This handles setting the client's color variable, which makes everything look a specific color.
// This proc is here so it can be called without needing to check if the client exists, or if the client relogs.
// This is for inheritence since /mob/living will serve most cases. If you need ghosts to use this you'll have to implement that yourself.
/mob/proc/update_client_color() as null
	if(client && client.color)
		animate(client, color = get_location_color_tint(), time = 10)
	return

/mob/proc/get_location_color_tint() /*returns: text|list(num)*/
	PROTECTED_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	var/turf/T = get_turf(src)
	var/area/A = get_area(src)
	if(!T || !A)
		return null
	if(T.is_outdoors()) // check weather
		var/datum/planet/P = SSplanets.planet_at_z(T.z)
		var/weather_tint = P?.weather_holder.current_weather.get_color_tint()
		if(weather_tint) // But not if the weather has no blending!
			return weather_tint
	// If not weather based then just area's
	return A.get_color_tint()

/mob/proc/swap_hand() as null
	return

//Throwing stuff
/// Throws the active item at target; `stance` is the thrower's input stance (the adapter reads it): in help, next to a person, it hands the item over instead.
/mob/proc/throw_item(atom/target, stance = I_HURT as text) as num
	return FALSE

/mob/proc/will_show_tooltip() as num
	if(alpha <= EFFECTIVE_INVIS)
		return FALSE
	return TRUE

/// The native mouse-over's actor (hover(), code/engine/lifeforms/input.dm): a hovered mob shows its nametag tooltip.
/mob/proc/hover_input(datum/act/input/A) as text
	if(A.entered)
		show_mob_hover_tip(A.actor, A.params)
	else
		closeToolTip(A.actor, src)
	return INPUT_FALLTHROUGH

/mob/proc/show_mob_hover_tip(mob/user, params) as null
	if(user != src && will_show_tooltip())
		openToolTip(user, src, params, title = get_nametag_name(user), content = get_nametag_desc(user))

// Manages a global list of mobs with clients attached, indexed by z-level.
/mob/proc/update_client_z(new_z as num) as null // +1 to register, null to unregister.
	var/was_z = STATE_GET(src, mob_misc, registered_z)
	if(was_z != new_z)
		if(was_z)
			GLOB.players_by_zlevel[was_z] -= SLOT_KNOWN(src)
		if(client)
			if(new_z)
				GLOB.players_by_zlevel[new_z] += SLOT(src)
			STATE_SET(src, mob_misc, registered_z, new_z)
		else
			STATE_SET(src, mob_misc, registered_z, null)

GLOBAL_LIST_EMPTY_TYPED(living_players_by_zlevel, /list) //: list(list(num)|null)
/mob/living/update_client_z(new_z as num)
	var/precall_reg_z = STATE_GET(src, mob_misc, registered_z)
	. = ..() // will update registered_z if necessary
	var/now_reg_z = STATE_GET(src, mob_misc, registered_z)
	if(precall_reg_z != now_reg_z) // parent did work, let's do work too
		if(precall_reg_z)
			GLOB.living_players_by_zlevel[precall_reg_z] -= SLOT_KNOWN(src)
			life_z_occupancy_changed(precall_reg_z)
		if(now_reg_z)
			GLOB.living_players_by_zlevel[now_reg_z] += SLOT(src)
			life_z_occupancy_changed(now_reg_z)

/mob/onTransitZ(old_z as num, new_z as num)
	..()
	update_client_z(new_z)

/mob/cloak()
	. = ..()
	if(client && cloaked_selfimage_of(src))
		client_images_add(client, cloaked_selfimage_of(src))

/mob/uncloak()
	if(client && cloaked_selfimage_of(src))
		client_images_remove(client, cloaked_selfimage_of(src))
	return ..()

/mob/get_cloaked_selfimage()
	var/icon/selficon = getCompoundIcon(src)
	selficon.MapColors(0,0,0, 0,0,0, 0,0,0, 1,1,1) //White
	var/image/selfimage = image(selficon)
	selfimage.color = "#0000FF"
	selfimage.alpha = 100
	selfimage.layer = initial(layer)
	selfimage.plane = initial(plane)
	image_anchor(selfimage, src)

	return selfimage

/mob/proc/GetAltName() /*returns: num|text|path|list(json|path|/datum)|/client|/datum*/
	return ""

/mob/proc/get_ghost(even_if_they_cant_reenter = 0 as num) as /mob/observer/dead
	if(mind)
		return mind.get_ghost(even_if_they_cant_reenter)

/mob/proc/grab_ghost(force as num) as /mob/observer/dead
	if(mind)
		return mind.grab_ghost(force = force)

/mob/is_incorporeal()
	if(incorporeal_move)
		return 1
	return ..()

/**
 * Get the mob VV dropdown extras
 */
/mob/vv_get_dropdown()
	. = ..()
	VV_DROPDOWN_OPTION("", "---------")
	VV_DROPDOWN_OPTION(VV_HK_GIB, "Gib")
	VV_DROPDOWN_OPTION(VV_HK_GIVE_AI, "Give AI Controller")
	VV_DROPDOWN_OPTION(VV_HK_GIVE_SPELL, "Give Spell")
	VV_DROPDOWN_OPTION(VV_HK_REMOVE_SPELL, "Remove Spell")
	VV_DROPDOWN_OPTION(VV_HK_GIVE_MODIFIER, "Give Modifier")
	VV_DROPDOWN_OPTION(VV_HK_ADDLANGUAGE, "Add Language")
	VV_DROPDOWN_OPTION(VV_HK_REMOVELANGUAGE, "Remove Language")
	VV_DROPDOWN_OPTION(VV_HK_ADDVERB, "Add Verb")
	VV_DROPDOWN_OPTION(VV_HK_REMOVEVERB, "Remove Verb")
	VV_DROPDOWN_OPTION(VV_HK_ADDORGAN, "Add Organ")
	VV_DROPDOWN_OPTION(VV_HK_REMOVEORGAN, "Remove Organ")
	VV_DROPDOWN_OPTION(VV_HK_GODMODE, "Toggle Godmode")
	VV_DROPDOWN_OPTION(VV_HK_DROP_ALL, "Drop Everything")
	VV_DROPDOWN_OPTION(VV_HK_REGEN_ICONS, "Regenerate Icons")
	VV_DROPDOWN_OPTION(VV_HK_REGEN_ICONS_FULL, "Regenerate Icons & Clear Stuck Overlays")
	VV_DROPDOWN_OPTION(VV_HK_PLAYER_PANEL, "Show player panel")
	VV_DROPDOWN_OPTION(VV_HK_BUILDMODE, "Toggle Buildmode")
	VV_DROPDOWN_OPTION(VV_HK_DIRECT_CONTROL, "Assume Direct Control")

/// A variable-edit choice needing +SPAWN.
/datum/prompt/choice/vv_spawn
	timeout = 0
	rights = R_SPAWN

/datum/prompt/choice/vv_spawn/recheck_extra()
	if(isdatum(value))
		var/datum/selected = value
		if(QDELETED(selected))
			return "gone"

/// A variable-edit choice needing +DEBUG.
/datum/prompt/choice/vv_debug
	timeout = 0
	rights = R_DEBUG

/datum/prompt/text/vv_ai_faction
	title = "AI faction"
	question = "Please input AI faction"
	default = "neutral"
	timeout = 0
	rights = R_HOLDER
	recheck_on_open = TRUE

/datum/prompt/choice/vv_ai_stance
	title = "AI combat mode"
	question = "Please choose AI combat mode"
	choices = list(I_HURT, I_HELP)
	timeout = 0
	rights = R_HOLDER
	recheck_on_open = TRUE

/datum/prompt/choice/vv_ai_wake
	title = "Wake mob?"
	question = "Make mob wake up? This is needed for carbon mobs."
	choices = list("Yes", "No")
	buttons = TRUE
	timeout = 0
	rights = R_HOLDER
	recheck_on_open = TRUE

/mob/proc/vv_language_added_apply(datum/act/op/A) as null
	var/mob/user = A.actor
	var/new_language = A.step_value("language")
	if(add_language(new_language))
		to_chat(user, "Added [new_language] to [src].")
		return
	to_chat(user, "Mob already knows that language.")

/mob/proc/vv_language_removed_apply(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/language/rem_language = A.step_value("language")
	if(remove_language(rem_language.name))
		to_chat(user, "Removed [rem_language] from [src].")
		return
	to_chat(user, "Mob doesn't know that language.")

/mob/proc/vv_verb_added_apply(datum/act/op/A) as null
	var/verb = A.step_value("verb")
	if(verb != "Cancel")
		// An admin's hand edit: lifts that admin hand's hide, grants from the admin source.
		revoke(src, granted_verb(verb, hidden = TRUE), verb_source(VERB_SOURCE_ADMIN))
		grant(src, granted_verb(verb), verb_source(VERB_SOURCE_ADMIN))

/mob/proc/vv_verb_removed_apply(datum/act/op/A) as null
	var/verb_name = A.step_value("verb")
	// Hidden, not revoked: the verb goes whatever grants it (the type, other sources).
	revoke(src, granted_verb(verb_name), verb_source(VERB_SOURCE_ADMIN))
	grant(src, granted_verb(verb_name, hidden = TRUE), verb_source(VERB_SOURCE_ADMIN))

/mob/proc/vv_organ_added_apply(datum/act/op/A) as null
	var/mob/user = A.actor
	var/new_organ = A.step_value("organ")
	var/mob/living/carbon/M = src
	if(locate_in_list(M.internal_organ_list(), new_organ))
		to_chat(user, "Mob already has that organ.")
		return
	new new_organ(M)

/mob/proc/vv_organ_removed_apply(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/organ/rem_organ = A.step_value("organ")
	var/mob/living/carbon/M = src
	if(!(locate_in_list(M.internal_organ_list(), rem_organ)))
		to_chat(user, "Mob does not have that organ.")
		return
	to_chat(user, "Removed [rem_organ] from [M].")
	rem_organ.removed()
	spent(rem_organ, src)


/mob/proc/vv_topic_regen_icons(datum/act/op/A) as num
	regenerate_icons()
	return TRUE

/mob/proc/vv_topic_regen_icons_full(datum/act/op/A) as num
	regenerate_icons()
	return TRUE

/mob/proc/vv_topic_player_panel(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user.client, /datum/admin_verb/show_player_panel, src)
	return TRUE

/mob/proc/vv_topic_godmode(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user.client, /datum/admin_verb/cmd_admin_godmode, src)
	return TRUE

/// The choices of the VV language questions.
/mob/proc/vv_language_choices(datum/act/op/A) as /list /*returns: list(/datum/language)*/
	return GLOB.all_languages

/mob/proc/vv_known_language_choices(datum/act/op/A) as /list /*returns: list(/datum/language)*/
	return languages



/// The choices of the VV verb questions.
/mob/proc/vv_verb_choices(datum/act/op/A) as /list /*returns: list(text)*/
	return vv_addable_verbs(src)

/mob/proc/vv_current_verb_choices(datum/act/op/A) as /list /*returns: list(path)*/
	return verbs

/// The verbs VV can add to `H` (a global proc: typesof(/mob/proc) inside a /mob proc is a cross-reference loop).
/proc/vv_addable_verbs(mob/H) as /list /*returns: list(text)*/
	var/list/possibleverbs /*: list(text) */ = list()
	possibleverbs += "Cancel" 								// One for the top...
	possibleverbs += typesof(/mob/proc, /mob/verb)
	if(isobserver(H))
		possibleverbs += typesof(/mob/observer/dead/proc,/mob/observer/dead/verb)
	if(isliving(H))
		possibleverbs += typesof(/mob/living/proc,/mob/living/verb)
	if(ishuman(H))
		possibleverbs += typesof(/mob/living/carbon/proc,/mob/living/carbon/human/verb,/mob/living/carbon/human/proc)
	if(isrobot(H))
		possibleverbs += typesof(/mob/living/silicon/proc,/mob/living/silicon/robot/proc,/mob/living/silicon/robot/verb)
	if(isAI(H))
		possibleverbs += typesof(/mob/living/silicon/proc,/mob/living/silicon/ai/proc,/mob/living/silicon/ai/verb)
	if(isanimal(H))
		possibleverbs += typesof(/mob/living/simple_mob/proc)
	possibleverbs -= H.verbs
	possibleverbs += "Cancel" 								// ...And one for the bottom

	return possibleverbs

/// The choices of the VV organ questions.
/mob/living/carbon/proc/vv_organ_type_choices(datum/act/op/A) as /list /*returns: list(path)*/
	return subtypesof(/obj/item/organ)

/mob/living/carbon/proc/vv_organ_choices(datum/act/op/A) as /list /*returns: list(/obj/item/organ)*/
	return internal_organ_list()

MSG_DEF_SELF(vv/player_mob, "This cannot be used on player mobs!")
MSG_DEF_SELF(vv/no_languages, "This mob knows no languages.")

/// Requirement: nobody drives the mob by remote control (its teleop is a relation view: null once that is gone).
/mob/proc/vv_not_remote_driven(datum/act/op/A) /*returns: path*/
	return (!teleop()) ? null : MSG(vv/player_mob)

/// A VV AI brain setup, after the faction, the combat mode and the wake question have all been answered.
/mob/living/proc/vv_topic_give_ai(datum/act/op/A) as null
	if(ai_brain)	//Cleaning up the original ai
		rel_clear(src, nameof(ai_brain))
	initialize_ai_brain()
	if(!ai_brain)
		return
	set_faction(A.step_value("faction"))
	var/stance = A.step_value("stance")
	if(stance)
		set_use_stance(stance)
	if(A.step_value("wake") == "Yes")
		status_adjust(STAT_SLEEPING, -100)

/mob/proc/vv_topic_give_spell(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/give_spell, src)
	return TRUE

/mob/proc/vv_topic_remove_spell(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/remove_spell, src)
	return TRUE

/mob/proc/vv_topic_give_modifier(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/admin_give_modifier, src)
	return TRUE

/mob/proc/vv_topic_gib(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/gib_them, src)
	return TRUE

/mob/proc/vv_topic_buildmode(datum/act/op/A) as num
	togglebuildmode(src)
	return TRUE

/mob/proc/vv_topic_drop_all(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/drop_everything, src)
	return TRUE

/mob/proc/vv_topic_direct_control(datum/act/op/A) as num
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/cmd_assume_direct_control, src)
	return TRUE


/**
 * extra var handling for the logging var
 */
/mob/vv_get_var(var_name as text, mob/viewer)
	//switch(var_name)
	//	if(NAMEOF(src, logging))
	//		return debug_variable(var_name, logging, 0, src, FALSE)
	. = ..(var_name, viewer)

/// What this item changes on its wearer while it is worn (lazy state field user_vars_to_edit: variable name -> value, set by an admin or a spawner), and the
/// originals it remembers to put back (lazy state field user_vars_remembered).
/obj/item/dropped(mob/living/user)
	. = ..()
	if (!istype(user))
		return
	item_restore_user_vars(user)

/// Puts back the wearer vars this item remembered, those still holding the value the item set.
/obj/item/proc/item_restore_user_vars(mob/living/user) as null
	var/list/remembered = STATE_PEEK(src, item_misc, user_vars_remembered)
	if(!LAZYLEN(remembered))
		return
	var/list/to_edit = STATE_PEEK(src, item_misc, user_vars_to_edit)
	for(var/variable in remembered)
		if(variable in user.vars)
			if(user.get_var_by_name(variable) == to_edit?[variable])
				user.set_var_by_name(variable, remembered[variable])
	STATE_SET(src, item_misc, user_vars_remembered, null)

/obj/item/equipped(mob/living/user, slot_equipped as text)
	. = ..()
	if (!istype(user))
		return
	if(item_fits_slot_flags(src, slot_equipped))
		var/list/to_edit = STATE_PEEK(src, item_misc, user_vars_to_edit)
		if (LAZYLEN(to_edit))
			for(var/variable in to_edit)
				if(variable in user.vars)
					var/list/remembered = STATE_PEEK(src, item_misc, user_vars_remembered)
					if(!remembered)
						remembered = list()
						STATE_SET(src, item_misc, user_vars_remembered, remembered)
					remembered[variable] = user.get_var_by_name(variable)
					user.vv_edit_var(variable, to_edit[variable])
	else
		item_restore_user_vars(user)

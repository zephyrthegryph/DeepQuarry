/datum/antagonist

	// Text shown when becoming this antagonist.
	var/list/restricted_jobs /* Jobs that cannot be this antagonist (depending on config) */ //: list(text)
	var/list/protected_jobs /* As above. */ //: list(text)
	var/list/roundstart_restricted /* Jobs that can be this antag, but not at roundstart */ //: list(text)
	var/avoid_silicons = FALSE as num				// If we won't hand this antag role to silicons (AI, borg, etc)

	// Strings.
	var/welcome_text = "Cry havoc and let slip the dogs of war!" as text
	var/antag_sound = 'sound/effects/antag_notice/general_baddie_alert.ogg' // The sound file to play when someone gets this role. Only they can hear it.
	var/leader_welcome_text as text|null                 // Text shown to the leader, if any.
	var/victory_text as text|null                        // World output at roundend for victory.
	var/loss_text as text|null                           // As above for loss.
	var/victory_feedback_tag as text|null                // Used by the database for end of round loss.
	var/loss_feedback_tag as text|null                   // Used by the database for end of round loss.

	// Role data.
	var/id = "traitor" as text                      // Unique datum identifier.
	var/role_type = BE_TRAITOR as num              // Preferences option for this role.
	var/role_text = "Traitor" as text               // special_role text.
	var/role_text_plural = "Traitors" as text       // As above but plural.

	// Visual references.
	var/antaghud_indicator = "hudsyndicate" as text // Used by the ghost antagHUD.
	var/antag_indicator as text|null                     // icon_state for icons/mob/mob.dm visual indicator.
	var/faction_indicator as text|null                   // See antag_indicator, but for factionalized people only.
	var/faction_invisible as num|null                   // Can members of the faction identify other antagonists?

	// Faction data.
	var/faction_role_text as text|null                   // Role for sub-antags. Mandatory for faction role.
	var/faction_descriptor as text|null                  // Description of the cause. Mandatory for faction role.
	var/faction_verb                        /* Verb added when becoming a member of the faction, if any. */ //: /proc|null
	var/faction_welcome as text|null                     // Message shown to faction members.

	// Spawn values (autotraitor and game mode)
	var/hard_cap = 3 as num                        // Autotraitor var. Won't spawn more than this many antags.
	var/hard_cap_round = 5 as num                  // As above but 'core' round antags ie. roundstart.
	var/initial_spawn_req = 1 as num               // Gamemode using this template won't start without this # candidates.
	var/initial_spawn_target = 3 as num            // Gamemode will attempt to spawn this many antags.
	var/announced as num|null                           // Has an announcement been sent?
	var/spawn_announcement as text|null                  // When the datum spawn proc is called, does it announce to the world? (ie. xenos)
	var/spawn_announcement_title as text|null            // Report title.
	var/spawn_announcement_sound as text|null            // Report sound clip.
	var/spawn_announcement_delay as num|null            // Time between initial spawn and round announcement.

	// Misc.
	var/landmark_id as text|null                         // Spawn point identifier.
	var/mob_path = /mob/living/carbon/human /* Mobtype this antag will use if none is provided. */ //: path|null
	var/feedback_tag = "traitor_objective" as text  // End of round
	var/bantype = JOB_SYNDICATE as text             // Ban to check when spawning this antag.
	var/minimum_player_age = 7 as num            	// Players need to be at least minimum_player_age days old before they are eligable for auto-spawning
	var/flags = NONE as num                           // Various runtime options.

	// Used for setting appearance.
	var/static/list/valid_species =       list(SPECIES_UNATHI,SPECIES_TAJARAN,SPECIES_SKRELL,SPECIES_HUMAN,SPECIES_DIONA,SPECIES_TESHARI) //: list(text)

	// Runtime vars.
	var/datum/mind/leader                   // Current leader, if any.
	var/cur_max = 0 as num                         // Autotraitor current effective maximum.
	var/spawned_nuke as text|null                        // Has a bomb been spawned?
	var/nuke_spawn_loc                      /* If so, where should it be placed? */ //: path|text|null
	var/list/current_antagonists /* All marked antagonists for this type. */ //: list(/datum/mind)
	var/list/pending_antagonists /* Candidates that are awaiting finalized antag status. */ //: list(/datum/mind)
	var/list/starting_locations /* Spawn points. */ //: list(/turf|/obj)
	var/list/datum/objective/global_objectives   // Universal objectives if any (owned; members share them through mind.shared_objectives).
	// ALLOW(instance_list): d: antagonist template state; filled every roundstart selection
	var/list/candidates =          list() /* Potential candidates. */ //: list(/datum/mind)
	var/list/faction_members /* Semi-antags (in-round revs, borer thralls) */ //: list(/datum/mind)

	var/allow_latejoin = 0 as num					//Determines whether or not the game mode will allow for the template to spawn try_latespawn

	// ID card stuff.
	var/list/default_access //: list(num)
	var/id_type = /obj/item/card/id //: path

	var/antag_text = "You are an antagonist! Within the rules, \
		try to act as an opposing force to the crew. Further RP and try to make sure \
		other players have " + span_italics("fun") + "! If you are confused or at a loss, always adminhelp, \
		and before taking extreme actions, please try to also contact the administration! \
		Think through your actions and make the roleplay immersive! <b>Please remember all \
		rules aside from those without explicit exceptions apply to antagonists.</b>"

	var/can_hear_aooc = TRUE as num		// If FALSE, the antag can neither speak nor hear AOOC. If TRUE, they can at least hear it.
	var/can_speak_aooc = TRUE as num		// If TRUE, the antag can freely spean in AOOC.

// The antagonist templates are built once by SSantag and live for the round: nothing deletes one.

CAPABILITIES(/datum/antagonist)
	owns_many(nameof(global_objectives), /datum/objective)
	ref_one(nameof(leader))
	ref_many(nameof(current_antagonists))
	ref_many(nameof(faction_members))
	ref_many(nameof(pending_antagonists))
	ref_many(nameof(starting_locations))

/datum/antagonist/New()
	..()
	cur_max = hard_cap
	get_starting_locations()
	if(!role_text_plural)
		role_text_plural = role_text
	if(CONFIG_GET(flag/protect_roles_from_antagonist))
		if(length(protected_jobs)) LAZYOR(restricted_jobs, protected_jobs)
	if(antaghud_indicator)
		if(!GLOB.hud_icon_reference)
			GLOB.hud_icon_reference = list()
		if(role_text) GLOB.hud_icon_reference[role_text] = antaghud_indicator
		if(faction_role_text) GLOB.hud_icon_reference[faction_role_text] = antaghud_indicator

/datum/antagonist/proc/tick() as num
	return 1

/datum/antagonist/proc/get_candidates(ghosts_only as num) as /list /*returns: list(/datum/mind)*/
	set_candidates(list()) // Clear.

	// Prune restricted status. Broke it up for readability.
	// Note that this is done before jobs are handed out.
	set_candidates(ticker_mode().get_players_for_role(role_type, id, ghosts_only))
	for(var/datum/mind/player in candidates)
		if(ghosts_only && !isobserver(player.current))
			remove_candidates(player)
			log_game("[key_name(player)] is not eligible to become a [role_text]: Only ghosts may join as this role! They have been removed from the draft.")
		else if(CONFIG_GET(flag/use_age_restriction_for_antags) && player.current.client.player_age < minimum_player_age)
			remove_candidates(player)
			log_game("[key_name(player)] is not eligible to become a [role_text]: Is only [player.current.client.player_age] day\s old, has to be [minimum_player_age] day\s!")
		else if(player.special_role)
			remove_candidates(player)
			log_game("[key_name(player)] is not eligible to become a [role_text]: They already have a special role ([player.special_role])! They have been removed from the draft.")
		else if (player in pending_antagonists)
			remove_candidates(player)
			log_game("[key_name(player)] is not eligible to become a [role_text]: They have already been selected for this role! They have been removed from the draft.")
		else if(!can_become_antag(player))
			remove_candidates(player)
			log_game("[key_name(player)] is not eligible to become a [role_text]: They are blacklisted for this role! They have been removed from the draft.")
		else if(SSantag.player_is_antag(player))
			remove_candidates(player)
			log_game("[key_name(player)] is not eligible to become a [role_text]: They are already an antagonist! They have been removed from the draft.")

	return candidates

/datum/antagonist/proc/attempt_random_spawn() as num
	build_candidate_list(flags & (ANTAG_OVERRIDE_MOB|ANTAG_OVERRIDE_JOB))
	attempt_spawn()
	finalize_spawn()

/datum/antagonist/proc/attempt_late_spawn(datum/mind/player) as num
	if(!can_late_spawn())
		return 0
	if(!istype(player))
		var/list/players /*: list(/datum/mind) */ = get_candidates(is_latejoin_template())
		if(players && players.len)
			player = pick(players)
	if(!istype(player))
		message_admins("[uppertext(ticker_mode().name)]: Failed to find a candidate for [role_text].")
		return 0
	to_chat(player.current, span_danger(span_italics("You have been selected this round as an antagonist!")), type = MESSAGE_TYPE_INFO)
	message_admins("[uppertext(ticker_mode().name)]: Selected [player] as a [role_text].")
	if(isobserver(player.current))
		create_default(player.current)
	else
		add_antagonist(player,0,0,0,1,1)
	return 1

/datum/antagonist/proc/build_candidate_list(ghosts_only as num) as null
	// Get the raw list of potential players.
	update_current_antag_max()
	set_candidates(get_candidates(ghosts_only))

//Selects players that will be spawned in the antagonist role from the potential candidates
//Selected players are added to the pending_antagonists lists.
//Attempting to spawn an antag role with ANTAG_OVERRIDE_JOB should be done before jobs are assigned,
//so that they do not occupy regular job slots. All other antag roles should be spawned after jobs are
//assigned, so that job restrictions can be respected.
/datum/antagonist/proc/attempt_spawn(rebuild_candidates = 1 as num) as num

	// Update our boundaries.
	if(!candidates.len)
		return 0

	//Grab candidates randomly until we have enough.
	while(candidates.len && length(pending_antagonists) < initial_spawn_target)
		var/datum/mind/player = pick(candidates)
		remove_candidates(player)
		draft_antagonist(player)

	return 1

/datum/antagonist/proc/draft_antagonist(datum/mind/player) as num
	//Check if the player can join in this antag role, or if the player has already been given an antag role.
	if(!can_become_antag(player) || (player.assigned_role in roundstart_restricted))
		log_game("[player.key] was selected for [role_text] by lottery, but is not allowed to be that role.")
		return 0
	if(player.special_role)
		log_game("[player.key] was selected for [role_text] by lottery, but they already have a special role.")
		return 0
	if(!(flags & ANTAG_OVERRIDE_JOB) && (!player.current || isnewplayer(player.current)))
		log_game("[player.key] was selected for [role_text] by lottery, but they have not joined the game.")
		return 0

	rel_add(src, nameof(pending_antagonists), player)
	log_game("[player.key] has been selected for [role_text] by lottery.")

	//Ensure that antags with ANTAG_OVERRIDE_JOB do not occupy job slots.
	if(flags & ANTAG_OVERRIDE_JOB)
		player.set_assigned_role(role_text)

	//Ensure that a player cannot be drafted for multiple antag roles, taking up slots for antag roles that they will not fill.
	player.set_special_role(role_text)

	return 1

//Spawns all pending_antagonists. This is done separately from attempt_spawn in case the game mode setup fails.
/datum/antagonist/proc/finalize_spawn() as null
	if(!pending_antagonists)
		return

	for(var/datum/mind/player in pending_antagonists)
		rel_remove(src, nameof(pending_antagonists), player)
		add_antagonist(player,0,0,1)

//Resets all pending_antagonists, clearing their special_role (and assigned_role if ANTAG_OVERRIDE_JOB is set)
/datum/antagonist/proc/reset() as null
	for(var/datum/mind/player in pending_antagonists)
		if(flags & ANTAG_OVERRIDE_JOB)
			player.set_assigned_role(null)
		player.set_special_role(null)
	rel_clear(src, nameof(pending_antagonists))

/// Leader (a relation view).
/datum/antagonist/proc/leader() as /datum/mind
	return leader

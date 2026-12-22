// Borers are probably still going to be buggy as fuck, this is just bringing their mob defines up to the new system.
// IMO they're a relic of several ages we're long past, their code and their design showing this plainly, but removing them would
// make certain people Unhappy so here we are. They need a complete redesign but thats beyond the scope of the rewrite.

/mob/living/simple_mob/animal/borer
	name = "cortical borer"
	desc = "A small, quivering sluglike creature."
	icon_state = "brainslug"
	item_state = "brainslug"
	icon_living = "brainslug"
	icon_dead = "brainslug_dead"

	response_help  = "pokes"
	response_disarm = "prods"
	response_harm   = "stomps on"
	attacktext = list("nipped")
	friendly = list("prods")

	organ_names = /datum/decl/mob_organ_names/borer

	status_flags = CANPUSH
	pass_flags = PASSTABLE
	movement_cooldown = 1.5
	mob_size = MOB_TINY // no landmines for you


	holder_type = /obj/item/holder/borer

	var/mob/living/captive_brain/host_brain		// Used for swapping control of the body back and forth.

	var/roundstart = FALSE as num						// If true, spawning won't try to pull a ghost.
	var/antag = TRUE as num							// If false, will avoid setting up objectives and events

	var/chemicals = 10 as num							// A resource used for reproduction and powers.
	var/true_name = null						/* String used when speaking among other worms. */ //: text|null
	var/controlling = FALSE as num						// Used in human death ceck.
	var/docile = FALSE as num							// Sugar can stop borers from acting.
	var/docile_counter = 0 as num						// How long we are docile for

	var/has_reproduced = FALSE as num
	var/used_dominate = 0 as num // world.time when the dominate power was last used.


	var/static/borer_chem_list = list( //: list(text = list(num|text)|null)
			// Antag utlity
			"Repair Brain Tissue" 	= list(REAGENT_ID_ALKYSINE, 5),
			"Repair Brute" 			= list(REAGENT_ID_BICARIDINE, 10),
			"Repair Burn" 			= list(REAGENT_ID_KELOTANE, 10),
			"Enhance Speed" 		= list(REAGENT_ID_HYPERZINE, 10),
			// Stablization
			"Stablize Mind" 		= list(REAGENT_ID_CITALOPRAM, 10),
			"Stablize Nerves" 		= list(REAGENT_ID_ADRANOL, 10),
			"Stablize Bleeding" 	= list(REAGENT_ID_INAPROVALINE, 5),
			"Stablize Infection" 	= list(REAGENT_ID_SPACEACILLIN, 15),
			"Stablize Pain"			= list(REAGENT_ID_TRAMADOL, 5),
			// Scene tools
			"Make Drunk" 			= list(REAGENT_ID_ETHANOL, 5),
			"Cure Drunk" 			= list(REAGENT_ID_ETHYLREDOXRAZINE, 10),
			"Euphoric High" 		= list(REAGENT_ID_BLISS, 5),
			"Mood Stimulant" 		= list(REAGENT_ID_APHRODISIAC, 5),
			// Borer last resport
			"Revive Dead Host" 		= null
		)

/mob/living/simple_mob/animal/borer/roundstart
	roundstart = TRUE

/mob/living/simple_mob/animal/borer/non_antag
	antag = FALSE

/mob/living/simple_mob/animal/borer/Login()
	. = ..()
	if(antag && mind)
		antag_borers().add_antagonist(mind)

/// Its true name: a rank and a number (rolls()).
/mob/living/simple_mob/animal/borer/proc/roll_true_name(datum/roller/R) as text
	return "[R.choose(list("Primary", "Secondary", "Tertiary", "Quaternary"))] [R.number(1000, 9999)]"

/// An antag borer spawned during the round asks for a player.
/mob/living/simple_mob/animal/borer/proc/find_player(datum/act/timer/A) as null
	if(roundstart || !antag)
		return
	request_player()

// a borer detaches from and leaves its host.
/mob/living/simple_mob/animal/borer/on_destroy(force as num)
	var/mob/living/carbon/human/host = src?.borer_host()
	motiontracker_unsubscribe()
	if(host)
		detatch()
		leave_host()
	..()

/mob/living/simple_mob/animal/borer/life_special(datum/seq_frame/life/F)
	src.handle_chemicals()
	src.handle_docile()
	after(src, 0, TYPE_PROC_REF(/mob/living/simple_mob/animal/borer, handle_braindamage))

/mob/living/simple_mob/animal/borer/get_status_tab_items()
	. = ..()
	. += "Chemicals: [FLOOR(chemicals,1)]"

/mob/living/simple_mob/animal/borer/proc/handle_chemicals() as null
	var/mob/living/carbon/human/host = src?.borer_host()
	if(stat == DEAD || !host || host.stat == DEAD)
		return
	if(chemicals >= BORER_MAX_CHEMS || docile)
		return

	var/chem_before = chemicals
	if(controlling)
		set_chemicals(chemicals + 0.25)
	else
		set_chemicals(chemicals + 0.1)
	var/new_chem = FLOOR(chemicals/10,1)
	if(new_chem > FLOOR(chem_before/10,1))
		to_chat(host, span_alien("Your chemicals have increased to [new_chem * 10]"))

/mob/living/simple_mob/animal/borer/proc/handle_docile() as null
	var/mob/living/carbon/human/host = src?.borer_host()
	if(stat == DEAD)
		docile_counter = 0
		return

	// Start docile
	if(host && (host.reagents.has_reagent(REAGENT_ID_SUGAR) || host.ingested.has_reagent(REAGENT_ID_SUGAR)))
		docile_counter = 5 SECONDS
		if(!docile)
			var/message = "You feel the soporific flow of sugar in your host's blood, lulling you into docility."
			var/target = controlling ? host : src
			to_chat(target, span_danger( message), type = MESSAGE_TYPE_WARNING)
			set_docile(TRUE)

	// Drop control if docile
	if(controlling && docile)
		to_chat(host, span_vdanger("You are feeling far too docile to continue controlling your host..."))
		host.release_control()
		return

	// wear it off
	docile_counter--
	if(docile_counter > 0)
		return

	// End docile
	if(docile)
		to_chat(controlling ? host : src, span_notice("You shake off your lethargy as the sugar leaves your host's blood."))
		set_docile(FALSE)
		docile_counter = 0

/mob/living/simple_mob/animal/borer/proc/handle_braindamage() as null
	var/mob/living/carbon/human/host = src?.borer_host()
	if(QDELETED(src) || !host || QDELETED(host) || !controlling)
		return
	if(prob(2))
		host.injure(INJURY_NEURAL, 0.1, source = src, flags = INJURE_SILENT)
	if(prob(host.injury_load(INJURY_CATEGORY_NEURAL)/20))
		host.say("*[pick(list("blink","blink_r","choke","aflap","drool","twitch","twitch_v","gasp"))]")

/// Why this borer cannot use a power from inside a host right now, or null. The one place the reason is written; the menu ops require it
/// and the player powers show it with tell_power_refusal().
/mob/living/simple_mob/animal/borer/proc/power_in_host_refusal() /*returns: text|path*/
	var/mob/living/carbon/human/host = src?.borer_host()
	if(QDELETED(src))
		return MSG(req_silent)
	if(!host || QDELETED(host))
		return span_warning("You are not inside a host body.")
	if(stat)
		return span_warning("You cannot that that in your current state.")
	return null

/// Why this borer cannot use a power that needs full control of its host, or null. Never prints.
/mob/living/simple_mob/animal/borer/proc/power_controlling_host_refusal() /*returns: text|path*/
	var/refusal = power_in_host_refusal()
	if(refusal)
		return refusal
	if(!controlling)
		return span_warning("You need to be in complete control to do this.")
	var/mob/living/carbon/human/host = borer_host()
	if(host.stat)
		return span_warning("Your host is in no condition to do that.")
	return null

/mob/living/simple_mob/animal/borer/proc/power_docile_refusal() as text
	return docile ? span_info("You are feeling far too docile to do that.") : null

/// Shows a power's refusal once, to whoever the borer acts as (the host it controls, else itself). The player power that asked calls it.
/mob/living/simple_mob/animal/borer/proc/tell_power_refusal(refusal as text) as null
	if(QDELETED(src) || refusal == MSG(req_silent))
		return
	var/mob/living/carbon/human/host = borer_host()
	to_chat(controlling && host ? host : src, refusal)

/mob/living/simple_mob/animal/borer/proc/use_chems(amount as num) as num
	var/mob/living/carbon/human/host = src?.borer_host()
	if(chemicals < amount)
		to_chat(controlling ? host : src, span_warning("You don't have enough chemicals, requires [amount]! Currently you have [FLOOR(chemicals,1)]."))
		return FALSE
	set_chemicals(chemicals - amount)
	to_chat(controlling ? host : src, span_info("You use [amount] chemicals, [FLOOR(chemicals,1)] remain."))
	return TRUE


/// Its own HUD stays awake (rerun every Life cycle while it has a client).
/mob/living/simple_mob/animal/borer/life_hud_idle()
	return FALSE

/mob/living/simple_mob/animal/borer/life_hud()
	. = ..()
	if(!.)
		return
	if(hud_used?.borer_chem_display)
		hud_used?.borer_chem_display?.invisibility = INVISIBILITY_NONE
		switch(src.chemicals)
			if(0 to 9)
				hud_used?.borer_chem_display?.icon_state = "ling_chems0e"
			if(10 to 19)
				hud_used?.borer_chem_display?.icon_state = "ling_chems10e"
			if(20 to 29)
				hud_used?.borer_chem_display?.icon_state = "ling_chems20e"
			if(30 to 39)
				hud_used?.borer_chem_display?.icon_state = "ling_chems30e"
			if(40 to 49)
				hud_used?.borer_chem_display?.icon_state = "ling_chems40e"
			if(50 to 59)
				hud_used?.borer_chem_display?.icon_state = "ling_chems50e"
			if(60 to 69)
				hud_used?.borer_chem_display?.icon_state = "ling_chems60e"
			if(70 to 79)
				hud_used?.borer_chem_display?.icon_state = "ling_chems70e"
			if(80 to INFINITY)
				hud_used?.borer_chem_display?.icon_state = "ling_chems80e"

/mob/living/simple_mob/animal/borer/proc/detatch() as null
	var/mob/living/carbon/human/host = src?.borer_host()
	if(!host || !controlling)
		return

	set_controlling(FALSE)

	host.remove_language("Cortical Link")
	revoke(host, granted_verb(/mob/living/carbon/proc/release_control), src)
	revoke(host, granted_verb(/mob/living/carbon/proc/punish_host), src)
	revoke(host, granted_verb(/mob/living/carbon/proc/spawn_larvae), src)

	// This entire section is awful and a relic of ancient times. It needs to be replaced
	if(host_brain)
		// these are here so bans and multikey warnings are not triggered on the wrong people when ckey is changed.
		// computer_id and IP are not updated magically on their own in offline mobs -walter0o

		// This shit need to die in a phoron fire.

		// host -> self
		var/h2s_id = STATE_GET(host, connection, computer_id)
		var/h2s_ip= STATE_GET(host, connection, lastKnownIP)
		STATE_SET(host, connection, computer_id, null)
		STATE_SET(host, connection, lastKnownIP, null)

		move_player(host, src, "borer [src] released control of [host]")

		if(!STATE_GET(src, connection, computer_id))
			STATE_SET(src, connection, computer_id, h2s_id)

		if(!STATE_GET(host_brain, connection, lastKnownIP))
			STATE_SET(src, connection, lastKnownIP, h2s_ip)

		// brain -> host
		var/b2h_id = STATE_GET(host_brain, connection, computer_id)
		var/b2h_ip= STATE_GET(host_brain, connection, lastKnownIP)
		STATE_SET(host_brain, connection, computer_id, null)
		STATE_SET(host_brain, connection, lastKnownIP, null)

		move_player_mind(host_brain.mind, host, "regained control of [host] from borer [src]")

		if(!STATE_GET(host, connection, computer_id))
			STATE_SET(host, connection, computer_id, b2h_id)

		if(!STATE_GET(host, connection, lastKnownIP))
			STATE_SET(host, connection, lastKnownIP, b2h_ip)

	rel_clear(src, nameof(host_brain))
	// End horrible ip swapping code for bans

/mob/living/simple_mob/animal/borer/proc/leave_host() as null
	var/mob/living/carbon/human/host = src?.borer_host()
	if(!host)
		return

	if(host.mind)
		antag_borers().remove_antagonist(host.mind)

	if(!QDELETED(src))
		forceMove(get_turf(host.loc))
	unset_machine()

	host.unset_machine()
	// Unlinking drops us from the head organ's implants list (host_lost(), called here too: the hook is not told while we are being deleted).
	host_lost(host)
	rel_set(src, nameof(borer_host_mob), null)

/mob/living/simple_mob/animal/borer/proc/transfer_personality(mob/candidate) as null
	if(!candidate)
		return
	bind_player(src, candidate.ckey, as_ckey = TRUE)

	if(candidate.mind)
		rel_set(src, nameof(mind), candidate.mind)
		rel_set(candidate.mind, nameof(/datum/forms::current), src)
		mind.assigned_role = JOB_CORTICAL_BORER
		mind.special_role = JOB_CORTICAL_BORER

	// TODO - This needs to be made into something more pref friendly if it's ever going to be used on virgo.
	to_chat(src, span_notice("You are a cortical borer! You are a brain slug that worms its way \
	into the head of its victim. Use stealth, persuasion and your powers of mind control to keep you, \
	your host and your eventual spawn safe and warm."))
	to_chat(src, "You can speak to your victim with <b>say</b>, to other borers with <b>say :x</b>, and use your Abilities tab to access powers.")

/mob/living/simple_mob/animal/borer/cannot_use_vents()
	var/mob/living/carbon/human/host = src?.borer_host()
	return host || stat

/mob/living/simple_mob/animal/borer/extra_huds(datum/hud/hud,icon/ui_style,list/hud_elements)
	// Chem hud
	rel_set(hud_used, nameof(/datum/hud::borer_chem_display), new /atom/movable/screen/borer/chems())
	hud_used?.borer_chem_display?.screen_loc = ui_ling_chemical_display
	hud_used?.borer_chem_display?.icon_state = "ling_chems"
	hud_elements |= hud_used?.borer_chem_display

/mob/living/simple_mob/animal/borer/UnarmedAttack(atom/A, proximity as num)
	if(ismob(loc))
		to_chat(src, span_notice("You cannot interact with that from inside a host!"))
		return
	. = ..()

// This is awful but its literally say code.
/// The mob a hostless borer's psionic pulse makes speak. Re-checked on the answer: the borer is
/// still hostless, and the speaker is conscious and within 7 tiles. A cancel: nothing heard it.
/datum/prompt/choice/borer_psychic_speaker
	value = null //: /mob/living|null
	timeout = 0
	title = "Target Choice"
	question = "Choose a target speaker:"
	/// What the speaker is made to say.
	var/said_text //: text|null

/datum/prompt/choice/borer_psychic_speaker/recheck_extra()
	var/reason = ..()
	if(reason)
		return reason
	var/mob/living/simple_mob/animal/borer/B = answerer
	var/mob/living/speaker = value
	if(QDELETED(speaker))
		return "gone"
	if(B.borer_host() || speaker.stat || exterior_dist(B, speaker) > 7)
		return "unable"
	return null

/mob/living/simple_mob/animal/borer/proc/psychic_speaker_chosen(datum/act/request/A) as null
	if(!A.answer)
		var/datum/request/R = A.request
		if(R.outcome == REQ_CANCELLED && isnull(R.value))
			to_chat(src, span_alien("..But nothing heard it.."))
		return
	var/datum/prompt/choice/borer_psychic_speaker/ask = A.answer
	var/mob/living/speaker = ask.value
	var/message = ask.said_text
	log_admin("[src.ckey]/([src]) tried to force [speaker] to say: [message]")
	message_admins("[src.ckey]/([src]) tried to force [speaker] to say: [message]")
	speaker.say("[message]")

/mob/living/simple_mob/animal/borer/say(message as text, datum/language/speaking = null, whispering = 0 as num)
	var/mob/living/carbon/human/host = src?.borer_host()
	message = sanitize(message)
	message = capitalize(message)

	if(!message)
		return

	if(stat >= DEAD)
		return say_dead(message)
	if(stat)
		return

	if(client && client.prefs.muted & MUTE_IC)
		to_chat(src, span_danger("You cannot speak in IC (muted)."), type = MESSAGE_TYPE_WARNING)
		return

	if(copytext(message, 1, 2) == "*")
		return emote(copytext(message, 2))

	var/list/message_pieces = parse_languages(message)
	if(istype(message_pieces, /datum/multilingual_say_piece)) // A hivemind or sign language takes the whole message.
		var/datum/multilingual_say_piece/whole = message_pieces
		if(whole.speaking.flags & HIVEMIND)
			whole.speaking.broadcast(src, whole.message, src.true_name)
			return

	if(!host)
		if(chemicals >= BORER_PSYCHIC_SAY_MINIMUM_CHEMS)
			to_chat(src, span_alien("..You emit a psionic pulse with an encoded message.."))
			var/list/nearby_mobs /*: list(/mob/living) */ = list()
			for(var/mob/living/LM in exterior_seen(src, 1 + round(6 * (chemicals / BORER_MAX_CHEMS))))
				if(LM == src)
					continue
				if(!LM.stat)
					nearby_mobs += LM
			if(nearby_mobs.len)
				open_request(src, /datum/prompt/choice/borer_psychic_speaker, PROC_REF(psychic_speaker_chosen), answerer = src, choices = nearby_mobs, said_text = message)
				return
			to_chat(src, span_alien("..But nothing heard it.."))
		else
			to_chat(src, span_warning("You have no host to speak to."))
		return //No host, no audible speech.

	to_chat(src, "You drop words into [host]'s mind: \"[message]\"")
	to_chat(host, "Your own thoughts speak: \"[message]\"")

	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(isnewplayer(M))
			continue
		else if(M.stat == DEAD && M.client)
			to_chat(M, "[src.true_name] whispers to [host], \"[message]\"")

/datum/decl/mob_organ_names/borer
TYPE_TABLE(/datum/decl/mob_organ_names/borer, mob_organ_hit_zones, list("head", "central segment", "tail segment"))

// Tracked inputs of the Life presentation reactions (HUD, sight, canmove; living_systems.dm): their setters publish.

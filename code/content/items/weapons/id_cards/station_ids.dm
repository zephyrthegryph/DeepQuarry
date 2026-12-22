/obj/item/card/id
	name = "identification card"
	desc = "A card used to provide ID and determine access across the station."
	icon_state = "generic-nt"
	item_state = "card-id"

	sprite_sheets = list(
		SPECIES_TESHARI = 'icons/mob/species/teshari/id.dmi'
		)

	var/list/access = list() /* ALLOW(instance_list): d: ID access; an empty list and null differ for access checks */ //: list(null|num)
	var/registered_name = "Unknown" as text // The name registered_name on the card

	var/age = "\[UNSET\]" //: num|text
	var/species = "\[UNSET\]" as text
	var/blood_type = "\[UNSET\]" as text
	var/dna_hash = "\[UNSET\]" as text
	var/fingerprint_hash = "\[UNSET\]" as text
	var/sex = "\[UNSET\]" as text
	/// The photo (a base64 PNG for the window), made the first time it is shown (id_photo()), not when the card is issued.
	var/front as text|null
	/// Who the photo is of until it is taken (set_id_photo()); the photo is taken of them as they are when it is first shown.
	var/photo_subject /* weak handle: read with photo_subject() */ //: num|text|null

	var/primary_color = rgb(0,0,0) as text // Obtained by eyedroppering the stripe in the middle of the card
	var/secondary_color = rgb(0,0,0) as text // Likewise for the oval in the top-left corner

	//alt titles are handled a bit weirdly in order to unobtrusively integrate into existing ID system
	var/assignment = null as text|null // can be alt title or the actual job
	var/rank = null			/* actual job */ //: text|null
	var/dorm = 0 as num			// determines if this ID has claimed a dorm already


/obj/item/card/id/examine(mob/user)
	. = ..()
	if(in_range(user, src))
		tgui_interact(user) //Not chat related
	else
		. += span_warning("It is too far away to read.")

/obj/item/card/id/proc/prevent_tracking() as num
	return 0

CAPABILITIES(/obj/item/card/id)
	setup(PROC_REF(stamp_job_switch))
	configure(item_worn(slots = SLOT_ID | SLOT_EARS))
	// Ten seconds of threatening to make it disappear in front of its owner (obj/item/proc/threat_eaten, code/game/objects/trash_eating.dm).
	op("threaten_eat", ai(), wait(10 SECONDS), then(PROC_REF(threat_eaten)))
	interface("IDCard", state = nameof(GLOB.tgui_deep_inventory_state))
	without("ui_open")
	ui_shape(registered_name = schema_text(), sex = schema_text(), species = schema_text(), age = num(), assignment = schema_text(), fingerprint_hash = schema_text(), blood_type = schema_text(), dna_hash = schema_text(), photo_front = any)
	// the old attack_self: flash the card (an unconfigured card has nothing to show)
	op("show", in_hand(), label("Show"), then(PROC_REF(interaction_show)))
	// the old object verb
	op("read", menu(button = "Read ID Card"), label("Read ID Card"), needs(carried()), then(PROC_REF(verb_read)))
	derives(nameof(access), PROC_REF(starting_access))
	ref_one(nameof(photo_subject), /mob, weak = TRUE)

/obj/item/card/id/proc/update_name() as null
	name = "[src.registered_name]'s ID Card ([src.assignment])"

/// The card's photo will be of `M`. Nothing is drawn now: a flat icon of a dressed human cost about 300 ms of every join (playtest 2026-11-08,
/// JOIN_TIMING_OUTFIT "post equip and ID info" 378 ms), and most cards are never opened. id_photo() takes it the first time it is shown.
/obj/item/card/id/proc/set_id_photo(mob/M) as null
	set_front(null)
	rel_set(src, nameof(photo_subject), M)

/// The photo for the card's window: of its subject as they are the first time it is asked for, then kept. It comes from the shared portrait
/// cache (code/content/appearance/portrait_cache.dm), rendered off the tick; until it lands the window shows no photo, then the photo.
/obj/item/card/id/proc/id_photo() as text
	var/mob/M = photo_subject()
	if(isnull(front) && M && !QDELETED(M))
		M.ImmediateOverlayUpdate()
		var/datum/portrait/P = portrait_request(M, SOUTH, src, PROC_REF(id_photo_ready))
		if(P)
			id_photo_ready(P)
	return front

/// The subject's portrait landed: it is the card's photo from now on.
/obj/item/card/id/proc/id_photo_ready(datum/portrait/P) as null
	if(!isnull(front) || !P?.b64)
		return
	set_front("'data:image/png;base64,[P.b64]'")
	rel_set(src, nameof(photo_subject), null)

/mob/proc/set_id_info(obj/item/card/id/id_card) as null
	id_card.set_age(0)
	id_card.set_registered_name(real_name)
	id_card.set_sex(capitalize(gender))
	id_card.set_species(SPECIES_HUMAN)
	id_card.set_id_photo(src)

	if(dna)
		id_card.set_blood_type(dna.b_type)
		id_card.set_dna_hash(dna.unique_enzymes)
		id_card.set_fingerprint_hash(md5(dna.GetUniIdentity()))
	id_card.update_name()

/mob/living/carbon/human/set_id_info(obj/item/card/id/id_card)
	..()
	id_card.set_age(bio.age)
	if(species.name == SPECIES_HANNER)
		id_card.set_species("[bio.custom_species ? "[bio.custom_species]" : species.name]")
	else
		id_card.set_species("[bio.custom_species ? "[bio.custom_species] ([species.name])" : species.name]")
	id_card.set_sex(capitalize(name_gender()))


/obj/item/card/id/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num|text) */ = list()
	data["registered_name"] = registered_name
	data["sex"] = sex
	data["species"] = species
	data["age"] = age
	data["assignment"] = assignment
	data["fingerprint_hash"] = fingerprint_hash
	data["blood_type"] = blood_type
	data["dna_hash"] = dna_hash
	data["photo_front"] = id_photo()
	return data

/// Old attack_self: flash the card.
/obj/item/card/id/proc/interaction_show(datum/act/op/A) as num
	return show_id_card(A.actor) ? OP_OK : OP_DECLINE

/obj/item/card/id/proc/verb_read(datum/act/op/A) as num
	id_read_effect(A.actor)
	return OP_OK

/// Flashes the card to everyone around, once it is configured. TRUE when shown.
/obj/item/card/id/proc/show_id_card(mob/user) as num
	if(can_configure && !configured)
		return FALSE
	act_message(user, src, MSG_SELF("You flash your ID card: [icon2html(src, user.client)] [src.name]. The assignment on the card: [src.assignment]"), \
		MSG_OTHERS("%U% shows you: [icon2html(src,exterior_viewers(src))] [src.name]. The assignment on the card: [src.assignment]"))

	src.add_fingerprint(user)
	return TRUE

/obj/item/card/id/GetAccess()
	return access

/obj/item/card/id/GetID()
	return src

/obj/item/card/id/proc/id_read_effect(mob/user) as null

	to_chat(user, "[icon2html(src, user.client)] [src.name]: The current assignment on the card is [src.assignment].")
	to_chat(user, "The blood type on the card is [blood_type].")
	to_chat(user, "The DNA hash on the card is [dna_hash].")
	to_chat(user, "The fingerprint hash on the card is [fingerprint_hash].")
	return

/obj/item/card/id/get_worn_icon_state(slot_name as text)
	if(slot_name == slot_wear_id_str)
		return "id" //Legacy, just how it is. There's only one sprite.

	return ..()

/// The access it starts with (derives(), at init): its rank's job's, else what it was given. A special card answers its own.
/obj/item/card/id/proc/starting_access() as /list /*returns: list(num)*/
	var/datum/job/J = SSjob.get_job(rank)
	return J ? J.get_access() : access

/obj/item/card/id/silver
	name = "identification card"
	desc = "A silver card which shows honour and dedication."
	icon_state = "silver-id"
	item_state = "silver_id"

/obj/item/card/id/gold
	name = "identification card"
	desc = "A golden card which shows power and might."
	icon_state = "gold-id"
	item_state = "gold_id"

/obj/item/card/id/gold/captain
	assignment = JOB_SITE_MANAGER
	rank = JOB_SITE_MANAGER

/obj/item/card/id/gold/captain/spare
	name = "\improper " + JOB_SITE_MANAGER + "'s spare ID"
	desc = "The emergency spare ID for the station's very own Big Cheese."
	icon_state = "gold-id-alternate"
	registered_name = JOB_SITE_MANAGER

/obj/item/card/id/gold/captain/spare/fakespare
	rank = "null"

/obj/item/card/id/synthetic
	name = "\improper Synthetic ID"
	desc = "Access module for NanoTrasen Synthetics"
	icon_state = "id-robot"
	item_state = "idgreen"
	assignment = "Synthetic"

/obj/item/card/id/synthetic/starting_access()
	return SSaccess.get_all_station_access().Copy() + ACCESS_SYNTH

/obj/item/card/id/lost
	name = "\improper Unknown ID"
	desc = "Access module for Lost drones"
	icon_state = "id-robot-n"
	assignment = "Lost"

/obj/item/card/id/lost/starting_access()
	. = ..()
	. += ACCESS_LOST

/obj/item/card/id/platform
	name = "\improper Support Platform ID"
	desc = "Access module for support platforms."
	icon_state = "id-robot"
	item_state = "tdgreen"
	assignment = "Synthetic"
	access = list(
		ACCESS_SYNTH, ACCESS_MINING, ACCESS_MINING_STATION, ACCESS_MINING_OFFICE, ACCESS_RESEARCH,
		ACCESS_XENOARCH, ACCESS_XENOBIOLOGY, ACCESS_EXTERNAL_AIRLOCKS, ACCESS_ROBOTICS, ACCESS_TOX,
		ACCESS_TOX_STORAGE, ACCESS_MAINT_TUNNELS, ACCESS_MAILSORTING, ACCESS_CARGO, ACCESS_CARGO_BOT
	)

/obj/item/card/id/centcom
	name = "\improper CentCom. ID"
	desc = "An ID straight from Central Command."
	icon_state = "cc-id"
	registered_name = "Central Command"
	assignment = "General"

/obj/item/card/id/centcom/starting_access()
	return SSaccess.get_all_centcom_access().Copy()

/obj/item/card/id/centcom/station/starting_access()
	return ..() | SSaccess.get_all_station_access()

/obj/item/card/id/centcom/ert
	name = "\improper " + JOB_EMERGENCY_RESPONSE_TEAM + "ID"
	assignment = JOB_EMERGENCY_RESPONSE_TEAM
	icon_state = "ert-id"
	rank = JOB_EMERGENCY_RESPONSE_TEAM

/obj/item/card/id/centcom/ert/starting_access()
	return ..() | SSaccess.get_all_station_access()

// Department-flavor IDs
/obj/item/card/id/medical
	name = "identification card"
	desc = "A card issued to station medical staff."
	icon_state = "medical-id"
	primary_color = rgb(189,237,237)
	secondary_color = rgb(223,255,255)
	rank = JOB_MEDICAL_DOCTOR

/obj/item/card/id/medical/head
	name = "identification card"
	desc = "A card which represents care and compassion."
	primary_color = rgb(189,237,237)
	secondary_color = rgb(255,223,127)
	assignment = JOB_CHIEF_MEDICAL_OFFICER
	rank = JOB_CHIEF_MEDICAL_OFFICER

/obj/item/card/id/security
	name = "identification card"
	desc = "A card issued to station security staff."
	icon_state = "security-id"
	primary_color = rgb(189,47,0)
	secondary_color = rgb(223,127,95)
	rank = JOB_SECURITY_OFFICER

/obj/item/card/id/security/warden
	assignment = JOB_WARDEN
	rank = JOB_WARDEN

/obj/item/card/id/security/head
	name = "identification card"
	desc = "A card which represents honor and protection."
	primary_color = rgb(189,47,0)
	secondary_color = rgb(255,223,127)
	assignment = JOB_HEAD_OF_SECURITY
	rank = JOB_HEAD_OF_SECURITY

/obj/item/card/id/engineering
	name = "identification card"
	desc = "A card issued to station engineering staff."
	icon_state = "engineering-id"
	primary_color = rgb(189,94,0)
	secondary_color = rgb(223,159,95)

/obj/item/card/id/engineering/atmos
	assignment = JOB_ATMOSPHERIC_TECHNICIAN
	rank = JOB_ATMOSPHERIC_TECHNICIAN

/obj/item/card/id/engineering/head
	name = "identification card"
	desc = "A card which represents creativity and ingenuity."
	primary_color = rgb(189,94,0)
	secondary_color = rgb(255,223,127)
	assignment = JOB_CHIEF_ENGINEER
	rank = JOB_CHIEF_ENGINEER

/obj/item/card/id/science
	name = "identification card"
	desc = "A card issued to station science staff."
	icon_state = "science-id"
	primary_color = rgb(142,47,142)
	secondary_color = rgb(191,127,191)

/obj/item/card/id/science/head
	name = "identification card"
	desc = "A card which represents knowledge and reasoning."
	primary_color = rgb(142,47,142)
	secondary_color = rgb(255,223,127)
	assignment = JOB_RESEARCH_DIRECTOR
	rank = JOB_RESEARCH_DIRECTOR

/obj/item/card/id/cargo
	name = "identification card"
	desc = "A card issued to station cargo staff."
	icon_state = "cargo-id"
	primary_color = rgb(142,94,0)
	secondary_color = rgb(191,159,95)

/obj/item/card/id/cargo/head
	name = "identification card"
	desc = "A card which represents service and planning."
	primary_color = rgb(142,94,0)
	secondary_color = rgb(255,223,127)
	assignment = JOB_QUARTERMASTER
	rank = JOB_QUARTERMASTER

/obj/item/card/id/assistant
	assignment = JOB_ALT_VISITOR // Visitor not Assistant
	rank = JOB_ALT_VISITOR // Visitor not Assistant

/obj/item/card/id/civilian
	name = "identification card"
	desc = "A card issued to station civilian staff."
	icon_state = "civilian-id"
	primary_color = rgb(0,94,142)
	secondary_color = rgb(95,159,191)
	assignment = "Civilian"
	rank = JOB_ALT_ASSISTANT

/obj/item/card/id/civilian/head //This is not the HoP. There's no position that uses this right now.
	name = "identification card"
	desc = "A card which represents common sense and responsibility."
	primary_color = rgb(0,94,142)
	secondary_color = rgb(255,223,127)

/obj/item/card/id/external
	name = "identification card"
	desc = "An identification card of some sort. It does not look like it is issued by NT."
	icon_state = "generic"
	primary_color = rgb(142,94,0)
	secondary_color = rgb(191,159,95)

//Event IDs
/obj/item/card/id/event
	can_configure = TRUE
	var/accessset = 0 as num
	initial_sprite_stack = list()
	var/list/title_strings //: list(text)
	var/preset_rank = FALSE as num
	///What type of polymorphic card we have. 0 = none. 1 = take our job state 2 = allow us to select an icon.
	var/polymorphic_type = 0 as num
	var/base_icon_state as text|null


CAPABILITIES(/obj/item/card/id/event)
	// the old attack_self: a configured card is flashed; an unconfigured one takes its holder's details
	without("show")
	op("configure", in_hand(), label("Configure"), then(PROC_REF(interaction_configure)))
	// another ID's access is copied once (then the card's ordinary item handling goes on)
	op("copy_access", item(/obj/item/card/id), label("Copy access"), then(PROC_REF(interaction_copy_access)))

/// Old attack_self: a configured card is flashed; an unconfigured one takes its holder's details.
/obj/item/card/id/event/proc/interaction_configure(datum/act/op/A) as num
	var/mob/user = A.actor
	if(configured)
		show_id_card(user)
		return OP_OK
	if(polymorphic_type == 1)
		set_icon_state(user.job)
		set_base_icon_state(user.job)
	else if(polymorphic_type == 2)
		var/static/list/jobs_to_icon /*: list(text = text) */ = list( //ITG only has a few kinds of icons so we have to group them up!
		JOB_PILOT = "itg",
		JOB_ALT_VISITOR = "itg",
		JOB_QUARTERMASTER = "itg",
		JOB_CARGO_TECHNICIAN = "itg",
		JOB_SHAFT_MINER = "itg",
		JOB_INTERN = "itg",
		JOB_TALON_PILOT = "itg",
		JOB_TALON_MINER = "itg",
		JOB_BARTENDER = "itg_green",
		JOB_BOTANIST = "itg_green",
		JOB_CHEF = "itg_green",
		JOB_JANITOR = "itg_green",
		JOB_CHAPLAIN = "itg_green",
		JOB_ENTERTAINER = "itg_green",
		JOB_LIBRARIAN = "itg_green",
		JOB_WARDEN = "itg_red",
		JOB_DETECTIVE = "itg_red",
		JOB_SECURITY_OFFICER = "itg_red",
		JOB_TALON_GUARD = "itg_red",
		JOB_ROBOTICIST = "itg_purple",
		JOB_SCIENTIST = "itg_purple",
		JOB_XENOBIOLOGIST = "itg_purple",
		JOB_XENOBOTANIST = "itg_purple",
		JOB_PATHFINDER = "itg_purple",
		JOB_EXPLORER = "itg_purple",
		JOB_CHEMIST = "itg_white",
		JOB_MEDICAL_DOCTOR = "itg_white",
		JOB_PARAMEDIC = "itg_white",
		JOB_PSYCHIATRIST = "itg_white",
		JOB_FIELD_MEDIC = "itg_white",
		JOB_TALON_DOCTOR = "itg_white",
		JOB_ATMOSPHERIC_TECHNICIAN = "itg_orange",
		JOB_ENGINEER = "itg_orange",
		JOB_OFFDUTY_OFFICER = "itg_red",
		JOB_OFFDUTY_ENGINEER = "itg_orange",
		JOB_OFFDUTY_MEDIC = "itg_white",
		JOB_OFFDUTY_SCIENTIST = "itg_purple",
		JOB_OFFDUTY_CARGO = "itg",
		JOB_OFFDUTY_EXPLORER = "itg_purple",
		JOB_OFFDUTY_WORKER = "itg_green"
		)
		var/guess = jobs_to_icon[user.job]

		if(!guess)
			to_chat(user, span_notice("ITG Cards do not seem to be able to accept the access codes for your ID."))
			return OP_OK
		else
			set_icon_state(guess)
			set_base_icon_state(guess)

	if(!preset_rank)
		var/title
		var/list/alt_titles /*: list(text = text) */ = user.client.prefs.read_preference(/datum/preference/player_alt_titles)
		if(islist(alt_titles) && alt_titles[user.job])
			title = alt_titles[user.job]
		else
			title = user.job
		set_assignment(text_or_null(title))
	user.set_id_info(src)
	if(user.mind && user.mind.initial_account())
		set_associated_account_number(user.mind.initial_account().account_number)
	if(length(title_strings))
		var/tempname = DEFAULTPICK(title_strings, null)
		name = tempname + " ([assignment] Contractor)" // Suffix contractor IDs
	else if(polymorphic_type == 2)
		name = user.name + "'s ITG ID card" + " ([assignment])"
	else
		name = user.name + "'s ID card" + " ([assignment] Contractor)" // Suffix contractor IDs

	configured = TRUE
	to_chat(user, span_notice("Card settings set."))
	return OP_OK

/// Old attackby: copy another card's access once; the base item handling follows.
/obj/item/card/id/event/proc/interaction_copy_access(datum/act/op/A) as num
	copy_access_from(A.actor, A.held)
	return OP_DECLINE

/obj/item/card/id/event/proc/copy_access_from(mob/user, obj/item/I) as null
	if(istype(I, /obj/item/card/id) && !accessset)
		var/obj/item/card/id/O = I
		include_access(O.GetAccess())
		desc = I.desc
		set_rank(O.rank)
		to_chat(user, span_notice("You copy the access from \the [I] to \the [src]."))
		consume(I, user)
		set_accessset(1)

/obj/item/card/id/event/accessset
	accessset = 1

/obj/item/card/id/event/accessset/itg
	name = "identification card"
	desc = "A small card designating affiliation with the Ironcrest Transport Group."
	icon = 'icons/obj/card.dmi'
	base_icon = 'icons/obj/card.dmi'
	icon_state = "itg"

/obj/item/card/id/event/accessset/itg/green
	icon_state = "itg_green"

/obj/item/card/id/event/accessset/itg/red
	icon_state = "itg_red"

/obj/item/card/id/event/accessset/itg/purple
	icon_state = "itg_purple"

/obj/item/card/id/event/accessset/itg/white
	icon_state = "itg_white"

/obj/item/card/id/event/accessset/itg/orange
	icon_state = "itg_orange"

/obj/item/card/id/event/accessset/itg/blue
	icon_state = "itg_blue"

/obj/item/card/id/event/accessset/itg/crew
	name = "\improper ITG Crew ID"
	assignment = "Crew"
	rank = "Crew"
	access = list(777)
	preset_rank = TRUE

/obj/item/card/id/event/accessset/itg/crew/pilot
	name = "\improper ITG Pilot's ID"
	desc = "An ID card belonging to the Pilot of an ITG vessel. The Pilot's responsibility is primarily to fly the ship. They may also be tasked to assist with cargo movement duties."
	assignment = JOB_PILOT
	rank = JOB_PILOT

/obj/item/card/id/event/accessset/itg/crew/service
	name = "\improper ITG " + JOB_ALT_COOK + "'s ID"
	desc = "An ID card belonging to the " + JOB_ALT_COOK + " of an ITG vessel. The " + JOB_ALT_COOK + "'s responsibility is primarily to provide sustinence to the crew and passengers. The " + JOB_ALT_COOK + " answers to the Passenger Liason. In the absence of a Passenger Liason, the " + JOB_ALT_COOK + " is also responsible for tending to passenger related care and duties."
	assignment = JOB_ALT_COOK
	rank = JOB_ALT_COOK
	icon_state = "itg_green"

/obj/item/card/id/event/accessset/itg/crew/security
	name = "\improper ITG Security's ID"
	desc = "An ID card belonging to Security of an ITG vessel. Security's responsibility is primarily to protect the ship, cargo, or facility. They may also be tasked to assist with cargo movement duties and rescue operations. ITG Security is almost exclusively defensive. They should not start fights, but they are very capable of finishing them."
	assignment = "Security"
	rank = "Security"
	icon_state = "itg_red"

/obj/item/card/id/event/accessset/itg/crew/research
	name = "\improper ITG Research's ID"
	desc = "An ID card belonging to ITG Research staff. ITG Research staff primarily specializes in starship and starship engine design, and overcoming astronomic phenomena."
	assignment = "Research"
	rank = "Research"
	icon_state = "itg_purple"

/obj/item/card/id/event/accessset/itg/crew/medical
	name = "\improper ITG Medic's ID"
	desc = "An ID card belonging to the Medic of an ITG vessel. The Medic's responsibility is primarily to treat crew and passenger injuries. They may also be tasked with rescue operations."
	assignment = "Medic"
	rank = "Medic"
	icon_state = "itg_white"

/obj/item/card/id/event/accessset/itg/crew/engineer
	name = "\improper ITG " + JOB_ENGINEER + "'s ID"
	desc = "An ID card belonging to the " + JOB_ENGINEER + " of an ITG vessel. The " + JOB_ENGINEER + "'s responsibility is primarily to maintain the ship. They may also be tasked to assist with cargo movement duties."
	assignment = JOB_ENGINEER
	rank = JOB_ENGINEER
	icon_state = "itg_orange"

/obj/item/card/id/event/accessset/itg/crew/passengerliason
	name = "\improper ITG Passenger Liason's ID"
	desc = "An ID card belonging to the Passenger Liason of an ITG vessel. The Passenger Liason's responsibility is primarily to manage and tend to passenger needs and maintain supplies and facilities for passenger use."
	assignment = "Passenger Liason"
	rank = "Passenger Liason"
	icon_state = "itg_blue"

/obj/item/card/id/event/accessset/itg/crew/captain
	name = "\improper ITG " + JOB_ALT_CAPTAIN + "'s ID"
	desc = "An ID card belonging to the Captain of an ITG vessel. The Captain's responsibility is primarily to manage crew to ensure smooth ship operations. Captains often also often pilot the vessel when no dedicated pilot is assigned."
	assignment = JOB_ALT_CAPTAIN
	rank = JOB_ALT_CAPTAIN
	icon_state = "itg_blue"
	access = list(777, 778)

/obj/item/card/id/event/altcard
	icon = 'icons/obj/card_alt.dmi'
	base_icon = 'icons/obj/card_alt.dmi'
	icon_state = "id"

/obj/item/card/id/event/altcard/spare
	icon_state = "spare"

/obj/item/card/id/event/altcard/clown
	icon_state = "Clown"

/obj/item/card/id/event/altcard/mime
	icon_state = "Mime"

/obj/item/card/id/event/altcard/centcom
	icon_state = "CentCom Officer"

/obj/item/card/id/event/altcard/ert
	icon_state = "Emergency Responder"

/obj/item/card/id/event/altcard/nt
	icon_state = "nanotrasen"

/obj/item/card/id/event/altcard/syndiegold
	icon_state = "syndieGold"

/obj/item/card/id/event/altcard/syndie
	icon_state = "syndie"

/obj/item/card/id/event/altcard/greengold
	icon_state = "greenGold"

/obj/item/card/id/event/altcard/pink
	icon_state = "pink"

/obj/item/card/id/event/altcard/pinkgold
	icon_state = "pinkGold"

/obj/item/card/id/event/polymorphic
	polymorphic_type = 1

/obj/item/card/id/event/polymorphic/digest_act(atom/movable/item_storage = null)
	var/gimmeicon = icon
	. = ..()
	set_icon(gimmeicon)
	set_icon_state(base_icon_state + "_digested")

/obj/item/card/id/event/polymorphic/altcard
	icon = 'icons/obj/card_alt.dmi'
	base_icon = 'icons/obj/card_alt.dmi'
	icon_state = "blank"
	name = "contractor identification card"
	desc = "An ID card typically used by contractors."
	polymorphic_type = 1

CAPABILITIES(/obj/item/card/id/event/polymorphic/itg)
	without("copy_access")
	op("itg_copy_access", item(/obj/item/card/id), label("Copy access"), then(PROC_REF(interaction_itg_copy_access)))

/// Old attackby: ITG cards refuse command and clown access; otherwise the event card's copy, then the ITG description.
/obj/item/card/id/event/polymorphic/itg/proc/interaction_itg_copy_access(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(!accessset)
		var/obj/item/card/id/O = I
		var/static/list/itgdont /*: list(text) */ = list(JOB_SITE_MANAGER, JOB_HEAD_OF_PERSONNEL, JOB_COMMAND_SECRETARY, JOB_HEAD_OF_SECURITY, JOB_CHIEF_ENGINEER, JOB_CHIEF_MEDICAL_OFFICER, JOB_RESEARCH_DIRECTOR, JOB_CLOWN, JOB_MIME, JOB_TALON_CAPTAIN) //If you're in as one of these you probably aren't representing ITG
		if(O.rank in itgdont)
			to_chat(user, span_notice("ITG Cards do not seem to be able to accept the access codes for your ID."))
			return OP_PASS
	copy_access_from(user, I)
	. = OP_PASS
	desc = "A small card designating affiliation with the Ironcrest Transport Group. It has a NanoTrasen insignia and a lot of very small print on the back to do with practices and regulations for contractors to use."


/obj/item/card/id/event/polymorphic/itg
	icon = 'icons/obj/card.dmi'
	base_icon = 'icons/obj/card.dmi'
	icon_state = "itg"
	name = "\improper ITG identification card"
	desc = "A small card designating affiliation with the Ironcrest Transport Group. It has a NanoTrasen insignia and a lot of very small print on the back to do with practices and regulations for contractors to use."
	polymorphic_type = 2

/// The name on the card: a wearer's visible name reads it (MOB_KEY_IDENTITY on whoever carries the card).
/obj/item/card/id/proc/set_registered_name(value as text) as num
	if(TRACKED_UNCHANGED(registered_name, value))
		return FALSE
	registered_name = value
	tracked_changed(src, nameof(registered_name))
	identity_changed_on_holder()
	return TRUE
SETTER(/obj/item/card/id, registered_name)


/datum/antagonist/borer
	id = MODE_BORER
	role_type = BE_ALIEN
	role_text = "Cortical Borer"
	role_text_plural = "Cortical Borers"
	mob_path = /mob/living/simple_mob/animal/borer/roundstart // Use roundstart borer, or ghostcheck makes it take forever to enter mob when assigned
	bantype = "Borer"
	welcome_text = "Use your Infest power to crawl into the ear of a host and fuse with their brain. You can only take control temporarily, and at risk of hurting your host, so be clever and careful; your host is encouraged to help you however they can. Talk to your fellow borers with :x."
	antag_indicator = "brainworm"
	antaghud_indicator = "hudborer"

	flags = ANTAG_OVERRIDE_MOB | ANTAG_RANDSPAWN | ANTAG_OVERRIDE_JOB | ANTAG_VOTABLE

	faction_role_text = "Borer Thrall"
	faction_descriptor = "Unity"
	faction_welcome = "You are now a thrall to a cortical borer. Please listen to what they have to say; they're in your head."

	initial_spawn_req = 3
	initial_spawn_target = 5

	spawn_announcement = "Unidentified lifesigns detected coming aboard the station. Secure any exterior access, including ducting and ventilation."
	spawn_announcement_title = "Lifesign Alert"
	spawn_announcement_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS
	spawn_announcement_delay = 5000

/datum/antagonist/borer/New()
	..(1)

CAPABILITIES(/datum/antagonist/xenos/borer)
	op("move_to_spawn", topic("move_to_spawn", arg("move_to_spawn", schema_ref(/mob/living), optional = TRUE)), needs(req_rights(R_ADMIN|R_EVENT)), then(PROC_REF(topic_move_to_spawn)))

/// The panel's [put in host] link: nothing answered it.
/datum/antagonist/xenos/borer/proc/topic_move_to_spawn(datum/act/op/A, mob/living/href_mob) as null
	if(istype(href_mob))
		place_mob(href_mob)

/datum/antagonist/xenos/borer/get_extra_panel_options(datum/mind/player)
	if(!player.current)
		return ""
	return "<a href='byond://?src=[REF(src)];[HREF_TOKEN_PLACEHOLDER];move_to_spawn=[url_encode(handle_text(handle_of(player.current)))]'>\[put in host\]</a>"

/datum/antagonist/borer/create_objectives(datum/mind/player)
	if(!..())
		return
	player.add_objective(new /datum/objective/borer_survive())
	player.add_objective(new /datum/objective/borer_reproduce())
	player.add_objective(new /datum/objective/escape())

/datum/antagonist/borer/place_mob(mob/living/mob)
	if(istype(mob, /mob/living/simple_mob/animal/borer))
		var/mob/living/simple_mob/animal/borer/borer = mob
		var/mob/living/carbon/human/host
		for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_MOBS))
			if(H.stat != DEAD && !H.has_brain_worms())
				var/obj/item/organ/external/head = H.get_organ(BP_HEAD)
				if(head && !(head.is_robotic()))
					host = H
					break
		if(istype(host))
			var/obj/item/organ/external/head = host.get_organ(BP_HEAD)
			borer.take_host(host) // also lists it in head.implants
			borer.forceMove(head)
			if(!borer.host_brain)
				rel_set(borer, nameof(borer.host_brain), new /mob/living/captive_brain(borer)) // the borer owns the captive mind it makes
			borer.host_brain.name = host.name
			borer.host_brain.set_real_name(host.real_name)
			return
		// Place them at a vent if they can't get a host.
		borer.forceMove(get_turf(pick(get_vents())))

/datum/antagonist/borer/attempt_random_spawn()
	if(CONFIG_GET(flag/aliens_allowed)) ..()

/datum/antagonist/borer/proc/get_vents() as /list /*returns: list(/obj/machinery/atmospherics/unary/vent_pump)*/
	var/list/vents /*: list(/obj/machinery/atmospherics/unary/vent_pump) */ = list()
	for(var/obj/machinery/atmospherics/unary/vent_pump/temp_vent in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(!is_welded(temp_vent) && temp_vent.network && (temp_vent.loc.z in using_map.station_levels))
			if(temp_vent.network.normal_members.len > 50)
				vents += temp_vent
	return vents

/// The /datum/antagonist/borer template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_borers() as /datum/antagonist/borer
	return SSantag?.all_antag_types[MODE_BORER]

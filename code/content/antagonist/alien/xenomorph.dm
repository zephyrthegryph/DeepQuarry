
/datum/antagonist/xenos
	id = MODE_XENOMORPH
	role_type = BE_ALIEN
	role_text = "Genaprawn"
	role_text_plural = "Genaprawns"
	mob_path = /mob/living/carbon/alien/larva
	bantype = "Xenomorph"
	flags = ANTAG_OVERRIDE_MOB | ANTAG_RANDSPAWN | ANTAG_OVERRIDE_JOB | ANTAG_VOTABLE
	welcome_text = "Hiss! You are a larval alien. Hide and bide your time until you are ready to evolve."
	antaghud_indicator = "hudalien"

	hard_cap = 5
	hard_cap_round = 8
	initial_spawn_req = 4
	initial_spawn_target = 6

	spawn_announcement = "Unidentified lifesigns detected coming aboard the station. Secure any exterior access, including ducting and ventilation."
	spawn_announcement_title = "Lifesign Alert"
	spawn_announcement_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS
	spawn_announcement_delay = 5000

/datum/antagonist/xenos/New(no_reference)
	..()

/datum/antagonist/xenos/attempt_random_spawn()
	if(CONFIG_GET(flag/aliens_allowed)) ..()

/datum/antagonist/xenos/proc/get_vents() as /list /*returns: list(/obj/machinery/atmospherics/unary/vent_pump)*/
	var/list/vents /*: list(/obj/machinery/atmospherics/unary/vent_pump) */ = list()
	for(var/obj/machinery/atmospherics/unary/vent_pump/temp_vent in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(!is_welded(temp_vent) && temp_vent.network && (temp_vent.loc.z in using_map.station_levels))
			if(temp_vent.network.normal_members.len > 50)
				vents += temp_vent
	return vents

/datum/antagonist/xenos/create_objectives(datum/mind/player)
	if(!..())
		return
	player.add_objective(new /datum/objective/survive())
	player.add_objective(new /datum/objective/escape())

/datum/antagonist/xenos/place_mob(mob/living/player)
	player.forceMove(get_turf(pick(get_vents())))

/// The /datum/antagonist/xenos template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_xenomorphs() as /datum/antagonist/xenos
	return SSantag?.all_antag_types[MODE_XENOMORPH]

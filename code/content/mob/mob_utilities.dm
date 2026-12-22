/atom/movable/proc/get_mob() /*returns: /mob|list(/mob)|null*/
	var/list/mobs = src?.buckled_mob_list()
	if(mobs) return mobs.Copy()

/obj/mecha/get_mob()
	return src?.slot_item(MECHA_SLOT_PILOT)

/obj/vehicle_old/train/get_mob()
	return src?.buckled_mob_list()

/mob/get_mob()
	return src

/mob/living/bot/mulebot/get_mob()
	if(load && isliving(load))
		return list(src, load)
	return src

/proc/mobs_in_view(range as num, source) as /list /*returns: list(/mob)*/
	var/list/mobs = list()
	for(var/atom/movable/AM in exterior_seen(range, source)) // through an exterior page seam (view() with no live route)
		var/M = AM.get_mob()
		if(M)
			mobs += M

	return mobs

/// This gets a list of mobs ALL around us as if we had xray vision and can see through walls.
/// Currently only used in portable_turret.dm if you wish to see an example of how to use it.
/proc/mobs_in_xray_view(range as num|text, source /*: /obj/machinery/porta_turret/rcd */) as /list /*returns: list(/mob)*/
	var/list/mobs = list()
	for(var/atom/movable/AM in exterior_orange(range, source)) // through an exterior page seam (orange() with no live route)
		var/M = AM.get_mob()
		if(M)
			mobs += M

	return mobs
/proc/sanitize_name(name as text, species /*: /datum/species|text */ = SPECIES_HUMAN, robot = 0 as num) as text
	var/datum/species/current_species
	if(species)
		current_species = GLOB.all_species[species]

	return current_species ? current_species.sanitize_name(name, robot) : sanitizeName(name, MAX_NAME_LEN, robot)

/proc/random_name(gender as text, species = SPECIES_HUMAN as text) as text

	var/datum/species/current_species
	if(species)
		current_species = GLOB.all_species[species]

	if(!current_species || current_species.name_language == null)
		if(gender==FEMALE)
			return capitalize(pick(GLOB.first_names_female)) + " " + capitalize(pick(GLOB.last_names))
		else
			return capitalize(pick(GLOB.first_names_male)) + " " + capitalize(pick(GLOB.last_names))
	else
		return current_species.get_random_name(gender)

/// Medical-HUD health bar icon_state for a mob, from its vitality() (0..1).
/// Critical mobs show the bottom of the bar.
/proc/vitality_hud_state(mob/living/L) as text
	var/percent = L.is_critical() ? -100 : round(L.vitality() * 100)
	var/list/icon_states = icon_states_fast(GLOB.ingame_hud_med)
	for(var/icon_state in icon_states)
		if(percent >= text2num(icon_state))
			return icon_state
	return icon_states[icon_states.len] // If we had no match, return the last element

/// The one vitality -> "health0".."health7" band table for a mob's own health meter
/// (robots, brains, aliens, pAIs, simple mobs). Dead or faking death reads "health7",
/// critical or no vitality reads "health6".
/proc/vitality_health_band(mob/living/L) as text
	if(L.stat == DEAD || (L.status_flags & FAKEDEATH))
		return "health7"
	if(L.is_critical())
		return "health6"
	var/percent = L.vitality() * 100
	if(percent >= 100)
		return "health0"
	if(percent >= 80)
		return "health1"
	if(percent >= 60)
		return "health2"
	if(percent >= 40)
		return "health3"
	if(percent >= 20)
		return "health4"
	if(percent > 0)
		return "health5"
	return "health6"

/*
Proc for attack log creation, because really why not
1 argument is the actor
2 argument is the target of action
3 is the description of action(like punched, throwed, or any other verb)
4 should it make adminlog note or not
5 is the tool with which the action was made(usually item)					5 and 6 are very similar(5 have "by " before it, that it) and are separated just to keep things in a bit more in order
6 is additional information, anything that needs to be added
*/

/proc/add_attack_logs(mob/user, mob/target, what_done as text, admin_notify = TRUE as num|text) as null
	if(islist(target)) //Multi-victim adding
		var/list/targets = target
		for(var/mob/M in targets)
			add_attack_logs(user,M,what_done,admin_notify)
		return

	var/target_str = key_name(target)

	log_combat(user, target, what_done)
	if(admin_notify)
		msg_admin_attack("[key_name_admin(user)] vs [target_str]: [what_done]")

//checks whether this item is a module of the robot it is located in.
/proc/is_robot_module(obj/item/thing) as num
	READS_FROM(thing)
	if (!thing || !isrobot(thing.loc))
		return 0
	var/mob/living/silicon/robot/R = thing.loc
	return (thing in R.module.modules)

/proc/get_exposed_defense_zone(atom/movable/target) as text
	var/obj/item/grab/G = locate_within(target, /obj/item/grab)
	if(G && G.state >= GRAB_NECK) //works because mobs are currently not allowed to upgrade to NECK if they are grabbing two people.
		return pick(BP_HEAD, BP_L_HAND, BP_R_HAND, BP_L_FOOT, BP_R_FOOT, BP_L_ARM, BP_R_ARM, BP_L_LEG, BP_R_LEG)
	else
		return pick(BP_TORSO, BP_GROIN)

/atom/proc/living_mobs(range = world.view as num, count_held = FALSE as num) as /list /*returns: list(/mob/living)*/
	var/list/viewers /*: list(/mob) */ = oviewers(src,range)
	if(count_held)
		viewers = exterior_viewers(src,range)
	var/list/living /*: list(/mob/living) */ = list()
	for(var/mob/living/L in viewers)
		living += L
		if(count_held)
			for(var/obj/item/holder/H in contents_of(L))
				if(istype(H.held_mob, /mob/living))
					living += H.held_mob
	return living

/atom/proc/human_mobs(range = world.view as num|text) as /list /*returns: list(/mob/living/carbon/human)*/
	var/list/viewers /*: list(/mob) */ = oviewers(src,range)
	var/list/humans /*: list(/mob/living/carbon/human) */ = list()
	for(var/mob/living/carbon/human/H in viewers)
		humans += H

	return humans

/proc/not_has_ooc_text(mob/user) as num
	if (CONFIG_GET(flag/allow_metadata) && (!user.client?.prefs?.read_preference(/datum/preference/text/living/ooc_notes) || length(user.client.prefs.read_preference(/datum/preference/text/living/ooc_notes)) < 15))
		to_chat(user, span_warning("Please set informative OOC notes related to RP/ERP preferences. Set them using the 'OOC Notes' button on the 'General' tab in character setup."))
		return TRUE
	return FALSE

///Makes a call in the context of a different usr. Use sparingly
/world/proc/push_usr(mob/user_mob, datum/callback/invoked_callback, ...) /*returns: json|path|/datum|/client*/
	. = with_actor_callback(user_mob, invoked_callback, args.Copy(3))

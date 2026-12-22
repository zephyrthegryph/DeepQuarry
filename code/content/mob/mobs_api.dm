// The mob system's API (code/modules/mob/mob_service.dm declares the system).
//
//   SSmobs.report_death(mob)   queue a living mob's death for the death table and check the round's win condition

/datum/system/mobs/proc/report_death(mob/living/L) as null
	if(!L)
		return
	if(!L.key || !L.mind)
		return
	if(!SSticker || !ticker_mode())
		return
	ticker_mode().check_win()

	// Don't bother with the rest if we've not got a DB to do anything with
	if(!CONFIG_GET(flag/enable_stat_tracking) || !CONFIG_GET(flag/sql_enabled))
		return

	var/area/placeofdeath = get_area(L)
	var/podname = placeofdeath ? placeofdeath.name : "Unknown area"

	var/list/attacker /*: list(text) */ = L.last_attacker_record()
	var/laname = attacker[1]
	var/lakey = attacker[2]

	var/list/data = list(
	"name" = "[L.real_name]",
	"byondkey" = "[L.key]",
	"job" = "[L.mind.assigned_role]",
	"special" = "[L.mind.special_role]",
	"pod" = podname,
	"tod" = time2text(world.realtime, "YYYY-MM-DD hh:mm:ss"),
	"laname" = laname,
	"lakey" = lakey,
	"gender" = L.gender,
	"bruteloss" = L.injury_load(INJURY_CATEGORY_PHYSICAL),
	"fireloss" = L.injury_load(INJURY_CATEGORY_THERMAL),
	"brainloss" = L.injury_load(INJURY_CATEGORY_NEURAL),
	"oxyloss" = L.oxygen_debt(),
	"coord" = "[L.x], [L.y], [L.z]"
	)
	death_list += list(data)

/// The last mob to hit this one with a weapon (attack logs and death records): a weak lazy state field, null once the attacker is gone.
/mob/proc/lastattacker() as /mob
	return STATE_REF(src, attacker, lastattacker)

/// Records who last struck this mob: the weak handle, plus their name and key as text so a death record still names an attacker who is gone.
/mob/proc/note_attacker(mob/attacker) as null
	STATE_REF_SET(src, attacker, lastattacker, attacker)
	STATE_SET(src, attacker, lastattacker_name, attacker?.real_name)
	STATE_SET(src, attacker, lastattacker_key, attacker?.key)

/// The last attacker's name and key for the death record: the live mob's, else what was noted when they struck.
/mob/proc/last_attacker_record() as /list /*returns: list(text)*/
	var/mob/attacker = lastattacker()
	if(istype(attacker))
		return list(attacker.real_name, attacker.key)
	return list(STATE_GET(src, attacker, lastattacker_name), STATE_GET(src, attacker, lastattacker_key))

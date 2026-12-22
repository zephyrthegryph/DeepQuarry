/obj/machinery/traptile
	icon = 'icons/obj/machines/defense.dmi'
	icon_state = "traptile"
	anchored = 1
	use_power = USE_POWER_IDLE

CAPABILITIES(/obj/machinery/traptile)
	configure(uses_power(idle = 200))

/obj/machinery/traptile/proc/attack_mob(mob/living/L) as num
	var/target_zone
	if(L.lying)
		target_zone = ran_zone()
	else
		target_zone = pick("l_foot", "r_foot", "l_leg", "r_leg")

	//armour
	var/blocked = L.armor_against(INJURY_BURN, target_zone)

	if(blocked >= 100)
		return

	if(L?.buckled_to()) //wheelchairs, office chairs, rollerbeds
		return

	if(!L.injure(INJURY_BURN, 30, target_zone, src, flags = INJURE_ARMORED))
		return 0

	shock(L, 100, target_zone)

	L.apply_body_effect(/datum/body_effect/entangled, 3 SECONDS)

/obj/item/mecha_parts/mecha_equipment/tool/extinguisher
	name = "extinguisher"
	desc = "Exosuit-mounted extinguisher (Can be attached to: Engineering exosuits)"
	mech_flags = EXOSUIT_MODULE_WORKING | EXOSUIT_MODULE_COMBAT
	icon_state = "mecha_exting"
	equip_cooldown = 5
	energy_drain = 0
	range = MECH_MELEE|RANGED
	required_type = list(/obj/mecha/working)
	var/spray_particles = 5 as num
	var/spray_amount = 5 as num	//units of liquid per particle. 5 is enough to wet the floor - it's a big fire extinguisher, so should be fine
	var/max_water = 1000 as num

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/tool/extinguisher)
	reagents(nameof(max_water), starts = list(REAGENT_ID_FIREFOAM = nameof(max_water)))


/obj/item/mecha_parts/mecha_equipment/tool/extinguisher/action(atom/target, params as text, mob/user = null) //copypasted from extinguisher. TODO: Rewrite from scratch.
	if(!action_checks(target) || exterior_dist(chassis, target)>3) return
	if(exterior_dist(chassis, target)>2) return
	set_ready_state(FALSE)
	if(do_after_cooldown(target))
		if( istype(target, /obj/structure/reagent_dispensers) && exterior_dist(chassis,target) <= 1)
			var/obj/o = target
			var/amount = o.reagents.trans_to_obj(src, 200, user = user)
			occupant_message(span_notice("[amount] units transferred into internal tank."))
			play_sfx(src, SFX_EFFECTS_REFILL)
			return

		if (src.reagents.total_volume < 1)
			occupant_message(span_warning("\The [src] is empty."))
			return

		play_sfx(src, SFX_EFFECTS_EXTINGUISH)

		var/direction = get_dir(chassis,target)

		var/turf/T = get_turf(target)
		var/turf/T1 = get_step(T,turn(direction, 90))
		var/turf/T2 = get_step(T,turn(direction, -90))

		var/list/the_targets /*: list(/turf) */ = list(T,T1,T2)

		for(var/a = 1 to 5)
			var/obj/effect/effect/water/W = new /obj/effect/effect/water(get_turf(chassis))
			var/turf/my_target
			if(a == 1)
				my_target = T
			else if(a == 2)
				my_target = T1
			else if(a == 3)
				my_target = T2
			else
				my_target = pick(the_targets)
			W.create_reagents(10)
			if(!W || !src)
				continue
			reagents.trans_to_obj(W, spray_amount, user = user)
			W.tint_from_reagents()
			W.set_up(my_target, user = user)
		return 1

/obj/item/mecha_parts/mecha_equipment/tool/extinguisher/equip_info_lines()
	return list("Contents: [src.reagents.total_volume]")

/obj/item/mecha_parts/mecha_equipment/tool/extinguisher/on_reagent_change()
	return

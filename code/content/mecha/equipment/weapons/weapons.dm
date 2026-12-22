MATERIAL_MIX(/obj/item/mecha_parts/mecha_equipment/weapon, list(MAT_STEEL = 6000, MAT_GLASS = 3000))
/obj/item/mecha_parts/mecha_equipment/weapon
	desc = "An exosuit weapon, mounted in a weapon slot."
	name = "mecha weapon"
	range = RANGED
	var/projectile /* Type of projectile fired. */ //: path|null
	var/projectiles = 1 as num //Amount of projectiles loaded.
	var/projectiles_per_shot = 1 as num //Amount of projectiles fired per single shot.
	var/deviation = 0 as num //Inaccuracy of shots.
	var/fire_cooldown = 0 as num //Duration of sleep between firing projectiles in single shot.
	var/fire_sound as text|null //Sound played while firing.
	var/fire_volume = 50 as num //How loud it is played.
	var/auto_rearm = 0 as num //Does the weapon reload itself after each shot?
	required_type = list(/obj/mecha/combat, /obj/mecha/working/hoverpod/combatpod)

	step_delay = 0.1

	equip_type = EQUIP_WEAPON

/obj/item/mecha_parts/mecha_equipment/weapon/action_checks(atom/target)
	if(projectiles <= 0)
		return 0
	return ..()

/obj/item/mecha_parts/mecha_equipment/weapon/proc/burst_fire(obj/item/projectile/P, atom/target, params as text) as null
	if(QDELETED(P))
		return
	var/atom/movable/pilot
	if(!QDELETED(chassis))
		pilot = chassis.slot_item(MECHA_SLOT_PILOT)
	if(QDELETED(pilot))
		spent(P)
		return
	Fire(P, target, params)

/obj/item/mecha_parts/mecha_equipment/weapon/action(atom/target, params as text)
	if(!action_checks(target))
		return
	var/turf/curloc = chassis.loc
	var/turf/targloc = get_turf(target)
	if(!curloc || !targloc)
		return
	chassis.use_power(energy_drain)
	chassis.visible_message(span_warning("[chassis] fires [src]!"))
	occupant_message(span_warning("You fire [src]!"))
	src.mecha_log_message("Fired from [src], targeting [target].")
	add_attack_logs(chassis?.slot_item(MECHA_SLOT_PILOT),target,"Fired exosuit weapon [src.name] (MANUAL)")

	for(var/i = 1 to min(projectiles, projectiles_per_shot))
		var/turf/aimloc = targloc
		if(deviation)
			aimloc = locate(targloc.x+GaussRandRound(deviation,1),targloc.y+GaussRandRound(deviation,1),targloc.z)
		if(!aimloc || aimloc == curloc || (locs && (aimloc in locs)))
			break
		playsound(src, fire_sound, fire_volume, 1)
		projectiles--
		var/turf/projectile_turf
		if(chassis.locs && chassis.locs.len)	// Multi tile.
			for(var/turf/Tloc in chassis.locs)
				if(exterior_dist(Tloc, aimloc) < exterior_dist(loc, aimloc))
					projectile_turf = get_turf(Tloc)
		if(!projectile_turf)
			projectile_turf = get_turf(curloc)
		var/P = new projectile(projectile_turf)
		if(i > 1 && fire_cooldown)
			// Later shots of the burst follow fire_cooldown apart.
			var/shots_before = i - 1
			after(src, fire_cooldown * shots_before, PROC_REF(burst_fire), with = list(P, target, params))
		else
			Fire(P, target, params)
		if(i == 1)
			set_ready_state(FALSE)
	if(auto_rearm)
		projectiles = projectiles_per_shot

// redundant code removed. Fixes weapon lock on mob kill.
	add_attack_logs(chassis?.slot_item(MECHA_SLOT_PILOT),target, "Fired exosuit weapon [src.name] (MANUAL)")

	do_after_cooldown()

	return

/obj/item/mecha_parts/mecha_equipment/weapon/proc/Fire(atom/A, atom/target, params as text) as null
	if(istype(A, /obj/item/projectile))	// Sanity.
		var/obj/item/projectile/P = A
		P.dispersion = deviation
		process_accuracy(P, chassis?.slot_item(MECHA_SLOT_PILOT), target)
		P.launch_projectile_from_turf(target, chassis.get_pilot_zone_sel(), chassis?.slot_item(MECHA_SLOT_PILOT), params)
	else if(istype(A, /atom/movable))
		var/atom/movable/AM = A
		AM.throw_at(target, 7, 1, chassis)

/obj/item/mecha_parts/mecha_equipment/weapon/proc/process_accuracy(obj/projectile, mob/living/user, atom/target) as null
	if(!istype(projectile, /obj/item/projectile))
		return
	var/obj/item/projectile/P = projectile

	P.accuracy -= user.get_accuracy_penalty()

	// Body factors make it harder or easier to hit things.
	P.accuracy += user.accuracy
	var/dispersion_shift = user.dispersion
	if(dispersion_shift)
		P.dispersion = max(P.dispersion + dispersion_shift, 0)

	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		if(H.species)
			P.accuracy += H.species.gun_accuracy_mod
			P.dispersion = max(P.dispersion + H.species.gun_accuracy_dispersion_mod, 0)
		if(H.status_units(STAT_FEAR) > 30)
			P.accuracy -= 35

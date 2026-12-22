/obj/item/cell/spike
	name = "modified power cell"
	desc = "A modified power cell sitting in a highly conductive chassis."
	icon_state = "modded"
	charge = 10000
	maxcharge = 10000
	self_recharge = TRUE
	charge_amount = 150

// Beside its self-charge, the spike cell arcs to conductive things around it every two seconds, full or not.
CAPABILITIES(/obj/item/cell/spike)
	every(2 SECONDS, then(PROC_REF(spike_step)))

/obj/item/cell/spike/proc/spike_step(datum/act/timer/A) as null

	var/turf/Center = get_turf(src)

	var/shock_count = 0
	for(var/turf/T in exterior_range(Center, 1))

		if(prob(round(charge / 250)) && charge >= (maxcharge / 4))

			if(locate_within(T, /obj/effect/temporary_effect/pulse/staticshock))
				continue

			var/conductive = FALSE

			if(istype(T, /turf/simulated/wall))
				var/turf/simulated/wall/WT = T

				if(WT.material.conductive())
					conductive = TRUE
				else if(WT.girder_material.conductive())
					conductive = TRUE
				else if(WT.reinf_material && WT.reinf_material.conductive())
					conductive = TRUE

			if(istype(T, /turf/simulated/floor))
				var/turf/simulated/floor/F = T
				if(istype(F.flooring, /datum/decl/flooring/reinforced))
					conductive = TRUE

			if(conductive)
				shock_count += 1
				new /obj/effect/temporary_effect/pulse/staticshock(T)

	if(shock_count)
		while(shock_count)
			use(200)
			shock_count--

/obj/effect/temporary_effect/pulse/staticshock
	name = "electric field"
	desc = "Caution: Do not touch."
	pulses_remaining = 10
	pulse_delay = 2 SECONDS
	icon_state = "blue_static"

/obj/effect/temporary_effect/pulse/staticshock/on_pulse()
	..()

	for(var/mob/living/L in exterior_seen(1, src))
		if(!issilicon(L) && prob(MOB_EFFECTIVE_CLASS(L)))
			var/obj/item/projectile/beam/shock/weak/P = new (get_turf(src))
			P.launch_projectile_from_turf(L, BP_TORSO)

	var/obj/item/plastique/C4 = locate_within(get_turf(src), /obj/item/plastique)

	if(C4)
		C4.visible_message(span_danger("The current fries \the [C4]!"), chat_type = MESSAGE_TYPE_WARNING)

		if(prob(10))
			C4.explode(get_turf(src))
		else
			spent(C4)

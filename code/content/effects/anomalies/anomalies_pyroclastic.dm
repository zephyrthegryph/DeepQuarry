/obj/effect/anomaly/pyro
	name = "pyroclastic anomaly"
	icon_state = "pyroclastic"
	danger_mult = 1.3
	var/ticks = 0 as num
	/// How many seconds between each gas release
	var/releasedelay = 15 as num // seconds (anomalyEffect() gets seconds)
	anomaly_core_type = /obj/item/assembly/signaler/anomaly/pyro

CAPABILITIES(/obj/effect/anomaly/pyro)
	after_init(0, then(PROC_REF(init_wibbly_filters)))

/obj/effect/anomaly/pyro/proc/init_wibbly_filters(datum/act/timer/A) as null
	apply_wibbly_filters(src)


/obj/effect/anomaly/pyro/anomalyEffect(seconds_per_tick as num)
	..()
	if(stats)
		return
	ticks += seconds_per_tick
	if(ticks < releasedelay)
		return FALSE
	else
		ticks -= releasedelay
	burst()
	return TRUE

/obj/effect/anomaly/pyro/proc/burst(moles = 10 as num, temperature = 700 as num, volume = 400 as num) as null
	var/turf/base_turf = get_turf(src)
	if(istype(base_turf, /turf/simulated/floor))
		var/turf/simulated/floor/tile = base_turf
		tile.assume_gas(GAS_PHORON, moles, T20C)
		tile.hotspot_expose(temperature, volume)

/obj/effect/anomaly/pyro/detonate()
	burst()

	var/new_colour = pick(/mob/living/simple_mob/slime/xenobio/red, /mob/living/simple_mob/slime/xenobio/orange)
	var/mob/living/simple_mob/slime/xenobio/pyro = new new_colour(get_turf(src))
	pyro.enrage()

/obj/effect/anomaly/pyro/anomalyPulse()
	if(!..())
		return
	switch(stats.severity)
		if(0 to 15)
			fx_sparks(src, 3)
		if(16 to 33)
			burst()
		if(34 to 65)
			burst(20, 900, 600)
		else
			burst(30, 110, 800)

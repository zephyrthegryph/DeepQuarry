/datum/anomaly_stats
	var/severity = 1 as num
	var/stability as text|null
	var/max_health as num|null

	var/danger_type //: path|null
	var/unstable_type //: path|null
	var/containment_type //: path|null
	var/transformation_type //: path|null

	var/datum/anomaly_modifiers/modifier

	/// Relation view: the anomaly that owns these stats.
	var/obj/effect/anomaly/attached_anomaly
	/// The harvester draining this anomaly (a relation view, written by /obj/machinery/anomaly_harvester).
	var/obj/machinery/anomaly_harvester/attached_harvester

	COOLDOWN_DECLARE(next_activation)
	// Total of points we'll get once the anomaly does a pulse
	var/points as num|null
	var/curr_health as num|null
	var/flags //: num|null

	var/min_activation = 45 SECONDS as num
	var/max_activation = 90 SECONDS as num


CAPABILITIES(/datum/anomaly_stats)
	owns_one(nameof(modifier), /datum/anomaly_modifiers)
	ref_one(nameof(attached_anomaly))
	ref_one(nameof(attached_harvester))

/datum/anomaly_stats/New()
	randomize_particle_types()
	severity = rand(5, 15)
	max_health = rand(50, 150)
	curr_health = max_health
	set_stability(ANOMALY_STABLE)


/datum/anomaly_stats/proc/randomize_particle_types() as null
	var/list/particles = list(ANOMALY_PARTICLE_SIGMA, ANOMALY_PARTICLE_DELTA, ANOMALY_PARTICLE_ZETA, ANOMALY_PARTICLE_EPSILON)
	particles = shuffle(particles)
	set_danger_type(particles[1])
	set_unstable_type(particles[2])
	set_containment_type(particles[3])
	set_transformation_type(particles[4])

/datum/anomaly_stats/proc/calculate_points() as num
	var/total = 15

	var/obj/effect/anomaly/anomaly = attached_anomaly

	if(!anomaly)
		return

	total += severity/5
	total *= curr_health/max_health
	total *= anomaly.danger_mult

	if(modifier)
		total *= modifier.get_value()

	set_points(total)

	return points

/datum/anomaly_stats/proc/particle_hit(particle as text) as null
	// I don't really like this, but switch() expects a constant expression
	if(particle == danger_type)
		update_severity(1, 5)
		return
	else if(particle == unstable_type)
		update_state(TRUE)
		return
	else if(particle == containment_type)
		update_state(FALSE)
		update_health(-1, -5)
		return
	else if(particle == transformation_type)
		update_modifiers()
		return
	return

/datum/anomaly_stats/proc/update_severity(lower as num, upper as num) as null
	var/obj/effect/anomaly/anom = attached_anomaly
	if(!istype(anom))
		rel_clear(src, nameof(attached_anomaly))
		return
	var/sev_change = rand(lower, upper)
	set_severity(severity + sev_change)

	if(severity >= 100)
		kill_anomaly(TRUE)
		return

	var/scale_factor = 1.0+(severity/100)
	var/matrix/M = matrix()
	M.Scale(scale_factor, scale_factor)
	animate(anom, transform = M, time = 1 SECOND)

	// These don't have the wibbly filter
	if(!istype(anom, /obj/effect/anomaly/bioscrambler) && !istype(anom, /obj/effect/anomaly/dimensional))
		apply_wibbly_filters(anom)

	calculate_points()
	return

/datum/anomaly_stats/proc/update_health(lower as num, upper as num) as null
	var/health_change = rand(lower, upper)
	curr_health += health_change

	if(curr_health <= 0)
		kill_anomaly(FALSE)
		return

	calculate_points()
	return

/datum/anomaly_stats/proc/kill_anomaly(critical as num) as null
	var/obj/effect/anomaly/anom = attached_anomaly
	if(!istype(anom))
		rel_clear(src, nameof(attached_anomaly))
		return
	if(critical)
		anom.detonate()
	fx_sparks(src, 5)
	QDEL_NULL(anom)
	return

/datum/anomaly_stats/proc/update_state(unstable as num) as null
	var/obj/effect/anomaly/anom = attached_anomaly

	if(!istype(anom))
		return

	if(locate_within(get_turf(anom), /obj/effect/suspension_field))
		return

	switch(stability)
		if(ANOMALY_STABLE)
			if(unstable && prob(15))
				set_stability(ANOMALY_GROWING)
			else if(prob(15))
				set_stability(ANOMALY_DECAYING)
			return
		if(ANOMALY_GROWING)
			if(!unstable && prob(15))
				set_stability(ANOMALY_STABLE)
			return
		if(ANOMALY_DECAYING)
			if(unstable && prob(15))
				set_stability(ANOMALY_STABLE)
		else
			return
	return

/datum/anomaly_stats/proc/update_modifiers() as null
	var/picked_mod = pick(subtypesof(/datum/anomaly_modifiers))

	// Tough luck. No mod for you.
	if(istype(modifier, picked_mod))
		return

	if(modifier)
		modifier.on_remove(attached_anomaly)

	rel_set(src, nameof(modifier), new picked_mod) // disposes of the old modifier
	modifier.on_add(attached_anomaly)
	calculate_points()
	return

/datum/anomaly_stats/proc/get_activation_countdown() as num
	return (next_activation - world.time)/10

/datum/anomaly_stats/proc/pulse_effect() as null
	if(stability == ANOMALY_DECAYING)
		update_health(-1, -10)
	else if(stability == ANOMALY_GROWING)
		update_severity(1, 10)

	if(prob(5))
		if(stability == ANOMALY_STABLE)
			set_stability(pick(ANOMALY_DECAYING, ANOMALY_GROWING))
		else
			set_stability(ANOMALY_STABLE)

	if(attached_harvester)
		var/obj/machinery/anomaly_harvester/harvester = attached_harvester
		if(!istype(harvester))
			return

		harvester.add_points(points)

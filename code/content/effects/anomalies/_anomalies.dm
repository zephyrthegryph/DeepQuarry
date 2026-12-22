/obj/effect/anomaly
	name = "anomaly"
	desc = "A mysterious anomaly, seen commonly only in the region of space that the station orbits..."
	icon = 'icons/effects/anomalies.dmi'
	icon_state = "vortex"
	density = FALSE
	anchored = TRUE

	var/obj/item/assembly/signaler/anomaly/anomaly_core
	/// The type of core the anomaly drops (make_core()); null drops none.
	var/anomaly_core_type = /obj/item/assembly/signaler/anomaly //: path /obj/item/assembly/signaler/anomaly|null
	var/area/impact_area

	var/lifespan = ANOMALY_COUNTDOWN_TIMER as num
	COOLDOWN_DECLARE(death_time)

	var/countdown_colour //: text|null
	var/obj/effect/countdown/anomaly/countdown

	var/immortal = FALSE as num
	var/move_chance = ANOMALY_MOVECHANCE as num

	// Anomaly harvesting stuff
	var/datum/anomaly_stats/stats
	var/danger_mult = 1 as num

	// An anomaly acts only while a player is near (the proximity tracker, code/world/systems/proximity.dm).
	proximity_tracked = TRUE

CAPABILITIES(/obj/effect/anomaly)
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(anomaly_blast))))
	setup(PROC_REF(note_impact_area), mapload = TRUE)
	setup(PROC_REF(start_initial_countdown))
	setup(PROC_REF(configure_core))
	configure(light_glow(range = 3))
	after_init(nameof(lifespan), then(PROC_REF(lifespan_over)))
	every(2 SECONDS, then(PROC_REF(anomaly_step)), when = STAT_RELEVANCE)
	owns_one(nameof(anomaly_core), /obj/item/assembly/signaler/anomaly, starts = PROC_REF(make_core))
	owns_one(nameof(stats), /datum/anomaly_stats)
	owns_one(nameof(countdown), starts = /obj/effect/countdown/anomaly)
	op("scan_anomaly", item(/obj/item), then(PROC_REF(interaction_scan_anomaly)))
	op("buffer_anomaly", item(/obj/item/anomaly_scanner), label("Scan"), when(req(PROC_REF(has_stats))), wait(1 SECOND), then(PROC_REF(anomaly_buffered)))
	param(nameof(lifespan), pos = 1)
	param(nameof(drops_core), pos = 2)

/// Whether the anomaly leaves its core (its constructor param).
/obj/effect/anomaly/var/drops_core = TRUE as num

/// The stability a draw shows; the draw hears when it changes.
/obj/effect/anomaly/proc/look_stability(datum/look/look) as text
	look.watch(stats)
	return stats?.stability

/// The anomaly remembers the area it appeared in; one with none is deleted (the first setup hook).
/obj/effect/anomaly/proc/note_impact_area(mapload as num) as num
	impact_area = get_area(src)

	if(!impact_area())
		return INITIALIZE_HINT_QDEL

/// The core gets a random frequency and code and remembers the anomaly type (setup hook).
/obj/effect/anomaly/proc/configure_core() as null
	if(anomaly_core)
		anomaly_core.set_frequency(sanitize_frequency(rand(PUBLIC_LOW_FREQ, PUBLIC_HIGH_FREQ)))
		anomaly_core.code = rand(1, 100)
		anomaly_core.anomaly_type = type

/obj/effect/anomaly/proc/start_initial_countdown() as null
	COOLDOWN_START(src, death_time, lifespan)

	if(countdown_colour)
		countdown.color = countdown_colour

	if(immortal)
		return
	countdown.start()

/// The anomaly's lifespan ended (its timer): it detonates whether or not anyone is near.
/obj/effect/anomaly/proc/lifespan_over(datum/act/A) as null
	if(immortal || QDELETED(src))
		return
	if(loc)
		detonate()
	consume(src)

/// Acts only while a player is near (STAT_RELEVANCE); otherwise the every() parks until one comes near.
/obj/effect/anomaly/proc/anomaly_step(datum/act/timer/A) as null
	anomalyEffect(2) // seconds per step: the every() interval
	anomalyPulse()

/obj/effect/anomaly/proc/anomalyEffect(seconds_per_tick as num) as num
	if(prob(move_chance) && !locate_within(get_turf(src), /obj/effect/suspension_field))
		move_anomaly()

// Used in anomaly harvesting - Normal anomalies shouldn't pulse
/obj/effect/anomaly/proc/anomalyPulse() as num
	if(!stats)
		return FALSE
	if(COOLDOWN_RUNNING(stats, next_activation))
		return FALSE

	stats.pulse_effect()
	if(QDELETED(src))
		return FALSE
	COOLDOWN_START(stats, next_activation, rand(stats.min_activation, stats.max_activation))
	return TRUE

/obj/effect/anomaly/proc/move_anomaly() as null
	step(src, pick(GLOB.alldirs))

/obj/effect/anomaly/proc/detonate() as null
	return

/// Anomalies take no blast damage; only the worst blast consumes one.
/obj/effect/anomaly/proc/anomaly_blast(datum/act/hit/explosion/A) as num
	if(A.packet.severity <= 1)
		consume(src)
	return OP_OK

/obj/effect/anomaly/proc/anomalyNeutralize() as null
	new /obj/effect/effect/smoke(loc)
	if(!isnull(anomaly_core))
		anomaly_core.forceMove(get_turf(src))
		rel_clear(src, nameof(anomaly_core)) // still the type path here, or a core made early
	consume(src)

/obj/effect/anomaly/proc/stabilize(anchor = FALSE as num, has_core = TRUE as num, add_stats = FALSE as num) as null
	immortal = TRUE
	name = (has_core ? "stable " : "hollow ") + name
	if(!has_core)
		rel_clear(src, nameof(anomaly_core))
	if(anchor)
		move_chance = 0
	if(!stats && add_stats)
		rel_set(src, nameof(stats), new /datum/anomaly_stats)
		rel_set(stats, nameof(stats.attached_anomaly), src)
		stats.calculate_points()
		set_density(TRUE)
	return

/// Old attackby: analyzers read a stabilized core's frequency; anomaly scanners buffer the anomaly.
/obj/effect/anomaly/proc/interaction_scan_anomaly(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	var/obj/item/I = held
	if(istype(I, /obj/item/analyzer) || (istype(I, /obj/item/anomaly_scanner) && !stats))
		if(anomaly_core)
			to_chat(user, span_notice("Analyzing... [src]'s stabilized field is fluctuating along frequency [format_frequency(anomaly_core.frequency)], code [anomaly_core.code]."))
			return TRUE
	return OP_DECLINE

/// A scanner buffers an anomaly that has stats.
/obj/effect/anomaly/proc/has_stats(datum/act/op/A) /*returns: path*/
	return (!!stats) ? null : MSG(req_failed)

/obj/effect/anomaly/proc/anomaly_buffered(datum/act/op/A) as null
	var/obj/item/anomaly_scanner/scanner = A.held
	rel_set(scanner, nameof(scanner.buffered_anomaly), src)
	scanner.tgui_interact(A.actor)

/obj/effect/anomaly/bullet_act(obj/item/projectile/proj)
	if(stats && istype(stats.modifier, /datum/anomaly_modifiers/reflective) && prob(stats.severity/1.5))
		balloon_alert_visible("reflected!")

		var/new_x = proj.x = pick(0, 0, 0, -1, 1, -2, 2)
		var/new_y = proj.y = pick(0, 0, 0, -1, 1, -2, 2)

		var/turf/curloc = get_step(proj, get_dir(proj, proj.starting))

		proj.penetrating += 1

		proj.redirect(new_x, new_y, curloc, null)
		return FALSE

	if(istype(proj, /obj/item/projectile/energy/anomaly))
		var/obj/item/projectile/energy/anomaly/anom_proj = proj
		if(stats)
			stats.particle_hit(anom_proj.particle_type)

	return FALSE

/proc/generate_anomaly(turf/anomalycenter, type = FLUX_ANOMALY as text, anomalyrange = 5 as num, has_changed_lifespan = TRUE as num, drops_core = TRUE as num) as null
	var/turf/local_turf = pick(RANGE_TURFS(anomalyrange, anomalycenter))
	if(!local_turf)
		return
	switch(type)
		if(FLUX_ANOMALY)
			var/explosive = has_changed_lifespan ? FLUX_NO_EMP : FLUX_LIGHT_EMP
			new /obj/effect/anomaly/flux(local_turf, has_changed_lifespan ? rand(25 SECONDS, 35 SECONDS) : null, drops_core, explosive)
		if(GRAVITATIONAL_ANOMALY)
			new /obj/effect/anomaly/grav(local_turf, has_changed_lifespan ? rand(20 SECONDS, 30 SECONDS) : null, drops_core)
		if(PYRO_ANOMALY)
			new /obj/effect/anomaly/pyro(local_turf, has_changed_lifespan ? rand(15 SECONDS, 25 SECONDS) : null, drops_core)
		if(HALLUCINATION_ANOMALY)
			new /obj/effect/anomaly/hallucination/supermatter(local_turf, has_changed_lifespan ? rand(15 SECONDS, 25 SECONDS) : null, drops_core)
		if(BIOSCRAMBLER_ANOMALY)
			new /obj/effect/anomaly/bioscrambler/docile(local_turf, null, drops_core)
		if(DIMENSIONAL_ANOMALY)
			new /obj/effect/anomaly/dimensional(local_turf, null, drops_core)
		if(WEATHER_ANOMALY)
			new /obj/effect/anomaly/weather(local_turf, null, drops_core)
		if(DUST_ANOMALY)
			new /obj/effect/anomaly/dust(local_turf, null, drops_core)

/// The impact area (an area: a plain var).
/obj/effect/anomaly/proc/impact_area() as /area
	return impact_area

/// The core (owns_one(starts =)): the type in anomaly_core_type, made only when the anomaly drops one.
/obj/effect/anomaly/proc/make_core(current /*: /datum|path|null */) /*returns: path|/datum*/
	if(isdatum(current))
		return current
	if(drops_core && ispath(anomaly_core_type))
		return anomaly_core_type

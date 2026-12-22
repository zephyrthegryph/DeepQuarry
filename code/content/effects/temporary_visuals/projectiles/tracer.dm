/datum/beam_components_cache
	var/list/beam_components = list() /* ALLOW(instance_list): the component list is filled for every tracer: always in use, so a lazy list saves nothing */ //: list(text|num|/datum)

CAPABILITIES(/datum/beam_components_cache)
	owns_many(nameof(beam_components))


/proc/generate_tracer_between_points(datum/point/starting, datum/point/ending, datum/beam_components_cache/beam_components, beam_type /*: path */, color /*: text|list(num) */, qdel_in = 5 as num, light_range = 2 as num, light_color_override as text, light_intensity = 1 as num, instance_key as num|text) as /obj/effect/projectile/tracer		//Do not pass z-crossing points as that will not be properly (and likely will never be properly until it's absolutely needed) supported!
	if(!istype(starting) || !istype(ending) || !ispath(beam_type))
		return
	var/datum/point/midpoint = point_midpoint_points(starting, ending)
	var/obj/effect/projectile/tracer/PB = new beam_type
	if(isnull(light_color_override))
		light_color_override = color
	PB.apply_vars(angle_between_points(starting, ending), midpoint.return_px(), midpoint.return_py(), color, pixel_length_between_points(starting, ending) / world.icon_size, midpoint.return_turf(), 0)
	. = PB
	if(isnull(light_intensity) && !isnull(glow_of(PB).power))
		light_intensity = glow_of(PB).power
	if(isnull(light_range) && !isnull(glow_of(PB).range))
		light_range = glow_of(PB).range
	if(isnull(light_color_override) && !isnull(glow_of(PB).color))
		light_color_override = glow_of(PB).color
	if(light_range > 0 && light_intensity > 0)
		var/list/turf/line = getline(starting.return_turf(), ending.return_turf())
		tracing_line:
			for(var/turf/T as anything in line)
				for(var/obj/effect/projectile_lighting/PL in contents_of(T))
					if(PL.owner == instance_key)
						continue tracing_line
				rel_add(beam_components, nameof(beam_components.beam_components), new /obj/effect/projectile_lighting(T, light_color_override, light_range, light_intensity, instance_key))
		line = null
	rel_add(beam_components, nameof(beam_components.beam_components), PB)

/obj/effect/projectile/tracer
	name = "beam"
	icon = 'icons/obj/projectiles_tracer.dmi'

/obj/effect/projectile/tracer/stun
	icon_state = "stun"

CAPABILITIES(/obj/effect/projectile/tracer/stun)
	configure(light_glow(range = 2, power = 0.5, color = "#FFFFFF"))

/obj/effect/projectile/tracer/lightning
	icon_state = "lightning"

CAPABILITIES(/obj/effect/projectile/tracer/lightning)
	configure(light_glow(range = 2, power = 0.5, color = "#00C6FF"))

/obj/effect/projectile/tracer/laser_pulse
	icon_state = "u_laser"

CAPABILITIES(/obj/effect/projectile/tracer/laser_pulse)
	configure(light_glow(range = 2, power = 0.5, color = "#0066FF"))

/obj/effect/projectile/tracer/emitter
	icon_state = "emitter"

CAPABILITIES(/obj/effect/projectile/tracer/emitter)
	configure(light_glow(range = 2, power = 0.5, color = "#00CC33"))

/obj/effect/projectile/tracer/darkmatterstun
	icon_state = "darkt"

CAPABILITIES(/obj/effect/projectile/tracer/darkmatterstun)
	configure(light_glow(range = 2, power = 0.5, color = "#8837A3"))

/obj/effect/projectile/tracer/laser_omni
	icon_state = "beam_omni"

CAPABILITIES(/obj/effect/projectile/tracer/laser_omni)
	configure(light_glow(range = 2, power = 0.5, color = "#00C6FF"))

/obj/effect/projectile/tracer/xray
	icon_state = "xray"

CAPABILITIES(/obj/effect/projectile/tracer/xray)
	configure(light_glow(range = 2, power = 0.5, color = "#00CC33"))

/obj/effect/projectile/tracer/laser_heavy
	icon_state = "beam_heavy"

CAPABILITIES(/obj/effect/projectile/tracer/laser_heavy)
	configure(light_glow(range = 3, power = 1, color = "#FF0D00"))

/obj/effect/projectile/tracer/laser_em
	icon_state = "em_laser"

CAPABILITIES(/obj/effect/projectile/tracer/laser_em)
	configure(light_glow(range = 3, power = 1, color = "#00C6FF"))

/obj/effect/projectile/tracer/darkmatter
	icon_state = "darkb"

CAPABILITIES(/obj/effect/projectile/tracer/darkmatter)
	configure(light_glow(range = 2, power = 0.5, color = "#8837A3"))

/obj/effect/projectile/tracer/precursor // add precursor tracer
	icon = 'icons/obj/projectiles_ch.dmi' // Fix path + replace missing file
	icon_state = "prec"

CAPABILITIES(/obj/effect/projectile/tracer/precursor)
	configure(light_glow(range = 2, power = 0.7, color = "#FF0099"))

/obj/effect/projectile/tracer/inversion
	icon_state = "invert"

CAPABILITIES(/obj/effect/projectile/tracer/inversion)
	configure(light_glow(range = 2, power = -2, color = "#FFFFFF"))

/obj/effect/projectile/tracer/laser
	icon_state = "beam"

CAPABILITIES(/obj/effect/projectile/tracer/laser)
	configure(light_glow(range = 2, power = 0.5, color = "#FF0D00"))

/obj/effect/projectile/tracer/laser_blue
	icon_state = "beam_blue"

CAPABILITIES(/obj/effect/projectile/tracer/laser_blue)
	configure(light_glow(range = 2, power = 0.5, color = "#0066FF"))

/obj/effect/projectile/tracer/tungsten
	icon_state = "mhd_laser"

CAPABILITIES(/obj/effect/projectile/tracer/tungsten)
	configure(light_glow(range = 4, power = 3, color = "#3300ff"))

/obj/effect/projectile/tracer/cannon
	icon_state = "cannon"

CAPABILITIES(/obj/effect/projectile/tracer/cannon)
	configure(light_glow(range = 1, power = 0.5, color = "#f6f2b6"))

// medigun
/obj/effect/projectile/tracer/medigun
	icon = 'icons/obj/projectiles_vr.dmi'
	icon_state = "medbeam"

CAPABILITIES(/obj/effect/projectile/tracer/medigun)
	configure(light_glow(range = 2, power = 0.5, color = "#80F5FF"))
// ends
/obj/effect/projectile/tracer/pointdefense
	icon_state = "beam_pointdef"

/obj/effect/projectile/tracer/rainbow
	icon_state = "rainbow"

CAPABILITIES(/obj/effect/projectile/tracer/rainbow)
	configure(light_glow(range = 3, power = 1, color = "#ffffff"))

/obj/effect/projectile/tracer/coildefense
	icon_state = "tracer_coildef"

CAPABILITIES(/obj/effect/projectile/tracer/coildefense)
	configure(light_glow(range = 1, power = 2, color = "#FFFFFF"))

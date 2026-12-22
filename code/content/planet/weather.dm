/datum/weather_holder
	var/datum/planet/our_planet = null // Reference to the planet datum that holds this datum.
	var/datum/weather/current_weather = null // The current weather that is affecting the planet.
	var/imminent_weather = null as text|null // The current weather that is affecting the planet.
	var/temperature = T20C as num // The temperature to set planetary walls to.
	var/wind_dir = 0 as num // The direction the wind is blowing. Moving against the wind slows you down, while moving with it speeds you up.
	var/wind_speed = 0 as num // How fast or slow a mob can be due to wind acting on them.
	var/list/allowed_weather_types /* Assoc list of weather identifiers, containing the actual weather datum. */ //: list(text = /datum/weather)
	var/list/roundstart_weather_chances /* Assoc list of weather identifiers and their odds of being picked to happen at roundstart. */ //: list(text = num)
	COOLDOWN_DECLARE(next_weather_shift) // world.time when the weather subsystem will advance the forecast.
	COOLDOWN_DECLARE(imminent_weather_shift) // world.time when weather will shift towards pre-set imminent weather type.
	// ALLOW(instance_list): d: build_forecast() always keeps it filled
	var/list/forecast = list() /* A list of what the weather will be in the future. This allows it to be pre-determined and planned around. */ //: list(text)

	// Holds the weather icon, using vis_contents. Documentation says an /atom/movable is required for placing inside another atom's vis_contents.
	var/atom/movable/weather_visuals/visuals = null
	var/atom/movable/weather_visuals/special/special_visuals = null

	var/firework_override = FALSE as num

CAPABILITIES(/datum/weather_holder)
	owns_one(nameof(special_visuals), /atom/movable/weather_visuals/special)
	owns_one(nameof(visuals), /atom/movable/weather_visuals)
	ref_one(nameof(current_weather))

/datum/weather_holder/New(datum/planet/source)
	..()
	our_planet = source
	for(var/A in allowed_weather_types)
		var/datum/weather/W = LAZYACCESS(allowed_weather_types, A)
		if(istype(W))
			rel_set(W, nameof(W.holder), src)
	rel_set(src, nameof(visuals), new /atom/movable/weather_visuals())
	rel_set(src, nameof(special_visuals), new /atom/movable/weather_visuals/special())

/datum/weather_holder/proc/apply_to_turf(turf/T) as null
	if(visuals in T.vis_contents)
		WARNING("Was asked to add weather to [T.x], [T.y], [T.z] despite already having us in it's vis contents")
		return
	vis_add(T, visuals)
	vis_add(T, special_visuals)

/datum/weather_holder/proc/remove_from_turf(turf/T) as null
	if(!(visuals in T.vis_contents))
		WARNING("Was asked to remove weather from [T.x], [T.y], [T.z] despite it not having us in it's vis contents")
		return
	vis_remove(T, visuals)
	vis_remove(T, special_visuals)

/datum/weather_holder/proc/change_weather(new_weather /*: /datum/weather|text */) as null
	var/old_light_modifier = null
	var/datum/weather/old_weather = null
	if(current_weather)
		old_light_modifier = current_weather.light_modifier // We store the old one, so we can determine if recalculating the sun is needed.
		old_weather = current_weather
	rel_set(src, nameof(current_weather), LAZYACCESS(allowed_weather_types, new_weather))
	COOLDOWN_START(src, next_weather_shift, rand(current_weather.timer_low_bound, current_weather.timer_high_bound) MINUTES)
	if(current_weather != old_weather)
		if(istype(old_weather)) // At roundstart this is null.
			old_weather.process_sounds() // Ensure that people who should hear the ending sound will hear it.
			old_weather.stop_sounds()

		current_weather.process_sounds() // Same story, make sure the starting sound is heard.
		current_weather.start_sounds()
		show_transition_message()

	update_icon_effects()
	update_temperature()
	update_wind()
	if(old_light_modifier && current_weather.light_modifier != old_light_modifier) // Updating the sun should be done sparingly.
		our_planet.update_sun()
	log_game("[our_planet.name]'s weather is now [new_weather], with a temperature of [temperature]&deg;K ([temperature - T0C]&deg;C | [temperature * 1.8 - 459.67]&deg;F).")

/// The planet's weather step (its planet calls it every 2 s).
/datum/weather_holder/proc/weather_tick() as null
	if(imminent_weather && COOLDOWN_LAPSED(src, imminent_weather_shift))
		proceed_to_imminent_weather()
	else if(!imminent_weather && COOLDOWN_LAPSED(src, next_weather_shift))
		if(!current_weather) // Roundstart (hopefully).
			initialize_weather()
		else
			advance_forecast()
	else
		current_weather.process_effects()
		current_weather.process_sounds()


// Should only have to be called once.
/datum/weather_holder/proc/initialize_weather() as null
	if(!current_weather)
		change_weather(get_next_weather())
		build_forecast()

// Used to determine what the weather will be soon, in a semi-random fashion.
// The forecast is made by calling this repeatively, from the bottom (highest index) of the forecast list.
/datum/weather_holder/proc/get_next_weather(datum/weather/W) as text
	if(!current_weather) // At roundstart, choose a suitable initial weather.
		return pickweight(roundstart_weather_chances || list())
	return pickweight(W.transition_chances || list())

/datum/weather_holder/proc/advance_forecast() as null
	var/new_weather = forecast[1]
	forecast.Cut(1, 2) // Remove what we just took out, shortening the list.
	change_weather(new_weather)
	build_forecast() // To fill the forecast to the desired length.

/datum/weather_holder/proc/queue_imminent_weather(weather_to_queue as text) as null
	if(!(weather_to_queue in allowed_weather_types))
		return
	imminent_weather = weather_to_queue
	COOLDOWN_START(src, imminent_weather_shift, 90 SECONDS)

/datum/weather_holder/proc/proceed_to_imminent_weather() as null
	var/new_weather = imminent_weather
	imminent_weather = null
	forecast.Cut() // Clear the forecast, since we're force-changing the weather.
	change_weather(new_weather)
	build_forecast() // To fill the forecast.

// Creates a list of future weather shifts, that the planet will undergo at some point in the future.
// Determining it ahead of time allows for attentive players to plan further ahead, if they can see the forecast.
/datum/weather_holder/proc/build_forecast() as null
	var/desired_length = 3
	if(forecast.len >= desired_length)
		return

	while(forecast.len < desired_length)
		if(!forecast.len) // If the forecast is empty, the current_weather is used as a base instead.
			forecast += get_next_weather(current_weather)
		else
			var/position = forecast[forecast.len] // Go to the bottom of the list.
			var/datum/weather/W = LAZYACCESS(allowed_weather_types, position) // Get the actual datum and not a string.
			var/new_weather = get_next_weather(W) // Get a suitable weather pattern to shift to from this one.
			forecast += new_weather
	log_game("[our_planet.name]'s weather forecast is now '[english_list(forecast, and_text = " then ", final_comma_text = ", ")]'.")

// Wipes the forecast and regenerates it. Used for when the weather is forcefully changed, such as with admin verbs.
/datum/weather_holder/proc/rebuild_forecast() as null
	forecast.Cut()
	build_forecast()



/datum/weather_holder/proc/update_icon_effects() as null
	visuals.icon_state = current_weather.icon_state
	visuals.icon = current_weather.icon

/datum/weather_holder/proc/update_temperature() as null
	temperature = LERP(current_weather.temp_low, current_weather.temp_high, our_planet.sun_position)
	our_planet.needs_work |= PLANET_PROCESS_TEMP

/datum/weather_holder/proc/update_wind() as null
	var/new_wind_speed = rand(current_weather.wind_low, current_weather.wind_high)
	if(!new_wind_speed)
		wind_speed = 0
		wind_dir = 0
		return
	wind_speed = new_wind_speed
	var/direction = num_or_null(pick(GLOB.alldirs))
	wind_dir = direction
	var/message = "You feel the wind blowing [wind_speed > 2 ? "strongly ": ""]towards the <b>[dir2text(wind_dir)]</b>."
	message_all_outdoor_players(span_warning(message))

/datum/weather_holder/proc/message_all_outdoor_players(message as text) as null
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS)) // Don't need to care about clientless mobs.
		if(M.z in our_planet.expected_z_levels)
			var/turf/T = get_turf(M)
			if(!T.is_outdoors())
				continue
			to_chat(M, message, type = MESSAGE_TYPE_WARNING)
			M.update_client_color() // Passively done here instead of its own loop, the only issue is that if you enter an outdoor area to an indoor turf you won't get a blend update till your first message.

/datum/weather_holder/proc/get_weather_datum(desired_type as text) as /datum/weather
	return LAZYACCESS(allowed_weather_types, desired_type)

/datum/weather_holder/proc/show_transition_message() as null
	if(!length(current_weather.transition_messages))
		return

	var/message = DEFAULTPICK(current_weather.transition_messages, null) // So everyone gets the same message.
	message_all_outdoor_players(message)

/datum/weather
	var/name = "weather base" as text
	var/icon = 'icons/effects/weather.dmi' // I am making custom weather and I am not touching upstream.
	var/icon_state = null as text|null // Icon to apply to turf undergoing weather.
	var/temp_high = T20C as num // Temperature to apply when at noon.
	var/temp_low = T0C as num // Temperature to apply when at midnight.
	var/wind_high = 0 as num // Upper bound for mob slowdown when walking against the wind, and speedup when walking with it. Randomized between this and wind_low.
	var/wind_low = 0 as num // Lower bound for above.
	var/light_modifier = 1.0 as num // Lower numbers means more darkness.
	var/light_color = null as text|null // If set, changes how the day/night light looks.
	var/flight_failure_modifier = 0 as num // Some types of weather make flying harder, and therefore make crashes more likely. (This is not implemented)
	var/list/transition_chances /* Assoc list of weather identifiers and the odds to shift to a specific type of weather. Can contain its own identifier to prolong it. */ //: list(text = num)
	var/datum/weather_holder/holder = null // Reference to the datum that manages the planet's weather.
	var/timer_low_bound = 5 as num			// How long this weather must run before it tries to change, in minutes
	var/timer_high_bound = 10 as num		// How long this weather can run before it tries to change, in minutes
	var/sky_visible = FALSE as num			// If the sky can be clearly seen while this is occuring, used for flavor text when looking up.

	var/effect_message = null as text|null		// Should be a string, this is what is shown to a mob caught in the weather
	COOLDOWN_DECLARE(message_cooldown)			// Keeps track of when the weather last tells EVERY player it's hitting them
	var/message_delay = 10 SECONDS as num	// Delay in between weather hit messages
	var/show_message = FALSE as num		// Is set to TRUE and plays the messsage every [message_delay]

	var/list/transition_messages /* List of messages shown to all outdoor mobs when this weather is transitioned to, for flavor. Not shown if already this weather. */ //: list(text)
	var/imminent_transition_message = null as text|null
	var/observed_message = null as text|null // What is shown to a player 'examining' the weather.

	// Looping sound datums for weather sounds, both inside and outside.
	var/datum/looping_sound/outdoor_sounds = null
	var/datum/looping_sound/indoor_sounds = null
	var/outdoor_sounds_type = null //: path|null
	var/indoor_sounds_type = null //: path|null
	var/effect_flags = NONE as num

	VAR_PROTECTED/color_grading = null /* Color blending for weather to feel hotter, colder, or stranger */ //: list(num)|text|null

CAPABILITIES(/datum/weather)
	owns_one(nameof(indoor_sounds), /datum/looping_sound)
	owns_one(nameof(outdoor_sounds), /datum/looping_sound)
	ref_one(nameof(holder))

/datum/weather/New()
	if(outdoor_sounds_type)
		rel_set(src, nameof(outdoor_sounds), new outdoor_sounds_type(list(), FALSE, TRUE))
	if(indoor_sounds_type)
		rel_set(src, nameof(indoor_sounds), new indoor_sounds_type(list(), FALSE, TRUE))

/datum/weather/proc/process_effects() as null
	show_message = FALSE	// Need to reset the show_message var, just in case
	if(effect_message)	// Only bother with the code below if we actually need to display something
		if(COOLDOWN_FINISHED(src, message_cooldown))
			COOLDOWN_START(src, message_cooldown, message_delay)// Reset the timer
			show_message = TRUE			// Tell the rest of the process that we need to make a message
	if(effect_flags & HAS_PLANET_EFFECT)
		if(effect_flags & EFFECT_ALL_MOBS)
			for(var/mob/M as anything in REGISTRY_MEMBERS(REGISTRY_MOBS))
				if(M.is_incorporeal() && !(effect_flags & EFFECT_ALWAYS_HITS))
					continue
				planet_effect(M)
		if(effect_flags & EFFECT_ONLY_LIVING)
			for(var/mob/living/L as anything in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
				if(L.is_incorporeal() && !(effect_flags & EFFECT_ALWAYS_HITS))
					continue
				planet_effect(L)
		if(effect_flags & EFFECT_ONLY_HUMANS)
			for(var/mob/living/carbon/H as anything in REGISTRY_MEMBERS(REGISTRY_HUMANS))
				if(H.is_incorporeal() && !(effect_flags & EFFECT_ALWAYS_HITS))
					continue
				planet_effect(H)
		if(effect_flags & EFFECT_ONLY_ROBOTS)
			for(var/mob/living/silicon/R as anything in REGISTRY_MEMBERS(REGISTRY_SILICONS))
				if(R.is_incorporeal() && !(effect_flags & EFFECT_ALWAYS_HITS))
					continue
				planet_effect(R)

/datum/weather/proc/planet_effect(mob/living/L) as null
	return

/datum/weather/proc/process_sounds() as null
	if(!outdoor_sounds && !indoor_sounds) // No point bothering if we have no sounds.
		return

	for(var/z_level in 1 to world.maxz)
		for(var/mob/M as anything in slot_datums(GLOB.players_by_zlevel[z_level]))

			// Check if the mob left the z-levels we control. If so, make the sounds stop for them.
			if(!(z_level in holder.our_planet.expected_z_levels))
				hear_indoor_sounds(M, FALSE)
				hear_outdoor_sounds(M, FALSE)
				continue

			// Otherwise they should hear some sounds, depending on if they're inside or not.
			var/turf/T = get_turf(M)
			if(istype(T))
				if(T.is_outdoors()) // Mob is currently outdoors.
					hear_outdoor_sounds(M, TRUE)
					hear_indoor_sounds(M, FALSE)

				else // Mob is currently indoors.
					hear_outdoor_sounds(M, FALSE)
					hear_indoor_sounds(M, TRUE)

			else
				hear_indoor_sounds(M, FALSE)
				hear_outdoor_sounds(M, FALSE)

/datum/weather/proc/start_sounds() as null
	if(outdoor_sounds)
		outdoor_sounds.start()
	if(indoor_sounds)
		indoor_sounds.start()

/datum/weather/proc/stop_sounds() as null
	if(outdoor_sounds)
		outdoor_sounds.stop()
	if(indoor_sounds)
		indoor_sounds.stop()

	// Stop everything just in case.
	for(var/z_level in 1 to world.maxz)
		for(var/a in slot_datums(GLOB.players_by_zlevel[z_level]))
			hear_indoor_sounds(a, FALSE)
			hear_outdoor_sounds(a, FALSE)

// Adds or removes someone from the outdoor list.
/datum/weather/proc/hear_outdoor_sounds(mob/M, adding as num) as null
	if(!outdoor_sounds)
		return
	if(adding)
		outdoor_sounds.add_output(M)
		return
	outdoor_sounds.remove_output(M)

// Ditto, for indoors.
/datum/weather/proc/hear_indoor_sounds(mob/M, adding as num) as null
	if(!indoor_sounds)
		return
	if(adding)
		indoor_sounds.add_output(M)
		return
	indoor_sounds.remove_output(M)

/// TRUE when the mob is on this weather's planet and standing outdoors.
/datum/weather/proc/exposed_to_sky(mob/living/L) as num
	if(!(L.z in holder.our_planet.expected_z_levels))
		return FALSE
	var/turf/T = get_turf(L)
	return T.is_outdoors()

/// The open umbrella in either hand, or null.
/datum/weather/proc/open_umbrella_of(mob/living/L) as /obj/item/melee/umbrella
	var/obj/item/melee/umbrella/U = L.get_active_hand()
	if(!istype(U) || !U.open)
		U = L.get_inactive_hand()
	if(istype(U) && U.open)
		return U
	return null

/// Rain: wets whoever stands in it outdoors, unless an open umbrella is held.
/datum/weather/proc/rain_effect(mob/living/L, wetness as num, umbrella_message as text) as null
	if(!exposed_to_sky(L))
		return
	if(open_umbrella_of(L))
		if(show_message)
			to_chat(L, span_notice(umbrella_message))
		return
	L.water_act(wetness)
	if(show_message)
		to_chat(L, effect_message)

/// Hail: bruises a random body part outdoors unless an umbrella or a hard hat stops it.
/datum/weather/proc/hail_effect(mob/living/carbon/H) as null
	if(!exposed_to_sky(H))
		return
	if(open_umbrella_of(H))
		if(show_message)
			to_chat(H, span_notice("Hail patters onto your umbrella."))
		return

	var/target_zone = pick(BP_ALL)
	var/amount_blocked = H.armor_against(INJURY_BLUNT, target_zone)
	if(amount_blocked >= 30)
		return // Hardhats are 30; voidsuits 40, riot 80. Clothes are all less than 30.

	H.injure(INJURY_BLUNT, rand(1, 3), target_zone, flags = INJURE_ARMORED)
	if(show_message)
		to_chat(H, effect_message)

/// A downpour knocks an open umbrella out of the hands of whoever holds it.
/datum/weather/proc/knock_umbrella_away(mob/living/L) as null
	if(!ishuman(L) || !open_umbrella_of(L))
		return
	if(show_message)
		to_chat(L, span_notice("The rain pushes the umbrella off your hands!"))
	var/mob/living/carbon/human/H = L
	H.drop_both_hands()

/datum/weather/proc/downpour_effect(mob/living/L) as null
	if(!exposed_to_sky(L))
		return
	knock_umbrella_away(L)
	L.water_act(2)
	L.status_at_least(STAT_WEAKENED, 3)
	if(show_message)
		to_chat(L, effect_message)

/datum/weather/proc/downpourfatal_effect(mob/living/L) as null
	if(!exposed_to_sky(L))
		return
	knock_umbrella_away(L)
	var/target_zone = pick(BP_ALL)
	if(L.armor_against(INJURY_BLUNT, target_zone) >= 30)
		return
	L.injure(INJURY_BLUNT, rand(10, 30), target_zone, flags = INJURE_ARMORED) //Ow
	L.status_at_least(STAT_WEAKENED, 3)
	if(show_message)
		to_chat(L, effect_message)

/// Gets a hex color value for blending with a player's client.color.
/datum/weather/proc/get_color_tint() /*returns: text|list(num)*/
	return color_grading

// All this does is hold the weather icon.
/atom/movable/weather_visuals
	icon = 'icons/effects/weather.dmi'
	mouse_opacity = 0
	plane = PLANE_PLANETLIGHTING

// new(loc, icon, state): written before anything can read the atom, so building one inside a draw does not publish.
CAPABILITIES(/atom/movable/weather_visuals)
	param(nameof(icon), pos = 1)
	param(nameof(icon_state), pos = 2)

// This is for special effects for specific types of weather, such as lightning flashes in a storm.
// It's a seperate object to allow the use of flick().
/atom/movable/weather_visuals/special
	plane = PLANE_LIGHTING_ABOVE

// current_weather is one of allowed_weather_types, not a separate child.

/obj/item/integrated_circuit/output
	category_text = "Output"

/obj/item/integrated_circuit/output/screen
	name = "small screen"
	desc = "This small screen can display a single piece of data, when the machine is examined closely."
	extended_desc = "This will show the data loaded into it when the machine is examined."
	icon_state = "screen"
	inputs = list("displayed data" = IC_PINTYPE_ANY)
	outputs = list()
	activators = list("load data" = IC_PINTYPE_PULSE_IN)
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH
	power_draw_per_use = 10
	cooldown_per_use = 0 // Can be updated frequently.
	var/stuff_to_display = null //: json|path|/datum|/icon|/file|null

/obj/item/integrated_circuit/output/screen/disconnect_all()
	..()
	stuff_to_display = null

/obj/item/integrated_circuit/output/screen/any_examine(mob/user)
	return "There is a little screen labeled '[name]', which displays [!isnull(stuff_to_display) ? "'[stuff_to_display]'" : "nothing"]."

/obj/item/integrated_circuit/output/screen/do_work()
	var/datum/integrated_io/I = inputs[1]
	if(ic_is_ref(I.data))
		var/datum/d = I.data_as_type(/datum)
		if(d)
			stuff_to_display = "[d]"
	else
		stuff_to_display = I.data

/obj/item/integrated_circuit/output/screen/medium
	name = "medium screen"
	desc = "This screen allows for people holding the device to see a piece of data."
	extended_desc = "This will display a message to the user holding the assembly when activated."
	icon_state = "screen_medium"
	power_draw_per_use = 20

/obj/item/integrated_circuit/output/screen/medium/do_work()
	..()
	var/list/nearby_things /*: list(/atom) */ = exterior_range(0, get_turf(src))
	for(var/mob/M in nearby_things)
		var/obj/O = assembly() ? assembly() : src
		to_chat(M, span_notice("[icon2html(O,M.client)] [stuff_to_display]"))

/obj/item/integrated_circuit/output/screen/large
	name = "large screen"
	desc = "This screen allows for people able to see the device to see a piece of data."
	extended_desc = "This will display a message to everyone who can see the assembly when activated."
	icon_state = "screen_large"
	power_draw_per_use = 40
	cooldown_per_use = 1 SECOND // Because everyone will get the output instead of just the user/examiner.

/obj/item/integrated_circuit/output/screen/large/do_work()
	..()
	var/obj/O = assembly() ? assembly() : src
	O.visible_message(span_notice("[icon2html(O,exterior_viewers(O))] [stuff_to_display]"))

/obj/item/integrated_circuit/output/light
	name = "light"
	desc = "This light can turn on and off on command."
	icon_state = "light"
	complexity = 4
	inputs = list()
	outputs = list()
	activators = list("toggle light" = IC_PINTYPE_PULSE_IN)
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH
	var/light_toggled = 0 as num
	var/light_brightness = 3 as num
	var/light_rgb = "#FFFFFF" as text //: text
	power_draw_idle = 0 // Adjusted based on brightness.


/obj/item/integrated_circuit/output/light/do_work()
	light_toggled = !light_toggled
	update_lighting()

/obj/item/integrated_circuit/output/light/proc/update_lighting() as null
	if(assembly())
		var/atom/light_source = assembly()
		if(istype(assembly(),/obj/item/electronic_assembly/clothing))
			light_source = assembly().loc
		if(light_toggled)
			set_glow(light_source, GLOW(light_brightness, light_brightness, light_rgb))
		else
			set_glow(light_source, GLOW(0, null, null))
	set_power_draw_idle(light_toggled ? light_brightness * light_brightness : 0) // Should be the same draw as regular lights.

/obj/item/integrated_circuit/output/light/power_fail() // Turns off the flashlight if there's no power left.
	light_toggled = FALSE
	update_lighting()

/obj/item/integrated_circuit/output/light/advanced
	name = "advanced light"
	desc = "This light can turn on and off on command, in any color, and in various brightness levels."
	extended_desc = "The brightness is limited to values between 1 and 6."
	icon_state = "light_adv"
	complexity = 8
	inputs = list(
		"color" = IC_PINTYPE_COLOR,
		"brightness" = IC_PINTYPE_NUMBER
	)
	outputs = list()
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH

/obj/item/integrated_circuit/output/light/advanced/update_lighting()
	var/new_color = get_pin_data(IC_INPUT, 1)
	var/brightness = get_pin_data(IC_INPUT, 2)

	if(new_color && isnum(brightness))
		brightness = CLAMP(brightness, 0, 6)
		light_rgb = text_or_null(new_color)
		light_brightness = num_or_null(brightness)

	..()

/obj/item/integrated_circuit/output/light/advanced/on_data_written()
	update_lighting()

/obj/item/integrated_circuit/output/text_to_speech
	name = "text-to-speech circuit"
	desc = "A miniature speaker is attached to this component. It is able to transpose any valid text to speech."
	extended_desc = "This will emit an audible message to anyone who can hear the assembly."
	icon_state = "speaker"
	complexity = 5
	cooldown_per_use = 4 SECONDS
	inputs = list("text" = IC_PINTYPE_STRING)
	outputs = list()
	activators = list("to speech" = IC_PINTYPE_PULSE_IN)
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH
	power_draw_per_use = 60

/obj/item/integrated_circuit/output/text_to_speech/do_work()
	text = get_pin_data(IC_INPUT, 1)
	if(!isnull(text))
		var/obj/O = assembly() ? assembly() : src
		audible_message("[icon2html(O,exterior_hearers(src))] \The [O.name] states, \"[text]\"", runemessage = text)

/obj/item/integrated_circuit/output/text_to_speech/advanced
	name = "advanced text-to-speech circuit"
	desc = "A miniature speaker is attached to this component. It is able to transpose any valid text to speech, matching a scanned target's voice."
	complexity = 15
	cooldown_per_use = 6 SECONDS
	inputs = list("text" = IC_PINTYPE_STRING, "mimic target" = IC_PINTYPE_REF)
	power_draw_per_use = 100

	spawn_flags = IC_SPAWN_RESEARCH

	var/mob/living/voice/my_voice

CAPABILITIES(/obj/item/integrated_circuit/output/text_to_speech/advanced)
	owns_one(nameof(my_voice), starts = /mob/living/voice, starts_set = list("name" = "TTS Circuit"))

/// A text-to-speech circuit's voice is not a mob of the world: no mob registry.
/mob/living/voice/skips_registry(registry_id as text)
	return istype(loc, /obj/item/integrated_circuit) || ..()

/obj/item/integrated_circuit/output/text_to_speech/advanced/do_work()
	text = get_pin_data(IC_INPUT, 1)
	var/mob/living/target_mob = get_pin_data(IC_INPUT, 2)
	my_voice.transfer_identity(target_mob)
	if(!isnull(text) && !isnull(my_voice) && !isnull(my_voice.name))
		my_voice.forceMove(get_turf(src))
		my_voice.say("[text]")
		my_voice.forceMove(src)

/obj/item/integrated_circuit/output/sound
	name = "speaker circuit"
	desc = "A miniature speaker is attached to this component."
	icon_state = "speaker"
	complexity = 5
	cooldown_per_use = 4 SECONDS
	inputs = list(
		"sound ID" = IC_PINTYPE_STRING,
		"volume" = IC_PINTYPE_NUMBER,
		"frequency" = IC_PINTYPE_BOOLEAN
	)
	outputs = list()
	activators = list("play sound" = IC_PINTYPE_PULSE_IN)
	power_draw_per_use = 20
	var/list/sounds //: list(text = text)

CAPABILITIES(/obj/item/integrated_circuit/output/sound)
	per_type(nameof(extended_desc), PROC_REF(build_extended_desc))

/// Its description lists the sounds this circuit plays (per_type(): one text per type).
/obj/item/integrated_circuit/output/sound/proc/build_extended_desc() as text
	return "The first input pin determines which sound is used. The choices are; [jointext(sounds || list(), ", ")]. The second pin determines the volume of sound that is played, and the third determines if the frequency of the sound will vary with each activation."

/obj/item/integrated_circuit/output/sound/do_work()
	var/ID = get_pin_data(IC_INPUT, 1)
	var/vol = get_pin_data(IC_INPUT, 2)
	var/freq = get_pin_data(IC_INPUT, 3)
	if(!isnull(ID) && !isnull(vol))
		var/selected_sound = LAZYACCESS(sounds, ID)
		if(!selected_sound)
			return
		vol = between(0, vol, 100)
		playsound(src, selected_sound, vol, freq, -1)

/obj/item/integrated_circuit/output/sound/beeper
	name = "beeper circuit"
	desc = "A miniature speaker is attached to this component.  This is often used in the construction of motherboards, which use \
	the speaker to tell the user if something goes very wrong when booting up.  It can also do other similar synthetic sounds such \
	as buzzing, pinging, chiming, and more."
	sounds = list(
		"beep"			= SFX_MACHINES_TWOBEEP,
		"chime"			= SFX_MACHINES_CHIME,
		"buzz sigh"		= SFX_MACHINES_BUZZ_SIGH,
		"buzz twice"	= SFX_MACHINES_BUZZ_TWO,
		"ping"			= SFX_MACHINES_PING,
		"synth yes"		= SFX_MACHINES_SYNTH_YES,
		"synth no"		= SFX_MACHINES_SYNTH_NO,
		"warning buzz"	= SFX_MACHINES_WARNING_BUZZER
		)
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH

/obj/item/integrated_circuit/output/sound/beepsky
	name = "securitron sound circuit"
	desc = "A miniature speaker is attached to this component.  Considered by some to be the essential component for a securitron."
	sounds = list(
		"creep"			= SFX_VOICE_BCREEP,
		"criminal"		= SFX_VOICE_BCRIMINAL,
		"freeze"		= SFX_VOICE_BFREEZE,
		"god"			= SFX_VOICE_BGOD,
		"i am the law"	= SFX_VOICE_BIAMTHELAW,
		"insult"		= SFX_VOICE_BINSULT,
		"radio"			= SFX_VOICE_BRADIO,
		"secure day"	= SFX_VOICE_BSECUREDAY,
		)
	spawn_flags = IC_SPAWN_RESEARCH

/obj/item/integrated_circuit/output/sound/medbot
	name = "medbot sound circuit"
	desc = "A miniature speaker is attached to this component, used to annoy patients while they get pricked by a medbot."
	sounds = list(
		"surgeon"		= SFX_VOICE_MEDBOT_MSURGEON,
		"radar"			= SFX_VOICE_MEDBOT_MRADAR,
		"feel better"	= SFX_VOICE_MEDBOT_MFEELBETTER,
		"patched up"	= SFX_VOICE_MEDBOT_MPATCHEDUP,
		"injured"		= SFX_VOICE_MEDBOT_MINJURED,
		"insult"		= SFX_VOICE_MEDBOT_MINSULT,
		"coming"		= SFX_VOICE_MEDBOT_MCOMING,
		"help"			= SFX_VOICE_MEDBOT_MHELP,
		"live"			= SFX_VOICE_MEDBOT_MLIVE,
		"lost"			= SFX_VOICE_MEDBOT_MLOST,
		"flies"			= SFX_VOICE_MEDBOT_MFLIES,
		"catch"			= SFX_VOICE_MEDBOT_MCATCH,
		"delicious"		= SFX_VOICE_MEDBOT_MDELICIOUS,
		"apple"			= SFX_VOICE_MEDBOT_MAPPLE,
		"no"			= SFX_VOICE_MEDBOT_MNO,
		)
	spawn_flags = IC_SPAWN_RESEARCH

// Temporarily removing video camera circuit due to excessive server load it can cause.
// And being badly implemented at present. (We have handheld camera's anyway)

/obj/item/integrated_circuit/output/led
	name = "light-emitting diode"
	desc = "This a LED that is lit whenever there is TRUE-equivalent data on its input."
	extended_desc = "TRUE-equivalent values are: Non-empty strings, non-zero numbers, and valid refs."
	complexity = 0.1
	icon_state = "led"
	inputs = list("lit" = IC_PINTYPE_BOOLEAN)
	outputs = list()
	activators = list()
	power_draw_idle = 0 // Raises to 1 when lit.
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH
	var/led_color as text|null

/obj/item/integrated_circuit/output/led/on_data_written()
	set_power_draw_idle(get_pin_data(IC_INPUT, 1) ? 1 : 0)

/obj/item/integrated_circuit/output/led/power_fail()
	set_pin_data(IC_INPUT, 1, FALSE)

/obj/item/integrated_circuit/output/led/any_examine(mob/user)
	var/list/text_output = list()
	var/initial_name = initial(name)

	// Doing all this work just to have a color-blind friendly output.
	text_output += "There is "
	if(name == initial_name)
		text_output += "\an [name]"
	else
		text_output += "\an ["\improper[initial_name]"] labeled '[name]'"
	text_output += " which is currently [get_pin_data(IC_INPUT, 1) ? "lit <font color=[led_color]>¤</font>" : "unlit."]"
	return jointext(text_output,null)

/obj/item/integrated_circuit/output/led/red
	name = "red LED"
	led_color = COLOR_RED

/obj/item/integrated_circuit/output/led/orange
	name = "orange LED"
	led_color = COLOR_ORANGE

/obj/item/integrated_circuit/output/led/yellow
	name = "yellow LED"
	led_color = COLOR_YELLOW

/obj/item/integrated_circuit/output/led/green
	name = "green LED"
	led_color = COLOR_GREEN

/obj/item/integrated_circuit/output/led/blue
	name = "blue LED"
	led_color = COLOR_BLUE

/obj/item/integrated_circuit/output/led/purple
	name = "purple LED"
	led_color = COLOR_PURPLE

/obj/item/integrated_circuit/output/led/cyan
	name = "cyan LED"
	led_color = COLOR_CYAN

/obj/item/integrated_circuit/output/led/white
	name = "white LED"
	led_color = COLOR_WHITE

/obj/item/integrated_circuit/output/led/pink
	name = "pink LED"
	led_color = COLOR_PINK

/obj/item/integrated_circuit/output/holographic_projector
	name = "holographic projector"
	desc = "This projects a holographic copy of an object."
	extended_desc = "If the assembly moves, the hologram will also move.<br>\
	Position coordinates are relative to the assembly, and are capped between -7 and 7.<br>\
	The assembly must be able to see the object to make a holographic copy of it.<br>\
	Scaling is capped between -2 and 2.<br>\
	The rotation pin uses degrees.<br>\
	Imitated object cannot be changed while projecting. Position, \
	scale, and rotation can be updated without restarting by pulsing the update hologram pin."
	complexity = 40
	icon_state = "holo_projector"
	inputs = list(
		"project hologram" = IC_PINTYPE_BOOLEAN,
		"object to copy" = IC_PINTYPE_REF,
		"hologram color" = IC_PINTYPE_COLOR,
		"hologram X pos" = IC_PINTYPE_NUMBER,
		"hologram Y pos" = IC_PINTYPE_NUMBER,
		"hologram scale" = IC_PINTYPE_NUMBER,
		"hologram rotation" = IC_PINTYPE_NUMBER
		)
	inputs_default = list(
		"3" = "#7DB4E1",
		"4" = 0,
		"5" = 0,
		"6" = 1,
		"7" = 0
		)
	outputs = list()
	activators = list(
		"update hologram" = IC_PINTYPE_PULSE_IN,
		"on drawn hologram" = IC_PINTYPE_PULSE_OUT
		)
	power_draw_idle = 0 // Raises to 500 when active, like a regular holopad.
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH
	var/obj/effect/overlay/holographic/hologram = null // Reference to the hologram effect, and also used to see if component is active.
	/// The colour pin when the hologram was made (its picture lands later and is toned to it).
	var/hologram_color //: text
//	var/datum/beam/holo_beam = null // A visual effect, to make it easy to know where a hologram is coming from.
	// It is commented out due to picking up the assembly killing the beam.

CAPABILITIES(/obj/item/integrated_circuit/output/holographic_projector)
	owns_one(nameof(recursive_move), /datum/recursive_move, starts = /datum/recursive_move) // it hears its holders move
	on_notice(/datum/notice/movable_attempted_move, then(PROC_REF(on_moved)))
	owns_one(nameof(hologram), /obj/effect/overlay/holographic)

// its hologram goes with it.

/obj/item/integrated_circuit/output/holographic_projector/do_work()
	var/toggled = get_pin_data(IC_INPUT, 1)

	if(hologram) // Currently active.
		if(!toggled) // Being turned off.
			destroy_hologram()

		else // Updating position/dir/etc.
			update_hologram()

	else // Currently not active.
		if(toggled) // We're gonna turn on.
			create_hologram()

	activate_pin(2)

// Updates some changable aspects of the hologram like the size or position.
/obj/item/integrated_circuit/output/holographic_projector/proc/update_hologram() as num
	if(!hologram)
		return FALSE

	var/holo_scale = get_pin_data(IC_INPUT, 6)
	var/holo_rotation = get_pin_data(IC_INPUT, 7)

	if(!isnum(holo_scale) || !isnum(holo_rotation) )
		return FALSE // Invalid.

	hologram.adjust_scale(between(-2, holo_scale, 2) )
	hologram.adjust_rotation(holo_rotation)
	update_hologram_position()

	return TRUE

// This is a seperate function because other things besides do_work() might warrant updating position, like movement, without bothering with other parts.
/obj/item/integrated_circuit/output/holographic_projector/proc/update_hologram_position() as num
	var/holo_x = get_pin_data(IC_INPUT, 4)
	var/holo_y = get_pin_data(IC_INPUT, 5)
	if(!isnum(holo_x) || !isnum(holo_y) )
		return FALSE

	holo_x = between(-7, holo_x, 7)
	holo_y = between(-7, holo_y, 7)

	var/turf/T = get_turf(src)
	if(T)
		// Absolute coordinates.
		var/holo_abs_x = T.x + holo_x
		var/holo_abs_y = T.y + holo_y
		var/turf/W = locate(holo_abs_x, holo_abs_y, T.z)
		if(W) // Make sure we're not out of bounds.
			hologram.forceMove(W)
		return TRUE
	return FALSE

/obj/item/integrated_circuit/output/holographic_projector/proc/create_hologram() as num
	var/atom/movable/AM = get_pin_data_as_type(IC_INPUT, 2, /atom/movable)
	var/holo_color = text_or_null(get_pin_data(IC_INPUT, 3))

	if(istype(AM) && assembly())
		if(AM in exterior_seen(get_turf(src))) // It must be able to 'see' the object it will copy.
			rel_set(src, nameof(hologram), new /obj/effect/overlay/holographic(src))
			// The copied object's animated picture comes from the shared portrait cache (drawn off the tick): the hologram is blank until it
			// lands (hologram_picture_landed), then shows it.
			hologram_color = holo_color
			var/datum/portrait/P = portrait_request(AM, AM.dir, src, PROC_REF(hologram_picture_landed), animated = TRUE)
			if(P)
				hologram_picture_landed(P)
			hologram.name = "[AM.name] (Hologram)"
			update_hologram()

	//		holo_beam = assembly.Beam(hologram, icon_state = "holo_beam", time = INFINITY, maxdistance = world.view)
			set_power_draw_idle(500)
			return TRUE
	return FALSE

/// The copied object's picture landed: the hologram shows it (as getHologramIcon of its flat picture, toned to the colour pin).
/obj/item/integrated_circuit/output/holographic_projector/proc/hologram_picture_landed(datum/portrait/P) as null
	if(!hologram || !P?.picture)
		return
	var/icon/holo_icon = getHologramIcon(icon(P.picture), no_color = TRUE) // a copy: the cached picture is shared
	if(hologram_color) // The color pin should ensure that it is a valid hex.
		holo_icon.ColorTone(hologram_color)
	hologram.icon = holo_icon

/obj/item/integrated_circuit/output/holographic_projector/proc/destroy_hologram() as null
	rel_clear(src, nameof(hologram))


	set_power_draw_idle(0)

/obj/item/integrated_circuit/output/holographic_projector/on_data_written()
	if(hologram)
		update_hologram()

/obj/item/integrated_circuit/output/holographic_projector/proc/on_moved(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(hologram)
		update_hologram_position()

/obj/item/integrated_circuit/output/holographic_projector/power_fail()
	if(hologram)
		destroy_hologram()
		set_pin_data(IC_INPUT, 1, FALSE)

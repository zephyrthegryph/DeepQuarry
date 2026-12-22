// Stolen en masse from N3X15 of /vg/station with much gratitude.

// 5 seconds
#define TRACKS_CRUSTIFY_TIME   50

/datum/fluidtrack
	var/direction=0 as num
	var/basecolor="#A10808" as text
	var/wet=0 as num


/datum/fluidtrack/New(_direction as num,_color as text,_wet as num)
	src.direction=_direction
	set_basecolor(_color)
	src.wet=_wet

/obj/effect/decal/cleanable/blood/tracks/reveal_blood()
	if(!get_fluorescent(src))
		if(stack && length(stack))
			for(var/datum/fluidtrack/track in stack)
				track.set_basecolor(COLOR_LUMINOL)
		..()

// Footprints, tire trails...
/obj/effect/decal/cleanable/blood/tracks
	amount = 0
	random_icon_states = null
	var/dirs=0 as num
	icon = 'icons/effects/fluidtracks.dmi'
	icon_state = ""
	var/coming_state="blood1" as text
	var/going_state="blood2" as text
	persistent = TRUE
	generic_filth = FALSE

	// List of laid tracks and their colors.
	var/list/datum/fluidtrack/stack

	/**
	* Add tracks to an existing trail.
	*
	* @param DNA bloodDNA to add to collection.
	* @param comingdir Direction tracks come from, or 0.
	* @param goingdir Direction tracks are going to (or 0).
	* @param bloodcolor Color of the blood when wet.
	*/

CAPABILITIES(/obj/effect/decal/cleanable/blood/tracks)
	owns_many(nameof(stack), /datum/fluidtrack)
/// The laid track for one direction bit, found by what it records: positions in the stack shift whenever one is replaced.
/obj/effect/decal/cleanable/blood/tracks/proc/track_going(direction_bit as num) as /datum/fluidtrack
	for(var/datum/fluidtrack/track as anything in stack)
		if(track.direction == direction_bit)
			return track

/obj/effect/decal/cleanable/blood/tracks/proc/AddTracks(list/DNA, comingdir as num, goingdir /*: num */, bloodcolor /*: text */="#A10808") as null
	// Shift our goingdir 4 spaces to the left so it's in the GOING bitblock.
	var/realgoing=goingdir<<4

	// Current bit
	var/b=0

	// When tracks will start to dry out
	var/t=world.time + TRACKS_CRUSTIFY_TIME

	var/datum/fluidtrack/track

	// Process 4 bits
	for(var/bi=0;bi<4;bi++)
		b=1<<bi
		// COMING BIT
		// If setting
		if(comingdir&b)
			// If not wet or not set
			if(dirs&b)
				track=track_going(b)
				if(track?.wet==t && track.basecolor==bloodcolor)
					continue
				// Remove existing stack entry
				if(track)
					rel_remove(src, nameof(stack), track)
			track=new /datum/fluidtrack(b,bloodcolor,t)
			rel_add(src, nameof(stack), track)

		// GOING BIT (shift up 4)
		b=b<<4
		if(realgoing&b)
			// If not wet or not set
			if(dirs&b)
				track=track_going(b)
				if(track?.wet==t && track.basecolor==bloodcolor)
					continue
				// Remove existing stack entry
				if(track)
					rel_remove(src, nameof(stack), track)
			track=new /datum/fluidtrack(b,bloodcolor,t)
			rel_add(src, nameof(stack), track)

	dirs |= comingdir|realgoing
	init_forensic_data().merge_blooddna(null,DNA)

/// Drawn in the tracks' own colours.
/obj/effect/decal/cleanable/blood/tracks/wet_color()
	return "#FFFFFF"

/// Each track on the stack is a footprint pointing the way it came or went, in the colour it was laid in.
/obj/effect/decal/cleanable/blood/tracks/cleanable_look(datum/look/look)
	look.set_color(shown_color())
	dried_look(look)
	for(var/datum/fluidtrack/track in stack)
		look.watch(track)
		var/state = coming_state
		var/truedir = track.direction
		if(truedir&240) // Check if we're in the GOING block
			state = going_state
			truedir = truedir>>4
		look.overlay(look_overlay_image(icon, state, dir = num2dir(truedir), color = track.basecolor))
	janitor_hud(look)

/obj/effect/decal/cleanable/blood/tracks/footprints
	name = "wet footprints"
	dryname = "dried footprints"
	desc = "They look like still wet tracks left by footwear."
	drydesc = "They look like dried tracks left by footwear."
	coming_state = "human1"
	going_state  = "human2"
	amount = 0

/obj/effect/decal/cleanable/blood/tracks/snake
	name = "wet tracks"
	dryname = "dried tracks"
	desc = "They look like still wet tracks left by a giant snake."
	drydesc = "They look like dried tracks left by a giant snake."
	coming_state = "snake1"
	going_state  = "snake2"
	random_icon_states = null
	amount = 0

/obj/effect/decal/cleanable/blood/tracks/paw
	name = "wet tracks"
	dryname = "dried tracks"
	desc = "They look like still wet tracks left by a mammal."
	drydesc = "They look like dried tracks left by a mammal."
	coming_state = "paw1"
	going_state  = "paw2"
	random_icon_states = null
	amount = 0

/obj/effect/decal/cleanable/blood/tracks/claw
	name = "wet tracks"
	dryname = "dried tracks"
	desc = "They look like still wet tracks left by a reptile."
	drydesc = "They look like dried tracks left by a reptile."
	coming_state = "claw1"
	going_state  = "claw2"
	random_icon_states = null
	amount = 0

/obj/effect/decal/cleanable/blood/tracks/wheels
	name = "wet tracks"
	dryname = "dried tracks"
	desc = "They look like still wet tracks left by wheels."
	drydesc = "They look like dried tracks left by wheels."
	coming_state = "wheels"
	going_state  = ""
	gender = PLURAL
	random_icon_states = null
	amount = 0

//Used for the otieshelter and drgnplateu
/obj/effect/decal/cleanable/blood/tracks/suspicious
	color = "red"
	desc = "Your instincts say you shouldn't be following these."
	icon = 'icons/effects/blood.dmi'
	icon_state = "tracks"

#undef TRACKS_CRUSTIFY_TIME



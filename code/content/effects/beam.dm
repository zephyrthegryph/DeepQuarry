//Beam Datum and effect
/datum/beam
	var/atom/origin
	var/atom/target
	var/list/elements //: list(/obj/effect)
	var/icon/base_icon = null
	var/icon //: /icon|null
	var/icon_state = "" as text //icon state of the main segments of the beam
	var/beam_color = null /* Color of the beam segments */ //: text|null
	var/max_distance = 0 as num
	COOLDOWN_DECLARE(endtime)
	var/sleep_time = 0.3 SECONDS as num
	var/finished = 0 as num
	/// The handle (handle_of()) of the turf each end stood on at the last draw: a beam redraws when an end moves.
	var/target_oldloc = null //: num|text
	var/origin_oldloc = null //: num|text
	var/static_beam = 0 as num
	var/beam_type = /obj/effect/ebeam /* must be subtype */ //: path|null

CAPABILITIES(/datum/beam)
	ref_one(nameof(origin))
	ref_one(nameof(target))
	owns_many(nameof(elements))


/datum/beam/New(beam_origin /*: /datum */,beam_target /*: /datum */,beam_icon /*: /icon */='icons/effects/beam.dmi',beam_icon_state="b_beam" as text,time=5 SECONDS as num,maxdistance=10 as num,btype /*: path */ = /obj/effect/ebeam,beam_sleep_time=0.3 SECONDS as num,new_beam_color = null as text)
	..()
	lifecycle_decls_init(src) // starts the declaration (a non-atom has no materialize)
	COOLDOWN_START(src, endtime, time)
	rel_set(src, nameof(origin), beam_origin)
	origin_oldloc = handle_of(get_turf(origin()))
	rel_set(src, nameof(target), beam_target)
	target_oldloc = handle_of(get_turf(target()))
	sleep_time = beam_sleep_time
	if(isturf(origin()) && isturf(target())) // both ends are turfs: they never move
		static_beam = 1
	max_distance = maxdistance
	base_icon = new(beam_icon,beam_icon_state)
	icon = beam_icon
	icon_state = beam_icon_state
	if(new_beam_color)
		beam_color = new_beam_color
	if(ispath(btype, /obj/effect/ebeam))
		beam_type = btype

/datum/beam/proc/Start() as null
	Draw()
	if(QDELETED(src))
		return
	arm_tick()

/// Arms the next beam_tick() a sleep_time from now.
/datum/beam/proc/arm_tick() as null
	after(src, sleep_time, PROC_REF(beam_tick), key = "beam_tick")

/// Every `sleep_time` (it re-arms itself from Start()): redraw if an end moved; ends the beam when it runs out or breaks.
/datum/beam/proc/beam_tick() as null
	if(finished || !origin() || !target() || COOLDOWN_LAPSED(src, endtime) || get_dist(origin(),target()) >= max_distance || origin().z != target().z)
		lapsed(src)
		return
	if(!static_beam && (handle_of(get_turf(origin())) != origin_oldloc || handle_of(get_turf(target())) != target_oldloc))
		origin_oldloc = handle_of(get_turf(origin())) //so we don't keep checking against their initial positions, leading to endless Reset()+Draw() calls
		target_oldloc = handle_of(get_turf(target()))
		Reset()
		Draw()
		if(QDELETED(src))
			return
	arm_tick()

/datum/beam/proc/End() as null
	finished = TRUE

/datum/beam/proc/Reset() as null
	rel_clear(src, nameof(elements))


/datum/beam/proc/Draw() as null
	if(QDELETED(target()) || QDELETED(origin()))
		ended_with(src)
		return

	var/Angle = round(Get_Angle(origin(),target()))

	var/matrix/rot_matrix = matrix()
	rot_matrix.Turn(Angle)

	var/turf/T_target = get_turf(target())	//Turfs are referenced instead of the objects directly so that beams will link between 2 objects inside other objects.
	var/turf/T_origin = get_turf(origin())

	//Translation vector for origin and target
	var/DX = (32*T_target.x+target().pixel_x)-(32*T_origin.x+origin().pixel_x)
	var/DY = (32*T_target.y+target().pixel_y)-(32*T_origin.y+origin().pixel_y)
	var/N = 0
	var/length = round(sqrt((DX)**2+(DY)**2)) //hypotenuse of the triangle formed by target and origin's displacement

	for(N in 0 to length-1 step 32)//-1 as we want < not <=, but we want the speed of X in Y to Z and step X
		if(QDELETED(src) || finished)
			break
		var/obj/effect/ebeam/X = new beam_type(T_origin)

		if(beam_color)
			X.set_color(beam_color)

		rel_set(X, nameof(X.owner), src)
		rel_add(src, nameof(elements), X)

		//Assign icon, for main segments it's base_icon, for the end, it's icon+icon_state
		//cropped by a transparent box of length-N pixel size
		if(N+32>length)
			var/icon/II = new(icon, icon_state)
			II.DrawBox(null,1,(length-N),32,32)
			X.set_icon(II)
		else
			X.set_icon(base_icon)
		X.transform = rot_matrix

		//Calculate pixel offsets (If necessary)
		var/Pixel_x
		var/Pixel_y
		if(DX == 0)
			Pixel_x = 0
		else
			Pixel_x = round(sin(Angle)+32*sin(Angle)*(N+16)/32)
		if(DY == 0)
			Pixel_y = 0
		else
			Pixel_y = round(cos(Angle)+32*cos(Angle)*(N+16)/32)

		//Position the effect so the beam is one continous line
		var/a
		if(abs(Pixel_x)>32)
			a = Pixel_x > 0 ? round(Pixel_x/32) : CEILING(Pixel_x/32, 1)
			X.x += a
			Pixel_x %= 32
		if(abs(Pixel_y)>32)
			a = Pixel_y > 0 ? round(Pixel_y/32) : CEILING(Pixel_y/32, 1)
			X.y += a
			Pixel_y %= 32

		X.set_pixel_x(Pixel_x)
		X.set_pixel_y(Pixel_y)

		X.on_drawn()

/obj/effect/ebeam
	mouse_opacity = 0
	anchored = TRUE
	var/datum/beam/owner

CAPABILITIES(/obj/effect/ebeam)
	ref_one(nameof(owner))

/obj/effect/ebeam/singularity_pull()
	return
/obj/effect/ebeam/singularity_act()
	return

// Called when the beam datum finishes drawing and the ebeam object is placed correctly.
/obj/effect/ebeam/proc/on_drawn() as null
	return

/obj/effect/ebeam/deadly/Crossed(atom/A)
	if(A.is_incorporeal())
		return
	..()
	A.ex_act(1)

// 'Reactive' beam parts do something when touched or stood in.
/obj/effect/ebeam/reactive

CAPABILITIES(/obj/effect/ebeam/reactive)
	every(2 SECONDS, then(PROC_REF(reactive_beam_step)))

/obj/effect/ebeam/reactive/on_drawn()
	for(var/A in contents_of(loc))
		on_contact(A)

/obj/effect/ebeam/reactive/Crossed(atom/A)
	if(A.is_incorporeal())
		return
	..()
	on_contact(A)

/obj/effect/ebeam/reactive/proc/reactive_beam_step(datum/act/timer/timer) as null
	for(var/A in contents_of(loc))
		on_contact(A)

// Override for things to do when someone touches the beam.
/obj/effect/ebeam/reactive/proc/on_contact(atom/movable/AM) as null
	return

// Shocks things that touch it.
/obj/effect/ebeam/reactive/electric
	var/shock_amount = 25 as num // Be aware that high numbers may stun and result in dying due to not being able to get out of the beam.

/obj/effect/ebeam/reactive/electric/on_contact(atom/movable/AM)
	if(isliving(AM))
		var/mob/living/L = AM
		L.inflict_shock_damage(shock_amount)

/atom/proc/Beam(atom/BeamTarget, icon_state="b_beam" as text, icon /*: /file */='icons/effects/beam.dmi', time=5 SECONDS as num, maxdistance=10 as num, beam_type /*: path */=/obj/effect/ebeam, beam_sleep_time=0.3 SECONDS as num, beam_color = null as text) as /datum/beam
	var/datum/beam/newbeam = new(src,BeamTarget,icon,icon_state,time,maxdistance,beam_type,beam_sleep_time,beam_color)
	newbeam.Start()
	return newbeam

/// The atom the beam starts at (a relation view).
/datum/beam/proc/origin() as /atom
	return origin

/// The atom the beam ends at (a relation view).
/datum/beam/proc/target() as /atom
	return target

/// The beam this segment belongs to (a relation view).
/obj/effect/ebeam/proc/owner() as /datum/beam
	return owner

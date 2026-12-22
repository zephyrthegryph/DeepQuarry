/datum/position			//For positions with map x/y/z and pixel x/y so you don't have to return lists. Could use addition/subtraction in the future I guess.
	var/x = 0 as num
	var/y = 0 as num
	var/z = 0 as num
	var/pixel_x = 0 as num
	var/pixel_y = 0 as num

/datum/position/proc/valid() as num
	return x && y && z && !isnull(pixel_x) && !isnull(pixel_y)

/datum/position/New(_x = 0 as num, _y = 0 as num, _z = 0 as num, _pixel_x = 0 as num, _pixel_y = 0 as num)	//first argument can also be a /datum/point.
	if(istype(_x, /datum/point))
		var/datum/point/P = _x
		var/turf/T = P.return_turf()
		_x = T.x
		_y = T.y
		_z = T.z
		_pixel_x = P.return_px()
		_pixel_y = P.return_py()
	else if(istype(_x, /atom))
		var/atom/A = _x
		_x = A.x
		_y = A.y
		_z = A.z
		_pixel_x = A.pixel_x
		_pixel_y = A.pixel_y
	x = _x
	y = _y
	z = _z
	pixel_x = _pixel_x
	pixel_y = _pixel_y

/datum/position/proc/return_turf() as /turf
	return locate(x, y, z)

/datum/position/proc/return_px() as num
	return pixel_x

/datum/position/proc/return_py() as num
	return pixel_y

/proc/point_midpoint_points(datum/point/a, datum/point/b) as /datum/point	//Obviously will not support multiZ calculations! Same for the two below.
	var/datum/point/P = new
	P.x = a.x + (b.x - a.x) / 2
	P.y = a.y + (b.y - a.y) / 2
	P.z = a.z
	return P

/proc/pixel_length_between_points(datum/point/a, datum/point/b) as num
	return sqrt(((b.x - a.x) ** 2) + ((b.y - a.y) ** 2))

/proc/angle_between_points(datum/point/a, datum/point/b) as num
	return ATAN2((b.y - a.y), (b.x - a.x))

/datum/point		//A precise point on the map in absolute pixel locations based on world.icon_size. Pixels are FROM THE EDGE OF THE MAP!
	var/x = 0 as num
	var/y = 0 as num
	var/z = 0 as num

/datum/point/proc/valid() as num
	return x && y && z

/datum/point/proc/copy_to(datum/point/p = new) as /datum/point
	p.x = x
	p.y = y
	p.z = z
	return p

/datum/point/New(_x /*: /atom|/datum/position|num */, _y as num, _z as num, _pixel_x = 0 as num, _pixel_y = 0 as num)	//first argument can also be a /datum/position or /atom.
	if(istype(_x, /datum/position))
		var/datum/position/P = _x
		_x = P.x
		_y = P.y
		_z = P.z
		_pixel_x = P.pixel_x
		_pixel_y = P.pixel_y
	else if(istype(_x, /atom))
		var/atom/A = _x
		_x = A.x
		_y = A.y
		_z = A.z
		_pixel_x = A.pixel_x
		_pixel_y = A.pixel_y
	initialize_location(_x, _y, _z, _pixel_x, _pixel_y)

/datum/point/proc/initialize_location(tile_x as num, tile_y as num, tile_z as num, p_x = 0 as num, p_y = 0 as num) as null
	if(!isnull(tile_x))
		x = ((tile_x - 1) * world.icon_size) + world.icon_size / 2 + p_x + 1
	if(!isnull(tile_y))
		y = ((tile_y - 1) * world.icon_size) + world.icon_size / 2 + p_y + 1
	if(!isnull(tile_z))
		z = tile_z

/datum/point/proc/debug_out() as text
	var/turf/T = return_turf()
	return "[REF(src)] aX [x] aY [y] aZ [z] pX [return_px()] pY [return_py()] mX [T.x] mY [T.y] mZ [T.z]"

/datum/point/proc/move_atom_to_src(atom/movable/AM) as null
	AM.forceMove(return_turf())
	AM.set_pixel_x(return_px())
	AM.set_pixel_y(return_py())

/datum/point/proc/return_turf() as /turf
	return locate(CEILING(x / world.icon_size, 1), CEILING(y / world.icon_size, 1), z)

/datum/point/proc/return_px() as num
	return MODULUS(x, world.icon_size) - 16 - 1

/datum/point/proc/return_py() as num
	return MODULUS(y, world.icon_size) - 16 - 1

/datum/point/vector
	var/speed = 32 as num				//pixels per iteration
	var/iteration = 0 as num
	var/angle = 0 as num
	var/mpx = 0 as num					//calculated x/y movement amounts to prevent having to do trig every step.
	var/mpy = 0 as num
	var/starting_x = 0 as num			//just like before, pixels from EDGE of map! This is set in initialize_location().
	var/starting_y = 0 as num
	var/starting_z = 0 as num

/datum/point/vector/New(_x as num, _y as num, _z as num, _pixel_x = 0 as num, _pixel_y = 0 as num, _angle as num, _speed as num, initial_increment = 0 as num)
	..()
	initialize_trajectory(_speed, _angle)
	if(initial_increment)
		increment(initial_increment)

/datum/point/vector/initialize_location(tile_x as num, tile_y as num, tile_z as num, p_x = 0 as num, p_y = 0 as num)
	. = ..()
	starting_x = x
	starting_y = y
	starting_z = z

/datum/point/vector/copy_to(datum/point/vector/v = new)
	..(v)
	v.speed = speed
	v.iteration = iteration
	v.angle = angle
	v.mpx = mpx
	v.mpy = mpy
	v.starting_x = starting_x
	v.starting_y = starting_y
	v.starting_z = starting_z
	return v

/datum/point/vector/proc/initialize_trajectory(pixel_speed as num, new_angle as num) as null
	if(!isnull(pixel_speed))
		speed = pixel_speed
	set_angle(new_angle)

/datum/point/vector/proc/set_angle(new_angle as num) as null		//calculations use "byond angle" where north is 0 instead of 90, and south is 180 instead of 270.
	if(isnull(new_angle))
		return
	angle = new_angle
	tracked_changed(src, nameof(angle))
	update_offsets()

/datum/point/vector/proc/update_offsets() as null
	mpx = sin(angle) * speed
	mpy = cos(angle) * speed

/datum/point/vector/proc/set_speed(new_speed as num) as null
	if(isnull(new_speed) || speed == new_speed)
		return
	speed = new_speed
	tracked_changed(src, nameof(speed))
	update_offsets()

/datum/point/vector/proc/increment(multiplier = 1 as num) as null
	iteration++
	x += mpx * multiplier
	y += mpy * multiplier

/datum/point/vector/proc/return_vector_after_increments(amount = 7 as num, multiplier = 1 as num, force_simulate = FALSE as num) as /datum/point/vector
	var/datum/point/vector/v = copy_to()
	if(force_simulate)
		for(var/i in 1 to amount)
			v.increment(multiplier)
	else
		v.increment(multiplier * amount)
	return v

/// Moves the vector (and its start) by dx, dy whole tiles onto level new_z, keeping its angle, speed and sub-tile position: a body carried across
/// an exterior page seam is in another backing frame (exterior_frame_shift(), code/world/systems/mapping_exterior.dm).
/datum/point/vector/proc/translate_frame(dx as num, dy as num, new_z as num) as null
	x += dx * world.icon_size
	y += dy * world.icon_size
	starting_x += dx * world.icon_size
	starting_y += dy * world.icon_size
	z = new_z
	starting_z = new_z

/datum/point/vector/proc/on_z_change() as null
	return

/datum/point/vector/processed		//pixel_speed is per decisecond.
	var/last_process = 0 as num
	var/last_move = 0 as num
	var/paused = FALSE as num

/datum/point/vector/processed/proc/start() as null
	STAMP(src, last_process, CLOCK_WORLD)
	STAMP(src, last_move, CLOCK_WORLD)
	SSpoint_steps.kernel_join(src)

/datum/point/vector/processed/proc/point_step() as null
	if(paused)
		last_move += world.time - last_process
		STAMP(src, last_process, CLOCK_WORLD)
		return
	var/needed_time = world.time - last_move
	STAMP(src, last_process, CLOCK_WORLD)
	STAMP(src, last_move, CLOCK_WORLD)
	increment(needed_time) // was needed_time / SSprojectiles.wait, and that wait was 1

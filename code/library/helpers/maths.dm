/**
 * Get a list of turfs in a line from `starting_atom` to `ending_atom`.
 *
 * Uses the ultra-fast [Bresenham Line-Drawing Algorithm](https://en.wikipedia.org/wiki/Bresenham%27s_line_algorithm).
 */
/proc/get_line(atom/starting_atom, atom/ending_atom) as /list /*returns: list(/turf|null)*/
	var/current_x_step = starting_atom.x//start at x and y, then add 1 or -1 to these to get every turf from starting_atom to ending_atom
	var/current_y_step = starting_atom.y
	var/starting_z = starting_atom.z

	var/list/line /*: list(/turf|null) */ = list(get_turf(starting_atom))//get_turf(atom) is faster than locate(x, y, z)

	var/x_distance = ending_atom.x - current_x_step //x distance
	var/y_distance = ending_atom.y - current_y_step

	var/abs_x_distance = abs(x_distance)//Absolute value of x distance
	var/abs_y_distance = abs(y_distance)

	var/x_distance_sign = SIGN(x_distance) //Sign of x distance (+ or -)
	var/y_distance_sign = SIGN(y_distance)

	var/x = abs_x_distance >> 1 //Counters for steps taken, setting to distance/2
	var/y = abs_y_distance >> 1 //Bit-shifting makes me l33t.  It also makes get_line() unnecessarily fast.

	if(abs_x_distance >= abs_y_distance) //x distance is greater than y
		for(var/distance_counter in 0 to (abs_x_distance - 1))//It'll take abs_x_distance steps to get there
			y += abs_y_distance

			if(y >= abs_x_distance) //Every abs_y_distance steps, step once in y direction
				y -= abs_x_distance
				current_y_step += y_distance_sign

			current_x_step += x_distance_sign //Step on in x direction
			line += locate(current_x_step, current_y_step, starting_z)//Add the turf to the list
	else
		for(var/distance_counter in 0 to (abs_y_distance - 1))
			x += abs_x_distance

			if(x >= abs_y_distance)
				x -= abs_y_distance
				current_x_step += x_distance_sign

			current_y_step += y_distance_sign
			line += locate(current_x_step, current_y_step, starting_z)
	return line

// ---------------------------------------------------------------- dt helpers

/// Exponential approach of `x` toward `target` with rate `k` per second over `dt` seconds.
/// Exact for any dt: two half-steps equal one full step.
/proc/approach(x as num, target as num, k as num, dt as num) as num
	return target + (x - target) * NUM_E ** (-k * dt)

/// Exponential decay of `x` at `rate` per second over `dt` seconds.
/proc/decay(x as num, rate as num, dt as num) as num
	return x * NUM_E ** (-rate * dt)

/// TRUE with the probability that an event of `p_per_second` (0-1) happens within `dt` seconds.
/proc/chance_over(p_per_second as num, dt as num) as num
	if(p_per_second <= 0 || dt <= 0)
		return FALSE
	if(p_per_second >= 1)
		return TRUE
	return rand() < 1 - (1 - p_per_second) ** dt

/// Linear move of `x` toward `target` by at most `speed * dt`.
/proc/move_toward(x as num, target as num, speed as num, dt as num) as num
	var/delta = speed * dt
	if(abs(target - x) <= delta)
		return target
	return x + (target > x ? delta : -delta)

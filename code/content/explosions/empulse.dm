// Uncomment this define to check for possible lengthy processing of emp_act()s.
// If emp_act() takes more than defined deciseconds (1/10 seconds) an admin message and log is created.
// I do not recommend having this uncommented on main server, it probably causes a bit more lag, espicially with larger EMPs.

// # define EMPDEBUG 10

/proc/empulse(turf/epicenter, first_range as num, second_range as num, third_range as num, fourth_range as num, log=0 as num) as num
	if(!epicenter)
		return

	if(!istype(epicenter, /turf))
		epicenter = get_turf(epicenter.loc)

	if(log)
		message_admins("EMP with size ([first_range], [second_range], [third_range], [fourth_range]) in area [epicenter.loc.name] ")
		log_game("EMP with size ([first_range], [second_range], [third_range], [fourth_range]) in area [epicenter.loc.name] ")

	if(first_range > 1)
		new /obj/effect/temp_visual/emp/pulse(epicenter)

	if(first_range > second_range)
		second_range = first_range
	if(second_range > third_range)
		third_range = second_range
	if(third_range > fourth_range)
		fourth_range = third_range

	// One sound for the pulse; playsound already reaches every listener in range (Q6).
	if(locate_in_list(exterior_range(first_range, epicenter), /mob))
		play_sfx(epicenter, SFX_EFFECTS_EMPULSE)

	for(var/list/hit as anything in emp_falloff_turfs(epicenter, first_range, second_range, third_range, fourth_range))
		var/turf/T = hit[1]
		#ifdef EMPDEBUG
		var/time = world.timeofday
		#endif
		T.emp_act(hit[2])
		#ifdef EMPDEBUG
		if((world.timeofday - time) >= EMPDEBUG)
			log_and_message_admins("EMPDEBUG: [T.name] - [T.type] - took [world.timeofday - time]ds to process emp_act()!", null)
		#endif
	return TRUE

/// The turfs an EMP reaches and the severity each gets, as list(list(turf, severity), ...).
/// Rust computes the falloff bands (rays from the epicentre, so Chebyshev distance,
/// clipped at the map edge; beside a page seam the square continues onto the cells past it,
/// each at the band of its offset, as across ordinary floor); the coin flip on each band's edge ring happens here.
/// Ranges must be non-decreasing.
/proc/emp_falloff_turfs(turf/epicenter, first_range as num, second_range as num, third_range as num, fourth_range as num) as /list /*returns: list(tuple(/turf, num))*/
	. = list()
	var/list/falloff /*: list(/turf|num) */ = native_emp_falloff_cells(epicenter, list(first_range, second_range, third_range, fourth_range))
	if(!islist(falloff) || length(falloff) % 2)
		CRASH("emp_falloff_cells returned [length(falloff)] values for an EMP at [log_info_line(epicenter)]")
	for(var/i in 1 to length(falloff) step 2)
		var/severity = falloff[i + 1]
		if(severity <= 0)
			continue
		var/band = round(severity)
		if(severity != band)
			severity = prob(50) ? band : band + 1
		. += list(list(falloff[i], severity))

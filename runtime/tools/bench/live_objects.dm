// Runtime bench probe (runtime/tools/bench_tick.py). Compiled only into the tool's derived manifest
// (fluffstation.rtbench.dme), never into the game: with the world parameter `rt_live=N` it logs the live datum and
// atom counts every N real seconds from boot on, so the two hosts' object lifetimes can be compared over a run.
// With `rt_census=S` as well it logs, once S real seconds after boot, the live datums and atoms by type
// (`RTCENSUS <count> <type>`, the 80 most numerous), to name the types one host keeps that the other does not.
// Without the parameters it does nothing (the tick benchmark runs the same .dmb without them).

var/global/rt_live_probe = rt_live_probe_start()

/proc/rt_live_probe_start()
	spawn(0)
		rt_live_probe_loop()
	return 1

/proc/rt_live_probe_loop()
	var/every = text2num(world.params["rt_live"])
	var/census_at = text2num(world.params["rt_census"])
	if(!every)
		return
	var/start = world.timeofday
	var/next = start
	while(TRUE)
		if(world.timeofday >= next)
			var/datums = 0
			for(var/datum/D)
				if(!isatom(D))
					datums++
			var/atoms = 0
			for(var/atom/A in world)
				atoms++
			world.log << "RTLIVE t=[round((world.timeofday - start) / 10)] datums=[datums] atoms=[atoms] world_time=[world.time]"
			next += every * 10
		if(census_at && world.timeofday >= start + census_at * 10)
			census_at = 0
			rt_live_probe_census()
		sleep(world.tick_lag)

/proc/rt_live_probe_census()
	var/list/by_type = list()
	for(var/datum/D)
		if(!isatom(D))
			by_type["[D.type]"]++
	for(var/atom/A in world)
		by_type["[A.type]"]++
	// The 80 most numerous, most first (insertion into a short sorted list).
	var/list/names = list()
	for(var/t in by_type)
		var/at = 1
		while(at <= length(names) && by_type[names[at]] >= by_type[t])
			at++
		if(at > 80)
			continue
		names.Insert(at, t)
		if(length(names) > 80)
			names.Cut(81)
	for(var/t in names)
		world.log << "RTCENSUS [by_type[t]] [t]"

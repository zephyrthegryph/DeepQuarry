//Returns the world time in english
/proc/worldtime2text() as text
	return gameTimestamp("hh:mm:ss", world.time)

#define TimeOfGame (get_game_time())
#define TimeOfTick (TICK_USAGE*0.01*world.tick_lag)

#define DS2NEARESTTICK(DS) TICKS2DS(-round(-(DS2TICKS(DS))))

GLOBAL_VAR(world_startup_time) //: num|null

/proc/get_game_time() as num
	var/global/time_offset = 0
	var/global/last_time = 0
	var/global/last_usage = 0

	var/wtime = world.time
	var/wusage = TICK_USAGE * 0.01

	if(last_time < wtime && last_usage > 1)
		time_offset += last_usage - 1

	last_time = wtime
	last_usage = wusage

	return wtime + (time_offset + wusage) * world.tick_lag

GLOBAL_VAR_INIT(roundstart_hour, pick(2,7,12,17)) //: num|null
GLOBAL_VAR(station_date) //: text|null
GLOBAL_VAR_INIT(next_station_date_change, 1 DAY) //: num|null

#define duration2stationtime(time) time2text(station_time_in_ds + time, "hh:mm")
#define roundstart_delay_time (world.time - round_duration_in_ds)
#define world_time_in_ds(time) (GLOB.roundstart_hour HOURS + time - roundstart_delay_time)
#define round_duration_in_ds (GLOB.round_start_time ? REALTIMEOFDAY - GLOB.round_start_time : 0)
#define station_time_in_ds (GLOB.roundstart_hour HOURS + round_duration_in_ds)

/proc/stationtime2text() as text
	return time2text(station_time_in_ds + GLOB.timezoneOffset, "hh:mm")

/proc/worldtime2stationtime(time as num) as text
	return time2text(world_time_in_ds(time) + GLOB.timezoneOffset, "hh:mm")

/proc/stationdate2text() as text
	var/update_time = FALSE
	if(station_time_in_ds > GLOB.next_station_date_change)
		GLOB.next_station_date_change += 1 DAY
		update_time = TRUE
	if(!GLOB.station_date || update_time)
		GLOB.station_date = num2text((text2num(time2text(REALTIMEOFDAY, "YYYY"))+544)) + "-" + time2text(REALTIMEOFDAY, "MM-DD")
	return GLOB.station_date

/// Returns UTC timestamp with the specifified format and optionally deciseconds
/proc/time_stamp(format = "hh:mm:ss" as text, show_ds /*: num */) as text
	var/time_string = time2text(world.timeofday, format, TIMEZONE_UTC)
	return show_ds ? "[time_string]:[world.timeofday % 10]" : time_string

/proc/gameTimestamp(format = "hh:mm:ss" as text, wtime=null as num) as text
	if(!wtime)
		wtime = TIME_NOW(CLOCK_WORLD)
	return time2text(wtime - GLOB.timezoneOffset, format)

/* Returns 1 if it is the selected month and day */
GLOBAL_VAR_INIT(next_duration_update, 0) //: num|null
GLOBAL_VAR_INIT(last_round_duration, 0) //: num|text|null
GLOBAL_VAR_INIT(round_start_time, 0) //: num|null

/proc/roundduration2text() as num|text
	if(!GLOB.round_start_time)
		return "00:00"
	if(GLOB.last_round_duration && !COOLDOWN_FINISHED(GLOB, next_duration_update))
		return GLOB.last_round_duration

	var/mills = round_duration_in_ds // 1/10 of a second, not real milliseconds but whatever
	var/mins = round((mills % 36000) / 600)
	var/hours = round(mills / 36000)

	mins = mins < 10 ? add_zero(mins, 1) : mins
	hours = hours < 10 ? add_zero(hours, 1) : hours

	GLOB.last_round_duration = "[hours]:[mins]"
	COOLDOWN_START(GLOB, next_duration_update, 1 MINUTES)
	return GLOB.last_round_duration

/// The real-time clock's own state: how many midnights the server has crossed and what it last read. It lives on the clock, not in
/// scalar GLOB vars: only update_midnight_rollover() writes it, so the unit-test state guard sees no test-owned value change when a
/// test runs across midnight (28 October: boot_gate was failed for the clock's own increment). Never restore it to an earlier
/// count: REALTIMEOFDAY would move back a whole day.
/datum/wall_clock
	/// midnights crossed since boot
	var/rollovers = 0 as num
	/// world.timeofday at the last check
	var/last_timeofday = 0 as num
	/// world.realtime of the last accepted rollover (world/New sets the start of the boot day)
	var/safety_date = 0 as num

/// The one wall clock, made on first use: the time macros run during global init (the metrics system's preinit reads
/// REALTIMEOFDAY), before GLOB's managed datums exist.
/proc/wall_clock() as /datum/wall_clock
	RETURN_TYPE(/datum/wall_clock)
	var/static/datum/wall_clock/clock
	if(!clock)
		clock = new
	return clock

/proc/update_midnight_rollover(sample = world.timeofday as num) as num
	var/datum/wall_clock/clock = wall_clock()
	// A small backward adjustment (e.g. WSL clock synchronization) is
	// possible even late in the day. Count only a wrap across midnight.
	if(clock.last_timeofday - sample > (12 HOURS))
		// If the day started/last wrap was < 12 hours ago, this is spurious
		if(clock.safety_date < world.realtime - (12 HOURS))
			clock.rollovers++
			clock.safety_date = world.realtime
		else
			warning("Time rollover error: world.timeofday decreased from previous check, but the day or last rollover is less than 12 hours old. System clock?")
	clock.last_timeofday = sample
	return clock.rollovers

///Increases delay as the server gets more overloaded, as sleeps aren't cheap and sleeping only to wake up and sleep again is wasteful
#define DELTA_CALC max(((max(TICK_USAGE, world.cpu) / 100) * max(Kernel.sleep_delta-1,1)), 1)

///returns the number of ticks slept
/proc/stoplag(initial_delay as num) as num
	if (!Kernel || Kernel.init_stage_completed < INITSTAGE_MAX)
		// S8 allowlist: stoplag() primitive (the MC-aware yield itself).
		sleep(world.tick_lag) // ALLOW(scheduler): stoplag() is the tick-aware yield primitive; this sleep is its implementation
		return 1
	if (!initial_delay)
		initial_delay = world.tick_lag
// Unit tests are not the normal environemnt. The mc can get absolutely thigh crushed, and sleeping procs running for ages is much more common
// We don't want spurious hard deletes off this, so let's only sleep for the requested period of time here yeah?
#ifdef UNIT_TESTS
	// S8 allowlist: stoplag() primitive (the MC-aware yield itself).
	sleep(initial_delay) // ALLOW(scheduler): stoplag() is the tick-aware yield primitive; this sleep is its implementation
	return CEILING(DS2TICKS(initial_delay), 1)
#else
	. = 0
	var/i = DS2TICKS(initial_delay)
	do
		. += CEILING(i * DELTA_CALC, 1)
		// S8 allowlist: stoplag() primitive (the MC-aware yield itself).
		sleep(i * world.tick_lag * DELTA_CALC) // ALLOW(scheduler): stoplag() is the tick-aware yield primitive; this sleep is its implementation
		i *= 2
	while (TICK_USAGE > min(TICK_LIMIT_TO_RUN, Kernel.current_ticklimit))
#endif

#undef DELTA_CALC

//Takes a value of time in deciseconds.
//Returns a text value of that number in hours, minutes, or seconds.
/proc/DisplayTimeText(time_value as num, round_seconds_to = 0.1 as num) as text
	var/second = round(time_value * 0.1, round_seconds_to)
	if(!second)
		return "right now"
	if(second < 60)
		return "[second] second[(second != 1)? "s":""]"
	var/minute = FLOOR(second / 60, 1)
	second = MODULUS(second, 60)
	var/secondT
	if(second)
		secondT = " and [second] second[(second != 1)? "s":""]"
	if(minute < 60)
		return "[minute] minute[(minute != 1)? "s":""][secondT]"
	var/hour = FLOOR(minute / 60, 1)
	minute = MODULUS(minute, 60)
	var/minuteT
	if(minute)
		minuteT = " and [minute] minute[(minute != 1)? "s":""]"
	if(hour < 24)
		return "[hour] hour[(hour != 1)? "s":""][minuteT][secondT]"
	var/day = FLOOR(hour / 24, 1)
	hour = MODULUS(hour, 24)
	var/hourT
	if(hour)
		hourT = " and [hour] hour[(hour != 1)? "s":""]"
	return "[day] day[(day != 1)? "s":""][hourT][minuteT][secondT]"

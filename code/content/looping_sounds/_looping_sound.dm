/*
	output_atoms	(list of atoms)			The destination(s) for the sounds

	mid_sounds		(list or soundfile)		Since this can be either a list or a single soundfile you can have random sounds. May contain further lists but must contain a soundfile at the end.
	mid_length		(num)					The length to wait between playing mid_sounds

	start_sound		(soundfile)				Played before starting the mid_sounds loop
	start_length	(num)					How long to wait before starting the main loop after playing start_sound

	end_sound		(soundfile)				The sound played after the main loop has concluded

	chance			(num)					Chance per loop to play a mid_sound
	volume			(num)					Sound output volume
	muted			(bool)					Private. Used to stop the sound loop.
	max_loops		(num)					The max amount of loops to run for.
	direct			(bool)					If true plays directly to provided atoms instead of from them
	opacity_check	(bool)					If true, things behind walls/opaque things won't hear the sounds.
	pref_check		(type)					If set to a /datum/client_preference type, will check if the hearer has that preference active before playing it to them.
	volume_chan		(type)					If set to a specific volume channel via the incoming argument, we tell the playsound proc to modulate volume based on that channel
	exclusive		(bool)					If true, only one of this sound is allowed to play. Relies on if started is true or not. If true, it will not start another loop until it is false.
*/
/// How often a dormant loop rechecks for listeners without a chunk wake
/// (a moving source, or a player who appears without moving).
#define LOOPING_SOUND_DORMANT_RECHECK (10 SECONDS)

/**
 * A looping sound runs on engine wakes (Q5): each loop is an after() timer, and a
 * loop nobody can hear parks on the player chunk keys (/datum/mob_chunk, MOB_CHUNK_WATCH_PLAYER) around it until a player
 * moves into range (with a slow recheck timer).
 */
/datum/looping_sound
	/// The atoms the sound plays from; add_output()/remove_output() change it, output_list() reads it.
	/// The atoms the sound plays from: a relation list view.
	var/list/atom/output_atoms
	var/mid_sounds //: /file|list(/file = num)|null
	var/mid_length as num|null
	var/start_sound as text|null
	var/start_length as num|null
	var/end_sound //: /file|text|list(/file = num)|null
	var/chance as num|null
	var/volume = 100 as num
	var/max_loops //: num|null
	var/direct as num|null
	var/vary as num|null
	var/extra_range as num|null
	var/opacity_check as num|null
	var/pref_check //: num|null
	var/exclusive as num|null
	var/falloff as num|null
	var/volume_chan as text|null

	var/started as num|null
	/// TRUE from start() until stop(): the loop is waiting to start, looping or dormant.
	var/tmp/running = FALSE as num
	/// world.time of the first loop, so max_loops counts from the real start.
	var/tmp/loop_started_at = 0 as num|null
	/// Player chunk tokens while nobody can hear the loop; null while it is looping (Q5).
	var/tmp/list/dormant_chunk_tokens //: list(num)

/datum/looping_sound/New(list/_output_atoms /*: list(/atom) */=list(), start_immediately=FALSE as num, disable_direct=FALSE as num)
	if(!mid_sounds)
		WARNING("A looping sound datum was created without sounds to play.")
		return

	if(isatom(_output_atoms)) // a declared starting occupant (owns_one(starts =)) is made as new type(holder)
		_output_atoms = list(_output_atoms)
	for(var/atom/thing as anything in _output_atoms)
		add_output(thing)
	if(disable_direct)
		direct = FALSE

	if(start_immediately)
		start()

// stops the sound playing on its atoms.
/datum/looping_sound/on_destroy(force as num)
	stop()
	..()

/datum/looping_sound/proc/start(atom/add_thing, skip_start_sound = FALSE as num) as null
	if(QDELETED(src))
		return
	if(add_thing)
		add_output(add_thing)
	if(running)
		return
	if(skip_start_sound && (!exclusive && !started)) // Skip start sounds optionally, check if we're exclusive AND started already
		set_running(TRUE)
		started = TRUE
		sound_loop()
		return
	if(exclusive && started) // Prevents a sound from starting multiple times
		return // Don't start this loop.
	set_running(TRUE)
	on_start()
	started = TRUE

/datum/looping_sound/proc/stop(atom/remove_thing, skip_stop_sound = FALSE as num) as null
	if(remove_thing)
		remove_output(remove_thing)
	if(!running)
		return
	if(leave_dormancy())
		skip_stop_sound = TRUE // Nobody was in range to hear it end.
	if(!skip_stop_sound)
		on_stop()
	cancel_loop_timer()
	set_running(FALSE)
	started = FALSE
	loop_started_at = null

/datum/looping_sound/proc/cancel_loop_timer() as null
	if(after_pending(src, "loop_token"))
		cancel_after(src, "loop_token")

/// Arms the loop's one timer (the next loop, the start delay or the dormant recheck).
/datum/looping_sound/proc/set_loop_timer(delay as num) as null
	cancel_loop_timer()
	after(src, delay, PROC_REF(loop_timer_fired), key = "loop_token")

/datum/looping_sound/proc/loop_timer_fired() as null
	if(!running)
		return
	if(dormant_chunk_tokens)
		wake_from_dormancy(TRUE)
	else
		sound_loop()

/// A player moved near a dormant loop (its chunk watches).
/datum/looping_sound/proc/chunk_woke(datum/mob_chunk/C, bits) as null
	if(running && dormant_chunk_tokens)
		wake_from_dormancy(FALSE)

/datum/looping_sound/sleep_violation()
	if(running && !after_pending(src, "loop_token") && !dormant_chunk_tokens)
		return "running with no loop timer and no chunk keys"
	if(dormant_chunk_tokens && !after_pending(src, "loop_token"))
		return "dormant without its recheck timer"
	return null

/datum/looping_sound/proc/sound_loop() as null
	if(QDELETED(src) || !running)
		return
	if(!loop_started_at)
		STAMP(src, loop_started_at, CLOCK_WORLD)
	if(max_loops && ELAPSED(src, loop_started_at, CLOCK_WORLD) >= mid_length * max_loops)
		stop()
		return
	if(!direct && !has_listener())
		enter_dormancy()
		return
	if(!chance || prob(chance))
		var/soundfile = get_sound(loop_started_at)
		if(soundfile)
			play(soundfile)
	set_loop_timer(mid_length)

/// TRUE if a player could hear this loop from any of its output atoms.
/datum/looping_sound/proc/has_listener() as num
	var/max_distance = (world.view + extra_range) * 2
	for(var/atom/thing as anything in output_list())
		var/turf/source_turf = get_turf(thing)
		if(source_turf && playsound_has_listener(source_turf, max_distance))
			return TRUE
	return FALSE

/// Stops looping and waits on the player chunk keys in hearing range, with a slow recheck.
/datum/looping_sound/proc/enter_dormancy() as null
	cancel_loop_timer()
	leave_dormancy()
	var/max_distance = (world.view + extra_range) * 2
	var/list/tokens /*: list(/datum/mob_chunk|null) */ = list()
	var/list/seen /*: list(/turf = num) */ = list()
	for(var/atom/thing as anything in output_list())
		var/turf/source_turf = get_turf(thing)
		if(!source_turf || seen[source_turf])
			continue
		seen[source_turf] = TRUE
		tokens |= mob_chunks_around(source_turf, max_distance)
	sleep_audit_join(src)
	dormant_chunk_tokens = watch_mob_chunks(src, tokens, MOB_CHUNK_WATCH_PLAYER, PROC_REF(chunk_woke))
	set_loop_timer(LOOPING_SOUND_DORMANT_RECHECK)

/// Drops the chunk keys. TRUE if the loop was dormant.
/datum/looping_sound/proc/leave_dormancy() as num
	if(isnull(dormant_chunk_tokens))
		return FALSE
	dormant_chunk_tokens = unwatch_mob_chunks(src, dormant_chunk_tokens, MOB_CHUNK_WATCH_PLAYER)
	return TRUE

/// A player moved nearby, or the recheck fired. A chunk wake with still nobody in range
/// stays dormant on the same keys; the recheck rebuilds them (the source may have moved).
/datum/looping_sound/proc/wake_from_dormancy(recheck as num) as null
	if(!recheck && !direct && !has_listener())
		return
	leave_dormancy()
	cancel_loop_timer()
	sound_loop()

/datum/looping_sound/proc/play(soundfile as text) as null
	var/list/atoms_cache /*: list(/atom) */ = output_list()
	var/sound/S = sound(get_sfx(soundfile))
	if(direct)
		S.channel = SSsounds.ready().random_available_channel()
		S.volume = volume
	for(var/i in 1 to atoms_cache?.len)
		var/atom/thing = atoms_cache[i]
		if(direct)
			if(ismob(thing))
				var/mob/M = thing
				if(!M.check_sound_preference(pref_check))
					continue
			SEND_SOUND(thing, S)
		else
			playsound(thing, S, volume, vary, extra_range, falloff = falloff, ignore_walls = !opacity_check, preference = pref_check, volume_channel = volume_chan)

/datum/looping_sound/proc/get_sound(starttime as num, _mid_sounds /*: /file|null */) /*returns: /file|null*/
	var/selected /*: /file|list(/file = num)|null */ = _mid_sounds || mid_sounds
	while(!isnull(selected))
		if(isfile(selected))
			return selected
		selected = pickweight(selected)
	return null

/datum/looping_sound/proc/on_start() as null
	var/start_wait = 1 // On TG this is 0, however it needs to be 1 to work around an issue.
	if(start_sound)
		play(start_sound)
		start_wait = isnull(start_length) ? start_wait : start_length // a start sound without a stated length (most tcomms loops) waits as a silent start does
	set_loop_timer(start_wait)

/datum/looping_sound/proc/on_stop() as null
	if(end_sound)
		play(end_sound)

#undef LOOPING_SOUND_DORMANT_RECHECK

/// The atoms the sound plays from (a copy of the relation list view; deleted ones already left it).
/datum/looping_sound/proc/output_list() as /list /*returns: list(/atom)*/
	return output_atoms ? output_atoms.Copy() : list()

/// Adds an atom the sound plays from.
/datum/looping_sound/proc/add_output(atom/thing) as null
	if(!QDELETED(thing))
		rel_add(src, nameof(output_atoms), thing)

/// Removes an atom the sound plays from.
/datum/looping_sound/proc/remove_output(atom/thing) as null
	rel_remove(src, nameof(output_atoms), thing)

CAPABILITIES(/datum/looping_sound)
	ref_one(nameof(parent))
	ref_many(nameof(output_atoms))

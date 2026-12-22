/**********************
 * AWW SHIT IT'S TIME FOR RADIO
 *
 * Concept stolen from D2K5
 * Rewritten by N3X15 for vgstation
 * Adapted by Leshana for VOREStation
 ***********************/

// Uncomment to test the mediaplayer
// #define DEBUG_MEDIAPLAYER

#ifdef DEBUG_MEDIAPLAYER
#define MP_DEBUG(x) to_chat(owner,x)
#warn Please comment out #define DEBUG_MEDIAPLAYER before committing.
#else
#define MP_DEBUG(x)
#endif

// Set up player on login.
/client/New()
	. = ..()
	rel_set(src, nameof(media), new /datum/media_manager(src))
	media.open()
	media.update_music()

// Stop media when the round ends. I guess so it doesn't play forever or something (for some reason?)
// Update when moving between areas.
// TODO - While this direct override might technically be faster, probably better code to use observer or hooks ~Leshana
/area/Entered(mob/M)
	// Note, we cannot call ..() first, because it would update lastarea.
	if(!istype(M) || isEye(M))
		return ..()
	// Optimization, no need to call update_music() if both are null (or same instance, strange as that would be)
	if(M.lastarea?.media_source() == src.media_source())
		return ..()
	M.update_music()
	return ..()

//
// ### Media variable on /client ###
/client
	// Set on Login
	var/datum/media_manager/media = null

//
// ### Media procs on mobs ###
// These are all convenience functions, simple delegations to the media datum on mob.
// But their presense and null checks make other coder's life much easier.
//

/mob/proc/update_music() as null
	// The manager owns forced playback and checks it for every caller.
	client?.media?.update_music()

/mob/proc/stop_all_music() as null
	client?.media?.stop_music()

/mob/proc/force_music(url as text, start as num, volume=1 as num) as null
	if (client?.media)
		if(url == "")
			client.media.set_forced(FALSE)
			client.media.update_music()
		else
			client.media.set_forced(TRUE)
			client.media.push_music(url, start, volume)
	return

//
// ### Define media source to areas ###
// Each area may have at most one media source that plays songs into that area.
// We keep track of that source so any mob entering the area can lookup what to play.
//
/area
	// For now, only one media source per area allowed
	// Possible Future: turn into a list, then only play the first one that's playing.
	var/tmp/obj/machinery/media/media_source

//
// ### Media Manager Datum
//

/datum/media_manager
	var/url = "" as text				// URL of currently playing media
	var/start_time = 0 as num			// world.time when it started playing *in the source* (Not when started playing for us)
	var/source_volume = 1 as num		// Volume as set by source. Actual volume = "volume * source_volume"
	var/rate = 1 as num				// Playback speed.  For Fun(tm)
	var/volume = 0.5 as num			// Client's volume modifier. Actual volume = "volume * source_volume"
	var/tmp/client/owner	// Client this is actually running in
	var/forced=0 as num				// If true, current url overrides area media sources
	// media playback via TGUI MediaPlayer hosted in the
	// hidden rpane.mediapanel skin element. The skin element stays
	// invisible (is-visible=false); the TGUI's React bundle loads into
	// it anyway and the HTML5 <audio> element plays audio regardless
	// of CSS visibility. Replaces the legacy browse(player_html) +
	// output("...:SetMusic") JS interop.
	var/datum/tgui_window/media_window
	var/const/WINDOW_ID = SKIN_MEDIA_BROWSER

CAPABILITIES(/datum/media_manager)
	owns_one(nameof(media_window), /datum/tgui_window)
	interface("MediaPlayer", state = nameof(GLOB.tgui_always_state), pinned = TRUE, preinitialized = TRUE)
	ui_shape(url = schema_text(), start_time = num(), volume = num())
	ref_one(nameof(owner))

/datum/media_manager/New(client/C)
	ASSERT(istype(C))
	rel_set(src, nameof(owner), C)

/// Owned-child release: the media window is closed as it leaves us (replaced, or disposed at teardown).
/datum/media_manager/on_owned_release(var_name as text, datum/child)
	if(var_name == "media_window")
		var/datum/tgui_window/window = child
		window.close()
	return ..()

/// /datum/media_manager's window data.
/datum/media_manager/ui_data(datum/act/eval/A)
	var/gain = volume
	if(istype(owner()?.mob, /mob/new_player) && owner()?.prefs && !forced)
		gain = owner().prefs.read_preference(/datum/preference/numeric/volume/music_gain/lobby)
	return list(
		"url" = url,
		"start_time" = (world.time - start_time) / 10,
		"volume" = gain * source_volume,
	)

// Actually pop open the player in the background.

/// Renders in the hidden media browser element open() initializes.
/datum/media_manager/ui_window(mob/user)
	return media_window

/datum/media_manager/proc/open() as null
	if(!owner())
		return
	var/jukebox_volume = owner().prefs?.read_preference(/datum/preference/numeric/living/jukebox_volume)
	if(isnum(jukebox_volume))
		set_volume(jukebox_volume / 100)

	// Enable the hidden skin element so its BROWSER actually loads our
	// assets — the 1x1 size keeps it invisible regardless of is-visible.
	winset(owner(), WINDOW_ID, "is-disabled=false;is-visible=true")
	rel_set(src, nameof(media_window), new /datum/tgui_window(owner(), WINDOW_ID))
	media_window.initialize(
		assets = list(get_asset_datum(/datum/asset/simple/tgui)),
	)

	tgui_interact(owner().mob)

/// The server is shutting down: the page starts its own automatic reconnect (MediaPlayer.tsx), so a client whose chat column page never
/// loaded still comes back. Logged per client, since the column page's own reconnect leaves no server-side trace either.
/datum/media_manager/proc/send_roundrestart() as null
	if(!owner() || !media_window)
		return
	log_tgui_lifecycle(owner(), "Round restart sent to the media panel page ([media_window.document_id], status [media_window.status]): it reconnects by itself.", window = media_window)
	media_window.send_message("roundrestart")

// Push a fresh state to the React side; it'll re-sync audio src/volume/time.
/datum/media_manager/proc/send_update() as null
	if(!owner())
		return
	MP_DEBUG(span_green("Sending update to mediapanel ([url], [(world.time - start_time) / 10], [volume * source_volume])..."))
	SStgui.update_uis(src)

/datum/media_manager/proc/push_music(targetURL as text, targetStartTime as num, targetVolume as num) as null
	if (url != targetURL || abs(targetStartTime - start_time) > 1 || abs(targetVolume - source_volume) > 0.1 /* 10% */)
		set_url(targetURL)
		set_start_time(targetStartTime)
		set_source_volume(CLAMP(targetVolume, 0, 1))
		send_update()

/datum/media_manager/proc/stop_music() as null
	push_music("", 0, 1)

/datum/media_manager/proc/update_volume(value as num) as null
	set_volume(value)
	send_update()

// Scan for media sources and use them.
/datum/media_manager/proc/update_music() as null
	var/targetURL = ""
	var/targetStartTime = 0
	var/targetVolume = 0

	if (forced || !owner() || !owner().mob)
		return

	var/area/A = get_area(owner().mob)
	if(!A)
		MP_DEBUG("client=[owner()], mob=[owner().mob] not in an area! loc=[owner().mob.loc].  Aborting.")
		stop_music()
		return
	var/obj/machinery/media/M = A.media_source()
	if(M && M.playing)
		targetURL = M.media_url
		targetStartTime = M.media_start_time
		targetVolume = M.volume
	push_music(targetURL, targetStartTime, targetVolume)

#ifdef DEBUG_MEDIAPLAYER
#undef DEBUG_MEDIAPLAYER
#undef MP_DEBUG
#endif



/// the media_source this refers to (a relation view: null once it is deleted).
/area/proc/media_source() as /obj/machinery/media
	return media_source

/// Client this is actually running in (a relation view: null once it is deleted).
/datum/media_manager/proc/owner() as /client
	return owner

/hook/roundend/proc/stop_all_media() as num
	log_world("Stopping all playing media...")
	// Stop all music.
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(M && M.client)
			M.stop_all_music()
	// The reboot waits out its own round-end delay, so the stop messages reach the clients first.
	return TRUE

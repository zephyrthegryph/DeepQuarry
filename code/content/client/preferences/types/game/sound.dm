// Legacy booleans are already the endpoints of the new gain range.
/datum/preference/numeric/volume/music_gain
	abstract_type = /datum/preference/numeric/volume/music_gain
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_identifier = PREFERENCE_PLAYER
	maximum = 1
	step = 0.01

/datum/preference/numeric/volume/music_gain/admin
	savefile_key = "SOUND_MIDI"

/datum/preference/numeric/volume/music_gain/lobby
	savefile_key = "SOUND_LOBBY"

/datum/preference/numeric/volume/music_gain/lobby/apply_to_client_updated(client/client, value as num)
	if(!istype(client?.mob, /mob/new_player) || !client.media)
		return
	if(value && !client.media.url)
		client.playtitlemusic()
	else
		client.media.send_update()

/datum/preference/toggle/play_mentorhelp_ping
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "SOUND_MENTORHELP"
	default_value = TRUE
	savefile_identifier = PREFERENCE_PLAYER

/// Staff only: mentors and admins hear the ping.
/datum/preference/toggle/play_mentorhelp_ping/is_accessible(datum/preferences/preferences)
	. = ..()
	if(!.)
		return
	return check_rights_for(preferences.client(), R_ADMIN|R_MOD|R_MENTOR)

// Volume channels
/datum/preference/volume_channels
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	savefile_key = "volume_channels"
	savefile_identifier = PREFERENCE_PLAYER

/datum/preference/volume_channels/pref_deserialize(input /*: list(text = num) */, datum/preferences/preferences)
	if(!islist(input))
		return list()

	for(var/channel in input)
		if(!(channel in GLOB.all_volume_channels))
			// Channel no longer exists, yeet
			input -= channel

	for(var/channel in GLOB.all_volume_channels)
		if(!(channel in input))
			input["[channel]"] = 1
		else
			input["[channel]"] = clamp(input["[channel]"], 0, 2)

	return input

/datum/preference/volume_channels/is_valid(value /*: list(text = num) */)
	return islist(value)

/datum/preference/volume_channels/create_default_value()
	return list()

/mob/proc/get_preference_volume_channel(volume_channel as text) as num
	if(!client)
		return 0
	return client.get_preference_volume_channel(volume_channel)

/client/proc/get_preference_volume_channel(volume_channel as text) as num
	if(!volume_channel || !prefs)
		return 1

	var/list/volume_channels /*: list(text = num) */ = prefs.read_preference(/datum/preference/volume_channels)
	return volume_channels["[volume_channel]"]

/// The product of the volume channel's setting and the master volume, from one read of the preference (each read copies the channels list; a sound was reading it twice a hearer).
/client/proc/get_sound_volume_factor(volume_channel as text) as num
	if(!prefs)
		return 1
	var/list/volume_channels /*: list(text = num) */ = prefs.read_preference(/datum/preference/volume_channels)
	var/factor = volume_channels["[VOLUME_CHANNEL_MASTER]"]
	if(volume_channel)
		factor *= volume_channels["[volume_channel]"]
	return factor

// Neat little volume adjuster thing in case you don't wanna touch preferences by hand you lazy fuck
/datum/volume_panel

CAPABILITIES(/datum/volume_panel)
	interface("VolumePanel", title = "Volume Panel", state = nameof(GLOB.tgui_always_state))
	ui_shape(volume_channels = map_of(schema_text(), num()))
	op("adjust_volume", ui_act("adjust_volume", arg("channel", schema_text(4096)), arg("vol", num())), then(PROC_REF(ui_act_adjust_volume)))

/// /datum/volume_panel's window data.
/datum/volume_panel/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	if(!user.client || !user.client.prefs)
		return list()

	var/list/data /*: list(text = list(text = num)) */ = list()
	data["volume_channels"] = user.client.prefs.read_preference(/datum/preference/volume_channels)
	return data

/datum/volume_panel/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user?.client?.prefs)
		return FALSE
	return TRUE

/datum/volume_panel/proc/ui_act_adjust_volume(datum/act/op/A, channel_arg as text, vol as num) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/datum/preferences/P = user.client.prefs
	var/list/volume_channels /*: list(text = num) */ = P.read_preference(/datum/preference/volume_channels)
	var/channel = channel_arg
	if(channel in volume_channels)
		volume_channels["[channel]"] = clamp(vol, 0, 2)
		P.write_preference_by_type(/datum/preference/volume_channels, volume_channels)
		return TRUE

/// Opens the volume mixer (the Game Preferences window's Volume Mixer button).
/client/proc/open_volume_panel() as null
	if(!volume_panel)
		rel_set(src, nameof(volume_panel), new /datum/volume_panel(src))

	volume_panel.tgui_interact(mob)

// Jukebox volume
/datum/preference/numeric/living/jukebox_volume
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "media_volume"
	savefile_identifier = PREFERENCE_PLAYER

	minimum = 0
	maximum = 100
	step = 1

/datum/preference/numeric/living/jukebox_volume/apply_to_client_updated(client/client, value as num)
	client?.media?.update_volume(value / 100)

/datum/preference/numeric/volume
	abstract_type = /datum/preference/numeric/volume
	minimum = 0
	maximum = 100

/datum/preference/numeric/volume/create_default_value()
	return maximum

/// Controls hearing instruments
/datum/preference/numeric/volume/sound_instruments
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "sound_instruments"
	savefile_identifier = PREFERENCE_PLAYER

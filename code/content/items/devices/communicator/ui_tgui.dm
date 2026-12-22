// Etc UI-only vars
/obj/item/communicator
	// Stuff for moving cameras
	var/turf/last_camera_turf
	// Stuff needed to render the map
	var/map_name as text|null
	var/atom/movable/screen/map_view/cam_screen
	var/list/cam_plane_masters //: list(/atom/movable/screen)
	var/atom/movable/screen/background/cam_background
	var/atom/movable/screen/skybox/local_skybox

CAPABILITIES(/obj/item/communicator)
	configure(atom_rules(description_fluff = "As a concept, a device that allows long-distance communication has existed for over five hundred years.  A device that can accomplish \
	that while in space, across star systems, and that the consumer can afford and use without training, is much more recent, and is thanks to the backbone \
	that is the Exonet.<br>\
	<br>\
	The Exonet is the predominant interstellar telecomm system, servicing trillions of devices across a large portion of human-controlled space.  \
	It is distributed by a massive network of telecommunication satellites, some privately owned and others owned by the systems' local governments, \
	that utilize FTL technologies to bounce data between satellites at speeds that would not be possible at sub-light technology.  This communicator \
	uses a protocol called Exonet Protocol Version 2, generally shortened to EPv2.<br>\
	<br>\
	EPv2 is the most common communications protocol in the Exonet, and was specifically designed for it.  It was designed to facilitate communication \
	between any device in a star system, and have the ability to forward interstellar requests at the root node of that system's Exonet.  \
	It is also built to cope with the reality that the numerous nodes in a system will likely have frequent outages.  The protocol allows for \
	up to 18,446,744,073,709,551,616 unique addresses, one of which is assigned to this device.", description_antag = "Electromagnetic pulses will cause the device to disconnect all linked communicators.  Turning off the Exonet node at the Telecomms \
	satellite will also accomplish this, but for all communicators on and near the station.  This may be needed to allow for a quiet kill or capture."))
	configure(obj_rules(show_messages = 1))
	drag_onto(PROC_REF(communicator_dropped))
	setup(PROC_REF(prepare_camera_connection))
	configure(item_worn(slots = SLOT_ID | SLOT_BELT))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	ref_many(nameof(communicating))
	ref_many(nameof(voice_requests))
	every(2 SECONDS, then(PROC_REF(communicator_step)), when_proc = PROC_REF(has_connections))
	after_init(5 SECONDS, then(PROC_REF(register_to_holder)))
	// alt-click ejects the loaded ID (a silicon's alt-click goes on to its own)
	op("remove_id", hand(), ungated(), gesture(GESTURE_ALT), label("Remove ID"), when(req_actor_kind(/mob/living/silicon, not = TRUE)), then(PROC_REF(interaction_alt)))
	// an ID updates the occupation, or goes into the slot
	op("scan_id", item(/obj/item/card/id), label("Scan ID"), then(PROC_REF(interaction_item)))
	// the old attack_self: the communicator's window
	op("open", in_hand(), label("Open"), then(PROC_REF(interaction_self)))
	// a ghost's view refreshes the device list, then the ghost's own click goes on
	op("view", observer(), label("View"), then(PROC_REF(communicator_observer_use)))
	owns_one(nameof(id), on_destroy = ON_DESTROY_SPILL)
	owns_one(nameof(cam_background), /atom/movable/screen/background)
	owns_one(nameof(cam_screen), /atom/movable/screen/map_view)
	owns_one(nameof(exonet), /datum/exonet_protocol)
	owns_one(nameof(local_skybox), /atom/movable/screen/skybox)
	owns_many(nameof(cam_plane_masters))
	owns_many(nameof(voice_mobs))
	owns_one(nameof(camera), starts = /obj/machinery/camera/communicator)
	interface("Communicator", state = nameof(GLOB.tgui_inventory_state))
	ui_shape(visible = bool(), targetAddress = schema_text(), targetAddressName = schema_text(), currentTab = int(), ring = bool(), note = schema_text(), flashlight = bool(), selfie_mode = bool(), owner = schema_text(), occupation = schema_text(), connectionStatus = int(), address = schema_text(), knownDevices = list_of(row(name = schema_text(), address = schema_text())), invitesSent = list_of(row(name = schema_text(), address = schema_text(), ref = num())), requestsReceived = list_of(row(name = schema_text(), address = schema_text(), ref = num())), voice_mobs = list_of(row(name = schema_text(), true_name = schema_text(), ref = num())), communicating = list_of(row(name = schema_text(), true_name = schema_text(), address = nullable(schema_text()), ref = num())), video_comm = nullable(num()), phone_video_comm = nullable(num()), imContacts = list_of(row(name = schema_text(), address = schema_text(), ref = num())), imList = list_of(row(address = schema_text(), to_address = schema_text(), im = schema_text())), time = schema_text(), homeScreen = list_of(row(module = schema_text(), icon = schema_text(), number = int())), weather = list_of(row(Planet = schema_text(), Time = schema_text(), Weather = schema_text(), Temperature = num(), High = num(), Low = num(), WindDir = schema_text(), WindSpeed = schema_text(), Forecast = schema_text())), aircontents = list_of(row(entry = schema_text(), val = num(), units = schema_text(), bad_low = num(), poor_low = num(), poor_high = num(), bad_high = num())), feeds = list_of(row(name = schema_text(), censored = bool(), author = schema_text(), messages = list_of(row(author = schema_text(), body = schema_text(), message_type = schema_text(), time_stamp = schema_text(), has_image = bool(), caption = nullable(schema_text()), index = int())), index = int())), latest_news = list_of(row(channel = schema_text(), author = schema_text(), body = schema_text(), message_type = schema_text(), time_stamp = schema_text(), has_image = bool(), caption = nullable(schema_text()), time = num(), index = int())), target_feed = nullable(row(name = schema_text(), censored = bool(), author = schema_text(), messages = list_of(row(author = schema_text(), body = schema_text(), message_type = schema_text(), time_stamp = schema_text(), has_image = bool(), caption = nullable(schema_text()), index = int())), index = int())), manifest = list_of(row(cat = schema_text(), elems = list_of(row(name = schema_text(), rank = schema_text(), active = schema_text())))), mapRef = schema_text())
	without("ui_open")
	op("rename", ui_act("rename"), asks(/datum/prompt/text/communicator/name, fields = list("default" = computed(PROC_REF(actor_name))), step = "name"), then(PROC_REF(ui_act_rename)))
	op("set_ringer_tone", ui_act("set_ringer_tone"), asks(/datum/prompt/text/communicator/ringtone, step = "tone"), then(PROC_REF(ui_act_set_ringer_tone)))
	op("add_hex", ui_act("add_hex", arg("add_hex", schema_text(4096))), then(PROC_REF(ui_act_add_hex)))
	op("write_target_address", ui_act("write_target_address", arg("val", schema_text(4096))), then(PROC_REF(ui_act_write_target_address)))
	op("dial", ui_act("dial", arg("dial", schema_text(4096))), then(PROC_REF(ui_act_dial)))
	op("decline", ui_act("decline", arg("decline", schema_ref(/atom))), then(PROC_REF(ui_act_decline)))
	op("message", ui_act("message", arg("message", schema_text(4096))), asks(/datum/prompt/text/communicator/text_message, step = "text"), then(PROC_REF(ui_act_message)))
	op("disconnect", ui_act("disconnect", arg("disconnect", schema_text(4096))), then(PROC_REF(ui_act_disconnect)))
	op("startvideo", ui_act("startvideo", arg("startvideo", schema_ref(/obj/item/communicator))), then(PROC_REF(ui_act_startvideo)))
	// Buttons the window sends that lost their ops in the conversion (it still shows them).
	op("endvideo", ui_act("endvideo", arg("endvideo", schema_text(4096), optional = TRUE)), then(PROC_REF(ui_act_endvideo)))
	op("hang_up", ui_act("hang_up"), then(PROC_REF(ui_act_hang_up)))
	op("toggle_ringer", ui_act("toggle_ringer"), then(PROC_REF(ui_act_toggle_ringer)))
	op("toggle_visibility", ui_act("toggle_visibility"), then(PROC_REF(ui_act_toggle_visibility)))
	op("clear_target_address", ui_act("clear_target_address"), then(PROC_REF(ui_act_clear_target_address)))
	op("copy", ui_act("copy", arg("copy", schema_text(4096))), then(PROC_REF(ui_act_copy)))
	op("copy_name", ui_act("copy_name", arg("copy_name", schema_text(4096))), then(PROC_REF(ui_act_copy_name)))
	op("switch_tab", ui_act("switch_tab", arg("switch_tab", num())), then(PROC_REF(ui_act_switch_tab)))
	op("edit", ui_act("edit"), asks(/datum/prompt/text/communicator/note, fields = list("title" = computed(PROC_REF(device_name)), "default" = computed(PROC_REF(note_default))), step = "note"), then(PROC_REF(ui_act_edit)))
	op("Light", ui_act("Light"), then(PROC_REF(ui_act_light)))
	op("newsfeed", ui_act("newsfeed", arg("newsfeed", num())), then(PROC_REF(ui_act_newsfeed)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(communicator_emp)))
	op("action_Reply", topic("action=Reply", arg("target", schema_ref(/obj/item/communicator), optional = TRUE)), asks(/datum/prompt/text/communicator_reply, fields = list("subject" = computed(PROC_REF(reply_subject)), "comm" = arg_of("target")), step = "message"), then(PROC_REF(topic_reply)))
	ref_one(nameof(video_source), /obj/machinery/camera/communicator)
	ref_one(nameof(node), /obj/machinery/exonet_node)
	ref_many(nameof(im_contacts))
	ref_many(nameof(known_devices))
	ref_one(nameof(last_camera_turf))
	ref_many(nameof(voice_invites))


// Proc: setup_tgui_camera()
// Parameters: None
// Description: This sets up all of the variables above to handle in-UI map windows.
/obj/item/communicator/proc/setup_tgui_camera() as null
	set_map_name("communicator_[REF(src)]_map")

	// Initialize map objects
	rel_set(src, nameof(cam_screen), new /atom/movable/screen/map_view)
	cam_screen.name = "screen"
	cam_screen.assigned_map = map_name
	cam_screen.del_on_map_removal = FALSE
	cam_screen.screen_loc = "[map_name]:1,1"

	for(var/atom/movable/screen/plane_master as anything in get_tgui_plane_masters())
		rel_add(src, nameof(cam_plane_masters), plane_master)

	for(var/atom/movable/screen/instance as anything in cam_plane_masters)
		instance.assigned_map = map_name
		instance.del_on_map_removal = FALSE
		instance.screen_loc = "[map_name]:CENTER"

	rel_set(src, nameof(local_skybox), new /atom/movable/screen/skybox())
	local_skybox.assigned_map = map_name
	local_skybox.del_on_map_removal = FALSE
	local_skybox.screen_loc = "[map_name]:CENTER,CENTER"

	rel_set(src, nameof(cam_background), new /atom/movable/screen/background)
	cam_background.assigned_map = map_name
	cam_background.del_on_map_removal = FALSE

// Proc: update_active_camera_screen()
// Parameters: None
// Description: This refreshes the camera location
/obj/item/communicator/proc/update_active_camera_screen(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(!video_source?.can_use())
		show_static()
		return

	var/newturf = get_turf(video_source)
	if(!is_on_same_plane_or_station(get_z(newturf), get_z(src)))
		show_static()
		return

	var/atom/container_atom = video_source.loc
	if(istype(container_atom, /obj/item/communicator))
		var/obj/item/communicator/communicator = container_atom
		if(communicator.selfie_mode)
			var/mob/target = get(communicator, /mob)
			if(istype(target))
				vis_set(cam_screen, list(target))
			else
				vis_set(cam_screen, list(communicator))
			cam_background.fill_rect(1, 1, 1, 1)
			cam_background.icon_state = "clear"
			local_skybox.set_sky_image(null)
			return

	// If we're not forcing an update for some reason and the cameras are in the same location,
	// we don't need to update anything.
	if(last_camera_turf() == newturf)
		return

	// We get a new turf in case they've moved in the last half decisecond (it's BYOND, it might happen)
	rel_set(src, nameof(last_camera_turf), get_turf(video_source))

	if(!is_on_same_plane_or_station(get_z(last_camera_turf()), get_z(src)))
		show_static()
		return

	var/list/visible_turfs /*: list(/turf) */ = list()
	var/list/visible_things /*: list(/atom) */ = view(video_range, last_camera_turf())
	for(var/turf/visible_turf in visible_things)
		visible_turfs += visible_turf

	vis_set(cam_screen, visible_turfs)
	cam_background.icon_state = "clear"
	cam_background.fill_rect(1, 1, (video_range * 2), (video_range * 2))

	var/image/deck_sky = SSskybox.ready().get_skybox(get_z(last_camera_turf()))
	local_skybox.set_sky_image(deck_sky)
	local_skybox.scale_to_view(video_range * 2)
	local_skybox.set_position("CENTER", "CENTER", (world.maxx>>1) - last_camera_turf().x, (world.maxy>>1) - last_camera_turf().y)

/obj/item/communicator/proc/show_static() as null
	vis_clear(cam_screen)
	cam_background.icon_state = "scanline2"
	cam_background.fill_rect(1, 1, (video_range * 2), (video_range * 2))
	local_skybox.set_sky_image(null)

// Proc: tgui_state()
// Parameters: User
// Description: This tells TGUI to only allow us to be interacted with while in a mob inventory.

// Proc: tgui_interact()
// Parameters: User, UI, Parent UI
// Description: This proc handles opening the UI. It's basically just a standard stub.

/obj/item/communicator/ui_prepare(mob/user, datum/tgui/ui)
	// Update the camera every SStgui tick in case it moves
	update_active_camera_screen()
	return TRUE

/obj/item/communicator/ui_opening(mob/user, datum/tgui/ui)
	// Register map objects
	user.client.register_map_obj(cam_screen)
	for(var/plane in cam_plane_masters)
		user.client.register_map_obj(plane)
	user.client.register_map_obj(local_skybox) // owned via local_skybox, not the plane list
	user.client.register_map_obj(cam_background)

// Proc: tgui_data()
// Parameters: User, UI, State
// Description: Uses a bunch of for loops to turn lists into lists of lists, so they can be displayed in nanoUI, then displays various buttons to the user.
/obj/item/communicator/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["visible"] = network_visibility
	data["targetAddress"] = target_address
	data["targetAddressName"] = target_address_name
	data["currentTab"] = selected_tab
	data["ring"] = ringer
	data["note"] = note
	data["flashlight"] = fon
	data["selfie_mode"] = selfie_mode
	var/list/merged_1 = ui_data_obj_item_communicator(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/communicator's window data.
/obj/item/communicator/proc/ui_data_obj_item_communicator(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	// this is the data which will be sent to the ui
	var/list/data = list()						//General nanoUI information
	var/list/communicators /*: list(list(text = null|text)) */ = list()			    //List of communicators
	var/list/invites /*: list(list(text = null|num|text)) */ = list()					//Communicators and ghosts we've invited to our communicator.
	var/list/requests /*: list(list(text = null|num|text)) */ = list()					//Communicators and ghosts wanting to go in our communicator.
	var/list/voices /*: list(list(text = null|num|text)) */ = list()					//Current /mob/living/voice s inside the device.
	var/list/connected_communicators /*: list(list(text = null|num|text)) */ = list()	//Current communicators connected to the device.

	var/list/im_contacts_ui /*: list(list(text = null|num|text)) */ = list()			//List of communicators that have been messaged.
	var/list/im_list_ui = list()				//List of messages.

	var/list/weather /*: list(list(text = null|num|text)) */ = list()
	var/list/modules_ui /*: list(list(text = num|text)) */ = list()				//Home screen info.

	//First we add other 'local' communicators.
	for(var/obj/item/communicator/comm in known_devices)
		if(comm.network_visibility && comm.exonet)
			communicators.Add(list(list(
				"name" = sanitize(comm.name),
				"address" = comm.exonet.address
			)))


	//Lists all the other communicators that we invited.
	for(var/obj/item/communicator/comm in voice_invites)
		if(comm.exonet)
			invites.Add(list(list(
				"name" = sanitize(comm.name),
				"address" = comm.exonet.address,
				"ref" = handle_of(comm)
			)))

	//Ghosts we invited.
	for(var/mob/observer/dead/O in voice_invites)
		if(O.exonet && O.client)
			invites.Add(list(list(
				"name" = sanitize("[O.client.prefs.read_preference(/datum/preference/name/real_name)]'s communicator"),
				"address" = O.exonet.address,
				"ref" = handle_of(O)
			)))

	//Communicators that want to talk to us.
	for(var/obj/item/communicator/comm in voice_requests)
		if(comm.exonet)
			requests.Add(list(list(
				"name" = sanitize(comm.name),
				"address" = comm.exonet.address,
				"ref" = handle_of(comm)
			)))

	//Ghosts that want to talk to us.
	for(var/mob/observer/dead/O in voice_requests)
		if(O.exonet && O.client)
			requests.Add(list(list(
				"name" = sanitize("[O.client.prefs.read_preference(/datum/preference/name/real_name)]'s communicator"),
				"address" = O.exonet.address,
				"ref" = handle_of(O)
			)))

	//Now for all the voice mobs inside the communicator.
	FOR_REAL_CONTENTS(var/mob/living/voice/voice, src)
		voices.Add(list(list(
			"name" = sanitize("[voice.name]'s communicator"),
			"true_name" = sanitize(voice.name),
			"ref" = handle_of(voice),
		)))

	//Finally, all the communicators linked to this one.
	for(var/obj/item/communicator/comm in communicating)
		connected_communicators.Add(list(list(
			"name" = sanitize(comm.name),
			"true_name" = sanitize(comm.name),
			"address" = comm.exonet?.address,
			"ref" = handle_of(comm),
		)))

	//Devices that have been messaged or recieved messages from.
	for(var/obj/item/communicator/comm in im_contacts)
		if(comm.exonet)
			im_contacts_ui.Add(list(list(
				"name" = sanitize(comm.name),
				"address" = comm.exonet.address,
				"ref" = handle_of(comm)
			)))

	for(var/mob/observer/dead/ghost in im_contacts)
		if(ghost.exonet)
			im_contacts_ui.Add(list(list(
				"name" = sanitize(ghost.name),
				"address" = ghost.exonet.address,
				"ref" = handle_of(ghost)
			)))

	for(var/obj/item/integrated_circuit/input/EPv2/CIRC in im_contacts)
		if(CIRC.exonet && CIRC.assembly())
			im_contacts_ui.Add(list(list(
				"name" = sanitize(CIRC.assembly().name),
				"address" = CIRC.exonet.address,
				"ref" = handle_of(CIRC)
			)))

	//Actual messages.
	for(var/I in im_list)
		im_list_ui.Add(list(list(
			"address" = I["address"],
			"to_address" = I["to_address"],
			"im" = I["im"]
		)))

	//Weather reports.
	for(var/datum/planet/planet in planets_planets())
		if(planet.weather_holder && planet.weather_holder.current_weather)
			var/list/W /*: list(text = null|num|text) */ = list(
				"Planet" = planet.name,
				"Time" = planet.current_time.show_time("hh:mm"),
				"Weather" = planet.weather_holder.current_weather.name,
				"Temperature" = planet.weather_holder.temperature - T0C,
				"High" = planet.weather_holder.current_weather.temp_high - T0C,
				"Low" = planet.weather_holder.current_weather.temp_low - T0C,
				"WindDir" = planet.weather_holder.wind_dir ? dir2text(planet.weather_holder.wind_dir) : "None",
				"WindSpeed" = planet.weather_holder.wind_speed ? "[planet.weather_holder.wind_speed > 2 ? "Severe" : "Normal"]" : "None",
				"Forecast" = english_list(planet.weather_holder.forecast, and_text = "&#8594;", comma_text = "&#8594;", final_comma_text = "&#8594;") // Unicode RIGHTWARDS ARROW.
				)
			weather.Add(list(W))

	//Modules for homescreen.
	for(var/list/R /*: list(text = num|text) */ in modules)
		modules_ui.Add(list(R))

	data["owner"] = owner ? owner : "Unset"
	data["occupation"] = occupation ? occupation : "Swipe ID to set."
	data["connectionStatus"] = get_connection_to_tcomms()
	data["address"] = exonet?.address || "Unallocated"
	data["knownDevices"] = communicators
	data["invitesSent"] = invites
	data["requestsReceived"] = requests
	data["voice_mobs"] = voices
	data["communicating"] = connected_communicators
	data["video_comm"] = video_source ? handle_of(video_source.loc) : null
	data["phone_video_comm"] = data["video_comm"] // the phone tab's Stop Video button shows on the contact this matches
	data["imContacts"] = im_contacts_ui
	data["imList"] = im_list_ui
	data["time"] = stationtime2text()
	data["homeScreen"] = modules_ui
	data["weather"] = weather
	data["aircontents"] = src.analyze_air()
	data["feeds"] = compile_news(user)
	data["latest_news"] = get_recent_news()
	if(newsfeed_channel)
		data["target_feed"] = data["feeds"][newsfeed_channel]
	else
		data["target_feed"] = null

	return data

// Proc: ui_static_data()
// Parameters: User, UI, State
// Description: Just like tgui_data, except it only gets called once when the user opens the UI, not every tick.
/obj/item/communicator/ui_static_data(datum/act/eval/A)
	var/list/data = ..()
	// Update manifest'
	if(GLOB.data_core)
		GLOB.data_core.get_manifest_list()
	data["manifest"] = GLOB.PDA_Manifest
	data["mapRef"] = map_name
	return data

// Proc: tgui-act()
// Parameters: 4 (standard tgui_act arguments)
// Description: Responds to UI button presses.
/datum/prompt/text/communicator
	usable_state = "default"
	timeout = 0

/datum/prompt/text/communicator/name
	name_text = TRUE
	title = "Communicator"
	question = "Please enter your name."
	encode = FALSE

/datum/prompt/text/communicator/ringtone
	title = "Ringer"
	question = "Set Ringer Tone"

/datum/prompt/text/communicator/text_message
	title = "Text Message"
	question = "Enter your message."
	encode = FALSE

/// The note's text (an empty answer clears it).
/datum/prompt/text/communicator/note
	question = "Please enter message"
	multiline = TRUE

/obj/item/communicator/proc/actor_name(datum/act/op/A) as text
	return A.actor?.name

/obj/item/communicator/proc/device_name(datum/act/op/A) as text
	return name

/obj/item/communicator/proc/note_default(datum/act/op/A) as text
	return notehtml

/obj/item/communicator/proc/ui_act_rename(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/new_name = sanitizeSafe(A.step_value("name"))
	if(new_name)
		register_device(new_name)
	return TRUE

/obj/item/communicator/proc/ui_act_toggle_ringer(datum/act/op/A) as num
	add_fingerprint(A.actor)
	set_ringer(!ringer)
	return OP_OK

/obj/item/communicator/proc/ui_act_set_ringer_tone(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/tone = A.step_value("tone")
	if(tone)
		ttone = text_or_null(tone)
	return TRUE

/obj/item/communicator/proc/ui_act_add_hex(datum/act/op/A, add_hex as text) as num
	add_fingerprint(A.actor)
	. = TRUE
	var/hex = add_hex
	add_to_EPv2(hex)

/obj/item/communicator/proc/ui_act_write_target_address(datum/act/op/A, val as text) as num
	add_fingerprint(A.actor)
	. = TRUE
	set_target_address(sanitizeSafe(val))

/obj/item/communicator/proc/ui_act_dial(datum/act/op/A, dial as text) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	. = TRUE
	if(!get_connection_to_tcomms())
		to_chat(user, span_danger("Error: Cannot connect to Exonet node."), type = MESSAGE_TYPE_WARNING)
		return FALSE
	var/their_address = dial
	exonet.send_message(their_address, "voice")

/obj/item/communicator/proc/ui_act_decline(datum/act/op/A, decline_arg /*: /atom */) as num
	add_fingerprint(A.actor)
	. = TRUE
	var/atom/decline = decline_arg
	if(decline)
		del_request(decline)

/obj/item/communicator/proc/ui_act_message(datum/act/op/A, message as text) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	if(!get_connection_to_tcomms())
		to_chat(user, span_danger("Error: Cannot connect to Exonet node."), type = MESSAGE_TYPE_WARNING)
		return FALSE
	var/their_address = message
	var/text = sanitizeSafe(A.step_value("text"))
	if(!text)
		return TRUE
	exonet.send_message(their_address, "text", text)
	add_im_list(list(list("address" = exonet.address, "to_address" = their_address, "im" = text)))
	user.log_talk("(COMM: [src]) sent \"[text]\" to [exonet.get_atom_from_address(their_address)]", LOG_PDA)
	var/obj/item/communicator/comm = exonet.get_atom_from_address(their_address)
	to_chat(user, span_notice("[icon2html(src, user.client)] Sent message to [istype(comm, /obj/item/communicator) ? comm.owner : comm.name], <b>\"[text]\"</b> (<a href='byond://?src=[REF(src)];action=Reply;target=[REF(exonet.get_atom_from_address(comm.exonet.address))]'>Reply</a>)"))
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(M.stat == DEAD && M.client)
			if(isnewplayer(M) || STATE_GET(M, mob_misc, forbid_seeing_deadchat))
				continue
			if(exonet.get_atom_from_address(their_address) == M)
				continue
			M.show_message("Comm IM - [src] -> [exonet.get_atom_from_address(their_address)]: [text]")
	return TRUE

/obj/item/communicator/proc/ui_act_disconnect(datum/act/op/A, disconnect as text) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	. = TRUE
	var/name_to_disconnect = disconnect
	for(var/mob/living/voice/V in contents)
		if(name_to_disconnect == sanitize(V.name))
			close_connection(user, V, "[user] hung up")
	for(var/obj/item/communicator/comm in communicating)
		if(name_to_disconnect == sanitize(comm.name))
			close_connection(user, comm, "[user] hung up")

/obj/item/communicator/proc/ui_act_startvideo(datum/act/op/A, startvideo /*: /obj/item/communicator */) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	. = TRUE
	var/obj/item/communicator/comm = startvideo
	if(comm)
		connect_video(user, comm)

/obj/item/communicator/proc/ui_act_copy(datum/act/op/A, copy as text) as num
	add_fingerprint(A.actor)
	. = TRUE
	set_target_address(copy)

/obj/item/communicator/proc/ui_act_copy_name(datum/act/op/A, copy_name as text) as num
	add_fingerprint(A.actor)
	. = TRUE
	set_target_address_name(copy_name)

/obj/item/communicator/proc/ui_act_switch_tab(datum/act/op/A, switch_tab as num) as num
	add_fingerprint(A.actor)
	. = TRUE
	set_selected_tab(switch_tab)

/obj/item/communicator/proc/ui_act_edit(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/n = sanitizeSafe(A.step_value("note"), extra = 0)
	if(n)
		set_note(html_decode(n))
		notehtml = note
		set_note(replacetext(note, "\n", "<br>"))
	else
		set_note("")
		notehtml = note
	return TRUE

/obj/item/communicator/proc/ui_act_light(datum/act/op/A) as num
	add_fingerprint(A.actor)
	. = TRUE
	set_fon(!fon)
	set_glow(src, GLOW(fon * flum, null, null))

/obj/item/communicator/proc/ui_act_newsfeed(datum/act/op/A, newsfeed as num) as num
	add_fingerprint(A.actor)
	. = TRUE
	set_newsfeed_channel(newsfeed)

/// Relation view: last camera turf (reads null once it is gone).
/obj/item/communicator/proc/last_camera_turf() as /turf
	return last_camera_turf

/// Stop Video: ends the video feed, whichever contact it came from.
/obj/item/communicator/proc/ui_act_endvideo(datum/act/op/A, endvideo as text) as num
	add_fingerprint(A.actor)
	if(video_source)
		end_video("[A.actor] ended the video call")
	return OP_OK

/// Hang Up: closes every call (ghost callers and other communicators).
/obj/item/communicator/proc/ui_act_hang_up(datum/act/op/A) as num
	add_fingerprint(A.actor)
	if(video_source)
		end_video()
	close_connection(A.actor, null, "[A.actor] hung up")
	return OP_OK

/// Hides or shows this communicator in the directory other communicators list.
/obj/item/communicator/proc/ui_act_toggle_visibility(datum/act/op/A) as num
	add_fingerprint(A.actor)
	set_network_visibility(!network_visibility)
	return OP_OK

/obj/item/communicator/proc/ui_act_clear_target_address(datum/act/op/A) as num
	add_fingerprint(A.actor)
	set_target_address("")
	return OP_OK

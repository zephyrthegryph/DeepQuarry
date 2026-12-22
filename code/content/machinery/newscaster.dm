//##############################################
//################### NEWSCASTERS BE HERE! ####
//###-Agouri###################################

/datum/feed_message
	var/author ="" as text
	var/title as text|null
	var/body ="" as text
	var/message_type ="Story" as text
	var/datum/feed_channel/parent_channel
	var/is_admin_message = 0 as num
	var/img = null //: /file|/icon|null
	var/caption = "" as text
	var/time_stamp = "" as text
	var/backup_body = "" as text
	var/backup_author = "" as text
	var/backup_img = null //: /file|/icon|null
	var/backup_caption = "" as text
	var/post_time = 0 as num

CAPABILITIES(/datum/feed_message)
	ref_one(nameof(parent_channel), /datum/feed_channel)

/datum/feed_channel
	var/channel_name="" as text
	var/list/datum/feed_message/messages = list() // ALLOW(instance_list): d: newscaster channel posts
	var/locked=0 as num
	var/author="" as text
	var/backup_author="" as text
	var/censored=0 as num
	var/is_admin_channel=0 as num
	var/updated = 0 as num
	var/announcement = "" as text

CAPABILITIES(/datum/feed_channel)
	owns_many(nameof(messages))

/datum/feed_message/proc/clear() as null
	set_author("")
	set_body("")
	set_caption("")
	set_img(null)
	set_time_stamp("")
	src.backup_body = ""
	set_backup_author("")
	src.backup_caption = ""
	src.backup_img = null
	parent_channel().update()

/datum/feed_channel/proc/update() as null
	STAMP(src, updated, CLOCK_WORLD)

/datum/feed_channel/proc/clear() as null
	set_channel_name("")
	rel_set(src, nameof(messages), list())
	set_locked(0)
	set_author("")
	src.backup_author = ""
	set_censored(0)
	set_is_admin_channel(0)
	src.announcement = ""
	update()

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/feed_network)
// Built after the refresh queue (code/engine/change/refresh.dm): its constructor writes tracked vars, which queue a refresh.
GLOBAL_DATUM_INIT(news_network, /datum/feed_network, new) //The global news-network, which is coincidentally a global list.

/datum/feed_network
	var/list/datum/feed_channel/network_channels
	var/datum/feed_message/wanted_issue_owned

CAPABILITIES(/datum/feed_network)
	owns_one(nameof(wanted_issue_owned), /datum/feed_message)
	owns_many(nameof(network_channels), /datum/feed_channel)

/datum/feed_network/proc/CreateFeedChannel(channel_name as text, author as text, locked as num, adminChannel = 0 as num, announcement_message as text) as null
	var/datum/feed_channel/newChannel = new /datum/feed_channel
	newChannel.set_channel_name(channel_name)
	newChannel.set_author(author)
	newChannel.set_locked(locked)
	newChannel.set_is_admin_channel(adminChannel)
	if(announcement_message)
		newChannel.announcement = announcement_message
	else
		newChannel.announcement = "Breaking news from [channel_name]!"
	rel_add(src, nameof(network_channels), newChannel)

/datum/feed_network/proc/SubmitArticle(msg as text, author as text, channel_name as text, obj/item/photo/photo, adminMessage = 0 as num, message_type = "" as text, title as text) as null
	var/datum/feed_message/newMsg = new /datum/feed_message
	newMsg.set_author(author)
	newMsg.set_body(msg)
	newMsg.set_time_stamp("[stationtime2text()]")
	newMsg.is_admin_message = adminMessage
	if(title)
		newMsg.set_title(title)
	else
		newMsg.set_title("News Update")
	newMsg.set_post_time(round_duration_in_ds) // Should be almost universally unique
	if(message_type)
		newMsg.set_message_type(message_type)
	if(photo)
		newMsg.set_img(photo.img)
		newMsg.set_caption(text_or_null(photo.scribble))
	for(var/datum/feed_channel/FC in network_channels)
		if(FC.channel_name == channel_name)
			insert_message_in_channel(FC, newMsg) //Adding message to the network's appropriate feed_channel
			break

/datum/feed_network/proc/insert_message_in_channel(datum/feed_channel/FC, datum/feed_message/newMsg) as null
	rel_add(FC, nameof(FC.messages), newMsg)
	rel_set(newMsg, nameof(newMsg.parent_channel), FC)
	FC.update()
	alert_readers(FC.announcement)

/datum/feed_network/proc/alert_readers(annoncement as text) as null
	for(var/obj/machinery/newscaster/NEWSCASTER in REGISTRY_MEMBERS(REGISTRY_CASTERS))
		NEWSCASTER.newsAlert(annoncement)
	wanted_changed()

/obj/machinery/newscaster
	name = "newscaster"
	desc = "A standard newsfeed handler for use on commercial space stations. All the news you absolutely have no use for, in one place!"
	icon = 'icons/obj/terminals_vr.dmi'
	icon_state = "newscaster_normal"
	layer = ABOVE_WINDOW_LAYER
	vis_flags = VIS_HIDE // They have an emissive that looks bad in openspace due to their wall-mounted nature
	flags = WALL_ITEM
	var/ispowered = 1 as num //starts powered, changes with power_change()
	//var/list/datum/feed_channel/channel_list = list() //This list will contain the names of the feed channels. Each name will refer to a data region where the messages of the feed channels are stored.
	//OBSOLETE: We're now using a global news network
	var/paper_remaining = 15 as num
	var/securityCaster = 0 as num
		// 0 = Caster cannot be used to issue wanted posters
		// 1 = the opposite
	var/static/unit_no_cur = 0 as num //Each newscaster has a unit number
	var/unit_no as num|null
	//var/datum/feed_message/wanted //We're gonna use a feed_message to store data of the wanted person because fields are similar
	//var/wanted_issue = 0          //OBSOLETE
		// 0 = there's no WANTED issued, we don't need a special icon_state
		// 1 = Guess what.
	var/alert_delay = 500 as num
	var/alert = 0 as num
		// 0 = there hasn't been a news/wanted update in the last alert_delay
		// 1 = there has
	/// Will contain the name of the person who currently uses the newscaster
	var/scanned_user = "Unknown" as text //: text
	var/msg = "" as text                //Feed message
	var/title = "";				// Feed title
	var/datum/news_photo/photo_data = null
	var/channel_name = "" as text //the feed channel which will be receiving the feed, or being created
	var/c_locked=0 as num        //Will our new channel be locked to public submissions?
	var/hitstaken = 0 as num      //Death at 3 hits from an item with force>=15
	var/datum/feed_channel/viewing_channel
	anchored = TRUE
	var/obj/machinery/exonet_node/node
	// TGUI
	var/list/temp = null //: list(text = text)

CAPABILITIES(/obj/machinery/newscaster)
	configure(atom_rules(integrity_failure = 0.5))
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_NONE))
	setup(PROC_REF(allocate_unit_number))
	after_init(0, then(PROC_REF(connect_exonet)))
	after_init(0, then(PROC_REF(follow_wanted)))
	op("cleartemp", ui_act("cleartemp"), then(PROC_REF(ui_act_cleartemp)))
	op("set_channel_lock", ui_act("set_channel_lock"), then(PROC_REF(ui_act_set_channel_lock)))
	op("set_attachment", ui_act("set_attachment"),
		asks(/datum/prompt/choice, fields = list("question" = "Select image (numbered in order taken)", "title" = "Picture Choice", "choices" = computed(PROC_REF(photo_choices)), "timeout" = 0), step = "photo", when_proc = PROC_REF(asks_photo)),
		then(PROC_REF(ui_act_set_attachment)))
	owns_one(nameof(photo_data), /datum/news_photo)
	interface("Newscaster")
	ui_shape(user = schema_text(), wanted_issue = nullable(row(author = schema_text(), criminal = schema_text(), desc = schema_text(), img = nullable(schema_text()))), securityCaster = bool(), channels = list_of(row(admin = bool(), ref = int(), name = schema_text(), censored = bool())), photo_data = bool(), total_num = int(), active_num = int(), message_num = int(), viewing_channel = nullable(row(name = schema_text(), author = schema_text(), censored = bool(), messages = list_of(row(title = nullable(schema_text()), body = schema_text(), img = nullable(schema_text()), type = schema_text(), caption = nullable(schema_text()), author = schema_text(), timestamp = schema_text(), ref = int())), ref = int())), company = schema_text(), temp = nullable(row(text = schema_text(), style = schema_text())), channel_name = schema_text(), c_locked = bool(), msg = schema_text(), title = schema_text(), paper_remaining = int())
	op("set_channel_name", ui_act("set_channel_name", arg("val", schema_text(4096))), then(PROC_REF(ui_act_set_channel_name)))
	op("submit_new_channel", ui_act("submit_new_channel"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/yes_no/news_channel_create, fields = list("title" = "Network Channel Handler", "question" = "Please confirm Feed channel creation", "author" = computed(PROC_REF(channel_author)), "channel" = computed(PROC_REF(channel_prompt_name)), "locked" = computed(PROC_REF(channel_prompt_locked)), "timeout" = 0), when_proc = PROC_REF(channel_can_create)), then(PROC_REF(ui_act_submit_new_channel)))
	op("set_channel_receiving", ui_act("set_channel_receiving"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/choice, fields = list("title" = "Network Channel Handler", "question" = "Choose receiving Feed Channel", "choices" = computed(PROC_REF(receiving_channels)), "timeout" = 0)), then(PROC_REF(ui_act_set_channel_receiving)))
	op("set_new_message", ui_act("set_new_message"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/text, fields = list("title" = "Network Channel Handler", "question" = "Write your Feed story", "default" = "", "max_len" = MAX_MESSAGE_LEN, "multiline" = TRUE, "encode" = FALSE, "timeout" = 0)), then(PROC_REF(ui_act_set_new_message)))
	op("set_new_title", ui_act("set_new_title"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/text, fields = list("title" = "Network Channel Handler", "question" = "Enter your Feed title", "default" = "", "max_len" = MAX_KEYPAD_INPUT_LEN, "timeout" = 0)), then(PROC_REF(ui_act_set_new_title)))
	op("submit_new_message", ui_act("submit_new_message"), then(PROC_REF(ui_act_submit_new_message)))
	op("print_paper", ui_act("print_paper"), then(PROC_REF(ui_act_print_paper)))
	op("set_wanted_desc", ui_act("set_wanted_desc", arg("val", schema_text(4096))), then(PROC_REF(ui_act_set_wanted_desc)))
	op("submit_wanted", ui_act("submit_wanted"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/yes_no, fields = list("title" = "Network Security Handler", "question" = "Please confirm Wanted Issue change.", "yes_text" = "Confirm", "no_text" = "Cancel", "timeout" = 0), when_proc = PROC_REF(wanted_can_submit)), then(PROC_REF(ui_act_submit_wanted)))
	op("cancel_wanted", ui_act("cancel_wanted"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/yes_no, fields = list("title" = "Network Security Handler", "question" = "Please confirm Wanted Issue removal", "yes_text" = "Confirm", "no_text" = "Cancel", "timeout" = 0), when_proc = PROC_REF(wanted_can_remove)), then(PROC_REF(ui_act_cancel_wanted)))
	op("censor_channel_author", ui_act("censor_channel_author", arg("ref")), then(PROC_REF(ui_act_censor_channel_author)))
	op("censor_channel_story_author", ui_act("censor_channel_story_author", arg("ref")), then(PROC_REF(ui_act_censor_channel_story_author)))
	op("censor_channel_story_body", ui_act("censor_channel_story_body", arg("ref")), then(PROC_REF(ui_act_censor_channel_story_body)))
	op("toggle_d_notice", ui_act("toggle_d_notice", arg("ref")), then(PROC_REF(ui_act_toggle_d_notice)))
	op("show_channel", ui_act("show_channel", arg("show_channel")), then(PROC_REF(ui_act_show_channel)))
	op("open", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_open)))
	op("as_touch", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(TYPE_PROC_REF(/atom, op_as_touch)))
	display_disconnect_op()
	ref_one(nameof(viewing_channel), /datum/feed_channel)
	ref_one(nameof(node), /obj/machinery/exonet_node)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/newscaster)))

/obj/machinery/newscaster/security_unit                   //Security unit
	name = "Security Newscaster"
	securityCaster = 1

REGISTRY_MEMBERSHIP(/obj/machinery/newscaster, REGISTRY_CASTERS)

/obj/machinery/newscaster/proc/allocate_unit_number() as null
	set_unit_no(++unit_no_cur)

/// Joins the exonet node, once the map around it exists.
/obj/machinery/newscaster/proc/connect_exonet(datum/act/timer/A) as null
	rel_set(src, nameof(node), get_exonet_node())


/// TRUE while the network circulates a wanted issue: every caster shows it (set by the network, wanted_changed()).
/obj/machinery/newscaster/var/wanted_up = FALSE as num

/// What the caster shows: dark (and cracked) without power or broken; else the wanted notice, which hides everything else, or the normal
/// screen with the new-message alert and its cracks, lit while it is on.
/obj/machinery/newscaster/draw(datum/look/look)
	..()
	if(!ispowered || broken_now())
		look.state("newscaster_off")
		look.overlay("crack3", broken_now())
		return
	look.glow(GLOW(1.5, 1, "#00ff00"))
	if(wanted_up)
		look.state("newscaster_wanted")
		look.glow("newscaster_wanted_ov")
		return
	look.state("newscaster_normal")
	if(alert)
		look.glow("newscaster_alert")
	if(hitstaken > 0)
		look.overlay("crack[hitstaken]")
	look.glow("newscaster_normal_ov")

/// Shows the wanted issue the network circulates as the caster is made.
/obj/machinery/newscaster/proc/follow_wanted(datum/act/timer/A) as null
	set_wanted_up(!!GLOB.news_network?.wanted_issue())

/// The network's wanted issue went up or came down: every caster follows it.
/datum/feed_network/proc/wanted_changed() as null
	var/up = !!wanted_issue()
	for(var/obj/machinery/newscaster/NEWSCASTER in REGISTRY_MEMBERS(REGISTRY_CASTERS))
		NEWSCASTER.set_wanted_up(up)

/obj/machinery/newscaster/power_change()
	if(broken_now()) //Broken shit can't be powered.
		return
	. = ..()
	if(!power_lost())
		set_ispowered(1)
	else
		after(src, rand(0 SECONDS, 1.5 SECONDS), PROC_REF(lose_power))

/obj/machinery/newscaster/tgui_status(mob/user)
	if(!ispowered || (broken_now()))
		return STATUS_CLOSE
	. = ..()

/obj/machinery/newscaster/proc/interaction_open(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ispowered || (broken_now()))
		return OP_OK

	if(!node())
		rel_set(src, nameof(node), get_exonet_node())

	if(!node() || !node().on || !node().allow_external_newscasters)
		to_chat(user, span_danger("Error: Cannot connect to external content.  Please try again in a few minutes.  If this error persists, please \
		contact the system administrator."), type = MESSAGE_TYPE_WARNING)
		return OP_OK

	if(!user.IsAdvancedToolUser())
		return OP_OK

	tgui_interact(user)
	return OP_OK

/obj/machinery/newscaster/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

/**
 * Sets a temporary message to display to the user
 *
 * Arguments:
 * * text - Text to display, null/empty to clear the message from the UI
 * * style - The style of the message: (color name), info, success, warning, danger, virus
 */
/obj/machinery/newscaster/proc/show_temp(text = "" as text, style = "info" as text, update_now = FALSE as num) as null
	set_temp(list(text = text, style = style))
	if(update_now)
		SStgui.update_uis(src)

/obj/machinery/newscaster/ui_title(mob/user)
	return "Newscaster Unit #[unit_no]"

/obj/machinery/newscaster/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	// Main menu

	data["user"] = tgui_user_name(user)

	var/list/wanted_issue /*: list(text = null|num|text) */ = null
	if(GLOB.news_network.wanted_issue())
		wanted_issue = list(
			"author" = GLOB.news_network.wanted_issue().backup_author,
			"criminal" = GLOB.news_network.wanted_issue().author,
			"desc" = GLOB.news_network.wanted_issue().body,
			"img" = null
		)
		if(GLOB.news_network.wanted_issue().img)
			wanted_issue["img"] = icon2base64(GLOB.news_network.wanted_issue().img)

	data["wanted_issue"] = wanted_issue

	data["securityCaster"] = !!securityCaster

	var/list/network_channels /*: list(list(text = null|num|text)) */ = list()
	for(var/datum/feed_channel/FC in GLOB.news_network.network_channels)
		network_channels.Add(list(list(
			"admin" = FC.is_admin_channel,
			"ref" = handle_of(FC),
			"name" = FC.channel_name,
			"censored" = FC.censored,
		)))
	data["channels"] = network_channels

	// Creating Channels

	// Creating Messages
	// data["channel_name"] = channel_name
	data["photo_data"] = !!photo_data

	// Printing menu
	var/total_num = LAZYLEN(GLOB.news_network.network_channels)
	var/active_num = total_num
	var/message_num = 0
	for(var/datum/feed_channel/FC in GLOB.news_network.network_channels)
		if(!FC.censored)
			message_num += length(FC.messages)    //Dont forget, datum/feed_channel's var messages is a list of datum/feed_message
		else
			active_num--
	data["total_num"] = total_num
	data["active_num"] = active_num
	data["message_num"] = message_num

	// Viewing a specific channel
	var/list/viewing /*: list(text = list(list(text = null|num|text))|null|num|text) */ = null
	if(viewing_channel())
		var/list/messages /*: list(list(text = null|num|text)) */ = list()
		viewing = list(
			"name" = viewing_channel().channel_name,
			"author" = viewing_channel().author,
			"censored" = viewing_channel().censored,
			"messages" = messages,
			"ref" = handle_of(viewing_channel()),
		)
		if(!viewing_channel().censored)
			var/datum/feed_channel/viewed_channel = viewing_channel()
			for(var/datum/feed_message/M in viewed_channel.messages)
				var/list/msgdata /*: list(text = null|num|text) */ = list(
					"title" = M.title,
					"body" = M.body,
					"img" = null,
					"type" = M.message_type,
					"caption" = null,
					"author" = M.author,
					"timestamp" = M.time_stamp,
					"ref" = handle_of(M),
				)
				if(M.img)
					msgdata["img"] = icon2base64(M.img)
					msgdata["caption"] = M.caption

				messages.Add(list(msgdata))
	data["viewing_channel"] = viewing

	// Censorship
	data["company"] = using_map.company_name

	data["temp"] = temp
	data["channel_name"] = channel_name
	data["c_locked"] = c_locked
	data["msg"] = msg
	data["title"] = title
	data["paper_remaining"] = paper_remaining
	return data

/obj/machinery/newscaster/proc/ui_act_cleartemp(datum/act/op/A) as num
	set_temp(null)
	return OP_OK

/obj/machinery/newscaster/proc/ui_act_set_channel_name(datum/act/op/A, val as text) as num
	set_channel_name(sanitizeSafe(val, MAX_LNAME_LEN))
	return TRUE

/obj/machinery/newscaster/proc/ui_act_set_channel_lock(datum/act/op/A) as num
	set_c_locked(!c_locked)
	return OP_OK

/obj/machinery/newscaster/proc/ui_act_submit_new_channel(datum/act/op/A) as num
	if(A.answer)
		channel_creation_confirmed(A)
		return OP_OK
	var/mob/user = A.actor
	var/list/existing_authors /*: list(text) */ = list()
	for(var/datum/feed_channel/FC in GLOB.news_network.network_channels)
		if(FC.author == "\[REDACTED\]")
			existing_authors += FC.backup_author
		else
			existing_authors  +=FC.author
	var/check = 0
	for(var/datum/feed_channel/FC in GLOB.news_network.network_channels)
		if(FC.channel_name == channel_name)
			check = 1
			break
	var/our_user = tgui_user_name(user)
	if(channel_name == "" || channel_name == "\[REDACTED\]")
		show_temp("Error: Could not submit feed channel to network: Invalid Channel Name.", "danger", FALSE)
		return TRUE
	if(our_user == "Unknown")
		show_temp("Error: Could not submit feed channel to network: Channel author unverified.", "danger", FALSE)
		return TRUE
	if(check)
		show_temp("Error: Could not submit feed channel to network: Channel name already in use.", "danger", FALSE)
		return TRUE
	if(our_user in existing_authors)
		show_temp("Error: Could not submit feed channel to network: A feed channel already exists under your name.", "danger", FALSE)
		return TRUE

	channel_creation_confirmed(A)
	return TRUE

/obj/machinery/newscaster/proc/ui_act_set_channel_receiving(datum/act/op/A) as num
	receiving_channel_chosen(A)
	return OP_OK

/obj/machinery/newscaster/proc/ui_act_set_new_message(datum/act/op/A) as num
	story_written(A)
	return OP_OK

/obj/machinery/newscaster/proc/ui_act_set_new_title(datum/act/op/A) as num
	title_written(A)
	return OP_OK

/// The picture is asked of a silicon that holds no photo and has pictures saved.
/obj/machinery/newscaster/proc/asks_photo(datum/act/op/A) as num
	var/mob/living/silicon/S = A.actor
	return istype(S) && !istype(S.get_active_hand(), /obj/item/photo) && length(S.aiCamera?.aipictures)

/obj/machinery/newscaster/proc/photo_choices(datum/act/op/A) as /list /*returns: list(text)*/
	var/mob/living/silicon/S = A.actor
	return S.picture_choices()

/obj/machinery/newscaster/proc/ui_act_set_attachment(datum/act/op/A) as num
	AttachPhoto(A.actor, A.step_value("photo"))
	return OP_OK

/obj/machinery/newscaster/proc/ui_act_submit_new_message(datum/act/op/A) as num
	var/mob/user = A.actor
	var/our_user = tgui_user_name(user)
	if(msg == "" || msg == "\[REDACTED\]")
		show_temp("Error: Could not submit feed message to network: Invalid Message.", "danger", FALSE)
		return TRUE
	if(our_user == "Unknown")
		show_temp("Error: Could not submit feed message to network: Channel author unverified.", "danger", FALSE)
		return TRUE
	if(channel_name == "")
		show_temp("Error: Could not submit feed message to network: No feed channel selected.", "danger", FALSE)
		return TRUE
	if(title == "")
		show_temp("Error: Invalid Title.", "danger", FALSE)
		return TRUE

	var/image = photo_data ? photo_data.photo() : null
	feedback_inc("newscaster_stories",1)
	GLOB.news_network.SubmitArticle(msg, our_user, channel_name, image, 0, "", title)
	show_temp("Feed message created successfully.", "success", FALSE)
	return TRUE

/obj/machinery/newscaster/proc/ui_act_print_paper(datum/act/op/A) as num
	if(!paper_remaining)
		show_temp("Unable to print newspaper. Insufficient paper. Please notify maintenance personnel to refill machine storage.", "danger", FALSE)
		return TRUE

	print_paper()
	show_temp("Printing successful. Please receive your newspaper from the bottom of the machine.", "success", FALSE)
	return TRUE

/obj/machinery/newscaster/proc/ui_act_set_wanted_desc(datum/act/op/A, val as text) as num
	set_msg(sanitize(val))
	return TRUE

/obj/machinery/newscaster/proc/ui_act_submit_wanted(datum/act/op/A) as num
	if(A.answer)
		wanted_change_confirmed(A)
		return OP_OK
	var/mob/user = A.actor
	if(!securityCaster)
		return FALSE
	var/our_user = tgui_user_name(user)
	if(channel_name == "")
		show_temp("Error: Could not submit wanted issue to network: Invalid Criminal Name.", "danger", FALSE)
		return TRUE
	if(msg == "")
		show_temp("Error: Could not submit wanted issue to network: Invalid Description.", "danger", FALSE)
		return TRUE
	if(our_user == "Unknown")
		show_temp("Error: Could not submit wanted issue to network: Author unverified.", "danger", FALSE)
		return TRUE

	wanted_change_confirmed(A)
	return TRUE

/obj/machinery/newscaster/proc/ui_act_cancel_wanted(datum/act/op/A) as num
	if(A.answer)
		wanted_removal_confirmed(A)
		return OP_OK
	var/mob/user = A.actor
	if(!securityCaster)
		return FALSE
	if(GLOB.news_network.wanted_issue().is_admin_message)
		tgui_alert_async(user, "The wanted issue has been distributed by a [using_map.company_name] higherup. You cannot take it down.")
		return
	wanted_removal_confirmed(A)
	return TRUE

/obj/machinery/newscaster/proc/ui_act_censor_channel_author(datum/act/op/A, raw_ref as text) as num
	var/mob/user = A.actor
	if(!securityCaster)
		return FALSE
	var/datum/feed_channel/FC = ui_ref(raw_ref, null, /datum/feed_channel)
	if(!FC)
		return
	if(FC.is_admin_channel)
		tgui_alert_async(user, "This channel was created by a [using_map.company_name] Officer. You cannot censor it.")
		return
	if(FC.author != "\[REDACTED\]")
		FC.backup_author = FC.author
		FC.set_author("\[REDACTED\]")
	else
		FC.set_author(FC.backup_author)
	FC.update()
	return TRUE

/obj/machinery/newscaster/proc/ui_act_censor_channel_story_author(datum/act/op/A, raw_ref as text) as num
	var/mob/user = A.actor
	if(!securityCaster)
		return FALSE
	var/datum/feed_message/MSG = ui_ref(raw_ref, null, /datum/feed_message)
	if(!MSG)
		return
	if(MSG.is_admin_message)
		tgui_alert_async(user, "This message was created by a [using_map.company_name] Officer. You cannot censor its author.")
		return
	if(MSG.author != "\[REDACTED\]")
		MSG.set_backup_author(MSG.author)
		MSG.set_author("\[REDACTED\]")
	else
		MSG.set_author(MSG.backup_author)
	MSG.parent_channel().update()
	return TRUE

/obj/machinery/newscaster/proc/ui_act_censor_channel_story_body(datum/act/op/A, raw_ref as text) as num
	var/mob/user = A.actor
	if(!securityCaster)
		return FALSE
	var/datum/feed_message/MSG = ui_ref(raw_ref, null, /datum/feed_message)
	if(!MSG)
		return
	if(MSG.is_admin_message)
		tgui_alert_async(user, "This channel was created by a [using_map.company_name] Officer. You cannot censor it.")
		return
	if(MSG.body != "\[REDACTED\]")
		MSG.backup_body = MSG.body
		MSG.backup_caption = MSG.caption
		MSG.backup_img = MSG.img
		MSG.set_body("\[REDACTED\]")
		MSG.set_caption("\[REDACTED\]")
		MSG.set_img(null)
	else
		MSG.set_body(MSG.backup_body)
		MSG.set_caption(MSG.backup_caption)
		MSG.set_img(MSG.backup_img)

	MSG.parent_channel().update()
	return TRUE

/obj/machinery/newscaster/proc/ui_act_toggle_d_notice(datum/act/op/A, raw_ref as text) as num
	var/mob/user = A.actor
	if(!securityCaster)
		return FALSE
	var/datum/feed_channel/FC = ui_ref(raw_ref, null, /datum/feed_channel)
	if(!FC)
		return
	if(FC.is_admin_channel)
		tgui_alert_async(user, "This channel was created by a [using_map.company_name] Officer. You cannot place a D-Notice upon it.")
		return
	FC.set_censored(!FC.censored)
	FC.update()
	return TRUE

/obj/machinery/newscaster/proc/ui_act_show_channel(datum/act/op/A, show_channel as text) as num
	var/datum/feed_channel/FC = ui_ref(show_channel, null, /datum/feed_channel)
	rel_set(src, nameof(/obj/machinery/newscaster::viewing_channel), FC)
	return TRUE

/datum/prompt/yes_no/news_channel_create
	yes_text = "Confirm"
	no_text = "Cancel"
	var/author //: text|null
	var/channel //: text|null
	var/locked = FALSE as num

/// Prompt fields are sampled at opening, as the former request captured them.
/obj/machinery/newscaster/proc/channel_author(datum/act/op/A) as text
	return read_once(tgui_user_name(A.actor))

/obj/machinery/newscaster/proc/channel_prompt_name(datum/act/op/A) as text
	return read_once(channel_name)

/obj/machinery/newscaster/proc/channel_prompt_locked(datum/act/op/A) as num
	return read_once(c_locked)

/obj/machinery/newscaster/proc/channel_can_create(datum/act/op/A) as num
	var/name = read_once(channel_name)
	var/author = read_once(tgui_user_name(A.actor))
	if(name == "" || name == "\[REDACTED\]" || author == "Unknown")
		return FALSE
	for(var/datum/feed_channel/F in read_once(GLOB.news_network.network_channels))
		if(read_once(F.channel_name) == name || read_once(F.author == "\[REDACTED\]" ? F.backup_author : F.author) == author)
			return FALSE
	return TRUE

/obj/machinery/newscaster/proc/receiving_channels(datum/act/op/A) as /list /*returns: list(null|text)*/
	var/list/choices /*: list(null|text) */ = list()
	for(var/datum/feed_channel/F in read_once(GLOB.news_network.network_channels))
		if((!read_once(F.locked) || read_once(F.author) == read_once(scanned_user)) && !read_once(F.censored))
			choices += read_once(F.channel_name)
	return choices

/obj/machinery/newscaster/proc/wanted_can_submit(datum/act/op/A) as num
	return read_once(securityCaster) && read_once(channel_name) != "" && read_once(msg) != "" && read_once(tgui_user_name(A.actor)) != "Unknown"

/obj/machinery/newscaster/proc/wanted_can_remove(datum/act/op/A) as num
	return read_once(securityCaster) && !read_once(GLOB.news_network.wanted_issue()?.is_admin_message)

/obj/machinery/newscaster/proc/channel_creation_confirmed(datum/act/op/A) as null
	if(!A.answer || !A.answer.value)
		return
	var/datum/prompt/yes_no/news_channel_create/R = A.answer
	GLOB.news_network.CreateFeedChannel(R.channel, R.author, R.locked)
	show_temp("Feed channel [R.channel] created successfully.", "success", FALSE)
	SStgui.update_uis(src)

/obj/machinery/newscaster/proc/receiving_channel_chosen(datum/act/op/A) as null
	if(!A.answer)
		return
	var/new_channel_name = text_or_null(A.answer.value)
	set_channel_name(new_channel_name)
	SStgui.update_uis(src)

/obj/machinery/newscaster/proc/story_written(datum/act/op/A) as null
	if(!A.answer)
		return
	set_msg(sanitize(A.answer.value, MAX_MESSAGE_LEN, FALSE, FALSE, TRUE))
	SStgui.update_uis(src)

/obj/machinery/newscaster/proc/title_written(datum/act/op/A) as null
	if(!A.answer)
		return
	set_title(text_or_null(A.answer.value))
	SStgui.update_uis(src)

/obj/machinery/newscaster/proc/wanted_change_confirmed(datum/act/op/A) as null
	if(!A.answer || !A.answer.value)
		return
	var/mob/user = A.actor
	if(GLOB.news_network.wanted_issue())
		if(GLOB.news_network.wanted_issue() && GLOB.news_network.wanted_issue().is_admin_message)
			tgui_alert_async(user, "The wanted issue has been distributed by a [using_map.company_name] higherup. You cannot edit it.")
			return
		var/datum/feed_message/wanted = GLOB.news_network.wanted_issue()
		wanted.set_author(channel_name)
		wanted.set_body(msg)
		wanted.set_backup_author(scanned_user)
		if(photo_data)
			wanted.set_img(photo_data.photo().img)
		show_temp("Wanted issue for [channel_name] successfully edited.", "success", FALSE)
		SStgui.update_uis(src)
		return

	var/datum/feed_message/WANTED = new /datum/feed_message
	WANTED.set_author(channel_name)
	WANTED.set_body(msg)
	WANTED.set_backup_author(scanned_user) //I know, a bit wacky
	if(photo_data)
		WANTED.set_img(photo_data.photo().img)
	rel_set(GLOB.news_network, nameof(/datum/feed_network::wanted_issue_owned), WANTED)
	GLOB.news_network.alert_readers()
	show_temp("Wanted issue for [channel_name] is now in Network Circulation.", "success", FALSE)
	SStgui.update_uis(src)

/obj/machinery/newscaster/proc/wanted_removal_confirmed(datum/act/op/A) as null
	if(!A.answer || !A.answer.value)
		return
	if(GLOB.news_network.wanted_issue() && !GLOB.news_network.wanted_issue().is_admin_message)
		own_clear(GLOB.news_network, nameof(/datum/feed_network::wanted_issue_owned), OWN_DELETE)
		GLOB.news_network.wanted_changed()
		show_temp("Wanted issue taken down.", "success", FALSE)
		SStgui.update_uis(src)

/datum/news_photo
	var/is_synth = 0 as num
	var/obj/item/photo/photo

CAPABILITIES(/datum/news_photo)
	ref_one(nameof(photo), /obj/item/photo)

/datum/news_photo/New(obj/item/photo/p, synth as num)
	is_synth = synth
	rel_set(src, nameof(photo), p)

/// `picked_name`: the answer of the attachment op's picture question (a silicon's saved picture).
/obj/machinery/newscaster/proc/AttachPhoto(mob/user, picked_name) as null
	var/obj/item/photo/incoming
	if(istype(user.get_active_hand(), /obj/item/photo))
		incoming = user.get_active_hand()
		if(!own_bring_in(src, nameof(photo_data), incoming, null, user, TRUE, null, FALSE))
			return
	if(photo_data)
		if(!photo_data.is_synth)
			photo_data.photo().forceMove(src.loc)
			user.receive_news_photo(photo_data.photo())
		rel_clear(src, nameof(photo_data))

	if(incoming)
		rel_set(src, nameof(photo_data), new /datum/news_photo(incoming, 0))
	else
		var/obj/item/photo/selection = user.GetPicture(picked_name)
		if(!selection)
			return

		rel_set(src, nameof(photo_data), new /datum/news_photo(selection, 1))

////////////////////////////////////helper procs
/obj/machinery/newscaster/proc/tgui_user_name(mob/user) as text
	return user ? user.news_byline() : "Unknown"

/obj/machinery/newscaster/proc/scan_user(mob/living/user) as null
	if(ishuman(user))                       //User is a human
		var/mob/living/carbon/human/human_user = user
		var/obj/item/card/id/I = human_user.GetIdCard()
		if(I)
			scanned_user = GetNameAndAssignmentFromId(I)
		else
			scanned_user = "Unknown"
	else
		var/mob/living/silicon/ai_user = user
		scanned_user = "[ai_user.name] ([ai_user.job])"

/obj/machinery/newscaster/proc/print_paper() as null
	feedback_inc("newscaster_newspapers_printed",1)
	var/obj/item/newspaper/NEWSPAPER = new /obj/item/newspaper
	for(var/datum/feed_channel/FC in GLOB.news_network.network_channels)
		rel_add(NEWSPAPER, nameof(NEWSPAPER.news_content), FC) // the paper names the network's channels
	if(GLOB.news_network.wanted_issue())
		rel_set(NEWSPAPER, nameof(NEWSPAPER.important_message), GLOB.news_network.wanted_issue())
	NEWSPAPER.forceMove(get_turf(src))
	set_paper_remaining(paper_remaining - 1)
	return

/obj/machinery/newscaster/proc/newsAlert(news_call as text) as null
	if(!node() || !node().on || !node().allow_external_newscasters) //The messages will still be there once the connection returns.
		return
	var/turf/T = get_turf(src)
	if(news_call)
		for(var/mob/O in exterior_hearers(world.view-1, T))
			O.show_message(span_newscaster("<EM>[name]</EM> beeps, \"[news_call]\""),2)
		set_alert(1)
		after(src, 30 SECONDS, PROC_REF(clear_alert))
// playsound(src.loc, 'sound/machines/twobeep.ogg', 75, 1) // less peeps pls
	else
		for(var/mob/O in exterior_hearers(world.view-1, T))
			O.show_message(span_newscaster("<EM>[name]</EM> beeps, \"Attention! Wanted issue distributed!\""),2)
		play_sfx(src, SFX_MACHINES_WARNING_BUZZER, 1.5, vary = TRUE)
	return

/obj/machinery/newscaster/proc/lose_power() as null
	set_ispowered(0)

/obj/machinery/newscaster/proc/clear_alert() as null
	set_alert(0)

/// parent channel (a relation view: it reads null once the target is deleted).
/datum/feed_message/proc/parent_channel() as /datum/feed_channel
	return parent_channel

/// owns_one(): created for and owned by this holder; deleted with it.
/datum/feed_network/proc/wanted_issue() as /datum/feed_message
	return wanted_issue_owned

/// viewing channel (a relation view: it reads null once the target is deleted).
/obj/machinery/newscaster/proc/viewing_channel() as /datum/feed_channel
	return viewing_channel

/// node (a relation view: it reads null once the target is deleted).
/obj/machinery/newscaster/proc/node() as /obj/machinery/exonet_node
	return node

/// photo (a relation view: it reads null once the target is deleted).
/datum/news_photo/proc/photo() as /obj/item/photo
	return photo

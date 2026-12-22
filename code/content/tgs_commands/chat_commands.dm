/datum/tgs_chat_command/status
	name = "status"
	help_text = "Shows the current production server status"
	admin_only = FALSE

/datum/tgs_chat_command/status/Run(datum/tgs_chat_user/sender, params as text)
	var/counts = 0
	var/afks = 0
	var/active = 0
	var/bellied = 0
	var/map_name = "n/a"
	if(using_map && using_map.full_name)
		map_name = using_map.full_name

	for(var/client/C in GLOB.clients)
		counts++
		if(!(isnewplayer(C.mob) || istype(C.mob, /mob/observer)))
			if(C.mob && isbelly(C.mob.loc))
				bellied++
		if(C.is_afk())
			afks++
		else
			active++

	return "Current server status:\n**Web Manifest:** <http://manifest.chompstation13.net/>\n**Players:** [counts]\n**Active:** [active]\n**Bar Statues:** [afks]\n**Bellied:** [bellied]\n\n**Round Duration:** [roundduration2text()]\n**Current Map:** [map_name]"

/datum/tgs_chat_command/parsetest
	name = "parsetest"
	help_text = "Shows the current production server status"
	admin_only = FALSE

/datum/tgs_chat_command/parsetest/Run(datum/tgs_chat_user/sender, params as text)
	return new /datum/tgs_message_content("```You passed:[params]```")

/datum/tgs_chat_command/staffwho
	name = "staffwho"
	help_text = "Shows the current online staff count"
	admin_only = TRUE

/datum/tgs_chat_command/staffwho/Run(datum/tgs_chat_user/sender, params as text)
	var/message = "Current online staff:\n"

	var/list/admin_keys /*: list(text) */ = list()
	var/list/mod_keys /*: list(text) */ = list()
	var/list/dev_keys /*: list(text) */ = list()
	var/list/other_keys /*: list(text) */ = list()

	var/count = 0

	for(var/client/C in GLOB.admins)
		count++
		var/keymsg = "[C.key]"
		if(C.is_afk())
			keymsg += " (AFK)"
		else if(admin_fakekey(C))
			keymsg += " (Stealth)"
		else if(isobserver(C.mob))
			keymsg += " (Ghost)"
		else if(isnewplayer(C.mob))
			keymsg += " (Lobby)"
		else
			keymsg += " (Ingame)"

		if(check_rights_for(C, R_ADMIN) && check_rights_for(C, R_BAN)) // R_ADMIN and R_BAN apparently an admin makes
			admin_keys += keymsg

		else if(check_rights_for(C, R_ADMIN) && !(check_rights_for(C, R_SERVER))) // R_ADMIN but not R_SERVER makes a moderator
			mod_keys += keymsg

		else if(check_rights_for(C, R_SERVER)) // R_SERVER makes a dev
			dev_keys += keymsg

		else // No R_ADMIN&&R_BAN, R_ADMIN!R_BAN, R_SERVER, must be a GM or something
			other_keys += keymsg

	var/admin_msg = english_list(admin_keys, "-None-")
	var/mod_msg = english_list(mod_keys, "-None-")
	var/dev_msg = english_list(dev_keys, "-None-")
	var/other_msg = english_list(other_keys, "-None-")

	message += "**Admins:** [admin_msg]\n**Mods/GMs:** [mod_msg]\n**Devs:** [dev_msg]\n**Other:** [other_msg]\n**Total:** [count] online"
	return message

// ---------------------------------------------------------------- database commands
//
// A command that reads the database starts the read with sql_ask() (code/engine/io/db.dm) and returns null from Run(); its callback
// carries on, and the reply goes to the channel the command came from once the work is done (tgs_reply_when_ready()). A command that
// can answer at once (a bad argument, no database) returns its reply from Run() as usual. TGS drops the sender once Run() returns,
// so it is held here until the reply is sent.

/// Senders of commands waiting on a read, key -> sender (a declared keyed relation of GLOB), and when each started.
GLOBAL_ALIST_EMPTY(tgs_waiting_senders) //: alist(text = /datum/tgs_chat_user)
GLOBAL_ALIST_EMPTY(tgs_waiting_started) //: alist(text = null|num)
GLOBAL_VAR_INIT(tgs_waiting_seq, 0) //: num|null

/// Drops one waiting command's sender and its start time.
/proc/tgs_waiting_release(key as text) as null
	rel_add(GLOB, nameof(GLOB.tgs_waiting_senders), null, key)
	if(GLOB.tgs_waiting_started)
		GLOB.tgs_waiting_started -= key

/// Holds `sender` while this command's read is out; returns the key its callback finds the sender by.
/datum/tgs_chat_command/proc/tgs_hold_sender(datum/tgs_chat_user/sender) as text
	for(var/stale in GLOB.tgs_waiting_started) // a read dropped on the way never collects its sender
		if(TIME_NOW(CLOCK_WORLD) - GLOB.tgs_waiting_started[stale] > 10 MINUTES)
			tgs_waiting_release(stale)
	var/key = "[++GLOB.tgs_waiting_seq]"
	rel_add(GLOB, nameof(GLOB.tgs_waiting_senders), sender, key)
	GLOB.tgs_waiting_started[key] = TIME_NOW(CLOCK_WORLD)
	return key

/// The sender held under `key`, or null (the hold was dropped).
/datum/tgs_chat_command/proc/tgs_held_sender(key as text) as /datum/tgs_chat_user
	return GLOB.tgs_waiting_senders[key]

/// Sends `reply` (text or a tgs_message_content) to the channel the held command came from, and lets the sender go.
/datum/tgs_chat_command/proc/tgs_reply_when_ready(key as text, reply /*: /datum/tgs_message_content|text */) as null
	var/datum/tgs_chat_user/sender = GLOB.tgs_waiting_senders[key]
	tgs_waiting_release(key)
	if(!sender || isnull(reply))
		return
	var/datum/tgs_message_content/message = istext(reply) ? new /datum/tgs_message_content(reply) : reply
	world.TgsChatBroadcast(message, sender.channel ? list(sender.channel) : null)

GLOBAL_LIST_EMPTY(pending_discord_registrations) //: list(record(ckey = text, id = num|text, time = num))
/datum/tgs_chat_command/register
	name = "register"
	help_text = "Registers your chat username with your Byond username"
	admin_only = FALSE

/datum/tgs_chat_command/register/Run(datum/tgs_chat_user/sender, params as text)
	// Try to find if that ID is registered to someone already
	var/key = tgs_hold_sender(sender)
	sql_ask(src, "SELECT discord_id FROM erro_player WHERE discord_id = :discord_id", list("discord_id" = sender.id), PROC_REF(register_id_checked), key, params)
	return null

/datum/tgs_chat_command/register/proc/register_id_checked(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text, params as text) as null
	var/datum/tgs_chat_user/sender = tgs_held_sender(key)
	if(!sender)
		return
	var/list/registered_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "discord register: id lookup")
	if(length(registered_rows))
		tgs_reply_when_ready(key, "[sender.friendly_name], your Discord ID is already registered to a Byond username. Please contact an administrator if you changed your Byond username or Discord ID.")
		return
	var/key_to_find = "[ckey(params)]"

	// They didn't provide anything worth looking up.
	if(!length(key_to_find))
		tgs_reply_when_ready(key, "[sender.friendly_name], you need to provide your Byond username at the end of the command. It can be in 'key' format (with spaces and characters) or 'ckey' format (without spaces or special characters).")
		return

	// Try to find their client.
	var/client/user
	for(var/client/C in GLOB.clients)
		if(C.ckey == key_to_find)
			user = C
			break

	// Couldn't find them logged in.
	if(!user)
		tgs_reply_when_ready(key, "[sender.friendly_name], I couldn't find a logged-in user with the username of '[key_to_find]', which is what you provided after conversion to Byond's ckey format. Please connect to the game server and try again.")
		return

	sql_ask(src, "SELECT discord_id FROM erro_player WHERE ckey = :ckey", list("ckey" = key_to_find), PROC_REF(register_player_checked), key, key_to_find)

/datum/tgs_chat_command/register/proc/register_player_checked(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text, key_to_find as text) as null
	var/datum/tgs_chat_user/sender = tgs_held_sender(key)
	if(!sender)
		return
	var/list/player_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "discord register: player lookup for [key_to_find]")

	// We somehow found their client, BUT they don't exist in the database
	if(!length(player_rows))
		tgs_reply_when_ready(key, "[sender.friendly_name], the server's database is either not responding or there's no evidence you've ever logged in. Please contact an administrator.")
		return

	// We found them in the database, AND they already have a discord ID assigned
	var/list/player_row /*: list(list(num)|null|num|text) */ = player_rows[1]
	if(player_row[1])
		tgs_reply_when_ready(key, "[sender.friendly_name], it appears you've already registered your chat and game IDs. If you've changed game or chat usernames, please contact an administrator for help.")
		return

	// The client may have left while the lookup was out.
	var/client/user
	for(var/client/C in GLOB.clients)
		if(C.ckey == key_to_find)
			user = C
			break
	if(!user)
		tgs_reply_when_ready(key, "[sender.friendly_name], I couldn't find a logged-in user with the username of '[key_to_find]', which is what you provided after conversion to Byond's ckey format. Please connect to the game server and try again.")
		return

	// Okay. We found them, they're in the DB, and they have no discord ID set.
	var/message = span_notice("A request has been sent from Discord to validate your Byond username, by '[sender.friendly_name]' in '[sender.channel.friendly_name]'") + "\
	<br>" + span_warning("If you did not send this request, do not click the link below, and do notify an administrator in-game or on Discord ASAP.") + "\
	<br><a href='byond://?src=[REF(user)];discord_reg=[html_encode(sender.id)]'>Click Here</a> if you authorized this registration attempt. This link is valid for 10 minutes."
	to_chat(user, message)

	// To stifle href hacking
	GLOB.pending_discord_registrations.len++
	GLOB.pending_discord_registrations[GLOB.pending_discord_registrations.len] = list("ckey" = key_to_find, "id" = sender.id, "time" = world.realtime)

	tgs_reply_when_ready(key, "[sender.friendly_name], I've sent you a message in-game. Please verify your username there to complete your registration within 10 minutes.")

// Coin flip
/datum/tgs_chat_command/coinflip
	name = "flip"
	help_text = "babies first TGS command"
	admin_only = FALSE

/datum/tgs_chat_command/coinflip/Run(datum/tgs_chat_user/sender, params as text)
	var/x
	if(params != "tails" && params != "heads")
		return "```You need to guess!\n either heads or tails!```"
	if(prob(50))
		if(params == "tails")
			x = "correct"
		else
			x = "wrong"
		return "```Tails. [x]!```"

	if(params == "tails")
		x = "wrong"
	else
		x = "correct"
	return "```Heads. [x]!```"

/datum/tgs_chat_command/coinflip/alias
	name = "coin"

// Manifest
/datum/tgs_chat_command/manifest
	name = "manifest"
	help_text = "Shows the current crew manifest"
	admin_only = FALSE

/proc/ManifestToHtml() as null
	var/html = ""
	if(GLOB.data_core)
		html = GLOB.data_core.get_manifest(FALSE,TRUE,snowflake = TRUE)
	else
		html = span_bold("ERROR: NO DATACORE") //Could make the error more fancy later
	rustg_file_write(html,"[CONFIG_GET(string/nodebot_location)]\\html.html")

/datum/tgs_chat_command/manifest/Run(datum/tgs_chat_user/sender, params as text)
	if(CONFIG_GET(flag/nodebot_enabled))
		ManifestToHtml()
		return "http://manifest.chompstation13.net/"
	else
		var/outp = "Crew Manifest:"
		var/list/total /*: list(text) */ = list()
		if(GLOB.data_core)
			GLOB.data_core.get_manifest_list()
		for(var/list/item in GLOB.PDA_Manifest)
			outp += "\n__**[item["cat"]]:**__"
			for(var/list/person in item["elems"])
				var/output_string = "[person["name"]] -:- [person["rank"]]"
				total |= output_string
				outp += "\n[output_string]"

		return "**Total crew members:** [total.len]\n" + outp

// Discord ping
/datum/tgs_chat_command/discordping
	name = "discordping"
	help_text = "Pings the discord associated with the associated ckey"
	admin_only = TRUE

/datum/tgs_chat_command/discordping/Run(datum/tgs_chat_user/sender, params as text)
	var/key_to_find = "[ckey(params)]"

	// They didn't provide anything worth looking up.
	if(!length(key_to_find))
		return "[sender.friendly_name], you need to provide a Byond username at the end of the command. It can be in 'key' format (with spaces and characters) or 'ckey' format (without spaces or special characters)."

	var/key = tgs_hold_sender(sender)
	sql_ask(src, "SELECT discord_id FROM erro_player WHERE ckey = :t_ckey", list("t_ckey" = key_to_find), PROC_REF(discordping_found), key, key_to_find)
	return null

/datum/tgs_chat_command/discordping/proc/discordping_found(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text, key_to_find as text) as null
	var/datum/tgs_chat_user/sender = tgs_held_sender(key)
	if(!sender)
		return
	tgs_reply_when_ready(key, discordping_reply(sender, key_to_find, sql_answer_rows(result, error, "discord ping: lookup for [key_to_find]")))

/// The reply to a discordping: the ckey's discord, or why there is none.
/datum/tgs_chat_command/discordping/proc/discordping_reply(datum/tgs_chat_user/sender, key_to_find as text, list/ckey_rows /*: list(list(num|text|list(num)|null)) */) as text
	if(!length(ckey_rows))
		return "[sender.friendly_name], the server's database is either not responding or there's no such ckey in the database."

	var/list/ckey_row /*: list(list(num)|null|num|text) */ = ckey_rows[1]
	if(!ckey_row[1])
		return "[sender.friendly_name], [key_to_find] is in the database, but has no discord ID associated with them."
	var/discord_id = ckey_row[1]
	return "[key_to_find]'s discord is <@[discord_id]>"

/datum/tgs_chat_command/getkey
	name = "getkey"
	help_text = "Finds the key associated with a discord id"
	admin_only = TRUE

/datum/tgs_chat_command/getkey/Run(datum/tgs_chat_user/sender, params as text)
	if(!params)
		return "[sender.friendly_name], you need to provide a Discord ID at the end of the command. To obtain someone's Discord ID, you need to enable developer mode on discord, and then right click on their name and click Copy ID."

	var/key = tgs_hold_sender(sender)
	sql_ask(src, "SELECT ckey FROM erro_player WHERE discord_id = :t_discord", list("t_discord" = params), PROC_REF(getkey_found), key, params)
	return null

/datum/tgs_chat_command/getkey/proc/getkey_found(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text, params as text) as null
	var/datum/tgs_chat_user/sender = tgs_held_sender(key)
	if(!sender)
		return
	tgs_reply_when_ready(key, getkey_reply(sender, params, sql_answer_rows(result, error, "discord getkey: lookup for [params]")))

/// The reply to a getkey: the ckey of the discord id, or why there is none.
/datum/tgs_chat_command/getkey/proc/getkey_reply(datum/tgs_chat_user/sender, params as text, list/discord_rows /*: list(list(num|text|list(num)|null)) */) as text
	if(!length(discord_rows))
		return "[sender.friendly_name], the server's database is either not responding or there's no such Discord ID in the database."

	var/list/discord_row /*: list(list(num)|null|num|text) */ = discord_rows[1]
	var/user_key = discord_row[1]
	return "<@[params]>'s ckey is [user_key]"

/datum/tgs_chat_command/vore
	name = "vore"
	help_text = "vore"
	admin_only = FALSE

/datum/tgs_chat_command/vore/Run(datum/tgs_chat_user/sender, params as text)
	return "vore"

// - FAX
/datum/tgs_chat_command/readfax
	name = "readfax"
	help_text = "Reads a fax with specified faxid"
	admin_only = TRUE

/datum/tgs_chat_command/readfax/Run(sender /*: /datum/tgs_chat_user */, params as text)
	var/list/all_params /*: list(text) */ = splittext(params, " ")
	if(!LAZYLEN(all_params))
		return "```Invalid command, missing fax id```"
	var/faxid = all_params[1]
	if(!all_params[1] || !fexists("[CONFIG_GET(string/fax_export_dir)]/fax_[faxid].html"))
		return "I'm sorry Dave, I'm afraid I can't do that"
	var/faxmsg = file2text("[CONFIG_GET(string/fax_export_dir)]/fax_[faxid].html")
	return "FAX: ```[strip_html_properly(faxmsg)]```"

// Reply to admin tickets
/datum/tgs_chat_command/ticketreply
	name = "ticket"
	help_text = "allows admins to reply to open tickets. Usage: ticket id \[reply, reject, icissue, close, resolve, handle, reopen\] message"
	admin_only = TRUE

/datum/tgs_chat_command/ticketreply/Run(datum/tgs_chat_user/sender, params as text)
	var/list/message_as_list /*: list(text) */ = splittext(params, " ")
	if(!LAZYLEN(message_as_list))
		return "```Invalid command usage: ticket id \[reply, reject, icissue, close, resolve, handle, reopen\] message```"

	var/id = text2num(message_as_list[1])
	if(!isnum(id))
		return "```First param must be the ticket ID.```"
	message_as_list.Cut(1, 2)
	if(!LAZYLEN(message_as_list))
		return "```Invalid command usage: ticket id \[reply, reject, icissue, close, resolve, handle, reopen\] message```"

	var/action = message_as_list[1]
	message_as_list.Cut(1, 2)

	if(!LAZYLEN(message_as_list) && action == "reply")
		return "```Invalid command usage: ticket id \[reply, reject, icissue, close, resolve, handle, reopen\] message```"

	if(!(action in list("reply", "reject", "icissue", "close", "resolve", "handle", "reopen")))
		return "```Invalid command usage: ticket id \[reply, reject, icissue, close, resolve, handle, reopen\] message```"

	var/text_message
	if(LAZYLEN(message_as_list))
		text_message = message_as_list.Join(" ")

	var/datum/ticket/found
	if(action == "reopen")
		for(var/datum/ticket/ticket in GLOB.tickets.closed_tickets)
			if(ticket.id == id)
				found = ticket
		if(!found)
			return "```Ticket with id #[id] was not found in closed tickets!```"
	else
		for(var/datum/ticket/ticket in GLOB.tickets.active_tickets)
			if(ticket.id == id)
				found = ticket
		if(!found)
			return "```Ticket with id #[id] was not found in active tickets!```"

	if(text_message)
		to_chat(found.initiator(), span_admin_pm_warning("Admin PM from-" + span_bold("Discord Relay") + ": [text_message]"))
		found.AddInteraction("Discord Relay: [text_message]")
	switch(action)
		if("reject")
			found.Reject("Remote (Discord)")
		if("icissue")
			found.ICIssue("Remote (Discord)")
		if("close")
			found.Close("Remote (Discord)")
		if("resolve")
			found.Resolve("Remote (Discord)")
		if("handle")
			found.HandleIssue("Remote (Discord)")
		if("reopen")
			found.Reopen("Remote (Discord)")
	return "Ticket command ([action]) sent!"

// Remote smite
/datum/tgs_chat_command/remote_smite
	name = "smite"
	help_text = "allows admins to remotely smite players. Usage: smite \[bsa, lightning, pie, gib, dust\] name"
	admin_only = TRUE

/datum/tgs_chat_command/remote_smite/Run(datum/tgs_chat_user/sender, params as text)
	var/list/message_as_list /*: list(text) */ = splittext(params, " ")
	if(!LAZYLEN(message_as_list))
		return "```Invalid command usage: smite \[bsa, lightning, pie, gib, dust\] name```"
	var/smite_name = message_as_list[1]
	if(!istext(smite_name))
		return "```First param must be the smite name.```"

	message_as_list.Cut(1, 2)
	if(!LAZYLEN(message_as_list))
		return "```Invalid command usage: smite \[bsa, lightning, pie, gib, dust\] name```"

	var/player_name = message_as_list.Join(" ")
	var/mob/living/real_target
	for(var/mob/living/target in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(target.real_name == player_name)
			real_target = target
			break

	if(!real_target)
		return "Smite [smite_name] failed to find player ([player_name]), validate their name and try again."

	switch(smite_name)
		if("bsa")
			bluespace_artillery(real_target)
		if("lightning")
			var/turf/T = get_step(get_step(real_target, NORTH), NORTH)
			T.Beam(real_target, icon_state="lightning[rand(1,12)]", time = 5)
			real_target.electrocute_act(75,def_zone = BP_HEAD)
			act_message(real_target, null, others = span_danger("%U% is struck by lightning!"))
		if("pie")
			new/obj/effect/decal/cleanable/pie_smudge(get_turf(real_target))
			play_sfx(real_target, SFX_EFFECTS_SLIME_SQUISH, 2, extrarange = get_rand_frequency(), falloff = 5)
			real_target.status_at_least(STAT_WEAKENED, 1)
			act_message(real_target, null, others = span_danger("%U% is struck by pie!"))
		if("gib")
			real_target.gib()
		if("dust")
			real_target.dust()
	return "Smite [smite_name] sent!"

#define VALID_ACTIONS list("add", "remove", "list", "help")
#define VALID_KINDS list("job", "species", "language", "robot")
#define VALID_USAGE "whitelist \[[list2text(VALID_ACTIONS, ", ")]\] \[[list2text(VALID_KINDS, ", ")]\] <ckey> (role)"
/datum/tgs_chat_command/whitelist
	name = "whitelist"
	help_text = "allows the management of player whitelists.\nUsage: whitelist \[add, remove, list\] \[job, species, language, robot\] <ckey> (role)"
	admin_only = TRUE

/datum/tgs_chat_command/whitelist/Run(datum/tgs_chat_user/sender, params as text)
	var/list/message_as_list /*: list(text) */ = splittext(params, " ")
	var/datum/tgs_message_content/message = new("Invalid return message.")

	// Check if the command is valid
	if(!CONFIG_GET(flag/sql_enabled))
		message.set_text("```A database is required to be set up for this feature.```")
		return message

	if(!LAZYLEN(message_as_list))
		message.set_text("```Invalid command usage: [VALID_USAGE]```")
		return message

	var/action = message_as_list[1]
	if(!(action in VALID_ACTIONS))
		message.set_text("```First param must be a valid action.```")
		return message

	if(action == "help")
		var/list/whitelist_jobs /*: list(text) */ = list()
		for(var/datum/job/our_job in job_occupations())
			if(our_job.whitelist_only)
				whitelist_jobs += our_job.title
		var/list/whitelisted_language /*: list(text) */ = list()
		for(var/language, value in GLOB.all_languages)
			var/datum/language/current_lang = value
			if(current_lang.flags & WHITELISTED)
				whitelisted_language += language
		message.set_text("The following jobs, species, languages and robot modules have a whitelist:\nJobs: [english_list(whitelist_jobs)]\nSpecies: [english_list(GLOB.whitelisted_species)]\nLanguages: [english_list(whitelisted_language)]\nRobot Modules: [english_list(GLOB.whitelisted_module_types)]")
		return message

	message_as_list.Cut(1, 2)
	if(!LAZYLEN(message_as_list))
		message.set_text("```Invalid command usage: [VALID_USAGE]```")
		return message

	var/kind = message_as_list[1]
	if(!(kind in VALID_KINDS))
		message.set_text("```Second param must be a valid whitelist kind.```")
		return message
	message_as_list.Cut(1, 2)
	if(!LAZYLEN(message_as_list))
		message.set_text("```Invalid command usage: [VALID_USAGE]```")
		return message

	var/ckey = message_as_list[1]
	if(ckey != ckey(ckey))
		message.set_text("```Third param must be a valid ckey.```")
		return message

	// Role is not required for listing the roles of a ckey
	var/role
	if(action != "list")
		message_as_list.Cut(1, 2)
		if(!LAZYLEN(message_as_list))
			message.set_text("```Invalid command usage: [VALID_USAGE]```")
			return message

		role = message_as_list.Join(" ")
		if(!istext(role))
			message.set_text("```Fourth param must be a valid whitelist role.```")
			return message

	// Resolve the action
	switch(action)
		if("add")
			switch(kind)
				if("job")
					var/datum/job/job = SSjob.get_job(role)
					if(!job)
						message.set_text("Error, invalid job entered. Check spelling and capitalization.")
						return message
					if(!job.whitelist_only)
						message.set_text("Error, job \"[role]\" is not a whitelist job.")
						return message
				if("species")
					if(!(role in GLOB.playable_species))
						message.set_text("Error, invalid species entered. Check spelling and capitalization.")
						return message
					if(!(role in GLOB.whitelisted_species))
						message.set_text("Error, species \"[role]\" is not a whitelist species.")
						return message
				if("language")
					var/datum/language/chosen_language = GLOB.all_languages[role]
					if(!chosen_language)
						message.set_text("Error, invalid language entered. Check spelling and capitalization.")
						return message
					if(!(chosen_language.flags & WHITELISTED))
						message.set_text("Error, language \"[role]\" is not a whitelist language.")
						return message
				if("robot")
					if(!(role in GLOB.robot_modules))
						message.set_text("Error, invalid robot module entered. Check spelling and capitalization.")
						return message
					if(!(role in GLOB.whitelisted_module_types))
						message.set_text("Error, robot module \"[role]\" is not a whitelist robot module.")
						return message

			var/add_key = tgs_hold_sender(sender)
			sql_ask(src, "INSERT INTO [format_table_name("whitelist")] (ckey, kind, entry) VALUES (:ckey, :kind, :entry)", list("ckey" = ckey, "kind" = kind, "entry" = role), PROC_REF(whitelist_edit_done), add_key, action, kind, ckey, role)
			return null

		if("remove")
			var/remove_key = tgs_hold_sender(sender)
			sql_ask(src, "DELETE FROM [format_table_name("whitelist")] WHERE ckey = :ckey AND kind = :kind AND entry = :entry", list("ckey" = ckey, "kind" = kind, "entry" = role), PROC_REF(whitelist_edit_done), remove_key, action, kind, ckey, role)
			return null

		// Listing all whitelists for a specific ckey
		if("list")
			var/list_key = tgs_hold_sender(sender)
			sql_ask(src, "SELECT kind, entry FROM [format_table_name("whitelist")] WHERE ckey = :ckey", list("ckey" = ckey), PROC_REF(whitelist_listed), list_key, ckey)
			return null

	return message

/// A whitelist add or remove was written (or refused): the list is updated, the player told and the admins notified.
/datum/tgs_chat_command/whitelist/proc/whitelist_edit_done(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text, action as text, kind as text, ckey as text, role as text) as null
	var/datum/tgs_message_content/message = new("Invalid return message.")
	if(error || !result)
		log_sql("[error] | whitelist [action] of [ckey] for [role] [kind]")
		if(action == "add")
			log_sql("Error while trying to add [ckey] to the [role] [kind] whitelist.")
			message.set_text("Error while trying to add [ckey] to the [role] [kind] whitelist. Please review SQL logs.")
		else
			log_sql("Error while trying to remove [ckey] from the [role] [kind] whitelist.")
			message.set_text("Error while trying to remove [ckey] from the [role] [kind] whitelist. Please review SQL logs.")
		tgs_reply_when_ready(key, message)
		return

	// the write happened: the lists and the admins follow it, whether or not the chat sender is still held
	if(action == "add")
		switch(kind)
			if("job")
				LAZYOR(GLOB.job_whitelist[ckey], role)

			if("species")
				LAZYOR(GLOB.alien_whitelist[ckey], role)

			if("language")
				LAZYOR(GLOB.language_whitelist[ckey], role)

			if("robot")
				LAZYOR(GLOB.robot_whitelist[ckey], role)
	else
		switch(kind)
			if("job")
				LAZYREMOVE(GLOB.job_whitelist[ckey], role)

			if("species")
				LAZYREMOVE(GLOB.alien_whitelist[ckey], role)

			if("language")
				LAZYREMOVE(GLOB.language_whitelist[ckey], role)

			if("robot")
				LAZYREMOVE(GLOB.robot_whitelist[ckey], role)

	// Notify the player of the change
	var/key_to_find = "[ckey(ckey)]"
	if(length(key_to_find))
		var/client/user
		for(var/client/C in GLOB.clients)
			if(C.ckey == key_to_find)
				user = C
				break
		to_chat(user, span_info("You have been [action][action == "remove" ? "d" : "ed"] to the [kind] whitelist of [role] by an administrator."))

	// Notify the admins on discord that it was successful
	message.set_text("\[Whitelist Edit\] [ckey] has been [action][action == "remove" ? "d" : "ed"] to [kind] whitelist: [role]")
	log_admin(message.text)
	message_admins(message.text)

	tgs_reply_when_ready(key, message)

/// A ckey's whitelist entries were read: they go out as an embed.
/datum/tgs_chat_command/whitelist/proc/whitelist_listed(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text, ckey as text) as null
	if(!tgs_held_sender(key))
		return
	var/datum/tgs_message_content/message = new("Invalid return message.")
	var/datum/tgs_chat_embed/structure/embed = new()
	var/found = FALSE

	message.set_text("")
	rel_set(message, nameof(message.embed), embed)
	embed.title = "Whitelists for [ckey]"

	var/list/whitelist_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "whitelist list for [ckey]")
	if(isnull(whitelist_rows))
		log_sql("Error while trying to query whitelists for [ckey].")
		embed.description = "Error while trying to query whitelists for [ckey]. Please review SQL logs."
		embed.colour = "#FF0000"
		tgs_reply_when_ready(key, message)
		return
	for(var/list/whitelist_row as anything in whitelist_rows)
		var/kind_query_result = whitelist_row[1]
		var/entry_query_result = whitelist_row[2]

		embed.description += "- [kind_query_result] - [entry_query_result]\n"
		found = TRUE

	if(!found)
		embed.description += "No whitelist entries found for [ckey]"

	tgs_reply_when_ready(key, message)
#undef VALID_USAGE
#undef VALID_KINDS
#undef VALID_ACTIONS

/// The embed a status or whitelist reply carries is the message content's own (the TGS API type is vendored, so its owned var is declared here).
CAPABILITIES(/datum/tgs_message_content)
	owns_one(nameof(embed), /datum/tgs_chat_embed/structure)

/datum/computer_file/program/comm
	filename = "comm"
	filedesc = "Command and Communications Program"
	program_icon_state = "comm"
	program_key_state = "med_key"
	program_menu_icon = "flag"
	tguimodule_path =  /datum/tgui_module/communications/ntos
	extended_desc = "Used to command and control. Can relay long-range communications. This program can not be run on tablet computers."
	required_access = ACCESS_HEADS
	requires_ntnet = TRUE
	size = 12
	usage_flags = PROGRAM_CONSOLE | PROGRAM_LAPTOP
	network_destination = "long-range communication array"
	category = PROG_COMMAND
	var/datum/comm_message_listener/message_core

CAPABILITIES(/datum/computer_file/program/comm)
	owns_one(nameof(message_core), /datum/comm_message_listener, starts = /datum/comm_message_listener)

/// A program is a plain datum: its declared starting occupants (the message list) are made here.
/datum/computer_file/program/comm/New(obj/item/modular_computer/comp = null)
	..()
	lifecycle_decls_init(src)

/datum/computer_file/program/comm/clone()
	var/datum/computer_file/program/comm/temp = ..()
	temp.message_core.messages = null
	temp.message_core.messages = message_core.messages.Copy()
	return temp

/*
General message handling stuff
*/

/proc/get_comm_message_id() as num
	GLOB.last_message_id = GLOB.last_message_id + 1
	return GLOB.last_message_id

/proc/post_comm_message(message_title as text, message_text as text) as null
	var/list/message /*: list(text = null|num|text) */ = list()
	message["id"] = get_comm_message_id()
	message["title"] = message_title
	message["contents"] = message_text

	for(var/datum/comm_message_listener/l in REGISTRY_MEMBERS(REGISTRY_COMM_MESSAGE_LISTENERS))
		l.Add(message)

/datum/comm_message_listener
	var/list/messages //: list(list(text = json))

/// The station-wide listener (GLOB.global_message_listener): nothing may delete it. A program's own listener is an owned part and goes with it.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/comm_message_listener/global_listener)
/datum/comm_message_listener/global_listener

/datum/comm_message_listener/New()
	..()
	messages = list()
	join_registries()

REGISTRY_MEMBERSHIP(/datum/comm_message_listener, REGISTRY_COMM_MESSAGE_LISTENERS)

/datum/comm_message_listener/proc/Add(list/message /*: list(text = null|num|text) */) as null
	messages[++messages.len] = message

/datum/comm_message_listener/proc/Remove(list/message) as null
	if(messages)
		messages -= list(message)

TGS_DEFINE_AND_SET_GLOBAL(tgs, null) //: /datum/tgs_api|null

/datum/tgs_api
	var/datum/tgs_version/version
	var/datum/tgs_event_handler/event_handler

	var/list/warned_deprecated_command_runs //: list(text = num)

CAPABILITIES(/datum/tgs_api)
	owns_one(nameof(version), /datum/tgs_version)
	owns_one(nameof(event_handler), /datum/tgs_event_handler)

CAPABILITIES(/datum/tgs_chat_user)
	owns_one(nameof(channel), /datum/tgs_chat_channel)

/datum/tgs_api/New(datum/tgs_event_handler/event_handler, datum/tgs_version/version, datum/tgs_http_handler/http_handler)
	..()
	rel_set(src, nameof(event_handler), event_handler)
	rel_set(src, nameof(version), version)

/datum/tgs_api/proc/TerminateWorld() as null
	while(TRUE)
		TGS_DEBUG_LOG("About to terminate world. Tick: [world.time], sleep_offline: [world.sleep_offline]")
		world.sleep_offline = FALSE // https://www.byond.com/forum/post/2894866
		del(world)
		world.sleep_offline = FALSE // just in case, this is BYOND after all...
		sleep(world.tick_lag)
		TGS_DEBUG_LOG("BYOND DIDN'T TERMINATE THE WORLD!!! TICK IS: [world.time], sleep_offline: [world.sleep_offline]")

/datum/tgs_api/latest
	parent_type = /datum/tgs_api/v5

TGS_PROTECT_DATUM(/datum/tgs_api)

/datum/tgs_api/proc/ApiVersion() /*returns: text|/datum/tgs_version*/
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/OnWorldNew(datum/tgs_event_handler/event_handler) as num|text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/OnInitializationComplete() as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/OnTopic(T) as num|text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/OnReboot() as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/InstanceName() as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/TestMerges() /*returns: text|list(/datum/tgs_revision_information/test_merge)*/
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/EndProcess() as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/Revision() /*returns: text|/datum/tgs_revision_information*/
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/ChatChannelInfo() /*returns: text|list(list(text = json))*/
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/ChatBroadcast(message /*: /datum/tgs_message_content|text */, list/channels /*: list(/datum/tgs_chat_channel) */) as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/ChatTargetedBroadcast(message /*: /datum/tgs_message_content|text */, admin_only as num) as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/ChatPrivateMessage(message /*: /datum/tgs_message_content */, datum/tgs_chat_user/user) as text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/SecurityLevel() as num|text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/Visibility() as num|text
	return TGS_UNIMPLEMENTED

/datum/tgs_api/proc/TriggerEvent(event_name as text, list/parameters, wait_for_completion as num) as num
	return FALSE

/datum/tgs_api/proc/TriggerDeployment() as num|text
	return TGS_UNIMPLEMENTED


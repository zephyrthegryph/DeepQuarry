// Message templates runtime (doc/rewrite/systems.md §15). See code/defines/engine/messages.dm.

MSG_DEF_SELF(req_failed, "You can't do that.")

/// The /datum/msg singletons, by type.
GLOBAL_LIST_EMPTY(msg_defs) //: list(path = /datum/msg)

/**
 * A declared message template (a DEF singleton: never mutated, shared by every sender).
 * `self` goes to the actor, `others` to the people who see it, `blind` to those who can't.
 * Each is wrapped in `span_class` when shown ("notice" -> span_notice); null leaves it raw.
 * Subtypes whose wording depends on the call override texts().
 */
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/msg)
/datum/msg
	var/self as text|null
	var/others as text|null
	var/blind //: text|null
	var/span_class = "notice" as text
	/// Range for the others line.
	var/range //: num|null
	/// MSG_DISPLAY_*: how a refusal is shown to the actor (MSG_BALLOON declares a balloon alert).
	var/display = MSG_DISPLAY_CHAT as num
	/// The chat category (MESSAGE_TYPE_*) the lines are filed under; null lets the panel file them by span class.
	var/chat_type as text|null

/// A refusal whose text carries detail ("too big: 3 > 2", "the gloves are in the way"): a message instance, not a DEF singleton (admission.md D1,
/// the instance form). A pure requirement makes one with msg_reason(); it is read and shown like a type (reason_text(), op_tell()), and kept by
/// nothing, so it goes when its refusal is dropped.
/datum/msg/instance

/// msg_reason(self_text, display =): the message instance for one refusal's text.
/proc/msg_reason(self_text as text, display = MSG_DISPLAY_CHAT as num) as /datum/msg/instance
	var/datum/msg/instance/M = new
	M.self = self_text
	M.display = display
	return M

/// The singleton for a template type.
/proc/msg_def(msg_type /*: /datum/msg|path|text */) as /datum/msg
	var/datum/msg/def = GLOB.msg_defs[msg_type]
	if(!def)
		if(!ispath(msg_type, /datum/msg))
			CRASH("msg_def: [msg_type] is not a /datum/msg type")
		def = new msg_type
		GLOB.msg_defs[msg_type] = def
	return def

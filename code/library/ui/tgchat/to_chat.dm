/*!
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/**
 * The category a chat message goes to. A message that names one keeps it. One that does not and carries no markup at all
 * (a bare sentence, so nothing for the panel to sort it by) is plain game information; a message with markup is sorted
 * by the panel from its span classes, and the panel files what it cannot sort under Info and logs where it came from.
 */
/proc/chat_resolve_type(type as text, html as num|text, text as text) as text
	if(type)
		return type
	if(findtext(html, "<") || findtext(html, "class="))
		return null
	if(!html && !text)
		return null
	return MESSAGE_TYPE_INFO

/**
 * Circumvents the message queue and sends the message
 * to the recipient (target) as soon as possible.
 */
/proc/to_chat_immediate(
	target,
	html /*: num|text */,
	type /*: text */ = null,
	text /*: text */ = null,
	avoid_highlighting /*: num */ = FALSE,
	// FIXME: These flags are now pointless and have no effect
	handle_whitespace /*: num */ = TRUE,
	trailing_newline /*: num */ = TRUE,
	confidential /*: num */ = FALSE
) as null
	// Useful where the integer 0 is the entire message. Use case is enabling to_chat(target, some_boolean) while preventing to_chat(target, "")
	html = strip_improper("[html]")
	text = text ? strip_improper("[text]") : "[text]"

	if(!target)
		return
	if(!html && !text)
		CRASH("Empty or null string in to_chat proc call.")
	if(target == world)
		target = GLOB.clients

	if(islist(target) && !LAZYLEN(target))
		return

	// Build a message
	var/list/message = list()
	type = chat_resolve_type(type, html, text)
	if(type) message["type"] = type
	if(text) message["text"] = text
	if(html) message["html"] = html
	if(avoid_highlighting) message["avoidHighlighting"] = avoid_highlighting

	// send it immediately
	SSchat.send_immediate(target, message)

	if (CONFIG_GET(flag/chatlog_database_backend))
		if (islist(target))
			for(var/tgt in target)
				var/our_ckey = CKEY_FROM_VAR(tgt)
				if(isnull(our_ckey))
					continue
				vchatlog_write(our_ckey, html, GLOB.round_id, type)
		else
			var/our_ckey = CKEY_FROM_VAR(target)
			if(!isnull(our_ckey))
				vchatlog_write(our_ckey, html, GLOB.round_id, type)

/**
 * Sends the message to the recipient (target).
 *
 * Recommended way to write to_chat calls:
 * ```
 * to_chat(client,
 *     type = MESSAGE_TYPE_INFO,
 *     html = "You have found <strong>[object]</strong>")
 * ```
 */
/proc/to_chat(
	target,
	html /*: num|text */,
	type /*: text */ = null,
	text /*: text */ = null,
	avoid_highlighting /*: num */ = FALSE,
	// FIXME: These flags are now pointless and have no effect
	handle_whitespace /*: num */ = TRUE,
	trailing_newline /*: num */ = TRUE,
	confidential /*: num */ = FALSE
) as null
	OP_PURE_GUARD("a message was sent to a player")
#ifdef UNIT_TESTS
	test_chat_note(target, html || text, type)
#endif
	if(isnull(Kernel) || !SSbehaviours?.initialized || !KERNEL_RUNNING(INITSTAGE_LAST)) // the chat lane runs once the MC does
		to_chat_immediate(target, html, type, text, avoid_highlighting)
		return

	// Useful where the integer 0 is the entire message. Use case is enabling to_chat(target, some_boolean) while preventing to_chat(target, "")
	html = strip_improper("[html]")
	text = text ? strip_improper("[text]") : "[text]"

	if(!target)
		return
	if(!html && !text)
		CRASH("Empty or null string in to_chat proc call.")
	if(target == world)
		target = GLOB.clients

	if(islist(target) && !LAZYLEN(target))
		return

	// Build a message
	var/list/message = list()
	type = chat_resolve_type(type, html, text)
	if(type) message["type"] = type
	if(text) message["text"] = text
	if(html) message["html"] = html
	if(avoid_highlighting) message["avoidHighlighting"] = avoid_highlighting
	SSchat.queue(target, message)

	if (CONFIG_GET(flag/chatlog_database_backend))
		if (islist(target))
			for(var/tgt in target)
				var/our_ckey = CKEY_FROM_VAR(tgt)
				if(isnull(our_ckey))
					continue
				vchatlog_write(our_ckey, html, GLOB.round_id, type)
		else
			var/our_ckey = CKEY_FROM_VAR(target)
			if(!isnull(our_ckey))
				vchatlog_write(our_ckey, html, GLOB.round_id, type)

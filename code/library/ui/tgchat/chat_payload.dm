/// Stores information about a chat payload
/datum/chat_payload
	/// Sequence number of this payload
	var/sequence = 0 as num
	/// Message we are sending
	var/list/content //: list(text = text)
	/// Resend count
	var/resends = 0 as num
	/// The encoded message (into_message()), made once when the payload is made: sent, kept for resends and replays.
	var/encoded //: text

/// Converts the chat payload into a JSON string
/datum/chat_payload/proc/into_message() as text
	return "{\"sequence\":[sequence],\"content\":[json_encode(content)]}"

/// Returns an HTML-encoded message from our contents.
/datum/chat_payload/proc/get_content_as_html() as text
	return message_to_html(content)

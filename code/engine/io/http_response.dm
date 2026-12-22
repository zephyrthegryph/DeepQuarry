/datum/http_response
	var/status_code //: num|null
	var/body //: text|null
	var/list/headers //: list(text = text)

	var/errored = FALSE as num
	var/error //: text|null

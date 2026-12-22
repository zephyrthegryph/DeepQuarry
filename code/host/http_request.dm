/datum/http_request
	var/id //: num|text|null
	var/in_progress = FALSE as num

	var/method //: text|null
	var/body as text|null
	var/headers //: list(text = text)|null
	var/url //: text|null
	/// If present response body will be saved to this file.
	var/output_file //: text|null

	var/_raw_response //: text|null

/datum/http_request/proc/prepare(method as text, url as text, body = "" as text, list/headers /*: list(text = text) */, output_file as text) as null
	if (!length(headers))
		headers = ""
	else
		headers = json_encode(headers)

	src.method = method
	src.url = url
	src.body = body
	src.headers = headers
	src.output_file = output_file

/datum/http_request/proc/build_options() as text
	if(output_file)
		return json_encode(list("output_filename"=output_file,"body_filename"=null))
	return null

/datum/http_request/proc/is_complete() as num
	if (isnull(id))
		return TRUE

	if (!in_progress)
		return TRUE

	var/r = rustg_http_check_request(id)

	if (r == RUSTG_JOB_NO_RESULTS_YET)
		return FALSE
	else
		_raw_response = r
		in_progress = FALSE
		return TRUE

/datum/http_request/proc/into_response() as /datum/http_response
	var/datum/http_response/R = new()

	try
		var/list/L /*: json */ = json_decode(_raw_response)
		R.status_code = L["status_code"]
		var/list/declared_headers = L["headers"]
		R.headers = declared_headers
		R.body = L["body"]
	catch // ALLOW(silent_catch): a malformed response is returned as R.errored/R.error
		R.errored = TRUE
		R.error = _raw_response

	return R

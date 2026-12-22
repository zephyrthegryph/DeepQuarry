
// Schema version must always be the very last element in the array.

// Current Schema: 1.0.0
// [timestamp, category, message, data, world_state, semver_store, id, schema_version]

/// Log entry ids (the first is 0).
SERIAL_DEF(log_entry, 0, FALSE)

/// A datum which contains log information.
/datum/log_entry
	/// Unique id of the log entry.
	var/id //: num

	/// access_logs() can hand this record to a reader beyond the current tick.
	var/exposed = FALSE as num

	/// Schema version of the log entry.
	var/schema_version = "1.0.0" as text

	/// Share the date and second across the ring. Keeping thousands of
	/// near-identical text keys alive can stall DreamDaemon's string table.
	var/stamp_second = "" as text
	var/stamp_fraction = "" as text

	/// Category of the log entry.
	var/category as text|null

	/// Message of the log entry.
	var/message //: text|null

	/// Bitfield that describes how exactly to log stuff exactly
	/// See code/__DEFINES/logging/dm
	var/flags = NONE as num

	/// Data of the log entry; optional.
	var/list/data //: nested(text|num|/datum|path|null)

	/// Semver store of the log entry, used to store the schema of data entries
	var/list/semver_store //: list(text = text)

GENERAL_PROTECT_DATUM(/datum/log_entry)

/datum/log_entry/New(timestamp as text, category as text, message /*: /exception|text */, flags as num, list/data, list/semver_store)
	..()
	set_record(timestamp, category, message, flags, data, semver_store)

/datum/log_entry/proc/set_record(timestamp as text, category as text, message /*: /exception|text */, flags as num, list/data, list/semver_store /*: list(text = text) */) as null
	src.data = null
	src.semver_store = null
	src.id = next_serial(log_entry)
	stamp_second = copytext(timestamp, 1, 20)
	stamp_fraction = copytext(timestamp, 20)
	src.category = category
	src.flags = flags
	src.message = istext(message) ? message : "[message]"
	with_data(data)
	with_semver_store(semver_store)

/datum/log_entry/proc/timestamp_text() as text
	return stamp_second + stamp_fraction

/datum/log_entry/proc/with_data(list/data) as /datum/log_entry
	if(!isnull(data))
		if(!islist(data))
			src.data = list("data" = data)
			stack_trace("Log entry data was not a list, it was [data.type].")
		else
			src.data = data
	return src

/datum/log_entry/proc/with_semver_store(list/semver_store /*: list(text = text) */) as /datum/log_entry
	if(isnull(semver_store))
		return
	if(!islist(semver_store))
		stack_trace("Log entry semver store was not a list, it was [semver_store.type]. We cannot reliably convert it to a list.")
	else
		src.semver_store = semver_store
	return src

/// Converts the log entry to a human-readable string.
/datum/log_entry/proc/to_readable_text(format = TRUE as num) as text
	var/output = ""
	if(format)
		output += "\[[timestamp_text()]\] [uppertext(category)]: [message]"
	else
		output += "[uppertext(category)]: [message]"

	if(flags & ENTRY_USE_DATA_W_READABLE)
		output += json_encode(data, JSON_PRETTY_PRINT)
	return output

/// Build the ordered object in one encode. Avoid interning a prefixed
/// string for every field and a second copy of the joined payload.
/datum/log_entry/proc/to_json_text() as text
	return json_encode(list(
		LOG_ENTRY_KEY_TIMESTAMP = timestamp_text(),
		LOG_ENTRY_KEY_CATEGORY = category,
		LOG_ENTRY_KEY_MESSAGE = message,
		LOG_ENTRY_KEY_DATA = data,
		LOG_ENTRY_KEY_WORLD_STATE = world.get_world_state_for_logging(),
		LOG_ENTRY_KEY_SEMVER_STORE = semver_store,
		LOG_ENTRY_KEY_ID = id,
		LOG_ENTRY_KEY_SCHEMA_VERSION = schema_version,
	))

/// Writes the log entry to a file.
/datum/log_entry/proc/write_entry_to_file(file as text) as null
	var/begin = TICK_USAGE_REAL
	var/line = "[to_json_text()]\n"
	var/encoded = TICK_USAGE_REAL
	WRITE_LOG_NO_FORMAT(file, line)
	var/finish = TICK_USAGE_REAL
	if(TICK_DELTA_TO_MS(finish - begin) >= LOG_WORLD_SLOW_MS)
		world_log_line("LOG_JSON_SLOW: entry [id] encode_ms=[TICK_DELTA_TO_MS(encoded - begin)] append_ms=[TICK_DELTA_TO_MS(finish - encoded)]")

/// Writes the log entry to a file as a human-readable string.
/datum/log_entry/proc/write_readable_entry_to_file(file as text, format_internally = TRUE as num) as null
	// If it's being formatted internally we need to manually add a newline
	if(format_internally)
		WRITE_LOG_NO_FORMAT(file, "[to_readable_text(format = TRUE)]\n")
	else
		WRITE_LOG(file, "[to_readable_text(format = FALSE)]")

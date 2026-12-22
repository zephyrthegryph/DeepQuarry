/// The main datum that contains all log entries for a category
/datum/log_category
	/// The category name
	var/category as text|null

	/// The schema version of this log category.
	/// Expected format of "Major.Minor.Patch"
	var/schema_version = LOG_CATEGORY_SCHEMA_VERSION_NOT_SET as text

	/// The master category that contains this category
	var/master_category /* the master category's type; the log holder links the instance (master()) */ //: path|null
	var/tmp/datum/log_category/master_static

	/// Flags to apply to our /datum/log_entry's
	/// See code/__DEFINES/logging/dm
	var/entry_flags = NONE as num

	/// If set this config flag is checked to enable this log category
	var/config_flag //: path|null

	/// Whether or not this log should not be publically visible
	var/secret = FALSE as num

	/// The list of header information for this category. Used for log file re-initialization
	var/list/category_header //: list(text = text|num|null|list(text))

	/// Whether the readable version of the log message is formatted internally instead of by rustg
	/// IF YOU CHANGE THIS VERIFY LOGS ARE STILL PARSED CORRECTLY
	var/internal_formatting = FALSE as num

	/// Ring buffer of log entries for this category
	var/list/log_ring //: list(/datum/log_entry)

	/// Total number of entries this round so far
	var/entry_count = 0 as num

	/// We have a lot more than those log lines, so we only store the last ones in a ring
	var/ring_write_index = 1 as num

CAPABILITIES(/datum/log_category)
	owns_many(nameof(log_ring))

GENERAL_PROTECT_DATUM(/datum/log_category)

/// Add an entry to this category. It is very important that any data you provide doesn't hold references to anything!
/datum/log_category/proc/create_entry(message /*: /exception|text */, list/data, list/semver_store) as null
	var/profile_runtime = category == LOG_CATEGORY_RUNTIME
	var/start_usage = profile_runtime ? TICK_USAGE_REAL : 0
	// The writer receives encoded text. Once full, keep the runtime ring's
	// ownership stable instead of tearing down a datum on every log line.
	// Never reuse records handed to a reader, or malformed inputs whose
	// validation can itself emit a diagnostic.
	var/stamp = logger.human_readable_timestamp()
	var/datum/log_entry/entry
	if(profile_runtime && entry_count >= CONFIG_MAX_CACHED_LOG_ENTRIES && (isnull(data) || islist(data)) && (isnull(semver_store) || islist(semver_store)))
		entry = log_ring[ring_write_index]
	var/reuse = entry && !entry.exposed && !QDELETED(entry)
	if(reuse)
		entry.set_record(stamp, category, message, entry_flags, data, semver_store)
	else
		entry = new(stamp, category, message, entry_flags, data, semver_store)

	var/created_usage = profile_runtime ? TICK_USAGE_REAL : 0
	write_entry(entry)
	var/written_usage = profile_runtime ? TICK_USAGE_REAL : 0
	set_entry_count(entry_count + 1)

	if(entry_count <= CONFIG_MAX_CACHED_LOG_ENTRIES)
		rel_add(src, nameof(log_ring), entry)
	else if(!reuse)
		rel_add(src, nameof(log_ring), entry, ring_write_index)
	ring_write_index++
	if(ring_write_index > CONFIG_MAX_CACHED_LOG_ENTRIES)
		ring_write_index = 1
	if(profile_runtime)
		var/end_usage = TICK_USAGE_REAL
		if(TICK_DELTA_TO_MS(end_usage - start_usage) >= LOG_WORLD_SLOW_MS)
			// Bypass logger.Log here to avoid recursion. No user data or message content.
			world_log_line("LOG_RUNTIME_SLOW: entry [entry_count] create_ms=[round(TICK_DELTA_TO_MS(created_usage - start_usage), 0.1)] format_and_enqueue_ms=[round(TICK_DELTA_TO_MS(written_usage - created_usage), 0.1)] ring_ms=[round(TICK_DELTA_TO_MS(end_usage - written_usage), 0.1)]")

/// Allows for category specific file splitting. Needs to accept a null entry for the default file.
/// If master_category it will always return the output of master_category.get_output_file(entry)
/datum/log_category/proc/get_output_file(list/entry, extension = "log.json" as text) as text
	var/datum/log_category/master = master()
	if(master)
		return master.get_output_file(entry, extension)
	if(secret)
		return "[GLOB.log_directory]/secret/[category].[extension]"
	return "[GLOB.log_directory]/[category].[extension]"

/// Writes an entry to the output file(s) for the category
/datum/log_category/proc/write_entry(datum/log_entry/entry) as null
	// config isn't loaded? assume we want human readable logs
	if(isnull(config) || CONFIG_GET(flag/log_as_human_readable))
		entry.write_readable_entry_to_file(get_output_file(entry, "log"), format_internally = internal_formatting)

	entry.write_entry_to_file(get_output_file(entry))

/datum/log_category/proc/access_logs() as /list /*returns: list(/datum/log_entry)*/
	var/list/result /*: list(/datum/log_entry) */ = list()
	var/count = min(entry_count, CONFIG_MAX_CACHED_LOG_ENTRIES)

	for(var/i = 0, i < count, i++)
		var/index = ((ring_write_index - count + i - 1 + CONFIG_MAX_CACHED_LOG_ENTRIES) % CONFIG_MAX_CACHED_LOG_ENTRIES) + 1
		var/datum/log_entry/entry = LAZYACCESS(log_ring, index)
		if(entry)
			entry.exposed = TRUE
		result += entry

	return result

/datum/log_category/proc/build_ui_log_entries() as /list /*returns: list(list(text = list(text = text)|nested(text|num|/datum|path|null)|null|num|text))*/
	var/list/entries = list()
	var/count = min(entry_count, CONFIG_MAX_CACHED_LOG_ENTRIES)

	for(var/i = 0, i < count, i++)
		var/index = ((ring_write_index - count + i - 1 + CONFIG_MAX_CACHED_LOG_ENTRIES) % CONFIG_MAX_CACHED_LOG_ENTRIES) + 1
		var/datum/log_entry/entry = LAZYACCESS(log_ring, index)

		entries += list(list(
			"id" = entry.id,
			"message" = entry.message,
			"timestamp" = entry.timestamp_text(),
			"data" = entry.data,
			"semver" = entry.semver_store
		))

	return entries

/// A shared (registered) definition/flyweight: never cleared.
/datum/log_category/proc/master() as /datum/log_category
	return master_static

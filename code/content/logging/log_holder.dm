/**
 * Main datum to manage logging actions
 */
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/log_holder)
/datum/log_holder
	/// Round ID, if set, that logging is initialized for
	var/round_id as text|null
	/// When the log_holder first initialized
	var/logging_start_timestamp //: num|text|null

	/// Associative: category -> datum
	var/list/datum/log_category/log_categories //: list(text = /datum/log_category)
	/// typecache list for categories that exist but are disabled
	var/list/disabled_categories //: list(text)
	/// category nesting tree for ui purposes
	var/list/category_group_tree //: list(/datum/log_category = list(/datum/log_category))

	/// list of Log args waiting for processing pending log initialization
	var/list/waiting_log_calls //: list(tuple(text, text, nested(text|num|/datum|path|null)|null))

	/// Whether or not logging as human readable text is enabled
	var/human_readable_enabled = FALSE as num

	/// Cached ui_data
	var/list/data_cache //: list(text = list(text = record(entries = list(json), entry_count = num)))

	/// Last time the ui_data was updated
	var/last_data_update = 0 as num

	var/initialized = FALSE as num
	var/shutdown = FALSE as num

GENERAL_PROTECT_DATUM(/datum/log_holder)

ADMIN_VERB(log_viewer_new, R_ADMIN|R_MOD|R_DEBUG, "View Round Logs", "View the rounds logs.", ADMIN_CATEGORY_LOGS)
	logger.tgui_interact(user.mob)

/datum/log_holder/ui_prepare(mob/user, datum/tgui/ui)
	if(!check_rights_for(user.client, R_ADMIN|R_MOD|R_DEBUG))
		return FALSE

	return TRUE

/datum/log_holder/ui_static_data(datum/act/eval/A)
	var/list/enabled_categories /*: list(text) */ = list()
	for(var/enabled in log_categories)
		enabled_categories += enabled
	return list("tree" = list("enabled" = enabled_categories))

/// /datum/log_holder's window data.
/datum/log_holder/ui_data(datum/act/eval/A)
	if(!last_data_update || ELAPSED(src, last_data_update, CLOCK_WORLD) > LOG_UPDATE_TIMEOUT)
		cache_ui_data()
	return data_cache || list()

/datum/log_holder/proc/cache_ui_data() as null
	var/list/category_map = list()
	for(var/datum/log_category/category as anything in log_categories)
		category = log_categories[category]
		var/list/category_data = list()

		category_data["entries"] = category.build_ui_log_entries()
		category_data["entry_count"] = category.entry_count

		category_map[category.category] = category_data

	clear_data_cache()
	STAMP(src, last_data_update, CLOCK_WORLD)

	set_data_cache_at("categories", category_map)

CAPABILITIES(/datum/log_holder)
	op("refresh", ui_act(), then(PROC_REF(ui_act_log_refresh)))
	interface("LogViewer", title = "Log Viewer", rights = R_ADMIN|R_MOD|R_DEBUG)
	ui_shape(tree = row(enabled = list_of(schema_text())), categories = map_of(schema_text(), row(entry_count = int(), entries = list_of(row(id = int(), message = schema_text(), timestamp = schema_text(), data = nullable(list_of(any)), semver = nullable(map_of(schema_text(), schema_text())))))))

/datum/log_holder/proc/ui_act_log_refresh(datum/act/op/A) as num
	cache_ui_data()
	SStgui.update_uis(src)
	return OP_OK

/// Assembles basic information for logging, creating the log category datums and checking for config flags as required
/datum/log_holder/proc/init_logging() as null
	if(initialized)
		CRASH("Attempted to call init_logging twice!")

	round_id = GLOB.round_id
	set_logging_start_timestamp(rustg_unix_timestamp())
	set_log_categories(list())
	set_disabled_categories(list())

	human_readable_enabled = !!CONFIG_GET(flag/log_as_human_readable)

	var/list/cached_category_group_tree = GLOBAL_TABLE_GET(log_category_tree)
	category_group_tree = cached_category_group_tree
	var/config_flag
	for(var/datum/log_category/master_category as anything in category_group_tree)
		var/list/sub_categories = category_group_tree[master_category]
		sub_categories = sub_categories.Copy()
		for(var/datum/log_category/sub_category as anything in sub_categories)
			config_flag = initial(sub_category.config_flag)
			if(config_flag && !config.Get(config_flag))
				set_disabled_categories_at(initial(sub_category.category), TRUE)
				sub_categories -= sub_category
				continue

		config_flag = initial(master_category.config_flag)
		if(config_flag && !config.Get(config_flag))
			set_disabled_categories_at(initial(master_category.category), TRUE)
			if(!length(sub_categories))
				continue
		// enabled, or any of the sub categories are enabled
		init_log_category(master_category, sub_categories)

	initialized = TRUE

	// process any waiting log calls and then cut the list
	for(var/list/arg_list as anything in waiting_log_calls)
		Log(arglist(arg_list))
	waiting_log_calls?.Cut()

	if(fexists(GLOB.config_error_log))
		fcopy(GLOB.config_error_log, "[GLOB.log_directory]/config_error.log")
		fdel(GLOB.config_error_log)

	world._initialize_log_files()

/// Tells the log_holder to not allow any more logging to be done, and dumps all categories to their json file
/datum/log_holder/proc/shutdown_logging() as null
	if(shutdown)
		CRASH("Attempted to call shutdown_logging twice!")
	shutdown = TRUE

/// Iterates over all log category types to assemble them into a tree of main category -> (sub category)[] while also checking for loops and sanity errors
/proc/build_log_category_tree() as /list /*returns: list(text = json)*/
	var/list/category_tree = list()
	var/list/all_types /*: list(path) */ = subtypesof(/datum/log_category)
	var/list/known_categories = list()
	var/list/sub_categories = list()

	// Assemble the master categories
	for(var/datum/log_category/category_type as anything in all_types)
		var/category = initial(category_type.category)
		if(category in known_categories)
			stack_trace("log category type '[category_type]' has duplicate category '[category]', skipping")
			continue

		if(!initial(category_type.schema_version))
			stack_trace("log category type '[category_type]' does not have a valid schema version, skipping")
			continue

		var/master_category = initial(category_type.master_category)
		if(master_category)
			sub_categories[master_category] += list(category_type)
			continue
		category_tree[category_type] = list()

	// Sort the sub categories
	for(var/datum/log_category/master as anything in sub_categories)
		if(!(master in category_tree))
			stack_trace("log category [master] is an invalid master category as it's a sub category")
			continue
		for(var/datum/log_category/sub_category as anything in sub_categories[master])
			if(initial(sub_category.secret) != initial(master.secret))
				stack_trace("log category [sub_category] has a secret status that differs from its master category [master]")
			category_tree[master] += list(sub_category)

	return category_tree

GLOBAL_TABLE(log_category_tree, GLOBAL_PROC_REF(build_log_category_tree)) //: list(text = json)

/// Log entry header used to mark a file is being reset
#define LOG_CATEGORY_RESET_FILE_MARKER "{\"LOG FILE RESET -- THIS IS AN ERROR\"}"
#define LOG_CATEGORY_RESET_FILE_MARKER_READABLE "LOG FILE RESET -- THIS IS AN ERROR"
/// Gets a recovery file for the given path. Caches the last known recovery path for each path.
/datum/log_holder/proc/get_recovery_file_for(path as text) as text
	var/static/list/cache /*: list(text = num) */
	if(isnull(cache))
		cache = list()

	var/count = cache[path] || 0
	while(fexists("[path].rec[count]"))
		count++
	cache[path] = count

	return "[path].rec[count]"

/// Sets up the given category's file and header.
/datum/log_holder/proc/init_category_file(datum/log_category/category) as null
	// Lines still queued for the old file must land before it is reset.
	log_file_flush()
	var/file_path = category.get_output_file(null)
	if(fexists(file_path)) // already exists? implant a reset marker
		log_file_append_sync(file_path, LOG_CATEGORY_RESET_FILE_MARKER)
		fcopy(file_path, get_recovery_file_for(file_path))
	var/header = "[json_encode(category.category_header)]\n"
	log_file_write_sync(file_path, header)
	log_file_set_header(file_path, header)

	if(!human_readable_enabled)
		return

	file_path = category.get_output_file(null, "log")
	if(fexists(file_path))
		log_file_append_sync(file_path, LOG_CATEGORY_RESET_FILE_MARKER_READABLE)
		fcopy(file_path, get_recovery_file_for(file_path))
	header = "\[[human_readable_timestamp()]\] Starting up round ID [round_id].\n - -------------------------\n"
	log_file_write_sync(file_path, header)
	log_file_set_header(file_path, header)

#undef LOG_CATEGORY_RESET_FILE_MARKER
#undef LOG_CATEGORY_RESET_FILE_MARKER_READABLE

/// Initializes the given log category and populates the list of contained categories based on the sub category list
/datum/log_holder/proc/init_log_category(datum/log_category/category_type, list/datum/log_category/sub_categories) as null
	var/datum/log_category/category_instance = new category_type

	var/list/contained_categories /*: list(text) */ = list()
	for(var/datum/log_category/sub_category as anything in sub_categories)
		sub_category = new sub_category
		var/sub_category_actual = sub_category.category
		sub_category.master_static = category_instance
		set_log_categories_at(sub_category_actual, sub_category)

		if(!semver_to_list(sub_category.schema_version))
			stack_trace("log category [sub_category_actual] has an invalid schema version '[sub_category.schema_version]'")
			sub_category.schema_version = LOG_CATEGORY_SCHEMA_VERSION_NOT_SET

		contained_categories += sub_category_actual

	set_log_categories_at(category_instance.category, category_instance)

	if(!semver_to_list(category_instance.schema_version))
		stack_trace("log category [category_instance.category] has an invalid schema version '[category_instance.schema_version]'")
		category_instance.schema_version = LOG_CATEGORY_SCHEMA_VERSION_NOT_SET

	contained_categories += category_instance.category

	var/list/category_header = list(
		LOG_HEADER_INIT_TIMESTAMP = logging_start_timestamp,
		LOG_HEADER_ROUND_ID = GLOB.round_id,
		LOG_HEADER_SECRET = category_instance.secret,
		LOG_HEADER_CATEGORY_LIST = contained_categories,
		LOG_HEADER_CATEGORY = category_instance.category,
	)

	category_instance.category_header = category_header
	init_category_file(category_instance, category_header)

/datum/log_holder/proc/human_readable_timestamp() as text
	return rustg_formatted_timestamp("%Y-%m-%d %H:%M:%S%.3f")

/// Adds an entry to the given category, if the category is disabled it will not be logged.
/// If the category does not exist, we will CRASH and log to the error category.
/// the data list is optional and will be recursively json serialized.
/datum/log_holder/Log(category as text, message /*: /exception|text */, list/data)
	// This is Log because log is a byond internal proc

	// do not include the message because these go into the runtime log and we might be secret!
	if(!istext(message))
		message = "[message]"
		stack_trace("Logging with a non-text message")

	if(!category)
		category = LOG_CATEGORY_INTERNAL_CATEGORY_NOT_FOUND
		stack_trace("Logging with a null or empty category")

	if(data && !islist(data))
		data = list("data" = data)
		stack_trace("Logging with data this is not a list, it will be converted to a list with a single key 'data'")

	if(!initialized) // we are initialized during /world/proc/SetupLogging which is called in /world/New
		LAZYADD(waiting_log_calls, list(list(category, message, data)))
		return

	if(disabled_categories[category])
		return

	var/datum/log_category/log_category = log_categories[category]
	if(!log_category)
		Log(LOG_CATEGORY_INTERNAL_CATEGORY_NOT_FOUND, message, data)
		CRASH("Attempted to log to a category that doesn't exist! [category]")

	var/list/semver_store = null
	if(length(data))
		semver_store = list()
		data = recursive_jsonify(data, semver_store)
	log_category.create_entry(message, data, semver_store)

/// Recursively converts an associative list of datums into their jsonified(list) form
/datum/log_holder/proc/recursive_jsonify(list/data_list, list/semvers) as /list /*returns: list(text = json)*/
	if(isnull(data_list))
		return null

	var/list/jsonified_list = list()
	for(var/key in data_list)
		var/datum/data = data_list[key]

		if(isnull(data))
			pass() // nulls are allowed

		else if(islist(data))
			data = recursive_jsonify(data, semvers)

		else if(isdatum(data))
			// A datum is logged as its saved state (code/datums/state/schema.dm), or
			// as its type and ref when its state does not serialize.
			var/datum/logged = data
			var/list/serialization_data = state_serialize(logged) || list(STATE_KEY_TYPE = "[logged.type]", "ref" = handle_of(logged))
			semvers[logged.type] = "[logged.state_version].0.0"
			data = recursive_jsonify(serialization_data, semvers)

		if(islist(data) && !length(data))
			stack_trace("recursive_jsonify got an empty list after serialization")
			continue

		jsonified_list[key] = data

	return jsonified_list


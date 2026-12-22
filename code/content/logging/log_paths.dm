GLOBAL_VAR(round_id) //: text|null
GLOBAL_PROTECT(round_id)

/// The directory in which ALL log files should be stored
GLOBAL_VAR_INIT(log_directory, "data/logs/") /* See world.dm for the full calculated path */ //: text|null
GLOBAL_PROTECT(log_directory)

/// A random tag, unique per DreamDaemon process, for scratch file paths under
/// tmp/ that must not collide between two worlds sharing a working directory
/// (a sharded dm-test run boots N worlds in the same worktree). See
/// the temporary DMI in code/library/ui/asset_cache/iconforge/universal_icon.dm.
// The port is unique per running world; the random part covers worlds without one.
GLOBAL_VAR_INIT(scratch_tag, "[world.port]_[num2text(rand(1, 999999999))]") //: text|null
GLOBAL_PROTECT(scratch_tag)

#define DECLARE_LOG_NAMED(log_var_name, log_file_name, start)\
GLOBAL_VAR(##log_var_name);\
GLOBAL_PROTECT(##log_var_name);\
/world/_initialize_log_files(temp_log_override = null as text){\
	..();\
	GLOB.##log_var_name = temp_log_override || "[GLOB.log_directory]/[##log_file_name].log";\
	if(!temp_log_override && ##start){\
		start_log(GLOB.##log_var_name);\
	}\
}

#define DECLARE_LOG(log_name, start) DECLARE_LOG_NAMED(##log_name, "[copytext(#log_name, 1, length(#log_name) - 3)]", start)
#define START_LOG TRUE
#define DONT_START_LOG FALSE

/// Populated by log declaration macros to set log file names and start messages
/world/proc/_initialize_log_files(temp_log_override /*: text */ = null) as null
	// Needs to be here to avoid compiler warnings
	SHOULD_CALL_PARENT(TRUE)
	return

// All individual log files.
// These should be used where the log category cannot easily be a json log file.
DECLARE_LOG(config_error_log, DONT_START_LOG) //: text|null
DECLARE_LOG(perf_log, DONT_START_LOG) /* Declared here but name is set in time_track subsystem */ //: text|null

#ifdef REFERENCE_TRACKING_LOG_APART
DECLARE_LOG_NAMED(harddel_log, "harddels", START_LOG)
#endif

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
DECLARE_LOG_NAMED(test_log, "tests", START_LOG) //: text|null
#endif

/// All admin related log lines minus their categories
GLOBAL_LIST_EMPTY(admin_activities) //: list(text)
GLOBAL_PROTECT(admin_activities)

GLOBAL_VAR(diary) //: text|null
GLOBAL_PROTECT(diary)

GLOBAL_VAR(error_log) //: text|null
GLOBAL_PROTECT(error_log)

GLOBAL_VAR(sql_error_log) //: text|null
GLOBAL_PROTECT(sql_error_log)

GLOBAL_VAR(query_debug_log) //: text|null
GLOBAL_PROTECT(query_debug_log)

GLOBAL_VAR(debug_log) //: text|null
GLOBAL_PROTECT(debug_log)

GLOBAL_VAR(href_logfile) //: text|null
GLOBAL_PROTECT(href_logfile)

/// All bomb related messages
GLOBAL_LIST_EMPTY(bombers) //: list(text)
GLOBAL_PROTECT(bombers)

/// Stores who uploaded laws to which silicon-based lifeform, and what the law was
GLOBAL_LIST_EMPTY(lawchanges) //: list(text)
GLOBAL_PROTECT(lawchanges)

#undef DECLARE_LOG
#undef DECLARE_LOG_NAMED
#undef START_LOG
#undef DONT_START_LOG

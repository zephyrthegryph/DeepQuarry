/// gives us the stack trace from CRASH() without ending the current proc.
/// Do not call directly, use the [stack_trace] macro instead.
/proc/_stack_trace(message as text, file as text, line as num) as null
	READS_FROM()
	CRASH("[message][WORKAROUND_IDENTIFIER][json_encode(list(file, line))][WORKAROUND_IDENTIFIER]")

/// While a list, report_caught_exception() appends "context: name" here instead of
/// raising a runtime (unit tests that exercise a catch on purpose).
GLOBAL_VAR(caught_capture) //: list(text)|null

/// "system: error" for each system whose initialize() threw at boot (kernel_boot_system()); the boot gate fails on any.
GLOBAL_LIST_EMPTY(boot_system_failures) //: list(text)

/// The one way a try/catch reports what it caught: logs a context line, then
/// hands the exception to world/Error, so its file, line and stack reach the
/// runtime log and it counts as a runtime (a test run with one fails).
/// tools/ci/silent_catch_lint.py rejects a catch block that does neither this,
/// a rethrow, a stack_trace/CRASH, nor (outside the core dirs) a log call.
/proc/report_caught_exception(exception/E, context as text) as null
	var/exception/ex = E
	if(!istype(ex))
		ex = new /exception("non-exception thrown: [E]", "", 0)
	var/list/capture /*: list(text) */ = GLOB.caught_capture
	if(islist(capture))
		capture += "[context]: [ex.name]"
		return
	log_runtime("CAUGHT EXCEPTION ([context]): [ex.name] at [ex.file]:[ex.line]")
	world.Error(ex)

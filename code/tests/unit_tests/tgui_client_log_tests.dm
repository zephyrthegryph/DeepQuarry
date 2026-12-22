// What a tgui page reports goes to tgui.log (its own category), with the window and document it came from, and one client cannot flood it.

/datum/unit_test/tgui_client_report_reaches_its_own_log
/datum/unit_test/tgui_client_report_reaches_its_own_log/Run()
	var/datum/log_category/category = logger.log_categories[LOG_CATEGORY_TGUI_CLIENT]
	TEST_ASSERT_NOTNULL(category, "tgui.log has its own category")
	var/before = category.entry_count
	log_tgui_client_report(null, list("kind" = "mount", "window" = "browseroutput", "document" = "browseroutput-2.5-3", "name" = "column page", "outcome" = "retried", "message" = "Target container is not a DOM element", "trail" = "bundle-start@10"), null, "browseroutput-2.5-3")
	TEST_ASSERT_EQUAL(category.entry_count, before + 1, "a failure report is one tgui.log entry")
	var/datum/log_entry/entry = category.log_ring[length(category.log_ring)]
	TEST_ASSERT(findtext(entry.message, "window=browseroutput"), "the entry names the window ([entry.message])")
	TEST_ASSERT(findtext(entry.message, "document=browseroutput-2.5-3"), "the entry names the document ([entry.message])")
	TEST_ASSERT(findtext(entry.message, "interface=column page"), "the entry names the interface ([entry.message])")
	log_tgui_client_report(null, list("kind" = "breadcrumb", "window" = "browseroutput", "crumbs" = list(list("script-start", 3, "readyState=loading"), list("root-mounted", 40))), null, "browseroutput-2.5-3")
	entry = category.log_ring[length(category.log_ring)]
	TEST_ASSERT(findtext(entry.message, "script-start@3(readyState=loading)") && findtext(entry.message, "root-mounted@40"), "breadcrumbs are written in order with their times ([entry.message])")

/datum/unit_test/tgui_client_report_text_is_bounded
/datum/unit_test/tgui_client_report_text_is_bounded/Run()
	TEST_ASSERT_EQUAL(length(tgui_client_text(pad_text(300), 40)), 40, "a page's text field is cut to its bound")
	TEST_ASSERT_NULL(tgui_client_text(list("a")), "a list is not text")

/datum/unit_test/log_timestamp_round_trip/Run()
	var/stamp = "2026-12-15 23:59:59.007"
	var/datum/log_entry/entry = new(stamp, LOG_CATEGORY_RUNTIME, "sample")
	TEST_ASSERT_EQUAL(entry.timestamp_text(), stamp, "millisecond precision survives ring storage")
	TEST_ASSERT(findtext(entry.to_readable_text(), stamp), "readable format keeps the timestamp")
	var/list/decoded = json_decode(entry.to_json_text())
	TEST_ASSERT_EQUAL(decoded[LOG_ENTRY_KEY_TIMESTAMP], stamp, "JSON preserves the timestamp")
	var/old_id = entry.id
	entry.set_record(stamp, LOG_CATEGORY_RUNTIME, "with metadata", ENTRY_USE_DATA_W_READABLE, list("a" = 1), list("a" = "v1"))
	var/list/previous = entry.data
	entry.set_record(stamp, LOG_CATEGORY_RUNTIME, "replacement", NONE, null, null)
	TEST_ASSERT(entry.id > old_id, "a reused slot receives a fresh serial")
	TEST_ASSERT_EQUAL(previous["a"], 1, "previously emitted metadata survives replacement")
	TEST_ASSERT_NULL(entry.data, "replacement clears data")
	TEST_ASSERT_NULL(entry.semver_store, "replacement clears versions")
	TEST_ASSERT_EQUAL(entry.message, "replacement", "the newest message is stored")
	qdel(entry)

/// A string of `n` characters.
/proc/pad_text(n as num) as text
	. = ""
	for(var/i in 1 to n)
		. += "x"

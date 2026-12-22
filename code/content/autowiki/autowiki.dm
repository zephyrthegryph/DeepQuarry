/// When the `AUTOWIKI` define is enabled, will generate an output file for tools/autowiki/autowiki.js to consume.
/// Autowiki code intentionally still *exists* even without the define, to ensure developers notice
/// when they break it immediately, rather than until CI or worse, call time.
#if defined(AUTOWIKI) || defined(UNIT_TESTS)
/proc/setup_autowiki()
	Kernel.sleep_offline_after_initializations = FALSE
	SSticker.OnRoundstart(null, GLOBAL_PROC_REF(generate_autowiki))
	SSticker.request_immediate_start(TRUE)
	CONFIG_SET(number/round_end_countdown, 0)

/proc/generate_autowiki()
	var/output = generate_autowiki_output()
	rustg_file_write(output, "data/autowiki_edits.txt")
	spent(world)
#endif

/// Returns a string of the autowiki output file
/proc/generate_autowiki_output() as text
	var/total_output = ""

	for (var/datum/autowiki/autowiki_type /*: path /datum/autowiki */ as anything in subtypesof(/datum/autowiki))
		var/datum/autowiki/autowiki = new autowiki_type
		var/output = autowiki.generate()

		if (!istext(output))
			CRASH("[autowiki_type] does not generate a proper output!")

		total_output += json_encode(list(
			"title" = autowiki.page,
			"text" = output,
		)) + "\n"

	return total_output

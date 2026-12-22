/**
 * Window-data pins: a generated snapshot of what a window host shows (its ui_data output) after a scripted set of state changes,
 * recorded on the code as it is before a host's window conversion (hand update_uis() calls and changed() marks deleted, the state
 * it shows tracked) and checked after it. Guide: doc/rewrite/snapshot_pins.md ("Window data pins").
 *
 *   bash tools/pin_check.sh --ui /datum/newscaster_panel      # before converting: make the empty pin file and record it
 *   ...convert...
 *   bash tools/focused_test.sh ui_data_pin            # after: what changed, row by row
 *
 * A pin is a /datum/ui_pin subtype in a ui_pins_*.dm file: host_type names the host (its snapshot file is
 * snapshots/ui_pins/<type with / as .>.txt) and script() builds the host, then alternates mutations (the way the window's own buttons and
 * the world change what it shows) with snap("label") calls. Every snap() writes one row per top-level key of the host's tgui_data():
 *
 *   <label> | <key>: <json of the value>
 *
 * Refs ([0x...]) are written as [ref], keys are sorted, and a driver keeps clock readings, random values and anything else that
 * differs between runs out of the data it snaps (or out of the host it builds). script() must work with no client: the data is read
 * through tgui_data(user, null, state), the way the window reads it, and state changes go through the host's own handlers.
 */
#define UI_PIN_DIR "code/tests/unit_tests/snapshots/ui_pins/"

/// A window stand-in for the pins and the push tests: counts the pushes the framework delivers to it (no client, no browser).
/datum/tgui/ui_probe
	var/pushes = 0
	/// The UI_PUSH_* bits the last delivery carried.
	var/last_owed = 0
	/// Status re-checks (process_status() calls) the framework made.
	var/status_checks = 0

/datum/tgui/ui_probe/New()
	return

/datum/tgui/ui_probe/push_coalesced(owed = UI_PUSH_DATA as num)
	pushes++
	last_owed = owed
	return TRUE

/datum/tgui/ui_probe/process_status()
	status_checks++
	return FALSE

/// One scripted host. Abstract; the subtypes live in ui_pins_*.dm.
/datum/ui_pin
	/// The host's type: the pin's snapshot file.
	var/host_type //: path|null
	var/datum/unit_test/test
	var/mob/living/carbon/human/user
	var/datum/host
	/// Window stand-in listening to the host (open_tguis), so a driver can count the pushes a step caused.
	var/datum/tgui/ui_probe/probe
	var/list/rows = list()
	/// label -> the data of the step before it, to know whether a step changed what the window shows.
	var/list/last_data
	var/list/changed_steps = list()
	var/list/pushes_by_step = list()

/// Builds the host and drives it. `T` is a clean floor tile; `test` allocates what the driver makes.
/datum/ui_pin/proc/script(turf/T) as null
	return

/// Attaches the probe window to the host: from here on every snap() records the pushes the step before it caused.
/datum/ui_pin/proc/watch_host() as null
	probe = test.allocate(/datum/tgui/ui_probe)
	LAZYADD(host.open_tguis, probe)

/// Writes the rows of the host's window data under `label`.
/datum/ui_pin/proc/snap(label as text) as null
	var/datum/tgui_state/state = GLOB.tgui_always_state
	var/list/data = host.tgui_data(user, null, state)
	if(!islist(data))
		rows += "[label] | <no data>"
		return
	var/list/keys = list()
	for(var/key in data)
		keys += "[key]"
	sortTim(keys, GLOBAL_PROC_REF(cmp_text_asc))
	var/list/now = list()
	for(var/key in keys)
		var/text = ui_pin_text(data[key])
		if(isnum(data[key]) && (key == "ref" || copytext(key, -4) == "_ref")) // a field named for a handle: its number is rolled per world
			text = "\"\[ref\]\""
		rows += "[label] | [key]: [text]"
		now[key] = text
	var/changed = !isnull(last_data) && !ui_pin_same(last_data, now)
	changed_steps[label] = changed
	pushes_by_step[label] = probe ? probe.pushes : null
	last_data = now

/// The text of one value of window data: JSON with refs and clock readings made stable.
/proc/ui_pin_text(value) as text
	var/static/regex/ref_text = regex(@"\[0x[0-9a-fA-F]+\]", "g")
	var/static/regex/token_text = regex(@"admin_token=([0-9a-f]+|@href_token@)", "g")
	// A handle (a number, or its text): a whole value in quotes, or a "ref" row's (a bare number elsewhere cannot be told from a count).
	var/static/regex/handle_whole = regex(@"^\x22[1-9][0-9]*\x22$")
	var/static/regex/handle_text = regex(@"(ref\x22:)(?:\x22[1-9][0-9]*\x22|[1-9][0-9]*)", "g")
	var/static/regex/gene_text = regex(@".name.:.[^,}]*:([0-9]+).,.tname.:.[^}]*?.,.state.", "g")
	// Which blocks hold a gene at all is rolled too (setupgenetics() picks each trait gene's block), so an idle cell, holding a gene or not, reads the same.
	var/static/regex/idle_cell = regex(@"\{.block.:([0-9]+),.name.:(null|.gene:[0-9]+.),(.tname.:null,)?.state.:.(empty|inactive).\}", "g")
	var/text = json_encode(value)
	text = ref_text.Replace(text, "\[ref\]")
	text = handle_whole.Replace(text, "\"\[ref\]\"")
	text = handle_text.Replace(text, "$1\"\[ref\]\"")
	// Only values rolled per world are masked: the admin href token, and the gene behind each DNA block (the block and its state are what
	// the window shows).
	text = token_text.Replace(text, "admin_token=\[token\]")
	text = gene_text.Replace(text, "\"name\":\"gene:$1\",\"state\"")
	text = idle_cell.Replace(text, "{\"block\":$1,\"state\":\"idle\"}")
	return text

/proc/ui_pin_same(list/a, list/b) as num
	if(length(a) != length(b))
		return FALSE
	for(var/key in a)
		if(a[key] != b[key])
			return FALSE
	return TRUE

/// Makes the human who reads the window.
/datum/ui_pin/proc/make_user(turf/T) as /mob/living/carbon/human
	user = test.allocate(/mob/living/carbon/human, T)
	// A spawned human rolls its name and its nutrition: the windows show both, so pin them.
	user.fully_replace_character_name(user.real_name, "Pin Tester")
	user.set_nutrition(living_rules_of(user).max_nutrition)
	return user

/// The pin of `host_type`, or null.
/proc/ui_pin_for(host_type) /*returns: path*/
	for(var/path in subtypesof(/datum/ui_pin))
		var/datum/ui_pin/P = path
		if(initial(P.host_type) == host_type)
			return path
	return null

/// Runs the driver of `host_type` and returns its pin (rows, per-step push counts), or null when no driver exists.
/datum/unit_test/proc/ui_pin_run(host_type) as /datum/ui_pin
	var/path = ui_pin_for(host_type)
	if(!path)
		return null
	var/datum/ui_pin/P = new path
	P.test = src
	rand_seed(test_seed_for("[host_type]"))
	try
		P.script(test_floor())
	catch(var/exception/e)
		var/static/regex/where = regex(@"^\S+\.dm:\d+:")
		P.rows += "runtime: [where.Replace(e.name, "")]" // without the file and line, which move with unrelated edits
	return P

/datum/unit_test/ui_data_pin

/datum/unit_test/ui_data_pin/Run()
	var/list/bad = list()
	var/list/expected_by_type = snapshot_read_dir(UI_PIN_DIR, bad)
	if(!length(expected_by_type) && !length(bad))
		return // no pins recorded
	var/list/actual_by_type = list()
	for(var/type in expected_by_type)
		var/datum/ui_pin/P = ui_pin_run(type)
		if(!P)
			bad += "[replacetext(copytext("[type]", 2), "/", ".")].txt"
			continue
		actual_by_type[type] = P.rows
	var/report = snapshot_compare(UI_PIN_DIR, "ui_pins", actual_by_type, expected_by_type, bad)
	TEST_ASSERT(isnull(report), report)

#undef UI_PIN_DIR

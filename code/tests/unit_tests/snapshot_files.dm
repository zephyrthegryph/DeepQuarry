/**
 * Snapshot files: a recorded snapshot kept as one text file per type, outside the DM.
 *
 * A snapshot test (the xform pins, the UI pins) records a few
 * text rows per type. The rows live in `code/tests/unit_tests/snapshots/<snapshot>/<type>.txt`, where
 * <type> is the type path without its leading slash and with `/` written as `.`
 * (`/obj/machinery/atm` is `obj.machinery.atm.txt`), one row per line. So:
 *
 *   - two branches that touch different types never edit the same file (the old inline `expected = list(...)`
 *     conflicted on nearly every parallel conversion);
 *   - the files are read at run time, not compiled: a snapshot-only change reuses the cached .dmb;
 *   - the set of types is the set of files: adding a type is adding its file (an empty file is a type
 *     not recorded yet, which the next run records instead of failing).
 *
 * Blessing: `bash tools/focused_test.sh --bless <test>` (world param snapshot-bless=1) writes each type's
 * current rows over its file instead of failing; review the diff and commit it. Without it, a mismatch fails
 * with every differing row, and the current rows are written to data/test-snapshots/<snapshot>/ for a look.
 * Guide: doc/rewrite/snapshot_pins.md.
 */

#define SNAPSHOT_ROOT "code/tests/unit_tests/snapshots/"

/// The file that holds `type`'s rows under `dir` (a directory path ending in /).
/proc/snapshot_type_file(dir as text, type) as text
	return "[dir][replacetext(copytext("[type]", 2), "/", ".")].txt"

/// Whether this run writes snapshots instead of checking them (`--bless`).
/proc/snapshot_blessing() as num
	return world.params?["snapshot-bless"] == "1"

/// The lines of one snapshot file as written (blank lines dropped, CRLF tolerated).
/proc/snapshot_plain_rows(file_name as text) as /list
	. = list()
	var/text = file2text(file_name)
	if(!text)
		return
	for(var/line in splittext(text, "\n"))
		line = replacetext(line, ascii2text(13), "")
		if(length(line))
			. += line

/// The rows of one snapshot file.
/proc/snapshot_file_rows(file_name as text) as /list
	return snapshot_plain_rows(file_name)

/**
 * Every type recorded under `dir`: an assoc list type => its rows, in type order. A file whose name is
 * not a type (renamed or deleted since) is listed in `bad` and left out.
 */
/proc/snapshot_read_dir(dir as text, list/bad) as /list
	. = list()
	var/list/names = flist(dir)
	sortTim(names, GLOBAL_PROC_REF(cmp_text_asc))
	for(var/name in names)
		if(copytext(name, -4) != ".txt")
			continue
		var/path = text2type("/[replacetext(copytext(name, 1, -4), ".", "/")]")
		if(!path)
			bad?.Add(name)
			continue
		.[path] = snapshot_file_rows("[dir][name]")

/// Writes `type`'s rows over its file under `dir`.
/proc/snapshot_write(dir as text, type, list/rows) as null
	var/file_name = snapshot_type_file(dir, type)
	fdel(file_name)
	text2file(length(rows) ? "[jointext(rows, "\n")]\n" : "", file_name)

/**
 * Compares the rows a snapshot test produced with the recorded ones: null when they match (or when this run
 * blesses, after writing them), else the failure text listing every differing row. `dir` is the snapshot
 * directory, `name` its short name (for data/test-snapshots/<name>/).
 */
/proc/snapshot_compare(dir as text, name as text, list/actual_by_type, list/expected_by_type, list/bad_files) as text
	if(snapshot_blessing())
		for(var/type in actual_by_type)
			snapshot_write(dir, type, actual_by_type[type])
			fdel(snapshot_type_file("data/test-snapshots/[name]/", type))
		log_test("snapshot [name]: blessed [length(actual_by_type)] type file(s) under [dir]")
		return null
	// Each differing row once, with the types it differs for: a change to an inherited row reads as one line, not one per type.
	var/list/mismatches = list()
	for(var/file_name in bad_files)
		mismatches["[dir][file_name] names no type (renamed or deleted?): delete or rename the file"] = list()
	for(var/type in actual_by_type)
		var/list/actual = actual_by_type[type]
		var/list/expected = expected_by_type[type] || list()
		// An empty file is a type not recorded yet record it, don't fail.
		if(!length(expected) && length(actual))
			snapshot_write(dir, type, actual)
			fdel(snapshot_type_file("data/test-snapshots/[name]/", type))
			log_test("snapshot [name]: recorded [type] ([length(actual)] rows) into [snapshot_type_file(dir, type)]")
			continue
		var/differs = FALSE
		for(var/line in actual)
			if(!(line in expected))
				snapshot_note_mismatch(mismatches, "new or changed snapshot: [line]", type)
				differs = TRUE
		for(var/line in expected)
			if(!(line in actual))
				snapshot_note_mismatch(mismatches, "missing snapshot: [line]", type)
				differs = TRUE
		// The current rows of a differing type go to data/test-snapshots/<name>/; a type that matches now drops any file an earlier
		// run left there, so the directory never shows rows that no longer differ.
		if(differs)
			snapshot_write("data/test-snapshots/[name]/", type, actual)
		else
			fdel(snapshot_type_file("data/test-snapshots/[name]/", type))
	if(!length(mismatches))
		return null
	var/report = "[length(mismatches)] snapshot rows differ (current rows in data/test-snapshots/[name]/; `bash tools/focused_test.sh --bless <test>` rewrites [dir]):"
	for(var/row in mismatches)
		var/list/types = mismatches[row]
		switch(length(types))
			if(0)
				report += "\n[row]"
			if(1)
				report += "\n[row] ([types[1]])"
			else
				report += "\n[row] ([length(types)] types: [jointext(types.Copy(1, min(length(types), 3) + 1), ", ")][length(types) > 3 ? ", ..." : ""])"
	return report

/// Records that `row` differs for `type` (each distinct row is reported once, with its types).
/proc/snapshot_note_mismatch(list/mismatches, row as text, type) as null
	var/list/types = mismatches[row]
	if(!types)
		types = list()
		mismatches[row] = types
	types += type

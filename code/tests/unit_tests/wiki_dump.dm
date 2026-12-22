// The wiki dump: every article, serialized exactly as the window is sent it (wiki_window_data), written under data/wiki_dump/ for the static
// viewer (tools/wiki_live/publish.ts). The test always runs the serialization, so a page that cannot be built or does not survive
// json_encode fails here whether or not anyone uses the dump.
//
//   data/wiki_dump/wiki.json            the window's static data (index, readmes, readme_of, empty_folders), when it was made, and (dump only, never sent to the
//                                       game window) where each page and folder README is written: "sources" (article id -> kind "page" with
//                                       the file and the /datum/wiki_page type, or "generated" with the file and the body proc), "readme_sources"
//                                       (folder path -> kind "readme" or "template", the key in readmes.dm and the file: the folder's one editable
//                                       text, moved page bodies included) and "readme_generated" (folder path -> the generated article that follows
//                                       its text: id, proc, file and the tail's block count; the folder's README is its text then that tail, no heading between)
//   data/wiki_dump/articles/<n>.json    wiki_window_data() of the n-th index row (0-based), one file per article

#define WIKI_DUMP_DIR "data/wiki_dump"
#define WIKI_SOURCE_DIRS list("code/content/wiki/pages/", "code/content/wiki/sources/", "code/content/wiki/")
#define WIKI_READMES_FILE "code/content/wiki/readmes.dm"

/// Where each authored page (id -> file) and each body proc (name -> file) is written, read from the wiki's source files.
/proc/wiki_dump_source_files() as /list
	var/list/page_file = list()
	var/list/proc_file = list()
	for(var/dir in WIKI_SOURCE_DIRS)
		for(var/name in flist(dir))
			if(copytext(name, -3) != ".dm")
				continue
			var/file = "[dir][name]"
			for(var/line in splittext(file2text(file), "\n"))
				if(copytext(line, 1, 7) == "\tid = ")
					var/id = copytext(line, 8, findtext(line, "\"", 8))
					if(!page_file[id])
						page_file[id] = file
				else if(copytext(line, 1, 7) == "/proc/")
					var/proc_name = copytext(line, 7, findtext(line, "(", 7))
					if(!proc_file[proc_name])
						proc_file[proc_name] = file
	return list("pages" = page_file, "procs" = proc_file)

/// The source of every article and folder README: article id -> list("kind", "file", ...), folder path -> list("kind", "key", "file").
/proc/wiki_dump_sources() as /list
	var/list/files = wiki_dump_source_files()
	var/list/page_file = files["pages"]
	var/list/proc_file = files["procs"]
	var/list/sources = list()
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		var/body_proc = article["body_proc"]
		if(body_proc == GLOBAL_PROC_REF(wiki_authored_body))
			sources[id] = list("kind" = "page", "file" = page_file[id], "type" = "[article["body_key"]]")
		else
			var/list/bits = splittext("[body_proc]", "/")
			var/proc_name = bits[length(bits)]
			sources[id] = list("kind" = "generated", "file" = proc_file[proc_name], "proc" = proc_name)
	var/list/readme_sources = list()
	var/list/readme_generated = list()
	var/list/tail_ids = GLOBAL_TABLE_GET(wiki_readme_articles_table)
	for(var/path in wiki_folder_paths())
		var/list/ids = tail_ids[path]
		// A folder with a generated tail uses its own text only, never a template (build_wiki_readmes).
		var/list/entry = wiki_folder_readme_entry(path, !length(ids))
		if(entry)
			readme_sources[path] = list("kind" = entry["kind"], "key" = entry["key"], "file" = WIKI_READMES_FILE)
		if(length(ids))
			var/list/tail = sources[ids[1]]
			// "blocks": how many blocks at the end of the folder's README the generated articles add (build_wiki_readmes), so the
			// live viewer keeps them after an edited README text whatever text the dump was made from.
			var/tail_blocks = 0
			for(var/tail_id in ids)
				var/list/tail_blocks_of = wiki_article(tail_id)["blocks"]
				tail_blocks += length(tail_blocks_of)
			readme_generated[path] = list("id" = ids[1], "proc" = tail["proc"], "file" = tail["file"], "blocks" = tail_blocks)
	return list("sources" = sources, "readme_sources" = readme_sources, "readme_generated" = readme_generated)

/datum/unit_test/wiki_dump

/datum/unit_test/wiki_dump/Run()
	var/list/rows = GLOBAL_TABLE_GET(wiki_index_rows_table)
	var/list/index = wiki_index()
	TEST_ASSERT(length(rows) && length(rows) + length(GLOBAL_TABLE_GET(wiki_readme_of_table)) - length(GLOB.wiki_readme_aliases) == length(index), "the window's index lists every article that is not a folder's generated README")
	var/total = 0
	var/list/bad = list()
	for(var/n in 1 to length(rows))
		var/list/row = rows[n]
		var/id = row[1]
		var/list/data = wiki_window_data(id)
		var/list/article = data["article"]
		if(!article || article["id"] != id)
			bad += "[id] (no article)"
			continue
		var/text = json_encode(data)
		if(!length(text) || !islist(json_decode(text)))
			bad += "[id] (does not round-trip through json)"
			continue
		rustg_file_write(text, "[WIKI_DUMP_DIR]/articles/[n - 1].json")
		total += length(text)
	// The generated README tails are not listed (they follow their folder's text), but they serialize like any article.
	var/list/tails = GLOBAL_TABLE_GET(wiki_readme_articles_table)
	for(var/folder in tails)
		for(var/id in tails[folder])
			var/list/data = wiki_window_data(id)
			if(!data["article"] || !islist(json_decode(json_encode(data))))
				bad += "[id] (a README article that does not serialize)"
	TEST_ASSERT(!length(bad), "[length(bad)] article(s) do not serialize: [english_list(bad.Copy(1, min(length(bad), 30) + 1))]")
	var/list/source_info = wiki_dump_sources()
	var/meta = json_encode(list(
		"index" = rows,
		"readmes" = GLOBAL_TABLE_GET(wiki_readmes_table),
		"readme_of" = GLOBAL_TABLE_GET(wiki_readme_of_table),
		"empty_folders" = GLOBAL_TABLE_GET(wiki_empty_folders_table),
		"generated" = time2text(world.realtime, "YYYY-MM-DD hh:mm:ss"),
		"articles" = length(rows),
		"sources" = source_info["sources"],
		"readme_sources" = source_info["readme_sources"],
		"readme_generated" = source_info["readme_generated"],
	))
	rustg_file_write(meta, "[WIKI_DUMP_DIR]/wiki.json")
	log_world("WIKI DUMP: wrote [length(rows)] article(s) ([total] bytes) and wiki.json ([length(meta)] bytes) to [WIKI_DUMP_DIR]/")

#undef WIKI_DUMP_DIR
#undef WIKI_SOURCE_DIRS
#undef WIKI_READMES_FILE

/// The dump says where every page and folder README is written: an authored page names its file and type, a generated page its body proc and
/// file, a folder its key in readmes.dm.
/datum/unit_test/wiki_dump_sources

/datum/unit_test/wiki_dump_sources/Run()
	var/list/info = wiki_dump_sources()
	var/list/sources = info["sources"]
	TEST_ASSERT_EQUAL(length(sources), length(wiki_index()), "every article has a source")
	var/list/page = sources["guide/medical/triage"]
	TEST_ASSERT_EQUAL(page["kind"], "page", "an authored page is a page")
	TEST_ASSERT_EQUAL(page["file"], "code/content/wiki/pages/guides.dm", "and names the file that holds its /datum/wiki_page")
	TEST_ASSERT(findtext(file2text(page["file"]), "id = \"guide/medical/triage\""), "which does declare that id")
	var/list/missing = list()
	for(var/id in sources)
		var/list/source = sources[id]
		if(!source["file"] || !fexists(source["file"]))
			missing += "[id] ([source["kind"]] [source["proc"] || source["type"]])"
	TEST_ASSERT(!length(missing), "[length(missing)] article(s) with no source file: [english_list(missing.Copy(1, min(length(missing), 20) + 1))]")
	var/list/generated = sources["chem/purity"]
	TEST_ASSERT_EQUAL(generated["kind"], "generated", "a built page is generated")
	TEST_ASSERT_EQUAL(generated["proc"], "wiki_purity_body", "and names its body proc")
	var/list/folders = info["readme_sources"]
	var/list/generated_tails = info["readme_generated"]
	var/list/sent = GLOBAL_TABLE_GET(wiki_readmes_table)
	var/list/unsourced = list()
	for(var/path in sent)
		if(!folders[path] && !generated_tails[path])
			unsourced += "[path]"
	TEST_ASSERT(!length(unsourced), "[length(unsourced)] folder README(s) with no source entry: [english_list(unsourced.Copy(1, min(length(unsourced), 20) + 1))]")
	for(var/path in folders + generated_tails)
		TEST_ASSERT(sent[path], "the source entry for [path] is for a folder README the window gets")
	var/readmes_file = "code/content/wiki/readmes.dm"
	var/station_file = "code/content/wiki/sources/station.dm"
	// One folder of each kind, with its exact entry.
	TEST_ASSERT_EQUAL(json_encode(folders["Departments/Medical/Drugs"]), json_encode(list("kind" = "readme", "key" = "Departments/Medical/Drugs", "file" = readmes_file)), "a written README names its own key")
	TEST_ASSERT_EQUAL(json_encode(folders["Departments/Security/Jobs"]), json_encode(list("kind" = "readme", "key" = "Departments/*/Jobs", "file" = readmes_file)), "a department's Jobs folder names its wildcard key")
	TEST_ASSERT_EQUAL(json_encode(folders["Departments/Medical/Drugs/Other"]), json_encode(list("kind" = "template", "key" = "Departments/Medical/Drugs", "file" = readmes_file)), "a folder made from data names its template")
	// A moved page body is the folder's text (a "readme"), and the generated article that follows it is named beside it.
	TEST_ASSERT_EQUAL(json_encode(folders["Departments/Medical"]), json_encode(list("kind" = "readme", "key" = "Departments/Medical", "file" = readmes_file)), "the medical reference's body is the medical folder's text")
	TEST_ASSERT_EQUAL(json_encode(generated_tails["Departments/Medical"]), json_encode(list("id" = "dept/medical", "proc" = "wiki_dept_body", "file" = station_file, "blocks" = 2)), "and the department page follows it as a generated tail")
	// A folder with no text of its own is its generated tail alone.
	TEST_ASSERT(isnull(folders["Departments/Command"]), "a department has no text of its own")
	TEST_ASSERT_EQUAL(json_encode(generated_tails["Departments/Command"]), json_encode(list("id" = "dept/command", "proc" = "wiki_dept_body", "file" = station_file, "blocks" = 2)), "its README is the generated department page")
	TEST_ASSERT_EQUAL(json_encode(folders["Lore/Species"]), json_encode(list("kind" = "readme", "key" = "Lore/Species", "file" = readmes_file)), "a lore chapter's README is written text in readmes.dm")
	TEST_ASSERT(isnull(generated_tails["Lore/Species"]), "with no generated tail")
	var/list/lore = sources["lore/species/human"]
	TEST_ASSERT_EQUAL(lore["kind"], "page", "a lore page is a written page")
	TEST_ASSERT_EQUAL(lore["file"], "code/content/wiki/pages/lore.dm", "in the lore file")

/datum/unit_test/medical_reference_export

/datum/unit_test/medical_reference_export/Run()
	var/list/book = medical_book_data()
	var/list/context = wiki_med_context()
	var/list/triggers = book["causes"]
	var/index = 0
	for(var/datum/affliction_trigger/c as anything in affliction_triggers_registry())
		var/list/entry = triggers[++index]
		var/list/limits = list()
		if(istype(c, /datum/affliction_trigger/injury))
			var/datum/affliction_trigger/injury/I = c
			limits = list("wound"=I.wound_class, "regions"=I.body_regions, "minimum"=I.min_damage, "cumulative"=I.min_cumulative_damage)
		if(istype(c, /datum/affliction_trigger/organ_integrity))
			var/datum/affliction_trigger/organ_integrity/O = c
			limits = list("organ"=O.organ, "threshold_pct"=O.threshold_pct)
		if(istype(c, /datum/affliction_trigger/progression))
			var/datum/affliction_trigger/progression/P = c
			limits = list("from"=_condition_name(P.source_condition), "severity"=P.threshold)
		if(istype(c, /datum/affliction_trigger/infection))
			var/datum/affliction_trigger/infection/G = c
			limits = list("organ"=G.organ, "germs"=G.threshold_level)
		if(istype(c, /datum/affliction_trigger/metric))
			var/datum/affliction_trigger/metric/M = c
			limits = list("metric"=M.metric, "comparison"=M.cmp, "organ"=M.host_organ)
		entry["limits"] = limits
		var/j = 0
		for(var/datum/affliction_trigger_outcome/o as anything in c.produces)
			var/list/result = entry["produces"][++j]
			result["threshold"] = o.threshold
			result["chance"] = o.chance
	var/list/out = list("conditions"=book["conditions"], "symptoms"=book["symptoms"], "causes"=context["causes"], "triggers"=triggers)
	rustg_file_write(json_encode(out), "data/medical-reference.json")

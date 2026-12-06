// The station wiki (code/content/wiki/): every article has a title, a place and a body; no id is used twice; every link resolves; the medical
// pages cover every catalogued condition and every treatment mechanism; every catalogued medical entry carries a description of its own.

/// No two sources add the same id.
/datum/unit_test/wiki_no_duplicate_ids

/datum/unit_test/wiki_no_duplicate_ids/Run()
	wiki_index()
	TEST_ASSERT(!length(GLOB.wiki_duplicate_ids), "article ids added twice: [english_list(GLOB.wiki_duplicate_ids)]")

/// Every article has a title, a section and a body with something in it.
/datum/unit_test/wiki_every_article_has_body

/datum/unit_test/wiki_every_article_has_body/Run()
	var/list/empty = list()
	for(var/id in wiki_index())
		var/list/article = wiki_article(id)
		if(!article["title"] || !article["path"] || !wiki_body_has_content(article["blocks"]))
			empty += id
	TEST_ASSERT(!length(empty), "[length(empty)] article(s) with no title, section or body: [english_list(empty.Copy(1, min(length(empty), 30) + 1))]")

/// Every link in every article and every folder README (links blocks and inline [[id]] links, tabs included) names an article that exists, or
/// an id that opens a folder (a README alias or a generated tail).
/datum/unit_test/wiki_links_resolve

/datum/unit_test/wiki_links_resolve/Run()
	var/list/index = wiki_index()
	var/list/opens = GLOBAL_TABLE_GET(wiki_readme_of_table)
	var/list/folders = wiki_folder_paths()
	var/list/broken = list()
	for(var/id in index)
		for(var/target in wiki_link_ids(wiki_article(id)["blocks"]))
			if(isnull(target))
				continue
			if(!wiki_link_resolves(target, index, opens, folders))
				broken |= "[id] -> [target]"
	// Every README, whether its text was moved from a page or written in readmes.dm.
	var/list/readmes = GLOBAL_TABLE_GET(wiki_readmes_table)
	TEST_ASSERT(length(readmes), "there are folder READMEs to check")
	for(var/folder in readmes)
		for(var/target in wiki_link_ids(readmes[folder]))
			if(isnull(target))
				continue
			if(!wiki_link_resolves(target, index, opens, folders))
				broken |= "README of [folder || "/"] -> [target]"
	// Notes (notes.dm) are shown on pages, so the links in them must resolve too.
	for(var/id in GLOB.wiki_notes)
		for(var/target in wiki_link_ids(wiki_markup_blocks(GLOB.wiki_notes[id])))
			if(!wiki_link_resolves(target, index, opens, folders))
				broken |= "note on [id] -> [target]"
		if(!index[id])
			broken |= "note on [id] (no such page)"
	TEST_ASSERT(!length(broken), "[length(broken)] broken link(s): [english_list(broken.Copy(1, min(length(broken), 30) + 1))]")

/// The generated medical pages cover every catalogued condition, every symptom, every trigger, every finding step and every treatment
/// mechanism a condition or a drug names, and each mechanism is explained.
/datum/unit_test/wiki_medical_coverage

/datum/unit_test/wiki_medical_coverage/Run()
	var/list/index = wiki_index()
	for(var/T in GLOBAL_TABLE_GET(catalogued_affliction_types))
		TEST_ASSERT(index[wiki_cond_id(T)], "no wiki article for the condition [T]")
		var/datum/affliction/proto = proto_of(T)
		for(var/tag in proto.treated_by)
			TEST_ASSERT(GLOB.treatment_tag_names[tag], "[T] is treated by [tag], which has no name")
		for(var/tag in proto.worsened_by_tags)
			TEST_ASSERT(GLOB.treatment_tag_names[tag], "[T] is worsened by [tag], which has no name")
	var/list/table = GLOBAL_TABLE_GET(reagent_tag_table)
	for(var/id in table)
		for(var/tag in table[id])
			TEST_ASSERT(GLOB.treatment_tag_names[tag], "[id] provides [tag], which has no name")
	for(var/tag in GLOB.treatment_tag_names)
		TEST_ASSERT(index[wiki_mech_id(tag)], "no wiki article for the mechanism [tag]")
		TEST_ASSERT(wiki_treatment_about(tag), "the mechanism [tag] has no explanation in GLOB.wiki_treatment_about")
	for(var/T in subtypesof(/datum/affliction_symptom))
		var/datum/affliction_symptom/symptom = T
		if(initial(symptom.abstract_type) == T)
			continue
		TEST_ASSERT(index[wiki_sym_id(T)], "no wiki article for the symptom [T]")
	for(var/datum/affliction_trigger/c as anything in affliction_triggers_registry())
		TEST_ASSERT(index[wiki_trigger_id(c.type)], "no wiki article for the trigger [c.type]")
	for(var/datum/surgical_step/S as anything in surgical_steps())
		if(S.finds)
			TEST_ASSERT(index[wiki_surgery_id(S.type)], "no wiki article for the finding step [S.type]")
	TEST_ASSERT(index[WIKI_ID_PURITY], "the purity page exists")

/// Every catalogued medical entry has a description of its own: conditions, symptoms, triggers and the drugs the book files by category.
/datum/unit_test/wiki_medical_entries_described

/datum/unit_test/wiki_medical_entries_described/Run()
	var/list/data = medical_book_data()
	var/list/missing = list()
	for(var/list/entry in data["conditions"])
		if(!entry["description"])
			missing += "condition [entry["id"]]"
	for(var/list/entry in data["symptoms"])
		if(!entry["clinical_description"])
			missing += "symptom [entry["id"]]"
	for(var/list/entry in data["causes"])
		if(!entry["description"])
			missing += "trigger [entry["id"]]"
	for(var/list/entry in data["surgeries"])
		if(!entry["description"])
			missing += "surgical step [entry["id"]]"
	for(var/id in reagent_category_table())
		if(!reagent_description(id))
			missing += "drug [id]"
	TEST_ASSERT(!length(missing), "[length(missing)] medical entr(ies) with no description: [english_list(missing.Copy(1, min(length(missing), 40) + 1))]")

/// A condition's causes gather every route: a trigger, another condition's complication and a chemical each show on the page they cause.
/datum/unit_test/wiki_causes_aggregate

/datum/unit_test/wiki_causes_aggregate/Run()
	var/list/causes = wiki_med_context()["causes"]
	var/list/concussion_causes = list()
	for(var/list/link in causes[wiki_cond_id(/datum/affliction/subdural_hematoma)])
		concussion_causes += link["id"]
	TEST_ASSERT(wiki_trigger_id(/datum/affliction_trigger/injury/blunt_head) in concussion_causes, "a subdural hematoma lists the head blow that causes it")
	var/multi = 0
	for(var/cond_id in causes)
		if(length(causes[cond_id]) > 1)
			multi++
	TEST_ASSERT(multi >= 10, "at least ten conditions list more than one cause (found [multi])")

/// Markup: headings, bullets, numbered steps, notes and paragraphs; inline links are found.
/datum/unit_test/wiki_markup

/datum/unit_test/wiki_markup/Run()
	var/list/blocks = wiki_markup_blocks("One line\nstill one.\n\n## Head\n- a\n- b\n1. first\n2. second\n> careful")
	TEST_ASSERT_EQUAL(length(blocks), 5, "paragraph, heading, bullets, steps and note")
	TEST_ASSERT_EQUAL(blocks[1]["t"], "One line\nstill one.", "lines of a paragraph keep their line break")
	var/list/spaced = wiki_markup_blocks("a\n\n\n\nb")
	TEST_ASSERT_EQUAL(length(spaced), 4, "two paragraphs and the two extra blank lines between them")
	TEST_ASSERT_EQUAL(spaced[2]["k"], "sp", "an extra blank line is a space block")
	TEST_ASSERT_EQUAL(blocks[3]["k"], "ul", "bullets")
	TEST_ASSERT_EQUAL(blocks[4]["items"][2], "second", "numbered steps lose their numbers")
	var/list/ids = wiki_text_link_ids("See [wiki_ref("a/b", "label")] and [wiki_ref("c")].")
	TEST_ASSERT_EQUAL(jointext(ids, ","), "a/b,c", "inline links are found with and without a label")
	var/list/folder_ids = wiki_text_link_ids("Open \[\[Departments/Medical/Drugs/|drugs]] or \[\[nope/|x]].")
	TEST_ASSERT_EQUAL(jointext(folder_ids, ","), "Departments/Medical/Drugs/,nope/", "a folder link keeps its trailing slash")
	var/list/folders = wiki_folder_paths()
	var/list/no_ids = list()
	TEST_ASSERT(wiki_link_resolves("Departments/Medical/Drugs/", no_ids, no_ids, folders), "a link ending in / resolves to a real folder")
	TEST_ASSERT(!wiki_link_resolves("nope/", no_ids, no_ids, folders), "a link to a folder that does not exist is broken")
	TEST_ASSERT(!wiki_link_resolves("Departments/Medical/Drugs", no_ids, no_ids, folders), "without the slash a folder path is not an article id")

/// The window sends the index once and the article the reader is on.
/datum/unit_test/wiki_window_sends_one_article

/datum/unit_test/wiki_window_sends_one_article/Run()
	var/datum/station_wiki/wiki = allocate(/datum/station_wiki)
	var/list/static_data = wiki.ui_static_data(null)
	TEST_ASSERT(length(static_data["index"]) > 100, "the index lists the articles")
	TEST_ASSERT_EQUAL(static_data["readme_of"][WIKI_ID_MEDICAL_INDEX], "Departments/Medical", "the medical reference's old id still opens the medical folder")
	TEST_ASSERT(isnull(wiki_article(WIKI_ID_MEDICAL_INDEX)), "the medical reference is no article of its own: its text is the folder's README")

/// Every catalogued item and machine has a description of its own (its design's or its type's), and is filed in a department's or the game's
/// catalogue.
/datum/unit_test/wiki_catalogue_described

/datum/unit_test/wiki_catalogue_described/Run()
	var/list/index = wiki_index()
	var/list/missing = list()
	var/count = 0
	for(var/id in index)
		if(findtext(id, "cat/") != 1)
			continue
		count++
		var/list/article = index[id]
		var/list/sources = GLOBAL_TABLE_GET(wiki_catalogue_sources_table)
		// Designed and ordered things are held to a description each; things only placed, sold or made are wiki_coverage's ratchet.
		if((sources["designs"][article["body_key"]] || sources["packs"][article["body_key"]]) && !wiki_catalogue_description(article["body_key"]))
			missing += "[article["body_key"]]"
		var/list/parts = splittext(article["path"], "/")
		TEST_ASSERT(parts[1] == "Departments" && length(parts) >= 4 && parts[3] == "Catalogue", "[id] is filed at [article["path"]], not in a department's catalogue")
	TEST_ASSERT(count > 100, "the catalogue lists the station's things ([count])")
	TEST_ASSERT(!length(missing), "[length(missing)] catalogued thing(s) with no description: [english_list(missing.Copy(1, min(length(missing), 40) + 1))]")

/// The departments, their jobs, the manuals and the lore are in the wiki.
/datum/unit_test/wiki_station_content

/datum/unit_test/wiki_station_content/Run()
	var/list/index = wiki_index()
	for(var/id in list(wiki_dept_id(DEPARTMENT_ENGINEERING), wiki_dept_id(DEPARTMENT_MEDICAL), wiki_dept_id(DEPARTMENT_RESEARCH), wiki_dept_id(DEPARTMENT_CARGO), wiki_dept_id(DEPARTMENT_SECURITY)))
		TEST_ASSERT(index[id], "no department page [id]")
	var/jobs = 0
	var/lore = 0
	var/manuals = 0
	for(var/id in index)
		if(findtext(id, "job/") == 1)
			jobs++
		else if(findtext(id, "lore/") == 1)
			lore++
		else if(findtext(id, "manual/") == 1)
			manuals++
	TEST_ASSERT(jobs >= 10, "the jobs have pages ([jobs])")
	TEST_ASSERT(lore >= 10, "the lore has pages ([lore])")
	TEST_ASSERT(manuals >= 5, "the manuals have pages ([manuals])")

/// Every department with work to explain has at least one guide, and the guides are filed under their department.
/datum/unit_test/wiki_guides

/datum/unit_test/wiki_guides/Run()
	var/list/index = wiki_index()
	for(var/id in list("guide/chemistry/lab", "guide/medical/triage", "guide/medical/surgery", "guide/engineering/power", "guide/engineering/atmos", "guide/research/basics", "guide/cargo/ordering", "guide/cargo/trade_ships", "guide/cargo/haggling", "guide/cargo/black_market", "guide/cargo/salvage"))
		TEST_ASSERT(index[id], "no guide [id]")
		TEST_ASSERT(findtext(index[id]["path"], "/Guides"), "[id] is filed at [index[id]["path"]], not under a department's guides")

/// The wiki is a client verb (every client has it from connecting, in the lobby and as an observer too), run by name from the Status
/// view's quick row and the Menu page; the stat panel does not list it again in a Help group of its own (that was a duplicate button).
/datum/unit_test/wiki_verb_is_an_unlisted_client_verb

/datum/unit_test/wiki_verb_is_an_unlisted_client_verb/Run()
	var/procpath/wiki_verb = /client/verb/open_station_wiki
	TEST_ASSERT_EQUAL(wiki_verb.name, "Station Wiki", "the verb is named Station Wiki (the panel's station-wiki command)")
	TEST_ASSERT(!verb_panel_listed(/client/verb/open_station_wiki), "the verb is not listed in the stat panel a second time")

/// Every folder in the index (and the root) has a README, and the top-level folders have text of their own, not a template's.
/datum/unit_test/wiki_every_folder_has_readme

/datum/unit_test/wiki_every_folder_has_readme/Run()
	var/list/folders = wiki_folder_paths()
	var/list/sent = GLOBAL_TABLE_GET(wiki_readmes_table)
	var/list/tails = GLOBAL_TABLE_GET(wiki_readme_articles_table)
	var/list/missing = list()
	for(var/path in folders)
		if(!length(sent[path]))
			missing += "[path || "/"]"
	TEST_ASSERT(!length(missing), "[length(missing)] folder(s) with no README: [english_list(missing.Copy(1, min(length(missing), 30) + 1))]")
	for(var/path in folders)
		if(path && !findtext(path, "/"))
			TEST_ASSERT(GLOB.wiki_folder_readmes[path] || tails[path], "top-level folder [path] has no README text or generated README of its own")
	TEST_ASSERT_EQUAL(length(sent), length(folders), "the window is sent a README for every folder")
	var/list/top = list()
	for(var/path in folders)
		if(path && !findtext(path, "/"))
			top += path
	TEST_ASSERT_EQUAL(english_list(sortList(top)), english_list(list("Creatures", "Departments", "Game", "Lore")), "the root holds exactly four folders")

/// A template fills in the folder's name, and an exact README wins over a template.
/datum/unit_test/wiki_readme_resolution

/datum/unit_test/wiki_readme_resolution/Run()
	TEST_ASSERT_EQUAL(wiki_folder_readme("Departments/Medical/Drugs/Analgesics"), "Medicines filed as Analgesics: dose, effect and warnings.", "a template fills in the folder name")
	TEST_ASSERT_EQUAL(wiki_folder_readme("Departments/Medical/Drugs"), GLOB.wiki_folder_readmes["Departments/Medical/Drugs"], "an exact README wins")
	TEST_ASSERT(length(wiki_folder_readme("Departments/Security/Jobs")), "a department wildcard covers the jobs folder")
	TEST_ASSERT(isnull(wiki_folder_readme("Nowhere/Nothing")), "an unknown folder has no README")

/// The wiki's home is the root folder's README: a reader on no article is sent no article, the root README is among the sent READMEs,
/// written as markup like an article body, and there is no separate welcome article.
/datum/unit_test/wiki_home_is_root_readme

/datum/unit_test/wiki_home_is_root_readme/Run()
	var/list/sent = GLOBAL_TABLE_GET(wiki_readmes_table)
	var/list/root = sent[""]
	TEST_ASSERT(length(root), "the root folder has a README for the home page")
	var/headings = 0
	for(var/list/block in root)
		if(block["k"] == "h")
			headings++
	TEST_ASSERT(headings >= 2, "the root README is full markup (headings and lists), not one line")
	TEST_ASSERT(isnull(wiki_article("")), "the home is no article")
	TEST_ASSERT(isnull(wiki_article("welcome")), "the old welcome article is gone: its text is the root README")
	var/list/index = wiki_index()
	var/list/dead = list()
	for(var/id in wiki_link_ids(root))
		if(!index[id])
			dead += id
	TEST_ASSERT(!length(dead), "the root README links only to pages that exist: [english_list(dead)]")

/// Nothing is left Uncategorised: every article is filed in a real folder, and the catalogue's last-resort groups hold next to nothing.
/datum/unit_test/wiki_nothing_uncategorised

/datum/unit_test/wiki_nothing_uncategorised/Run()
	var/list/index = wiki_index()
	var/list/lost = list()
	var/list/fallback = list()
	var/list/last_resort = list()
	for(var/group in GLOB.wiki_catalogue_fallback_groups)
		last_resort += GLOB.wiki_catalogue_fallback_groups[group]
	for(var/id in index)
		var/list/article = index[id]
		var/path = article["path"]
		if(!path || findtext(path, "Uncategorised") == 1)
			lost += "[id] ([path])"
		var/list/parts = splittext(path, "/")
		if(length(parts) >= 3 && (parts[length(parts)] in last_resort) && (parts[length(parts) - 1] == "Catalogue"))
			fallback += id
	TEST_ASSERT(!length(lost), "[length(lost)] article(s) uncategorised: [english_list(lost.Copy(1, min(length(lost), 30) + 1))]")
	TEST_ASSERT(length(fallback) <= 10, "[length(fallback)] catalogue thing(s) fell to a last-resort group; give them a row in GLOB.wiki_catalogue_departments: [english_list(fallback.Copy(1, min(length(fallback), 30) + 1))]")
	var/list/roots = list()
	for(var/path in wiki_folder_paths())
		if(path && !findtext(path, "/"))
			roots += path
	TEST_ASSERT(!(("Uncategorised") in roots), "there is no Uncategorised folder")

/// A folder's overview article is declared its README (`readme_of`), not guessed: every article whose title names a folder beside it, every
/// department's page and every index page declares the folder it is the README of, and that folder exists.
/datum/unit_test/wiki_readme_pairs_declared

/datum/unit_test/wiki_readme_pairs_declared/Run()
	var/list/index = wiki_index()
	var/list/folders = wiki_folder_paths()
	var/list/undeclared = list()
	var/list/dangling = list()
	var/pairs = 0
	for(var/id in index)
		var/list/article = index[id]
		var/declared = article["readme_of"]
		if(declared)
			pairs++
			if(!folders[declared])
				dangling += "[id] -> [declared]"
			continue
		if(folders["[article["path"]]/[article["title"]]"])
			undeclared += "[id] names the folder [article["path"]]/[article["title"]]"
		else if(findtext(id, "dept/") == 1 || copytext(id, -6) == "/index")
			undeclared += "[id] is an overview page"
	TEST_ASSERT(!length(undeclared), "[length(undeclared)] overview article(s) do not declare readme_of: [english_list(undeclared.Copy(1, min(length(undeclared), 30) + 1))]")
	TEST_ASSERT(!length(dangling), "readme_of names a folder that does not exist: [english_list(dangling)]")
	TEST_ASSERT(pairs >= 8, "the departments' overview pages are declared README articles ([pairs])")
	// They are not listed as files, and the window is told which folder each id opens.
	var/list/listed = list()
	for(var/list/row in GLOBAL_TABLE_GET(wiki_index_rows_table))
		listed[row[1]] = TRUE
	var/list/of = GLOBAL_TABLE_GET(wiki_readme_of_table)
	var/list/sent = GLOBAL_TABLE_GET(wiki_readmes_table)
	var/list/tails = GLOBAL_TABLE_GET(wiki_readme_articles_table)
	TEST_ASSERT_EQUAL(length(of), pairs + length(GLOB.wiki_readme_aliases), "the window is told every README id's folder")
	for(var/id in of)
		TEST_ASSERT(!listed[id], "[id] is a README, not a listed file")
		TEST_ASSERT(length(sent[of[id]]), "[of[id]] has a README to show for [id]")
	// One text per folder: a folder has at most one generated tail, and an alias is no article (its body is the folder's text).
	for(var/folder in tails)
		TEST_ASSERT_EQUAL(length(tails[folder]), 1, "[folder] has one generated README tail, not several")
	for(var/id in GLOB.wiki_readme_aliases)
		var/folder = GLOB.wiki_readme_aliases[id]
		TEST_ASSERT(isnull(index[id]), "[id] is an alias, not an article")
		TEST_ASSERT(folders[folder], "[id] opens a folder that exists")
		TEST_ASSERT(GLOB.wiki_folder_readmes[folder], "[id]'s body is the text of [folder]")
	TEST_ASSERT_EQUAL(of[WIKI_ID_MEDICAL_INDEX], "Departments/Medical", "the medical reference opens the medical department's folder")
	TEST_ASSERT_EQUAL(of["dept/medical"], "Departments/Medical", "so does the medical department page")
	// The folder's README is its text, then the generated tail, with no title headings between: the old titles are not headings any more.
	var/found_text = FALSE
	for(var/list/block in sent["Departments/Medical"])
		if(block["k"] == "h")
			TEST_ASSERT(block["t"] != "Medical reference" && block["t"] != "Medical department", "a README part's title is not a heading ([block["t"]])")
			if(block["t"] == "Curative or stabilising")
				found_text = TRUE
	TEST_ASSERT(found_text, "the medical reference's text is in the folder's README")
	for(var/folder in tails)
		var/list/article = wiki_article(tails[folder][1])
		for(var/list/block in sent[folder])
			TEST_ASSERT(!(block["k"] == "h" && block["t"] == article["title"]), "[folder]'s README shows no heading titled [article["title"]]")

/// A note (GLOB.wiki_notes) is shown after any page's body under a "Notes" heading, generated pages included, and never written into the
/// cached body.
/datum/unit_test/wiki_notes_appended

/datum/unit_test/wiki_notes_appended/Run()
	var/list/index = wiki_index()
	var/id = "guide/medical/triage"
	var/generated = WIKI_ID_PURITY
	TEST_ASSERT(index[id] && index[generated], "the pages the test uses exist")
	var/before = length(wiki_article(id)["blocks"])
	var/before_generated = length(wiki_article(generated)["blocks"])
	GLOB.wiki_notes[id] = "A note on this page, with a \[\[[generated]|link]]."
	GLOB.wiki_notes[generated] = "A second note.\n\n- one\n- two"
	var/list/authored = wiki_article(id)["blocks"]
	var/list/built = wiki_article(generated)["blocks"]
	GLOB.wiki_notes -= id
	GLOB.wiki_notes -= generated
	TEST_ASSERT(length(authored) > before, "an authored page gains the note's blocks")
	TEST_ASSERT(length(built) > before_generated, "a generated page gains them too")
	var/list/heading = authored[before + 1]
	TEST_ASSERT_EQUAL(heading["k"], "h", "the note starts under a heading")
	TEST_ASSERT_EQUAL(heading["t"], "Notes", "called Notes")
	TEST_ASSERT(findtext(json_encode(authored[length(authored)]), "link") || findtext(json_encode(authored), generated), "the note's markup is parsed (its link is kept)")
	TEST_ASSERT_EQUAL(length(wiki_article(id)["blocks"]), before, "the note is not written into the cached body")
	TEST_ASSERT_EQUAL(length(wiki_article(generated)["blocks"]), before_generated, "nor into a generated one")

/// The markup forms beyond paragraphs, headings, lists and notes parse to the blocks the editor's TypeScript twin
/// (tgui/packages/tgui/components/WikiMarkup/blocks.ts, wikiBlocks) produces: callout tones, fact rows, tables and the rule.
/datum/unit_test/wiki_markup_forms

/datum/unit_test/wiki_markup_forms/Run()
	var/list/blocks = wiki_markup_blocks("> plain\n> \[!tip] a tip\n> \[!warning] careful\n> \[!danger] no\n> \[!info] fyi")
	TEST_ASSERT_EQUAL(length(blocks), 5, "each callout line is a note block")
	var/list/tones = list("label", "good", "average", "bad", "label")
	var/list/texts = list("plain", "a tip", "careful", "no", "fyi")
	for(var/i in 1 to 5)
		TEST_ASSERT_EQUAL(blocks[i]["k"], "note", "callout [i] is a note")
		TEST_ASSERT_EQUAL(blocks[i]["tone"], tones[i], "callout [i]'s tone")
		TEST_ASSERT_EQUAL(blocks[i]["t"], texts[i], "callout [i]'s text has its tag removed")

	blocks = wiki_markup_blocks(": Severity | Mild\n: Course | Self | resolving\n: Link | see \[\[a|b]]\n\nafter")
	TEST_ASSERT_EQUAL(length(blocks), 2, "neighbouring fact rows are one block, then the paragraph")
	var/list/rows = blocks[1]["rows"]
	TEST_ASSERT_EQUAL(blocks[1]["k"], "kv", "fact rows make a kv block")
	TEST_ASSERT_EQUAL(length(rows), 3, "one row per line")
	TEST_ASSERT_EQUAL(json_encode(rows[1]), json_encode(list("Severity", "Mild")), "a fact row is its label and its text")
	TEST_ASSERT_EQUAL(rows[2][2], "Self | resolving", "a later bar stays in the text")
	TEST_ASSERT_EQUAL(rows[3][2], "see \[\[a|b]]", "the bar in a link does not split the row")

	blocks = wiki_markup_blocks("| Name | Dose |\n|---|:--:|\n| Aspirin | 5u |\n| \[\[a|b]] | 1u |")
	TEST_ASSERT_EQUAL(length(blocks), 1, "a header, a separator and rows are one table")
	TEST_ASSERT_EQUAL(blocks[1]["k"], "table", "a table block")
	TEST_ASSERT_EQUAL(json_encode(blocks[1]["head"]), json_encode(list("Name", "Dose")), "the row above the separator is the header")
	var/list/table_rows = blocks[1]["rows"]
	TEST_ASSERT_EQUAL(length(table_rows), 2, "the separator is not a row")
	TEST_ASSERT_EQUAL(table_rows[2][1], "\[\[a|b]]", "a bar inside a link does not split a cell")
	TEST_ASSERT_EQUAL(table_rows[2][2], "1u", "cells are trimmed")

	blocks = wiki_markup_blocks("| a | b |\n| c | d |")
	TEST_ASSERT_EQUAL(length(blocks), 1, "bar lines with no separator are text")
	TEST_ASSERT_EQUAL(blocks[1]["k"], "p", "a paragraph")
	TEST_ASSERT_EQUAL(blocks[1]["t"], "| a | b |\n| c | d |", "kept as lines of one paragraph")

	blocks = wiki_markup_blocks("one\n---\ntwo")
	TEST_ASSERT_EQUAL(length(blocks), 3, "a rule splits the paragraph")
	TEST_ASSERT_EQUAL(blocks[2]["k"], "hr", "--- is a rule")
	TEST_ASSERT_EQUAL(blocks[1]["t"], "one", "text before it")
	TEST_ASSERT_EQUAL(blocks[3]["t"], "two", "and after it")

	// The old forms are unchanged beside the new ones.
	blocks = wiki_markup_blocks("## Head\n- a\n- b\n1. x\n2. y\n> note")
	TEST_ASSERT_EQUAL(length(blocks), 4, "heading, two lists, a note")
	TEST_ASSERT_EQUAL(blocks[3]["k"], "ol", "a numbered list")
	TEST_ASSERT_EQUAL(json_encode(blocks[3]["items"]), json_encode(list("x", "y")), "keeps its steps")

/// Game/ is out-of-character player help and nothing else: every article filed under it is a written Game page (controls, the interface or chat),
/// the folder tree is exactly those three, and the department content that used to sit there is filed under its department.
/datum/unit_test/wiki_game_is_ooc_only

/datum/unit_test/wiki_game_is_ooc_only/Run()
	var/list/index = wiki_index()
	var/list/folders = list()
	var/count = 0
	for(var/id in index)
		var/list/article = index[id]
		var/path = article["path"]
		if(path != "Game" && findtext(path, "Game/") != 1)
			TEST_ASSERT(findtext(id, "game/") != 1, "[id] is a Game page but is filed at [path]")
			continue
		count++
		folders[path] = TRUE
		TEST_ASSERT(findtext(id, "game/") == 1, "[id] ([path]) is department content in the Game folder")
		TEST_ASSERT_EQUAL(article["body_proc"], GLOBAL_PROC_REF(wiki_authored_body), "[id] is a written page, not a generated one")
		TEST_ASSERT(findtext("[article["body_key"]]", "/datum/wiki_page/game/") == 1, "[id] is a /datum/wiki_page/game type")
	TEST_ASSERT(count >= 15, "Game holds its pages ([count])")
	TEST_ASSERT_EQUAL(english_list(sortList(folders)), english_list(list("Game/Chat", "Game/Controls", "Game/Interface")), "Game's folders are controls, the interface and chat")
	for(var/path in wiki_folder_paths())
		if(path != "Game" && findtext(path, "Game/") == 1)
			TEST_ASSERT(path in list("Game/Chat", "Game/Controls", "Game/Interface"), "[path] is not an OOC folder")
	var/list/sent = GLOBAL_TABLE_GET(wiki_readmes_table)
	for(var/path in list("Game", "Game/Chat", "Game/Controls", "Game/Interface"))
		TEST_ASSERT(GLOB.wiki_folder_readmes[path], "[path] has a README of its own")
		TEST_ASSERT(length(sent[path]), "[path] has a README the window gets")

/// The Game pages are written by hand, so this is what keeps them true: every default key of every non-admin keybinding, every escape menu button,
/// every radio key and every text marker the game has is named on its page. A key, button or prefix added or changed without its page fails here.
/datum/unit_test/wiki_game_pages_name_the_game

/datum/unit_test/wiki_game_pages_name_the_game/Run()
	var/list/index = wiki_index()
	var/list/missing = list()
	var/list/page_text = list()
	for(var/id in index)
		if(findtext(id, "game/") == 1)
			page_text[id] = lowertext(json_encode(wiki_article(id)["blocks"]))
	var/list/controls = list()
	for(var/id in page_text)
		if(findtext(id, "game/controls/") == 1)
			controls[id] = page_text[id]
	var/bindings = 0
	for(var/id in GLOB.keybindings)
		var/datum/keybinding/binding = GLOB.keybindings[id]
		if(binding.category == KEYBIND_CAT_ADMIN || binding.category == KEYBIND_CAT_ABILITIES || binding.category == KEYBIND_CAT_INTERACTION)
			continue
		bindings++
		var/page = page_text["game/controls/[ckey(binding.category)]"]
		if(!page)
			missing += "no controls page for the [binding.category] category ([binding.name])"
			continue
		for(var/profile in KEYBIND_PROFILES)
			for(var/key in binding.defaults_for(profile))
				if(!findtext(page, lowertext(replacetext(key, "+REP", ""))))
					missing += "the key [key] of [binding.name] is not on the [binding.category] page"
	TEST_ASSERT(bindings > 50, "there are keybindings to check ([bindings])")
	// The interaction categories and the ability slots: each kind is named on its page.
	for(var/category in INTERACTION_CATEGORIES)
		if(!findtext(page_text["game/controls/interaction"], lowertext(category)))
			missing += "the interaction kind [category] is not on the Interaction page"
	TEST_ASSERT(findtext(page_text["game/controls/abilities"], "alt+1") && findtext(page_text["game/controls/abilities"], "alt+[ABILITY_HOTKEY_SLOTS]"), "the ability slot keys are named on the Abilities page")
	var/menu = page_text["game/interface/escape-menu"]
	for(var/id in GLOB.escape_menu_targets)
		var/list/row = GLOB.escape_menu_targets[id]
		if(!findtext(menu, lowertext(row["label"])))
			missing += "the escape menu button [row["label"]] is not on its page"
	for(var/key in GLOB.department_radio_keys)
		if(copytext(key, 1, 2) != ":" || length(key) != 2)
			continue
		var/code = text2ascii(key, 2)
		if(!(code >= 97 && code <= 122) && code != 43)
			continue
		if(!findtext(page_text["game/chat/radio"], lowertext(key)))
			missing += "the radio key [key] is not on the radio page"
	for(var/marker in GLOB.speech_toppings)
		if(!findtext(page_text["game/chat/formatting"], lowertext(GLOB.speech_toppings[marker] == "b" ? "bold" : GLOB.speech_toppings[marker] == "i" ? "italic" : "underline")))
			missing += "the text marker [marker] is not described on the formatting page"
	TEST_ASSERT(!length(missing), "[length(missing)] thing(s) the game has that the Game pages do not name: [english_list(missing.Copy(1, min(length(missing), 30) + 1))]")

/// The chemist works for medical in the job data, so chemistry is filed under Medical; gases under atmospherics and materials under
/// engineering (the catalogue files every material stack there too).
/datum/unit_test/wiki_reference_filed_by_department

/datum/unit_test/wiki_reference_filed_by_department/Run()
	var/owner
	for(var/datum/department/D as anything in SSjob.get_all_department_datums())
		if(D.primary_jobs?[JOB_CHEMIST])
			owner = D.name
	TEST_ASSERT_EQUAL(owner, "Medical", "the chemist's department in the job data")
	var/list/index = wiki_index()
	TEST_ASSERT_EQUAL(index[WIKI_ID_PURITY]["path"], "Departments/[owner]/Chemistry", "purity is filed under the chemist's department")
	var/chem = 0
	var/gases = 0
	var/materials = 0
	for(var/id in index)
		var/path = index[id]["path"]
		if(findtext(path, "Departments/Medical/Chemistry/Reagents/") == 1)
			chem++
		else if(findtext(path, "Departments/Engineering/Atmospherics/Gases") == 1)
			gases++
		else if(findtext(path, "Departments/Engineering/Materials/") == 1)
			materials++
	TEST_ASSERT(chem > 100 && gases >= 5 && materials >= 20, "reagents, gases and materials are filed in their departments ([chem], [gases], [materials])")

/// A folder with a README entry exists in the index tree even when nothing is filed in it: it is a folder path, it has a README the window gets,
/// and the window is told it is empty so the listing shows it. A department wildcard is not a folder.
/datum/unit_test/wiki_readme_only_folders

/datum/unit_test/wiki_readme_only_folders/Run()
	var/folder = "Departments/Medical/Triage drill/Practice"
	TEST_ASSERT(isnull(wiki_folder_paths()[folder]), "the test folder does not exist yet")
	GLOB.wiki_folder_readmes[folder] = "A folder somebody just made."
	var/list/paths = wiki_folder_paths()
	var/list/empty = wiki_empty_folders()
	GLOB.wiki_folder_readmes -= folder
	TEST_ASSERT(paths[folder], "a README entry makes a folder")
	TEST_ASSERT(paths["Departments/Medical/Triage drill"], "and the folders above it")
	TEST_ASSERT(folder in empty, "a folder with nothing filed in it is listed as empty")
	TEST_ASSERT(("Departments/Medical/Triage drill" in empty), "and so is the empty folder above it")
	TEST_ASSERT(!("Departments/Medical" in empty), "a folder with articles is not empty")
	TEST_ASSERT(isnull(wiki_folder_paths()[folder]), "removing the entry removes the folder")
	for(var/path in wiki_folder_paths())
		TEST_ASSERT(!findtext(path, "*"), "[path] is a wildcard, not a folder")
	var/list/sent = GLOBAL_TABLE_GET(wiki_empty_folders_table)
	var/list/rows = GLOBAL_TABLE_GET(wiki_index_rows_table)
	var/list/filed = list()
	for(var/list/row in rows)
		filed[row[3]] = TRUE
	for(var/path in sent)
		TEST_ASSERT(!filed[path], "[path] is sent as empty but has files")
	var/datum/station_wiki/wiki = allocate(/datum/station_wiki)
	TEST_ASSERT_EQUAL(wiki.ui_static_data(null)["empty_folders"], sent, "the window is sent the empty folders")
	var/list/readmes = GLOBAL_TABLE_GET(wiki_readmes_table)
	for(var/path in sent)
		TEST_ASSERT(length(readmes[path]), "the empty folder [path] has a README to show")

/// The lore is written text, not generated from the codex: every lore page is a written /datum/wiki_page (so the editor can save it), every
/// chapter's own text is a folder README in readmes.dm, and the old chapter ids stay as aliases of their folders.
/datum/unit_test/wiki_lore_is_written

/datum/unit_test/wiki_lore_is_written/Run()
	var/list/index = wiki_index()
	var/pages = 0
	for(var/id in index)
		if(findtext(id, "lore/") != 1)
			continue
		pages++
		TEST_ASSERT_EQUAL(index[id]["body_proc"], GLOBAL_PROC_REF(wiki_authored_body), "[id] is a written page")
		TEST_ASSERT(findtext("[index[id]["body_key"]]", "/datum/wiki_page/lore/") == 1, "[id] is a /datum/wiki_page/lore type")
		TEST_ASSERT(wiki_body_has_content(wiki_article(id)["blocks"]), "[id] has text")
	TEST_ASSERT_EQUAL(pages, 34, "the Traveler's Guide pages are all there")
	var/list/chapters = list("lore/index" = "Lore", "lore/importantlocations" = "Lore/Important Locations", "lore/species" = "Lore/Species", "lore/species/teshari" = "Lore/Species/Teshari", "lore/species/positronics" = "Lore/Species/Positronics", "lore/politicalfactions" = "Lore/Political Factions")
	var/list/sent = GLOBAL_TABLE_GET(wiki_readmes_table)
	for(var/id in chapters)
		var/folder = chapters[id]
		TEST_ASSERT_EQUAL(GLOB.wiki_readme_aliases[id], folder, "[id] still opens [folder]")
		TEST_ASSERT(isnull(index[id]), "[id] is an alias, not a generated page")
		TEST_ASSERT(GLOB.wiki_folder_readmes[folder], "[folder] has its text in readmes.dm")
		TEST_ASSERT(length(sent[folder]), "[folder] has a README the window gets")

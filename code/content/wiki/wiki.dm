// The station wiki: one in-game reference for every department, read in the StationWiki window (wiki_window.dm) from the Status panel's
// quick row (the "Station Wiki" command) or from a reference book.
//
// An article is a plain list, never a datum: id, title, path (its place in the index, "Medical/Conditions/Cardiac"), summary, and its body
// as a list of blocks. A catalogue or reagent article may also carry a sprite (wiki_set_sprite) or a colour swatch (wiki_set_swatch); the
// window shows it, with the body's first labelled facts, in an infobox card. Ids are stable strings ("med/cond/concussion", "chem/bicaridine"); any article links to any other by id.
//
// Where articles come from (all data, nothing per-department in the engine):
//   * Sources: wiki_run_sources() calls the builder procs. Each is called once with the index and adds its articles with wiki_add(). A
//     generated source (medical, chemistry) reads the game's own data; its bodies are built on first read through `body_proc`.
//   * Authored pages: every /datum/wiki_page subtype with an `id` is an article; its `body` is wiki markup (below). A department adds
//     content by adding a subtype in its own folder, without touching the engine.
//
// Blocks (the window renders each kind; text fields take inline links):
//   p     list("k" = "p", "t" = text)                                   a paragraph
//   h     list("k" = "h", "t" = text)                                   a sub-heading
//   ul/ol list("k" = "ul"|"ol", "items" = list(text, ...))              a bullet or numbered list
//   note  list("k" = "note", "t" = text, "tone" = "good"|"bad"|...)     a callout box: good = tip, average = warning, bad = danger,
//                                                                       anything else = info
//   kv    list("k" = "kv", "rows" = list(list(label, text), ...))       labelled facts
//   links list("k" = "links", "t" = label, "items" = list(wiki_link(), ...))  a labelled row of links
//   table list("k" = "table", "head" = list(text, ...), "rows" = list(list(text, ...), ...))
//   hr    list("k" = "hr")                                              a horizontal rule
//   sp    list("k" = "sp")                                              one blank line of space (each blank line past the first between two blocks)
//   tabs  list("k" = "tabs", "tabs" = list(list("name" = text, "blocks" = list(block, ...)), ...))
//
// Inline links in any text: [[id]] (shows the target's title) or [[id|label]]. A target ending in "/" is a folder ("Departments/Medical/Drugs/"): the link opens it (wiki_link_resolves()). wiki_link_ids() finds them; the link test resolves every one.
// In a DM string the brackets are escaped: "\[\[med/index|Medical]]". Markup (authored bodies, wiki_markup_blocks()): a blank line ends a paragraph and each extra blank line adds a blank line of space; the lines of a paragraph keep their line breaks; "## " a heading; "- " a bullet; "1. " a numbered step;
// "> " a note, "> [!tip] " (good), "> [!warning] " (average), "> [!danger] " (bad) or "> [!info] " (label, as a plain "> ")
// callout; ": Label | text" a labelled fact (neighbouring lines are one kv block); "| a | b |" then "|---|---|" then "| c | d |" rows a table (the
// separator makes the row above it the header; cells split on "|" outside [[...]]; a "|" run without a separator is text); "---" a rule.
// The TypeScript twin is tgui/packages/tgui/components/WikiMarkup/blocks.ts (wikiBlocks()).
//
// Everything is built once per world: the index (wiki_index()) on first open, each body on first read (wiki_article()). The window sends
// the index once per open and the one article a reader is on, never the whole wiki. GLOB.wiki_trace logs every build and every read.

/// An authored article. Subtype it with an id, a title, a path and a body in wiki markup.
/datum/wiki_page
	/// The article id (unique). A type without one is a grouping type and is not an article.
	var/id as text|null
	var/title as text|null
	/// Its place in the index: "Engineering/Guides".
	var/path as text|null
	/// One line shown under the title and searched.
	var/summary as text|null
	/// The body, in wiki markup.
	var/body as text|null
	var/readme_of as text|null

/// Logs every article read and body build to the world log.
GLOBAL_VAR_INIT(wiki_trace, FALSE) //: num|null

/// Runs the builders of the wiki's articles, in index order, each logged with what it added. A department adds its source here.
/proc/wiki_run_sources(list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */) as null
	var/before = length(index)
	wiki_source_authored(index)
	before = wiki_source_logged("wiki_source_authored", index, before)
	wiki_source_medical(index)
	before = wiki_source_logged("wiki_source_medical", index, before)
	wiki_source_chemistry(index)
	before = wiki_source_logged("wiki_source_chemistry", index, before)
	wiki_source_catalogue(index)
	before = wiki_source_logged("wiki_source_catalogue", index, before)
	wiki_source_station(index)
	before = wiki_source_logged("wiki_source_station", index, before)
	wiki_source_world(index)
	before = wiki_source_logged("wiki_source_world", index, before)
	wiki_source_fauna(index)
	before = wiki_source_logged("wiki_source_fauna", index, before)
	wiki_source_operations(index)
	wiki_source_logged("wiki_source_operations", index, before)

/// Logs what one source added; returns the index's new length.
/proc/wiki_source_logged(source as text, list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */, before as num) as num
	log_world("WIKI: source /proc/[source] added [length(index) - before] article(s)")
	return length(index)

/// id -> article. Built once.
GLOBAL_TABLE(wiki_index_table, GLOBAL_PROC_REF(build_wiki_index)) //: list(text = json)

/proc/wiki_index() as /list /*returns: list(text = record(id = text, title = text, path = text, summary = text|null, blocks = list(list(text = json))|null, body_proc = /proc|null, body_key = text|path|null, readme_of = text|null, icon = text|null, icon_state = text|null, swatch = text|null))*/
	return GLOBAL_TABLE_GET(wiki_index_table)

/proc/build_wiki_index() as /list /*returns: list(text = record(id = text, title = text, path = text, summary = text|null, blocks = list(list(text = json))|null, body_proc = /proc|null, body_key = text|path|null, readme_of = text|null, icon = text|null, icon_state = text|null, swatch = text|null))*/
	var/list/index = list()
	var/started = REALTIMEOFDAY
	wiki_run_sources(index)
	log_world("WIKI: index built, [length(index)] article(s) in [REALTIMEOFDAY - started] ds")
	return index

/// The ids added twice, in the order they were refused (the duplicate-id test reads it).
GLOBAL_LIST_EMPTY(wiki_duplicate_ids) //: list(text)

/// Adds one article. `blocks` is its body, or null with `body_proc` (called with `body_key`) to build it on first read.
/// `readme_of` makes the article the README of that folder (see /datum/wiki_page/readme_of).
/proc/wiki_add(list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */, id as text, title as text, path as text, summary as text, list/blocks /*: list(list(text = json)) */, body_proc /*: /proc */, body_key /*: text|path|list(text = json) */, readme_of as text) as /list /*returns: record(id = text, title = text, path = text, summary = text|null, blocks = list(list(text = json))|null, body_proc = /proc|null, body_key = text|path|null, readme_of = text|null, icon = text|null, icon_state = text|null, swatch = text|null)*/
	if(index[id])
		var/list/first = index[id]
		log_world("WIKI: duplicate article id [id] ([title]); the first one ([first["title"]]) is kept")
		LAZYADD(GLOB.wiki_duplicate_ids, id)
		return null
	var/list/article = list("id" = id, "title" = title, "path" = path, "summary" = summary, "blocks" = blocks, "body_proc" = body_proc, "body_key" = body_key, "readme_of" = readme_of)
	index[id] = article
	return article

/// The article with this id, its body built (once, then cached), or null. A new list: the index itself is never written.
/proc/wiki_article(id as text) as /list /*returns: list(text = json)*/
	var/list/article = wiki_index()[id]
	if(!islist(article))
		return null
	var/list/blocks = article["blocks"]
	if(isnull(blocks))
		var/started = REALTIMEOFDAY
		blocks = CACHED(wiki_bodies, id)
		if(GLOB.wiki_trace)
			log_world("WIKI: read [id] ([length(blocks)] block(s), [REALTIMEOFDAY - started] ds)")
	blocks = wiki_with_notes(id, blocks)
	return list("id" = id, "title" = article["title"], "path" = article["path"], "summary" = article["summary"], "blocks" = blocks || list(),
		"icon" = article["icon"], "icon_state" = article["icon_state"], "swatch" = article["swatch"])

/// `blocks` with the page's note (GLOB.wiki_notes, notes.dm) after it, under a "Notes" heading. The note is markup, like an authored body. A new
/// list: the cached body is never written.
/proc/wiki_with_notes(id as text, list/blocks /*: list(list(text = json)) */) as /list /*returns: list(list(text = json))*/
	var/note = GLOB.wiki_notes[id]
	if(!length(note))
		return blocks
	var/list/with = blocks ? blocks.Copy() : list()
	with += list(wiki_h("Notes"))
	with += wiki_markup_blocks(note)
	return with

/// Gives an article a sprite (its infobox shows it): the type's own icon and state, read once when the index is built.
/proc/wiki_set_sprite(list/article /*: list(text = json|path|/proc|/icon|/file) */, path /*: path */) as null
	if(!article || !ispath(path, /atom))
		return
	var/atom/A /*: path /atom */ = path
	if(!initial(A.icon))
		return
	article["icon"] = "[initial(A.icon)]"
	article["icon_state"] = initial(A.icon_state) || ""

/// Gives an article a colour swatch (a reagent's colour), shown in its infobox.
/proc/wiki_set_swatch(list/article /*: list(text = json|path|/proc|/icon|/file) */, color as text) as null
	if(article && istext(color) && length(color))
		article["swatch"] = color

DECLARE_SHARED_CACHE(wiki_bodies, GLOBAL_PROC_REF(build_wiki_body), SC_NEVER) //: list(text = json)

/proc/build_wiki_body(id /*: text */) as /list /*returns: list(list(text = json))*/
	var/list/article = wiki_index()[id]
	if(!article?["body_proc"])
		return list()
	var/list/blocks = call(article["body_proc"])(article["body_key"])
	return islist(blocks) ? blocks : list()

/// The window's index: list(id, title, path, summary) per article that is a file in a listing. An article that is a folder's README is not a
/// row: it is shown at the top of its folder, and the window finds it through wiki_readme_of_table. Built once.
GLOBAL_TABLE(wiki_index_rows_table, GLOBAL_PROC_REF(build_wiki_index_rows)) //: list(text = json)

/proc/build_wiki_index_rows() as /list /*returns: list(tuple(text, text, text, text))*/
	var/list/rows = list()
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		if(article["readme_of"])
			continue
		rows += list(list(id, article["title"], article["path"], article["summary"] || ""))
	return rows

/// The title of an article, or null when there is none.
/proc/wiki_title(id as text) as text
	var/list/article = wiki_index()[id]
	return islist(article) ? article["title"] : null

// ---- block helpers ----

/proc/wiki_p(text as text) as /list /*returns: list(text = text)*/
	return list("k" = "p", "t" = text)

/proc/wiki_h(text as text) as /list /*returns: list(text = text)*/
	return list("k" = "h", "t" = text)

/proc/wiki_ul(list/items /*: list(text|list(text = json)) */) as /list /*returns: list(text = list(text|list(text = json))|text)*/
	return list("k" = "ul", "items" = items)

/proc/wiki_ol(list/items /*: list(text|list(text = json)) */) as /list /*returns: list(text = list(text|list(text = json))|text)*/
	return list("k" = "ol", "items" = items)

/proc/wiki_note(text as text, tone = "label" as text) as /list /*returns: list(text = text)*/
	return list("k" = "note", "t" = text, "tone" = tone)

/proc/wiki_kv(list/rows /*: list(list(json)) */) as /list /*returns: list(text = list(list(json))|text)*/
	return list("k" = "kv", "rows" = rows)

/proc/wiki_links(label as text, list/items /*: list(text|list(text = json)) */) as /list /*returns: list(text = list(text|list(text = json))|text)*/
	return list("k" = "links", "t" = label, "items" = items)

/proc/wiki_table(list/head /*: list(text) */, list/rows /*: list(list(json)) */) as /list /*returns: list(text = list(list(json))|list(text)|text)*/
	return list("k" = "table", "head" = head, "rows" = rows)

/proc/wiki_tab(name as text, list/blocks /*: list(list(text = json)) */) as /list /*returns: list(text = list(list(text = json))|text)*/
	return list("name" = name, "blocks" = blocks)

/proc/wiki_tabs(list/tabs /*: list(list(text = json)) */) as /list /*returns: list(text = list(list(text = json))|text)*/
	return list("k" = "tabs", "tabs" = tabs)

/// One link of a links block: the target id, its label, a short grey note and a colour (good, bad, average, grey); `sprite` (a type path)
/// shows that type's icon beside the label.
/proc/wiki_link(id as text, name as text, note as text, tone as text, sprite /*: path */) as /list /*returns: list(text = text)*/
	var/list/link /*: list(text = text) */ = list("id" = id, "name" = name, "note" = note, "tone" = tone)
	if(ispath(sprite, /atom))
		var/atom/A /*: path /atom */ = sprite
		if(initial(A.icon))
			link["icon"] = "[initial(A.icon)]"
			link["icon_state"] = initial(A.icon_state) || ""
	return link

/// An inline link for text: [[id|label]].
/proc/wiki_ref(id as text, label as text) as text
	return label ? "\[\[[id]|[label]\]\]" : "\[\[[id]\]\]"

/// Inline links (id -> label), as an English list.
/proc/wiki_ref_list(list/labels_by_id /*: list(text = json|path) */) as text
	var/list/parts /*: list(null|text) */ = list()
	for(var/id in labels_by_id)
		parts += wiki_ref(id, labels_by_id[id])
	return english_list(parts)

// ---- markup ----

/// The cells of `text` split on "|" outside a [[link|label]].
/proc/wiki_split_cells(text as text) as /list /*returns: list(text)*/
	var/list/cells /*: list(text) */ = list()
	var/cell = ""
	var/depth = 0
	var/at = 1
	var/len = length(text)
	while(at <= len)
		var/two = copytext(text, at, at + 2)
		var/one = copytext(text, at, at + 1)
		if(two == "\[\[")
			depth++
			cell += two
			at += 2
		else if(two == "]]" && depth > 0)
			depth--
			cell += two
			at += 2
		else if(one == "|" && depth == 0)
			cells += cell
			cell = ""
			at++
		else
			cell += one
			at++
	cells += cell
	return cells

/// The cells of one `| a | b |` table row, trimmed (the closing bar is not a cell).
/proc/wiki_table_cells(line /*: text */) as /list /*returns: list(text)*/
	var/body = trimtext(line)
	if(copytext(body, 1, 2) == "|")
		body = copytext(body, 2)
	var/list/cells /*: list(text) */ = wiki_split_cells(body)
	if(length(cells) > 1 && !length(trimtext(cells[length(cells)])))
		cells.Cut(length(cells))
	for(var/i in 1 to length(cells))
		cells[i] = trimtext(cells[i])
	return cells

/// A table's separator row: every cell is dashes (`|---|---|`, with optional colons).
/proc/wiki_table_separator(line /*: text */) as num
	var/static/regex/separator_cell = regex(@"^:?-{2,}:?$")
	var/list/cells = wiki_table_cells(line)
	if(!length(cells))
		return FALSE
	for(var/cell in cells)
		if(!separator_cell.Find(cell))
			return FALSE
	return TRUE

/// A callout's tag -> the note tone (a plain "> " note is "label").
GLOBAL_LIST_INIT(wiki_callout_tones, list("info" = "label", "tip" = "good", "warning" = "average", "danger" = "bad")) //: list(text = text)

/// Wiki markup to blocks (see the header). tgui/packages/tgui/components/WikiMarkup/blocks.ts is its TypeScript twin: change both together.
/proc/wiki_markup_blocks(text as text) as /list /*returns: list(list(text = json))*/
	var/static/regex/numbered = regex(@"^\d+[.)]\s+")
	var/static/regex/callout = regex(@"^\[!(tip|warning|danger|info)\]\s*")
	var/list/lines = list()
	var/list/kinds = list()
	for(var/raw_line in splittext(text, "\n"))
		var/line = trimtext(raw_line)
		var/kind = ""
		if(copytext(line, 1, 4) == "## ")
			kind = "h"
		else if(copytext(line, 1, 3) == "- ")
			kind = "ul"
		else if(copytext(line, 1, 3) == "> ")
			kind = "note"
		else if(numbered.Find(line))
			kind = "ol"
		else if(line == "---")
			kind = "hr"
		else if(copytext(line, 1, 3) == ": ")
			kind = "kv"
		else if(copytext(line, 1, 2) == "|")
			kind = "tr"
		lines += line
		kinds += kind
	var/count = length(lines)
	// A run of "|" lines is a table only when its second line is a separator; otherwise it is text.
	var/at /*: num */ = 1
	while(at <= count)
		if(kinds[at] != "tr")
			at++
			continue
		var/end /*: num */ = at
		while(end <= count && kinds[end] == "tr")
			end++
		if(end - at < 2 || !wiki_table_separator(lines[at + 1]))
			for(var/k in at to end - 1)
				kinds[k] = ""
		at = end
	var/list/blocks = list()
	at = 1
	var/blanks = 0
	while(at <= count)
		var/line = lines[at]
		if(!line)
			blanks++
			at++
			continue
		// The first blank line only ends the block above; every further one is a line of space.
		if(length(blocks))
			for(var/space in 2 to blanks)
				blocks += list(list("k" = "sp"))
		blanks = 0
		var/kind = kinds[at]
		if(!kind)
			var/list/paragraph = list()
			while(at <= count && lines[at] && !kinds[at])
				paragraph += lines[at]
				at++
			blocks += list(wiki_p(jointext(paragraph, "\n")))
		else if(kind == "h")
			blocks += list(wiki_h(copytext(line, 4)))
			at++
		else if(kind == "hr")
			blocks += list(list("k" = "hr"))
			at++
		else if(kind == "note")
			var/note = copytext(line, 3)
			var/tone = "label"
			if(callout.Find(note))
				tone = GLOB.wiki_callout_tones[callout.group[1]]
				note = copytext(note, length(callout.match) + 1)
			blocks += list(wiki_note(note, tone))
			at++
		else if(kind == "ul" || kind == "ol")
			var/list/items /*: list(text) */ = list()
			while(at <= count && lines[at] && kinds[at] == kind)
				items += (kind == "ul" ? copytext(lines[at], 3) : replacetext(lines[at], numbered, ""))
				at++
			blocks += list(list("k" = kind, "items" = items))
		else if(kind == "kv")
			var/list/rows /*: list(list(text)) */ = list()
			while(at <= count && lines[at] && kinds[at] == "kv")
				var/list/cells /*: list(text) */ = wiki_split_cells(copytext(lines[at], 3))
				rows += list(list(trimtext(cells[1]), trimtext(jointext(cells.Copy(2), "|"))))
				at++
			blocks += list(wiki_kv(rows))
		else
			var/list/rows = list()
			while(at <= count && lines[at] && kinds[at] == "tr")
				rows += list(wiki_table_cells(lines[at]))
				at++
			blocks += list(wiki_table(rows[1], length(rows) > 2 ? rows.Copy(3) : list()))
	return blocks

/// Every article id an inline link in `text` points to.
/proc/wiki_text_link_ids(text as text) as /list /*returns: list(text)*/
	. = list()
	if(!istext(text))
		return
	var/regex/link = regex(@"\[\[([^\]|]+)(\|[^\]]*)?\]\]", "g")
	while(link.Find(text))
		. += link.group[1]

/// A link target resolves when it is an article id, an id that opens a folder (`opens`, wiki_readme_of_table), or a folder path ending in "/"
/// that is in `folders` (wiki_folder_paths()).
/proc/wiki_link_resolves(target as text, list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */, list/opens /*: list(text = json|path) */, list/folders /*: list(text = json|path) */) as num
	if(index[target] || opens[target])
		return TRUE
	if(copytext(target, -1) == "/")
		return !!folders[copytext(target, 1, -1)]
	return FALSE

/// Every article id a body links to: its links blocks and every inline link in its text, tabs included.
/proc/wiki_link_ids(list/blocks /*: list(list(text = json)) */) as /list /*returns: list(text)*/
	. = list()
	for(var/list/block in blocks)
		. += wiki_text_link_ids(block["t"])
		for(var/item in block["items"])
			if(islist(item))
				var/list/link_item = item
				. += link_item["id"]
				. += wiki_text_link_ids(link_item["note"])
			else
				. += wiki_text_link_ids(item)
		for(var/cell in block["head"])
			. += wiki_text_link_ids(cell)
		for(var/list/row in block["rows"])
			for(var/cell in row)
				. += wiki_text_link_ids(cell)
		for(var/list/tab in block["tabs"])
			. += wiki_link_ids(tab["blocks"])

/// A body has something to read: a block with text, items, rows or tabs.
/proc/wiki_body_has_content(list/blocks /*: list(list(text = json)) */) as num
	for(var/list/block in blocks)
		if(block["t"] || length(block["items"]) || length(block["rows"]) || length(block["tabs"]))
			return TRUE
	return FALSE

// ---- authored pages ----

/proc/wiki_source_authored(list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */) as null
	for(var/T /*: path /datum/wiki_page */ in subtypesof(/datum/wiki_page))
		var/datum/wiki_page/page /*: path /datum/wiki_page */ = T
		if(!initial(page.id))
			continue
		wiki_add(index, initial(page.id), initial(page.title), initial(page.path), initial(page.summary), null, GLOBAL_PROC_REF(wiki_authored_body), T, readme_of = initial(page.readme_of))

/proc/wiki_authored_body(page_type /*: /datum/wiki_page */) as /list /*returns: list(list(text = json))*/
	var/datum/wiki_page/page = page_type
	return wiki_markup_blocks(initial(page.body))

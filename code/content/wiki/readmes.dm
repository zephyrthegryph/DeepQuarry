// The wiki's folder READMEs. The window files articles in folders (an article's `path`, "Medical/Conditions/Cardiac") and opens a folder on its
// README, so every folder needs one: a short in-universe note on what is filed there.
//
// Three tables, all data:
//   * GLOB.wiki_folder_readmes: one folder's README by its exact path. "" is the wiki's root. A "*" first segment stands for any department
//     ("*/Jobs"), for the folders every department has.
//   * GLOB.wiki_folder_templates: a README for every folder under a path that is made from the game's data (a reagent family, a catalogue group,
//     a research category, a codex chapter). The nearest ancestor with a template wins; %name is the folder's own name, %path its full path.
//   * wiki_folder_readme(path) reads them in that order. The window gets every folder's README once per open (wiki_readmes_table).
// The folder README test fails for a folder in the index that resolves to nothing.

/// Folder path -> README text. Exact folders; a "*" first segment matches any department.
GLOBAL_LIST_INIT(wiki_folder_readmes, list(
	"" = "Station reference, filed like a ship's data core. Every folder holds a README like this one and the files it describes. Pick a folder to open it, a file to read it, or search by name.",
	"Welcome" = "Start here. How the wiki is laid out and where to look first.",
	"Command" = "The bridge staff: who runs the station, what the heads of staff answer for, and the tools command works with.",
	"Security" = "Law, order and the armoury: the alert levels, the officers' standing orders and the gear they carry.",
	"Engineering" = "Power, air, pipes and plating. Everything that keeps the station alive and in one piece, and how to fix it when it is not.",
	"Medical" = "The medbay's reference: what hurts people, what the scanner is telling you, and what to do about it.",
	"Research" = "The lab's notes: the technology tree, the things it unlocks and the robots and machines built from it.",
	"Cargo" = "Supply, trade and mining: what can be ordered, what the ore is worth and how the shuttle schedule works.",
	"Civilian" = "Service crew work: the kitchen, the bar, the garden, the library and everything that makes the station feel like home.",
	"Exploration" = "Expedition crews and pilots: contracts, flight plans and what waits out in the dark.",
	"Synthetic" = "Cyborgs, AIs and the staff who look after them.",
	"Miscellaneous" = "Posts that belong to no department.",
	"Non crew" = "Roles that are aboard without being on the manifest.",
	"Chemistry" = "The chem lab's reference: every reagent that is not a medicine, sorted by what it does, and the rules of purity.",
	"Creatures" = "A field guide to the animals and monsters the station has met, sorted by kind.",
	"Lore" = "The Traveler's Guide: history, factions and the wider setting, as every new arrival is handed it.",
	"Uncategorised" = "Things nobody has filed yet, sorted by what they look like.",
	"Medical/Guides" = "Step-by-step guides for the medbay: triage, surgery and the routines in between.",
	"Medical/Conditions" = "What can go wrong with a body, by system. Each file lists causes, signs, tests and treatments.",
	"Medical/Symptoms" = "What a patient or a scanner shows. Each file says which conditions it points to.",
	"Medical/Triggers" = "What sets a condition off: events, exposures and thresholds.",
	"Medical/Surgery" = "Operations, step by step: the tools, the order and what can go wrong on the table.",
	"Medical/Drugs" = "Medicines, filed by what they treat. Each file gives the dose, the effect and the warnings.",
	"Medical/Treatment mechanisms" = "The ways a treatment works (stopping bleeding, thinning blood, calming the heart) and which drugs and tools use each.",
	"Medical/Organs" = "The organs of the body, what each one does and what happens without it.",
	"Medical/Manuals" = "Operating manuals from the medbay's shelf.",
	"Chemistry/Reagents" = "Every reagent that is not a medicine, filed by family: what each does, how it is made and what it is mixed from.",
	"Civilian/Botany" = "The garden: growing plants, their care and their harvest.",
	"Civilian/Botany/Plants" = "Every plant the hydroponics trays can grow, with its yield and chemicals.",
	"Civilian/Guides" = "How-tos for the service crew: the kitchen, the garden and the bar.",
	"Civilian/Manuals" = "Cookbooks and handbooks from the service crew's shelves.",
	"Engineering/Guides" = "Step-by-step guides for the engineers: power, air and materials.",
	"Engineering/Power" = "Generators, cells and cabling, and the reactions that feed them.",
	"Engineering/Atmospherics" = "Air handling: pipes, tanks and the gases in them.",
	"Engineering/Atmospherics/Gases" = "Every gas the station can hold, with its properties and dangers.",
	"Engineering/Materials" = "Raw materials and what they are good for.",
	"Engineering/Materials/Sheets" = "Materials that come as stackable sheets.",
	"Engineering/Materials/Other materials" = "Materials that are not made into sheets: ores, alloys and the exotic.",
	"Engineering/Manuals" = "Operating manuals for the engine room's equipment.",
	"Research/Guides" = "How to work the lab: the technology tree and the machines around it.",
	"Research/Manuals" = "Operating manuals from the lab's shelf.",
	"Research/Research nodes" = "The technology tree, one folder per field. Each file lists what a node costs and what it unlocks.",
	"Cargo/Guides" = "How cargo works: ordering, trade ships, haggling, salvage and ore.",
	"Cargo/Supply packs" = "Everything that can be ordered through the cargo console, in the groups the console files it under.",
	"Security/Guides" = "Standing orders and procedure for the security team.",
	"Exploration/Guides" = "How an expedition runs, from the contract to the flight home.",
	"*/Jobs" = "The posts in this department: who holds them and who they answer to.",
	"*/Catalogue" = "The station's catalogue of objects for this department, one folder per kind. Every file gives the object's description and how it is made, found or bought.",
))

/// Ancestor path -> README template for every folder below it. %name is the folder's name, %path its path.
GLOBAL_LIST_INIT(wiki_folder_templates, list(
	"Medical/Conditions" = "Conditions of the body filed under %name: causes, signs, tests and treatments.",
	"Medical/Symptoms" = "Symptoms of the %name kind: what shows and what it points to.",
	"Medical/Triggers" = "Triggers of the %name kind: what sets conditions off.",
	"Medical/Surgery" = "Operations of the %name kind: tools, steps and risks.",
	"Medical/Drugs" = "Medicines filed as %name: dose, effect and warnings.",
	"Chemistry/Reagents" = "Reagents of the family %name: what they are, what they do and how they are made.",
	"Research/Research nodes" = "Technology nodes in the %name field: cost, prerequisites and what each unlocks.",
	"Cargo/Supply packs" = "Supply packs the cargo console files under %name: contents and price.",
	"Creatures" = "Creatures of the %name kind: how they look, what they eat and how dangerous they are.",
	"Lore" = "The Traveler's Guide chapter %name.",
	"Uncategorised" = "Objects nobody has filed under a department yet: %name.",
	"*/Catalogue" = "Catalogue entries for %name: what each object is, and how it is made, found or bought.",
	"Medical" = "Medical reference filed under %name.",
	"Engineering" = "Engineering reference filed under %name.",
	"Security" = "Security reference filed under %name.",
	"Research" = "Research reference filed under %name.",
	"Cargo" = "Cargo reference filed under %name.",
	"Civilian" = "Service crew reference filed under %name.",
	"Command" = "Command reference filed under %name.",
	"Exploration" = "Exploration reference filed under %name.",
))

/// The key a path is looked up under with its department replaced by "*" ("Security/Jobs" -> "*/Jobs"), or null for a top-level folder.
/proc/wiki_folder_wildcard(path)
	var/slash = findtext(path, "/")
	return slash ? "*[copytext(path, slash)]" : null

/// The README for the folder at `path` ("" is the root), or null when none is written.
/proc/wiki_folder_readme(path)
	var/text = GLOB.wiki_folder_readmes[path]
	if(text)
		return text
	var/wild = wiki_folder_wildcard(path)
	if(wild && GLOB.wiki_folder_readmes[wild])
		return GLOB.wiki_folder_readmes[wild]
	var/list/parts = splittext(path, "/")
	var/name = length(parts) ? parts[length(parts)] : ""
	for(var/depth in length(parts) - 1 to 1 step -1)
		var/ancestor = jointext(parts.Copy(1, depth + 1), "/")
		var/template = GLOB.wiki_folder_templates[ancestor]
		if(!template)
			var/ancestor_wild = wiki_folder_wildcard(ancestor)
			template = ancestor_wild ? GLOB.wiki_folder_templates[ancestor_wild] : null
		if(template)
			return replacetext(replacetext(template, "%name", name), "%path", path)
	return null

/// Every folder in the index: each proper prefix of an article's path, and "" for the root.
/proc/wiki_folder_paths()
	var/list/folders = list("" = TRUE)
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		var/list/parts = splittext(article["path"] || "Uncategorised", "/")
		for(var/depth in 1 to length(parts))
			folders[jointext(parts.Copy(1, depth + 1), "/")] = TRUE
	return folders

/// Folder path -> README for every folder in the index (a folder with none is left out), sent to the window once per open.
GLOBAL_TABLE(wiki_readmes_table, GLOBAL_PROC_REF(build_wiki_readmes))

/proc/build_wiki_readmes()
	var/list/readmes = list()
	for(var/path in wiki_folder_paths())
		var/text = wiki_folder_readme(path)
		if(text)
			readmes[path] = text
		else if(GLOB.wiki_trace)
			log_world("WIKI: folder [path] has no README")
	log_world("WIKI: [length(readmes)] folder README(s) built")
	return readmes

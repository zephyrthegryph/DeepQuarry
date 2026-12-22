// The wiki's folder READMEs. The window files articles in folders (an article's `path`, "Medical/Conditions/Cardiac") and opens a folder on its
// README, so every folder needs one: a short in-universe note on what is filed there.
//
// Three tables, all data:
//   * GLOB.wiki_folder_readmes: one folder's README by its exact path. "" is the wiki's root. A "*" department segment stands for any department
//     ("Departments/*/Jobs"), for the folders every department has.
//   * GLOB.wiki_folder_templates: a README for every folder under a path that is made from the game's data (a reagent family, a catalogue group,
//     a research category, a codex chapter). The nearest ancestor with a template wins; %name is the folder's own name, %path its full path.
//   * wiki_folder_readme(path) reads them in that order. The window gets every folder's README once per open (wiki_readmes_table).
// A folder has exactly ONE README text: its entry above (or a template). That is the only text anyone edits for a folder.
// Two things sit beside it, neither is text of its own:
//   * A generated tail: an article built from the game's data that declares `readme_of` (wiki.dm), such as a department's job list. The folder's
//     README is its text (if any) followed directly by that article's blocks, with no heading between. A folder has at most one.
//   * An alias: an old article id that now opens a folder (GLOB.wiki_readme_aliases). Its body moved into the folder's text; the id stays so links
//     and wiki_open() still work. wiki_readme_of_table tells the window which folder every alias and every tail's id opens.
// The folder README test fails for a folder in the index that resolves to nothing.

/// Folder path -> README text, in wiki markup (wiki.dm header). Exact folders; a "*" first segment matches any department. The root's ("") is the
/// wiki's home page.
GLOBAL_LIST_INIT(wiki_folder_readmes, list( //: list(text = text)
	"" = {"## FluffStation

Welcome to FluffStation!

FluffStation is an 18+ Anthro Space Station 13 server.

## Getting Started

Make sure to read the rules, lore primer, and character creation guidelines!

## Links

- Discord

- Wiki

- Game Server"},
	"Departments" = "One folder per department: the people who work there, the guides and manuals they use, the reference for their field and a catalogue of the things they make, order and carry. A department's own folder opens on its overview.",
	"Game" = "How to play: controls, interface and chat, outside the game world. Every page here is built from the tables the game itself runs on, so the keys and prefixes it lists are the ones in force.",
	"Game/Controls" = "The default keys for every action, one page per kind of action. Change any of them in the hotkeys window.",
	"Game/Interface" = "The windows and menus that are about playing, not about the station: what each button of the escape menu opens.",
	"Game/Chat" = "Talking: the markers that style your words and the prefixes that send them down a radio channel.",
	"Departments/Medical" = {"Medical is responsible for all the carbons on the station, curing the various horrifying ailments plaguing the station's inhabitants.

Patients will come in with \[\[Departments/Medical/Conditions/|conditions]], the underlying cause of their \[\[Departments/Medical/Symptoms/|symptoms]] which is caused by a \[\[Departments/Medical/Triggers/|trigger]]. The two main treatment methods are \[\[Departments/Medical/Drugs/|drugs]] and \[\[Departments/Medical/Surgery/|surgery]].

## Triage

The first step of treating any patient making sure they don't die before you figure out what's wrong with them. Symptoms can be detected by:
- **Examining** the patient, which reveals visual symptoms such as tremors
- \[\[cat/item/healthanalyzer|Scanning]] the patient, which reveals internal symptoms such as organ damage
- **Asking** the patient, which reveals personal symptoms such as pain or cramping

Always make sure to check the patient's medical records for anything important like allergies, Do Not Revive requests, etc.

> \[!danger] A patient dies when their brain takes too much damage.

When a condition progresses, it can cascade into other conditions, for instance lung damage leading to oxygen depravation causing brain damage. If those symptoms are getting worse, stabilizing chems like **(name)** can buy you more time.

## Diagnosis

Each condition can potentially have a pool of different symptoms, luckily your PDA has the Clipboard app, which can help match symptoms to conditions. Open it, document the symptoms, and pick out the matching condition. Print out the diagnosis after you finish to document it.

> \[!tip] If you don't have the Clipboard app, there's a cartridge in the Medical Vending Machine that sells it.

## Treatment

Treatment usually comes in one of two forms: Drugs, or surgery. Each option comes with its own downsides.

## Drugs

Drugs can be synthesized by Chemistry or bought through Cargo. Each drug treats a class of issue, like organ damage or high blood pressure. The more of a drug someone takes, the more of an effect it has. Not all drugs are equal, a drug's quality shows how much \[\[chem/purity|contaminants]] it has, which can cause adverse effects in a patient.

## Surgery

Surgery is used to fix physical issues like broken bones or damaged organs. It can cure patients much cheaper than a drug at the cost of requiring an unconscious patient and clean operating area.

## Stasis

Stasis can help to keep a patient alive for a little longer. \[\[cat/item/bodybag/cryobag|Stasis bags]] allow dragging a patient, but prevents injecting chems and deprives them of oxygen. \[\[cat/machinery/atmospherics/unary/cryo_cell|Cryo tubes]] can treat a variety of symptoms and slow metabolism, preventing most chems from having an effect. The \[\[cat/machinery/sleeper|sleeper]] can put a patient in stasis without harming them and allow removal of chems and toxins from the bloodstream.

## Revival

If you manage to barely save a patient's brain, a \[\[cat/item/defib_kit|Defibrilator]] can bring them back to life. If not, the **Resleever** can print them out from a \[\[cat/item/backup_implanter|Backup]].

> \[!danger] If they're past the point of saving a MMI can make them Robotic's problem as well. Just make sure they don't have a Do Not Borgify request.

## Finishing

After a patient is treated, you can submit the initial and final scan along with your diagnosis to the NanoTrasen Insurance Department to get a reward for your work.

> \[!danger] Taking too much can cause an overdose. However, some overdoses can have upsides. A master doctor might use one to heal their patient."},
	"Departments/Miscellaneous" = "Posts that belong to no department.",
	"Departments/Non crew" = "Roles that are aboard without being on the manifest.",
	"Departments/Medical/Chemistry" = "The chem lab's reference: every reagent that is not a medicine, sorted by family, and the rules of purity. Chemists are part of the medical staff.",
	"Lore" = {"Don't panic!

The many star systems inhabitied by humanity and friends can seem bewildering to the uninitiated. This guide seeks to provide valuable information to anyone new in the system. This edition is tailored for visitors to the Borealis system, however it also contains useful general information about human space, such as locations you may hear about, the current (as of 2562) political climate, various aliens you may meet in your travels, the big Trans-Stellars, and more.

## In this section
- \[\[lore/importantlocations|Important Locations]]
- \[\[lore/species|Species]]
- \[\[lore/transstellarcorporations|Trans-Stellar Corporations]]
- \[\[lore/localactors|Local Actors]]
- \[\[lore/governments|Governments]]
- \[\[lore/militaries|Militaries]]
- \[\[lore/politicalfactions|Political Factions]]
- \[\[lore/about|About]]"},
	"Lore/Important Locations" = {"There are several locations of interest that you may come across when visiting the system Borealis-Erigone.

## In this section
- \[\[lore/importantlocations/borealisstarsystem|Borealis (Star System)]]
- \[\[lore/importantlocations/borealis1nodata|Borealis 1 (No Data)]]
- \[\[lore/importantlocations/borealismajorisarctictundra|Borealis Majoris (Arctic/Tundra)]]
- \[\[lore/importantlocations/borealismajorisbetabarrenmoon|Borealis Majoris Beta (Barren Moon)]]
- \[\[lore/importantlocations/nsccryogaiantphoronminingresearchinstallation|NSC Cryogaia (NT Phoron Mining & Research Installation)]]
- \[\[lore/importantlocations/ncsserenityntphoronrefineryrefuellingstation|NCS Serenity (NT Phoron Refinery & Refuelling Station)]]
- \[\[lore/importantlocations/borealis3alphanodata|Borealis 3 Alpha (No Data)]]
- \[\[lore/importantlocations/borealis3betanodata|Borealis 3 Beta (No Data)]]
- \[\[lore/importantlocations/borealis3gammanodata|Borealis 3 Gamma (No Data)]]
- \[\[lore/importantlocations/borealis4alphanodata|Borealis 4 Alpha (No Data)]]
- \[\[lore/importantlocations/borealis4betanodata|Borealis 4 Beta (No Data)]]"},
	"Lore/Species" = {"There are many different types of lifeforms (both alive and artificial) in the galaxy, which you may find inside Vir.

## In this section
- \[\[lore/species/human|Human]]
- \[\[lore/species/skrell|Skrell]]
- \[\[lore/species/unathi|Unathi]]
- \[\[lore/species/tajaran|Tajaran]]
- \[\[lore/species/diona|Diona]]
- \[\[lore/species/akula|Akula]]
- \[\[lore/species/nevrean|Nevrean]]
- \[\[lore/species/sergal|Sergal]]
- \[\[lore/species/vulpkanin|Vulpkanin]]
- \[\[lore/species/vox|Vox]]
- \[\[lore/species/grey|Grey]]
- \[\[lore/species/zorren|Zorren]]
- \[\[lore/species/teshari|Teshari]]
- \[\[lore/species/positronics|Positronics]]"},
	"Lore/Species/Teshari" = {"The Teshari are reptilian pack predators from the \[\[lore/species/skrell|Skrell]] homeworld, Sirisai (Qerr'balak). While they evolved alongside the Skrell, their interactions with them tended to be confused and violent, and until peaceful contact was made they largely stayed in their territories on and around the poles, in tundral terrain far too desolate and cold to be of interest to the Skrell. In more enlightened times, the Teshari are a minority culture on many Skrell worlds, maintaining their own settlements and cultures, but often finding themselves standing on the shoulders of their more technologically advanced neighbors when it comes to meeting and exploring the rest of the galaxy.

It is important to note that Teshari names are unlike standard human names. Their pack name precedes their given name.

## In this section
- \[\[lore/teshari/tesharipacks|Teshari Packs]]
- \[\[lore/teshari/physiologyofteshari|Physiology of Teshari]]"},
	"Lore/Species/Positronics" = {"A Positronic being, is an individual with a positronic brain, manufactured and fostered amongst organic life. Positronic brains enjoy the same legal status as a human in SolGov space, although discrimination is still prevalent, and are considered sapient on all accounts. They can be considered a "synthetic species". Half-developed and half-discovered in the 2280's by a human black lab studying alien artifacts, the first positronic brain was an inch-wide cube of an palladium-iridium alloy, nano-etched with billions upon billions of conduits and connections. Upon activation, hard-booted with an emitter laser, the brain issued a single sentence before the neural pathways collapsed and it became an inert lump of platinum: "What is my purpose?".

## In this section
- \[\[lore/positronics/physicalstructureofapositronicbrain|Physical Structure of a Positronic Brain]]
- \[\[lore/positronics/positronicmemory|Positronic Memory]]
- \[\[lore/positronics/jansfhriedetest|Jans-Fhriede Test]]"},
	"Lore/Political Factions" = {"For some weird reason, this section is blank. This looks like a publishing error.

## In this section
- \[\[lore/politicalfactions/blankpage|Blank Page]]"},
	"Creatures" = "A field guide to the animals and monsters the station has met, sorted by kind.",
	"Departments/Medical/Guides" = "Step-by-step guides for the medbay: triage, surgery and the routines in between.",
	"Departments/Medical/Conditions" = "What can go wrong with a body, by system. Each file lists causes, signs, tests and treatments.",
	"Departments/Medical/Symptoms" = "What a patient or a scanner shows. Each file says which conditions it points to.",
	"Departments/Medical/Triggers" = "What sets a condition off: events, exposures and thresholds.",
	"Departments/Medical/Surgery" = "Operations, step by step: the tools, the order and what can go wrong on the table.",
	"Departments/Medical/Drugs" = "Medicines, filed by what they treat. Each file gives the dose, the effect and the warnings.",
	"Departments/Medical/Treatment mechanisms" = "The ways a treatment works (stopping bleeding, thinning blood, calming the heart) and which drugs and tools use each.",
	"Departments/Medical/Organs" = "The organs of the body, what each one does and what happens without it.",
	"Departments/Medical/Manuals" = "Operating manuals from the medbay's shelf.",
	"Departments/Medical/Chemistry/Reagents" = "Every reagent that is not a medicine, filed by family: what each does, how it is made and what it is mixed from.",
	"Departments/Civilian/Botany" = "The garden: growing plants, their care and their harvest.",
	"Departments/Civilian/Botany/Plants" = "Every plant the hydroponics trays can grow, with its yield and chemicals.",
	"Departments/Civilian/Guides" = "How-tos for the service crew: the kitchen, the garden and the bar.",
	"Departments/Civilian/Manuals" = "Cookbooks and handbooks from the service crew's shelves.",
	"Departments/Engineering/Guides" = "Step-by-step guides for the engineers: power, air and materials.",
	"Departments/Engineering/Power" = "Generators, cells and cabling, and the reactions that feed them.",
	"Departments/Engineering/Atmospherics" = "Air handling: pipes, tanks and the gases in them.",
	"Departments/Engineering/Atmospherics/Gases" = "Every gas the station can hold, with its properties and dangers.",
	"Departments/Engineering/Materials" = "Raw materials and what they are good for: the sheets engineers build with and the ores and alloys behind them.",
	"Departments/Engineering/Materials/Sheets" = "Materials that come as stackable sheets.",
	"Departments/Engineering/Materials/Other materials" = "Materials that are not made into sheets: ores, alloys and the exotic.",
	"Departments/Engineering/Manuals" = "Operating manuals for the engine room's equipment.",
	"Departments/Research/Guides" = "How to work the lab: the technology tree and the machines around it.",
	"Departments/Research/Manuals" = "Operating manuals from the lab's shelf.",
	"Departments/Research/Research nodes" = "The technology tree, one folder per field. Each file lists what a node costs and what it unlocks.",
	"Departments/Cargo/Guides" = "How cargo works: ordering, trade ships, haggling, salvage and ore.",
	"Departments/Cargo/Supply packs" = "Everything that can be ordered through the cargo console, in the groups the console files it under.",
	"Departments/Security/Guides" = "Standing orders and procedure for the security team.",
	"Departments/Exploration/Guides" = "How an expedition runs, from the contract to the flight home.",
	"Departments/*/Jobs" = "The posts in this department: who holds them and who they answer to.",
	"Departments/*/Catalogue" = "The station's catalogue of objects for this department, one folder per kind. Every file gives the object's description and how it is made, found or bought.",
))

/// Ancestor path -> README template for every folder below it. %name is the folder's name, %path its path.
GLOBAL_LIST_INIT(wiki_folder_templates, list( //: list(text = text)
	"Departments/Medical/Conditions" = "Conditions of the body filed under %name: causes, signs, tests and treatments.",
	"Departments/Medical/Symptoms" = "Symptoms of the %name kind: what shows and what it points to.",
	"Departments/Medical/Triggers" = "Triggers of the %name kind: what sets conditions off.",
	"Departments/Medical/Surgery" = "Operations of the %name kind: tools, steps and risks.",
	"Departments/Medical/Drugs" = "Medicines filed as %name: dose, effect and warnings.",
	"Departments/Medical/Chemistry/Reagents" = "Reagents of the family %name: what they are, what they do and how they are made.",
	"Departments/Research/Research nodes" = "Technology nodes in the %name field: cost, prerequisites and what each unlocks.",
	"Departments/Cargo/Supply packs" = "Supply packs the cargo console files under %name: contents and price.",
	"Creatures" = "Creatures of the %name kind: how they look, what they eat and how dangerous they are.",
	"Lore" = "The Traveler's Guide chapter %name.",
	"Departments/*/Catalogue" = "Catalogue entries for %name: what each object is, and how it is made, found or bought.",
	"Departments/Medical" = "Medical reference filed under %name.",
	"Departments/Engineering" = "Engineering reference filed under %name.",
	"Departments/Security" = "Security reference filed under %name.",
	"Departments/Research" = "Research reference filed under %name.",
	"Departments/Cargo" = "Cargo reference filed under %name.",
	"Departments/Civilian" = "Service crew reference filed under %name.",
	"Departments/Command" = "Command reference filed under %name.",
	"Departments/Exploration" = "Exploration reference filed under %name.",
))

/// The key a path is looked up under with its department replaced by "*" ("Departments/Security/Jobs" -> "Departments/*/Jobs"), or null for a
/// path that is not below a department's folder.
/proc/wiki_folder_wildcard(path as text) as text
	var/list/parts /*: list(text) */ = splittext(path, "/")
	if(length(parts) < 3 || parts[1] != "Departments")
		return null
	parts[2] = "*"
	return jointext(parts, "/")

/// Where a folder's README text comes from: list("text", "kind", "key"), or null when none is written. "readme" is an exact entry or a department
/// wildcard in GLOB.wiki_folder_readmes (the key is the entry's key, with its "*"), "template" an ancestor's in GLOB.wiki_folder_templates. The
/// own README comes first; a template only when `templates` is TRUE.
/proc/wiki_folder_readme_entry(path as text, templates = TRUE as num) as /list /*returns: list(text = null|text)*/
	var/text = GLOB.wiki_folder_readmes[path]
	if(text)
		return list("text" = text, "kind" = "readme", "key" = path)
	var/wild = wiki_folder_wildcard(path)
	if(wild && GLOB.wiki_folder_readmes[wild])
		return list("text" = GLOB.wiki_folder_readmes[wild], "kind" = "readme", "key" = wild)
	if(!templates)
		return null
	var/list/parts /*: list(text) */ = splittext(path, "/")
	var/name = length(parts) ? parts[length(parts)] : ""
	for(var/depth in length(parts) - 1 to 1 step -1)
		var/ancestor = jointext(parts.Copy(1, depth + 1), "/")
		var/template = GLOB.wiki_folder_templates[ancestor]
		var/key = ancestor
		if(!template)
			var/ancestor_wild = wiki_folder_wildcard(ancestor)
			template = ancestor_wild ? GLOB.wiki_folder_templates[ancestor_wild] : null
			key = ancestor_wild
		if(template)
			return list("text" = replacetext(replacetext(template, "%name", name), "%path", path), "kind" = "template", "key" = key)
	return null

/// The README written for the folder at `path` ("" is the root) itself: an exact entry or a department wildcard, no template. Null when none.
/proc/wiki_folder_readme_own(path as text) as text
	var/list/entry /*: list(text = null|text) */ = wiki_folder_readme_entry(path, FALSE)
	return entry?["text"]

/// The README for the folder at `path` ("" is the root), or null when none is written: its own, else the nearest ancestor's template.
/proc/wiki_folder_readme(path as text) as text
	var/list/entry /*: list(text = null|text) */ = wiki_folder_readme_entry(path)
	return entry?["text"]

/// Every folder in the index: each proper prefix of an article's path, and "" for the root, and every folder that has a README entry in
/// GLOB.wiki_folder_readmes (with its ancestors) even when nothing is filed in it yet. A department wildcard ("*") is not a folder.
/proc/wiki_folder_paths() as /list /*returns: list(text = num)*/
	var/list/folders /*: list(text = num) */ = list("" = TRUE)
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		for(var/path in list(article["path"], article["readme_of"]))
			wiki_folder_chain(folders, path)
	for(var/path in GLOB.wiki_folder_readmes)
		if(!findtext(path, "*"))
			wiki_folder_chain(folders, path)
	return folders

/// Adds `path` and every folder above it to `folders`.
/proc/wiki_folder_chain(list/folders /*: list(text = num) */, path /*: text */) as null
	if(!path || folders[path])
		return
	var/list/parts /*: list(text) */ = splittext(path, "/")
	for(var/depth in 1 to length(parts))
		folders[jointext(parts.Copy(1, depth + 1), "/")] = TRUE

/// The folders nothing is filed in or below: they exist only through a README entry, so the window's listing (built from the articles) has to be
/// told about them. Sorted. Built fresh by wiki_empty_folders(); the window gets the cached table.
/proc/wiki_empty_folders() as /list /*returns: list(text)*/
	var/list/used = list()
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		if(article["readme_of"])
			continue
		wiki_folder_chain(used, article["path"])
	var/list/empty /*: list(text) */ = list()
	for(var/path in wiki_folder_paths())
		if(path && !used[path])
			empty += path
	return sortList(empty)

GLOBAL_TABLE(wiki_empty_folders_table, GLOBAL_PROC_REF(wiki_empty_folders)) //: list(text = json)

/// Article id -> the folder it opens, for ids that have no article of their own: a README that was written as a page and is now the folder's text.
GLOBAL_LIST_INIT(wiki_readme_aliases, list( //: list(text = text)
	"med/index" = "Departments/Medical",
	"lore/index" = "Lore",
	"lore/importantlocations" = "Lore/Important Locations",
	"lore/species" = "Lore/Species",
	"lore/species/teshari" = "Lore/Species/Teshari",
	"lore/species/positronics" = "Lore/Species/Positronics",
	"lore/politicalfactions" = "Lore/Political Factions",
))

/// Folder path -> the id of the generated article that is the tail of its README (see the header). Built once.
GLOBAL_TABLE(wiki_readme_articles_table, GLOBAL_PROC_REF(build_wiki_readme_articles)) //: list(text = json)

/proc/build_wiki_readme_articles() as /list /*returns: list(text = list(text))*/
	var/list/by_folder = list()
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		var/folder = article["readme_of"]
		if(folder)
			var/list/ids = by_folder[folder] || list()
			ids += id
			by_folder[folder] = ids
	return by_folder

/// Article id -> the folder it opens, for every alias and every generated tail. The window sends it with the index: an id in it opens that folder.
GLOBAL_TABLE(wiki_readme_of_table, GLOBAL_PROC_REF(build_wiki_readme_of)) //: list(text = json)

/proc/build_wiki_readme_of() as /list /*returns: list(text = text)*/
	var/list/of = list()
	for(var/id in GLOB.wiki_readme_aliases)
		of[id] = GLOB.wiki_readme_aliases[id]
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		if(article["readme_of"])
			of[id] = article["readme_of"]
	return of

/// Folder path -> README for every folder in the index, as blocks (wiki markup, like an article body), sent to the window once per open: the
/// folder's one text, then the generated tail's blocks straight after it. A folder with a tail uses no template. A folder with neither is left out.
GLOBAL_TABLE(wiki_readmes_table, GLOBAL_PROC_REF(build_wiki_readmes)) //: list(text = json)

/proc/build_wiki_readmes() as /list /*returns: list(text = list(list(text = json)))*/
	var/list/readmes = list()
	var/list/articles = GLOBAL_TABLE_GET(wiki_readme_articles_table)
	for(var/path in wiki_folder_paths())
		var/list/ids = articles[path]
		var/text = length(ids) ? wiki_folder_readme_own(path) : wiki_folder_readme(path)
		var/list/blocks = list()
		if(text)
			blocks += wiki_markup_blocks(text)
		for(var/id in ids)
			blocks += wiki_article(id)["blocks"]
		if(length(blocks))
			readmes[path] = blocks
		else if(GLOB.wiki_trace)
			log_world("WIKI: folder [path] has no README")
	log_world("WIKI: [length(readmes)] folder README(s) built")
	return readmes

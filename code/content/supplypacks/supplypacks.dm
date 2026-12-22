//SUPPLY PACKS
//NOTE: only secure crate types use the access var (and are lockable)
//NOTE: hidden packs only show up when the computer has been hacked.
//ANOTER NOTE: Contraband is obtainable through modified supplycomp circuitboards.
//BIG NOTE: Don't add living things to crates, that's bad, it will break the shuttle.
//NEW NOTE: Do NOT set the price of any crates below 7 points. Doing so allows infinite points.
//NOTE NOTE: Hidden var is now deprecated, whoever removed support for it should've removed the var altogether

GLOBAL_LIST_INIT(all_supply_groups, list("Atmospherics", //: list(text)
								"Costumes",
								"Engineering",
								"Hospitality",
								"Hydroponics",
								"Materials",
								"Medical",
								"Miscellaneous",
								"Munitions",
								"Reagents",
								"Reagent Cartridges",
								"Recreation",
								"Robotics",
								"Science",
								"Security",
								"Supplies",
								"Vendor Refills",
								"Hardsuits",
								"Voidsuits"))

/datum/supply_pack
	var/name = null as text|null
	var/desc = "This is a placeholder description." as text	//information on what the crate is/contains
	// ALLOW(instance_list): d: one per supply pack singleton; every pack has contents
	var/list/contains = list() /* Typepaths, used to actually spawn the contents */ //: list(path|text = num)
	// ALLOW(instance_list): d: one per supply pack singleton, built from contains
	var/list/manifest = list() /* Object names, used to compile manifests */ //: list(text)
	var/cost = null as num|null
	var/containertype = null //: path|null
	var/containername = null as text|null
	// list of variant strings to apply to consolidated items.
	var/list/variant_pool = null //: list(text)
	var/access = null //: num|list(num)|null
	var/one_access = FALSE as num
	var/contraband = 0 as num
	var/num_contained = 0 as num		//number of items picked to be contained in a /randomised crate
	/// A mystery lot: the pure loot table (/loot/cargo_lot/...) rolled into the crate on delivery, in place of `contains`.
	/// Its manifest does not list what came; the crate is appraised as one lot (code/content/loot/tables/cargo_lots.dm).
	var/lot_table //: path|null
	var/group = "Miscellaneous" as text

/datum/supply_pack/New()
	for(var/path in contains)
		if(!path || !ispath(path, /atom))
			continue
		var/atom/O /*: path /atom */ = path
		manifest += "\proper[initial(O.name)]"

/datum/supply_pack/proc/get_html_manifest() as text
	var/dat = ""
	if(lot_table)
		return "An unsorted lot, sold as seen: appraise it once it arrives."
	if(num_contained)
		dat +="Contains any [num_contained] of:"
	dat += "<ul>"
	for(var/O in manifest)
		dat += "<li>[O]</li>"
	dat += "</ul>"
	return dat

// Keeping this subtype here for posterity, so it's more apparent that this is the subtype to use if making new randomised packs
/datum/supply_pack/randomised
	num_contained = 1
	// variant_pool moved to base /datum/supply_pack so non-randomised packs can use it too.

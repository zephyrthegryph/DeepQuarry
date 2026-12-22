// The wiki's catalogue: one article per thing the station makes or orders (cat/<type>), one per research node (research/node/<id>) and one per
// supply pack (cargo/pack/<type>), read from the techweb designs, the research nodes and the supply packs. Built once with the index; each
// body on first read.
//
// Where a thing is filed is data:
//   1. a design made for exactly one department's lathes (departmental_flags) is filed in that department;
//   2. otherwise the longest matching type prefix in GLOB.wiki_catalogue_departments;
//   3. otherwise the design category's department, else the department that owns that kind of object (GLOB.wiki_catalogue_fallback_departments). Every entry is filed in a department and nothing is left Uncategorised (a test).
// Its group inside the department is the first real production category of its design, else the prefix row's group, else "General".

/// Type prefix -> "Department/Group". Longest prefix wins.
GLOBAL_LIST_INIT(wiki_catalogue_departments, list( //: list(path = text)
	/obj/item/reagent_containers/glass = "Research/Chemistry glassware",
	/obj/item/reagent_containers/syringe = "Medical/Injectors",
	/obj/item/reagent_containers/hypospray = "Medical/Injectors",
	/obj/item/reagent_containers/pill = "Medical/Pills and patches",
	/obj/item/reagent_containers/food = "Civilian/Food and drink",
	/obj/item/reagent_containers = "Civilian/Containers",
	/obj/item/chem_funnel = "Research/Chemistry glassware",
	/obj/item/chem_filter = "Research/Chemistry glassware",
	/obj/machinery/chem_hot_plate = "Research/Chemistry machines",
	/obj/machinery/chem_condenser = "Research/Chemistry machines",
	/obj/machinery/chem_ice_machine = "Research/Chemistry machines",
	/obj/machinery/chem_master = "Research/Chemistry machines",
	/obj/machinery/chemical_dispenser = "Research/Chemistry machines",
	/obj/item/surgical = "Medical/Surgical tools",
	/obj/item/healthanalyzer = "Medical/Diagnostics",
	/obj/item/stack/medical = "Medical/Field treatment",
	/obj/item/bodybag = "Medical/Field treatment",
	/obj/item/organ = "Medical/Organs and prosthetics",
	/obj/item/robot_parts = "Research/Robotics",
	/obj/item/mecha_parts = "Research/Exosuits",
	/obj/item/mecha_parts/mecha_equipment = "Research/Exosuit equipment",
	/obj/item/robot_module = "Research/Cyborg modules",
	/obj/mecha = "Research/Exosuits",
	/obj/item/stock_parts = "Research/Machine parts",
	/obj/item/circuitboard = "Engineering/Circuit boards",
	/obj/item/integrated_circuit = "Research/Integrated circuits",
	/obj/item/implant = "Medical/Implants",
	/obj/item/implanter = "Medical/Implants",
	/obj/item/gun = "Security/Weapons",
	/obj/item/melee = "Security/Weapons",
	/obj/item/ammo_magazine = "Security/Ammunition",
	/obj/item/ammo_casing = "Security/Ammunition",
	/obj/item/handcuffs = "Security/Restraints",
	/obj/item/clothing/suit/armor = "Security/Armour",
	/obj/item/clothing/head/helmet = "Security/Armour",
	/obj/item/clothing = "Civilian/Clothing",
	/obj/item/stack/cable_coil = "Engineering/Power",
	/obj/item/cell = "Engineering/Power",
	/obj/machinery/power = "Engineering/Power",
	/obj/item/pipe = "Engineering/Atmospherics",
	/obj/machinery/atmospherics = "Engineering/Atmospherics",
	/obj/item/tank = "Engineering/Atmospherics",
	/obj/item/analyzer = "Engineering/Atmospherics",
	/obj/item/tool = "Engineering/Tools",
	/obj/item/weldingtool = "Engineering/Tools",
	/obj/item/multitool = "Engineering/Tools",
	/obj/item/t_scanner = "Engineering/Tools",
	/obj/item/rcd = "Engineering/Tools",
	/obj/item/stack/material = "Engineering/Materials",
	/obj/item/stack/tile = "Engineering/Construction",
	/obj/item/stack/rods = "Engineering/Construction",
	/obj/item/frame = "Engineering/Construction",
	/obj/item/pickaxe = "Cargo/Mining",
	/obj/item/mining_scanner = "Cargo/Mining",
	/obj/item/ore = "Cargo/Mining",
	/obj/item/seeds = "Civilian/Botany",
	/obj/item/material/minihoe = "Civilian/Botany",
	/obj/item/robotanalyzer = "Research/Robotics",
	/obj/item/modular_computer = "Command/Computers",
	/obj/item/computer_hardware = "Command/Computers",
	/obj/item/radio = "Command/Communications",
	/obj/item/paper = "Command/Paperwork",
	/obj/item/storage = "Civilian/Storage",
	/obj/item/toy = "Civilian/Recreation",
	/obj/item/flashlight = "Engineering/Tools",
	/obj/machinery = "Engineering/Machines",
	/obj/structure = "Engineering/Construction",
	// Things no catalogue row above names (the first sweep of the old Uncategorised folder), by type.
	/obj/item/airlock_electronics = "Engineering/Electronics",
	/obj/item/assembly = "Engineering/Electronics",
	/obj/item/tracker_electronics = "Engineering/Electronics",
	/obj/item/camera_assembly = "Engineering/Construction",
	/obj/item/solar_assembly = "Engineering/Power",
	/obj/item/smes_coil = "Engineering/Power",
	/obj/item/fuel_assembly = "Engineering/Power",
	/obj/item/inducer = "Engineering/Power",
	/obj/item/geiger = "Engineering/Tools",
	/obj/item/pipe_dispenser = "Engineering/Tools",
	/obj/item/pipe_painter = "Engineering/Tools",
	/obj/item/floor_painter = "Engineering/Tools",
	/obj/item/rcd_ammo = "Engineering/Tools",
	/obj/item/rms = "Engineering/Tools",
	/obj/item/weldpack = "Engineering/Tools",
	/obj/item/holosign_creator = "Engineering/Tools",
	/obj/item/whetstone = "Engineering/Tools",
	/obj/item/lightpainter = "Engineering/Lighting",
	/obj/item/lightreplacer = "Engineering/Lighting",
	/obj/item/light = "Engineering/Lighting",
	/obj/item/floor_light = "Engineering/Lighting",
	/obj/item/rig = "Engineering/Hardsuits",
	/obj/item/rig_module = "Engineering/Hardsuits",
	/obj/item/suit_cooling_unit = "Engineering/Hardsuits",
	/obj/item/shield_diffuser = "Engineering/Machines",
	/obj/item/inflatable = "Engineering/Construction",
	/obj/item/extinguisher = "Engineering/Safety",
	/obj/fiftyspawner = "Engineering/Materials",
	/obj/item/stack/flag = "Exploration/Survey",
	/obj/item/stack/marker_beacon = "Exploration/Survey",
	/obj/item/stack = "Engineering/Construction",
	/obj/item/core_sampler = "Cargo/Mining",
	/obj/item/depth_scanner = "Cargo/Mining",
	/obj/item/ore_bag = "Cargo/Mining",
	/obj/item/shovel = "Cargo/Mining",
	/obj/item/survivalcapsule = "Cargo/Mining",
	/obj/item/clamp = "Cargo/Salvage",
	/obj/item/extraction_pack = "Cargo/Salvage",
	/obj/item/fulton_core = "Cargo/Salvage",
	/obj/item/hoist_kit = "Cargo/Salvage",
	/obj/vehicle = "Cargo/Vehicles",
	/obj/item/eftpos = "Cargo/Commerce",
	/obj/item/retail_scanner = "Cargo/Commerce",
	/obj/item/barcodescanner = "Cargo/Commerce",
	/obj/item/coin = "Cargo/Commerce",
	/obj/item/moneybag = "Cargo/Commerce",
	/obj/item/spacecash = "Cargo/Commerce",
	/obj/item/spacecasinocash_fake = "Cargo/Commerce",
	/obj/item/mail = "Cargo/Mail",
	/obj/item/mail_scanner = "Cargo/Mail",
	/obj/item/destTagger = "Cargo/Mail",
	/obj/item/packageWrap = "Cargo/Mail",
	/obj/item/wrapping_paper = "Cargo/Mail",
	/obj/item/airway_kit = "Medical/Field treatment",
	/obj/item/bag_valve_mask = "Medical/Field treatment",
	/obj/item/decompression_needle = "Medical/Field treatment",
	/obj/item/defib_kit = "Medical/Field treatment",
	/obj/item/denecrotizer = "Medical/Field treatment",
	/obj/item/medigun_backpack = "Medical/Field treatment",
	/obj/item/roller = "Medical/Field treatment",
	/obj/item/tourniquet = "Medical/Field treatment",
	/obj/item/wheelchair = "Medical/Field treatment",
	/obj/item/syringe_cartridge = "Medical/Injectors",
	/obj/item/autopsy_scanner = "Medical/Diagnostics",
	/obj/item/bp_cuff = "Medical/Diagnostics",
	/obj/item/gene_scanner = "Medical/Diagnostics",
	/obj/item/pulse_oximeter = "Medical/Diagnostics",
	/obj/item/sleevemate = "Medical/Diagnostics",
	/obj/item/thermometer_medical = "Medical/Diagnostics",
	/obj/item/threadneedle = "Medical/Surgical tools",
	/obj/item/backup_implanter = "Medical/Implants",
	/obj/item/implantcase = "Medical/Implants",
	/obj/item/nif = "Medical/Implants",
	/obj/item/mass_spectrometer = "Research/Chemistry glassware",
	/obj/item/reagent_scanner = "Research/Chemistry glassware",
	/obj/item/chem_electrode = "Research/Chemistry glassware",
	/obj/item/slimepotion = "Research/Xenobiology",
	/obj/item/slime_crystal = "Research/Xenobiology",
	/obj/item/slime_cube = "Research/Xenobiology",
	/obj/item/slime_irradiator = "Research/Xenobiology",
	/obj/item/potion_material = "Research/Xenobiology",
	/obj/item/disk = "Research/Design disks",
	/obj/item/mmi = "Research/Robotics",
	/obj/item/paicard = "Research/Robotics",
	/obj/item/borg = "Research/Cyborg modules",
	/obj/item/module = "Research/Cyborg modules",
	/obj/item/farmbot_arm_assembly = "Research/Robotics",
	/obj/item/firstaid_arm_assembly = "Research/Robotics",
	/obj/item/disposable_teleporter = "Research/Bluespace",
	/obj/item/hand_tele = "Research/Bluespace",
	/obj/item/perfect_tele = "Research/Bluespace",
	/obj/item/bluespaceradio = "Research/Bluespace",
	/obj/item/capture_crystal = "Research/Bluespace",
	/obj/item/transfer_valve = "Research/Explosives",
	/obj/item/plastique = "Security/Weapons",
	/obj/item/grenade = "Security/Weapons",
	/obj/item/flash = "Security/Weapons",
	/obj/item/arrow = "Security/Weapons",
	/obj/item/beartrap = "Security/Restraints",
	/obj/item/cannonframe = "Security/Weapons",
	/obj/item/coilgun_assembly = "Security/Weapons",
	/obj/item/crossbowframe = "Security/Weapons",
	/obj/item/magnetic_ammo = "Security/Ammunition",
	/obj/item/personal_shield_generator = "Security/Armour",
	/obj/item/shield = "Security/Armour",
	/obj/item/hailer = "Security/Equipment",
	/obj/item/taperoll = "Security/Equipment",
	/obj/item/pinpointer = "Security/Equipment",
	/obj/item/detective_scanner = "Security/Forensics",
	/obj/item/forensics = "Security/Forensics",
	/obj/item/uv_light = "Security/Forensics",
	/obj/item/material/twohanded = "Security/Weapons",
	/obj/item/material/knife = "Security/Weapons",
	/obj/item/material/sword = "Security/Weapons",
	/obj/item/material/armor_plating = "Security/Armour",
	/obj/item/material/fishing_rod = "Civilian/Fishing",
	/obj/item/material/fishing_net = "Civilian/Fishing",
	/obj/item/material = "Security/Weapons",
	/obj/item/cartridge = "Command/Computers",
	/obj/item/pda = "Command/Computers",
	/obj/item/communicator = "Command/Communications",
	/obj/item/phone = "Command/Communications",
	/obj/item/megaphone = "Command/Communications",
	/obj/item/text_to_speech = "Command/Communications",
	/obj/item/universal_translator = "Command/Communications",
	/obj/item/clipboard = "Command/Paperwork",
	/obj/item/folder = "Command/Paperwork",
	/obj/item/paper_bin = "Command/Paperwork",
	/obj/item/pen = "Command/Paperwork",
	/obj/item/stamp = "Command/Paperwork",
	/obj/item/toner = "Command/Paperwork",
	/obj/item/hand_labeler = "Command/Paperwork",
	/obj/item/sticky_pad = "Command/Paperwork",
	/obj/item/card = "Command/Paperwork",
	/obj/item/tape = "Command/Recording",
	/obj/item/tape_roll = "Command/Recording",
	/obj/item/taperecorder = "Command/Recording",
	/obj/item/rectape = "Command/Recording",
	/obj/item/tvcamera = "Command/Recording",
	/obj/item/camera = "Command/Recording",
	/obj/item/camera_film = "Command/Recording",
	/obj/item/newspaper = "Command/Press",
	/obj/item/tabloid = "Command/Press",
	/obj/item/starcaster_news = "Command/Press",
	/obj/item/gps = "Exploration/Navigation",
	/obj/item/mapping_unit = "Exploration/Navigation",
	/obj/item/motiontracker = "Exploration/Navigation",
	/obj/item/cataloguer = "Exploration/Survey",
	/obj/item/emergency_beacon = "Exploration/Survey",
	/obj/item/binoculars = "Exploration/Survey",
	/obj/item/bee_pack = "Civilian/Botany",
	/obj/item/bee_smoker = "Civilian/Botany",
	/obj/item/beehive_assembly = "Civilian/Botany",
	/obj/item/honey_frame = "Civilian/Botany",
	/obj/item/plantspray = "Civilian/Botany",
	/obj/item/chaoscake_layer = "Civilian/Food and drink",
	/obj/item/thecake_layer = "Civilian/Food and drink",
	/obj/item/pizzabox = "Civilian/Food and drink",
	/obj/random/pizzabox = "Civilian/Food and drink",
	/obj/item/glass_jar = "Civilian/Containers",
	/obj/item/glass_extra = "Civilian/Containers",
	/obj/item/tray = "Civilian/Containers",
	/obj/item/refill_cartridge = "Civilian/Vending refills",
	/obj/item/mop = "Civilian/Janitorial",
	/obj/item/soap = "Civilian/Janitorial",
	/obj/item/bucket_sensor = "Civilian/Janitorial",
	/obj/item/trash = "Civilian/Janitorial",
	/obj/item/vac_attachment = "Civilian/Janitorial",
	/obj/item/towel = "Civilian/Janitorial",
	/obj/item/instrument = "Civilian/Instruments",
	/obj/item/juke_remote = "Civilian/Instruments",
	/obj/item/canvas = "Civilian/Art",
	/obj/item/paint_brush = "Civilian/Art",
	/obj/item/paint_palette = "Civilian/Art",
	/obj/item/poster = "Civilian/Decor",
	/obj/item/lampshade = "Civilian/Decor",
	/obj/item/bedsheet = "Civilian/Decor",
	/obj/item/stool = "Civilian/Furniture",
	/obj/item/lipstick = "Civilian/Clothing",
	/obj/item/book = "Civilian/Books",
	/obj/item/flame = "Civilian/Lighters and candles",
	/obj/item/deck = "Civilian/Recreation",
	/obj/item/dice = "Civilian/Recreation",
	/obj/item/pack = "Civilian/Recreation",
	/obj/item/target = "Civilian/Recreation",
	/obj/item/mine = "Civilian/Recreation",
	/obj/item/lasertagknife = "Civilian/Recreation",
	/obj/item/holo = "Civilian/Recreation",
	/obj/item/beach_ball = "Civilian/Recreation",
	/obj/item/bananapeel = "Civilian/Recreation",
	/obj/item/bikehorn = "Civilian/Recreation",
	/obj/item/inflatable_duck = "Civilian/Recreation",
	/obj/item/latexballon = "Civilian/Recreation",
	/obj/item/staff = "Civilian/Recreation",
	/obj/item/leash = "Civilian/Recreation",
	/obj/item/deskbell = "Civilian/Recreation",
	/obj/item/walkpod = "Civilian/Recreation",
	/obj/item/cane = "Civilian/Clothing",
	/obj/item/nullrod = "Civilian/Religion",
	/obj/item/soulstone = "Civilian/Religion",
	/obj/item/rsf = "Civilian/Food and drink",
	/obj/item/ice_pick = "Civilian/Food and drink",
	/obj/random/action_figure = "Civilian/Recreation",
	/obj/random = "Cargo/Commerce",
	/obj/item/godfig = "Civilian/Religion",
	/obj/item/xenos_claw = "Research/Xenobiology",
	/obj/item/chameleon = "Security/Equipment",
	/obj/item/mindbinder = "Medical/Diagnostics",
	/obj/item/slow_sizegun = "Civilian/Recreation",
	/obj/item/antag_spawner = "Research/Bluespace",
	/obj/item/broken_device = "Research/Robotics",
#if defined(UNIT_TESTS)
	/obj/item/fixture_spawn_probe = "Research/Machine parts",
#endif
	/obj/item/pressurelock = "Engineering/Construction",
	/obj/item/glasses_kit = "Medical/Diagnostics",
	/obj/item/kit = "Civilian/Decor",
	/obj/item/oar = "Cargo/Vehicles",
	/obj/item/key = "Cargo/Vehicles",
	/obj/item/material/kitchen = "Civilian/Kitchen",
	/obj/item/material/ashtray = "Civilian/Decor",
	/obj/item/material/gravemarker = "Civilian/Decor",
	/obj/item/material/snow = "Civilian/Recreation",
	/obj/item/material/barbedwire = "Engineering/Construction",
	/obj/item/material/shard = "Engineering/Materials",
	/obj/item/material/whip = "Security/Weapons",
	/obj/item/material/harpoon = "Security/Weapons",
	/obj/item/material/butterflyblade = "Security/Weapons",
	/obj/item/material/butterflyhandle = "Security/Weapons",
	/obj/item/kit/paint = "Research/Exosuits",
	/obj/item/module/power_control = "Engineering/Electronics",
	/obj/item/stack/lightpole = "Exploration/Survey",
	/obj/item/stack/telecrystal = "Research/Bluespace",
))

/// departmental_flags bit -> department.
GLOBAL_LIST_INIT(wiki_department_by_flag, list( //: list(text = text)
	"[DEPARTMENT_BITFLAG_SECURITY]" = "Security",
	"[DEPARTMENT_BITFLAG_SERVICE]" = "Civilian",
	"[DEPARTMENT_BITFLAG_CARGO]" = "Cargo",
	"[DEPARTMENT_BITFLAG_ENGINEERING]" = "Engineering",
	"[DEPARTMENT_BITFLAG_SCIENCE]" = "Research",
	"[DEPARTMENT_BITFLAG_MEDICAL]" = "Medical",
))

/proc/wiki_cat_id(path /*: path */) as text
	return "cat/[replacetext("[path]", "/obj/", "")]"

/proc/wiki_node_id(node_id /*: text */) as text
	return "research/node/[node_id]"

/proc/wiki_pack_id(datum/supply_pack/P) as text
	return "cargo/pack/[replacetext("[P.type]", "/datum/supply_pack/", "")]"

/// The "Department/Group" a type is filed under by its prefix, or null.
/proc/wiki_catalogue_prefix_section(path /*: path */) as text
	var/best
	var/best_len = 0
	for(var/prefix in GLOB.wiki_catalogue_departments)
		if(!ispath(path, prefix))
			continue
		var/prefix_len = length("[prefix]")
		if(prefix_len > best_len)
			best = GLOB.wiki_catalogue_departments[prefix]
			best_len = prefix_len
	return best

/// Design categories that say nothing about what a thing is: its type's own group is used instead.
GLOBAL_LIST_INIT(wiki_catalogue_junk_categories, list("initial", "hacked")) //: list(text)

/// A word in a design category -> the department the category belongs to, for a thing no department or type row claims. First match wins.
GLOBAL_LIST_INIT(wiki_catalogue_category_departments, list( //: list(text = text)
	"Medical" = "Medical",
	"Cybernetics" = "Medical",
	"Atmospherics" = "Engineering",
	"Engineering" = "Engineering",
	"Security" = "Security",
	"Weaponry" = "Security",
	"Supply" = "Cargo",
	"Mining" = "Cargo",
	"Cargo" = "Cargo",
	"Science" = "Research",
	"Stock Parts" = "Research",
	"Bluespace" = "Research",
	"Service" = "Civilian",
	"Janitorial" = "Civilian",
))

/// The group of a thing no row and no category places, by what kind of object it is (the last resort; the filing test reports what lands here).
GLOBAL_LIST_INIT(wiki_catalogue_fallback_groups, list( //: list(path = text)
	/obj/item = "Other items",
	/obj/machinery = "Other machines",
	/obj/structure = "Other structures",
	/obj/vehicle = "Other vehicles",
))

/// The department that owns a kind of object nothing else places, so a catalogue entry always lands in a department.
GLOBAL_LIST_INIT(wiki_catalogue_fallback_departments, list( //: list(path = text)
	/obj/item = "Civilian",
	/obj/machinery = "Engineering",
	/obj/structure = "Engineering",
	/obj/vehicle = "Cargo",
))

/// Where a catalogue entry is filed: "Departments/<department>/Catalogue/<group>".
/proc/wiki_catalogue_path(path /*: path */, datum/design_techweb/design) as text
	var/department
	var/group
	var/category
	if(design)
		for(var/entry in design.category)
			var/text = trim(replacetext("[entry]", "/", " "))
			if(length(text) && !(text in GLOB.wiki_catalogue_junk_categories))
				category = text
				break
	if(design && design.departmental_flags != ALL)
		var/found
		for(var/flag in GLOB.wiki_department_by_flag)
			if(design.departmental_flags & text2num(flag))
				if(found)
					found = null
					break
				found = GLOB.wiki_department_by_flag[flag]
		department = found
	var/section = wiki_catalogue_prefix_section(path)
	if(section)
		var/list/parts /*: list(text) */ = splittext(section, "/")
		department = department || parts[1]
		group = parts[2]
	if(category)
		group = category
		if(!department)
			for(var/word in GLOB.wiki_catalogue_category_departments)
				if(findtext(category, word))
					department = GLOB.wiki_catalogue_category_departments[word]
					break
	if(!department)
		for(var/root in GLOB.wiki_catalogue_fallback_groups)
			if(ispath(path, root))
				department = GLOB.wiki_catalogue_fallback_departments[root]
				group = group || GLOB.wiki_catalogue_fallback_groups[root]
				break
	return "Departments/[department || "Civilian"]/Catalogue/[group || "General"]"

/// path -> list(designs) and path -> list(packs), built once.
GLOBAL_TABLE(wiki_catalogue_sources_table, GLOBAL_PROC_REF(build_wiki_catalogue_sources)) //: list(text = json)

/proc/build_wiki_catalogue_sources() as /list /*returns: list(text = list(path = num)|list(path = list(path)))*/
	var/list/designs_by_path = list()
	var/list/packs_by_path = list()
	var/list/designs = research_techweb_designs()
	for(var/design_id in designs)
		var/datum/design_techweb/D = designs[design_id]
		var/path = D?.build_path ? saved_type_path(D.build_path) : null
		if(!ispath(path, /obj))
			continue
		LAZYADD(designs_by_path[path], D)
	var/list/packs = supply_supply_pack()
	for(var/pack_name in packs)
		var/datum/supply_pack/P = packs[pack_name]
		if(!P?.name || P.contraband)
			continue
		for(var/listed in P.contains)
			var/path = wiki_base_path(listed)
			if(ispath(path, /obj))
				LAZYOR(packs_by_path[path], P)
	return list("designs" = designs_by_path, "packs" = packs_by_path, "made" = wiki_catalogue_made_by(), "vended" = wiki_catalogue_vended(), "placed" = wiki_catalogue_placed(), "kinds" = wiki_catalogue_whole_kinds())

/// Families catalogued whole, every named subtype, placed or not: exosuits, their equipment and cyborg modules are built or chosen, not found.
GLOBAL_LIST_INIT(wiki_catalogue_whole_roots, list(/obj/mecha, /obj/item/mecha_parts/mecha_equipment, /obj/item/robot_module)) //: list(path)

/proc/wiki_catalogue_whole_kinds() as /list /*returns: list(path = num)*/
	. = list()
	for(var/root in GLOB.wiki_catalogue_whole_roots)
		for(var/path in subtypesof(root))
			var/obj/O = path
			if(initial(O.name))
				.[path] = TRUE

/// A catalogued thing: a physical object a player meets (an item, a machine, a structure, a vehicle or an exosuit).
/proc/wiki_catalogue_kind(path /*: path */) as num
	for(var/root in GLOB.wiki_catalogue_roots)
		if(ispath(path, root))
			return TRUE
	return FALSE

/// The object roots the catalogue files. Effects, landmarks, spawners and projectiles are not things a player handles.
GLOBAL_LIST_INIT(wiki_catalogue_roots, list(/obj/item, /obj/machinery, /obj/structure, /obj/vehicle, /obj/mecha)) //: list(path)

/// The station map the catalogue reads placed things from (the live map, AGENTS.md section 1): every .dmm in these folders.
GLOBAL_LIST_INIT(wiki_station_map_dirs, list("maps/southern_cross/")) //: list(text)

/// Every object type placed on the station map (path -> TRUE), read from the map files' type dictionaries. Var-edited instances count as their type.
/proc/wiki_catalogue_placed() as /list /*returns: list(path = num)*/
	. = list()
	for(var/dir in GLOB.wiki_station_map_dirs)
		for(var/file in flist(dir))
			if(copytext(file, -4) != ".dmm")
				continue
			for(var/line in splittext(file2text("[dir][file]"), "\n"))
				if(copytext(line, 1, 6) != "/obj/")
					continue
				var/stop = length(line) + 1
				for(var/mark in list("{", ",", ")", ascii2text(13)))
					var/at = findtext(line, mark)
					if(at && at < stop)
						stop = at
				var/path = text2type(copytext(line, 1, stop))
				if(path && wiki_catalogue_kind(path))
					.[path] = TRUE

/// What every vending machine sells (path -> list(vendor type)): its products and premium stock, not its hidden contraband.
/proc/wiki_catalogue_vended() as /list /*returns: list(path = list(path))*/
	. = list()
	var/list/catalog = vending_catalog_load()
	for(var/type_text in catalog)
		var/vendor = text2type(type_text)
		if(!vendor)
			continue
		for(var/section in list("products", "premium"))
			for(var/path in vending_catalog_section(vendor, section))
				if(ispath(path, /obj) && wiki_catalogue_kind(path))
					LAZYOR(.[path], vendor)

/// The rules that make each object (path -> list(/datum/xform)): cooking, crafting, stack recipes, smelting and every other transformation.
/proc/wiki_catalogue_made_by() as /list /*returns: list(path = list(/datum/xform))*/
	. = list()
	xform_rules_in(MEDIUM_CONTENTS, REGIME_COOKING) // the rules are compiled on first use
	for(var/datum/xform/X as anything in xform_all_rules())
		var/list/made = list()
		if(ispath(X.result, /obj))
			made += X.result
		for(var/list/row in X.makes)
			if(length(row) >= 2 && ispath(row[2], /obj))
				made |= row[2]
		for(var/datum/xform_spawn/spawn_row in X.spawn_rows)
			if(ispath(spawn_row.what, /obj))
				made |= spawn_row.what
		for(var/path in made)
			if(wiki_catalogue_kind(path))
				LAZYOR(.[path], X)

/proc/wiki_source_catalogue(list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */) as null
	var/list/sources = GLOBAL_TABLE_GET(wiki_catalogue_sources_table)
	var/list/paths = list()
	for(var/path in sources["designs"])
		paths[path] = TRUE
	for(var/path in sources["packs"])
		paths[path] = TRUE
	for(var/key in list("made", "vended", "placed", "kinds"))
		for(var/path in sources[key])
			paths[path] = TRUE
	for(var/path in paths)
		var/obj/O = path
		var/list/designs = sources["designs"][path]
		var/datum/design_techweb/first = length(designs) ? designs[1] : null
		var/name = initial(O.name) || first?.name
		if(!name)
			continue
		wiki_set_sprite(wiki_add(index, wiki_cat_id(path), capitalize(name), wiki_catalogue_path(path, first), null, null, GLOBAL_PROC_REF(wiki_catalogue_body), path), path)
	var/list/nodes = research_techweb_nodes()
	for(var/node_id in nodes)
		var/datum/techweb_node/N = nodes[node_id]
		if(!N || !N.show_on_wiki || N.hidden)
			continue
		wiki_add(index, wiki_node_id(node_id), N.display_name, "Departments/Research/Research nodes/[N.category || "Other"]", null, null, GLOBAL_PROC_REF(wiki_node_body), node_id)
	var/list/packs = supply_supply_pack()
	for(var/pack_name in packs)
		var/datum/supply_pack/P = packs[pack_name]
		if(!P?.name || P.contraband)
			continue
		wiki_add(index, wiki_pack_id(P), P.name, "Departments/Cargo/Supply packs/[P.group || "Other"]", null, null, GLOBAL_PROC_REF(wiki_pack_body), pack_name)

/// The description a catalogued thing gives of itself: its design's, else the type's own.
/proc/wiki_catalogue_description(path /*: path */) as text
	var/list/designs = GLOBAL_TABLE_GET(wiki_catalogue_sources_table)["designs"][path]
	for(var/datum/design_techweb/D as anything in designs)
		var/text = D.get_description()
		if(text)
			return text
	var/obj/O /*: path /obj */ = path
	return initial(O.desc)

/// A design's machines, by build_type.
/proc/wiki_design_machines(datum/design_techweb/D) as /list /*returns: list(text)*/
	. = list()
	if(D.build_type & AUTOLATHE)
		. += "an autolathe"
	if(D.build_type & PROTOLATHE)
		. += "a protolathe"
	if(D.build_type & IMPRINTER)
		. += "a circuit imprinter"
	if(D.build_type & MECHFAB)
		. += "an exosuit fabricator"
	if(D.build_type & PROSFAB)
		. += "a prosthetics fabricator"

/// A material cost table as text: "2000 steel, 500 glass".
/proc/wiki_material_text(list/materials /*: list(text = num) */) as text
	var/list/parts /*: list(text) */ = list()
	for(var/key in materials)
		var/name = "[key]"
		if(ispath(key, /datum/material))
			var/datum/material/M /*: path /datum/material */ = key
			name = initial(M.name) || name
		parts += "[materials[key]] [name]"
	return english_list(parts)

/proc/wiki_catalogue_body(path /*: path */) as /list /*returns: list(list(text = json))*/
	var/list/sources = GLOBAL_TABLE_GET(wiki_catalogue_sources_table)
	var/list/blocks = list(wiki_p(wiki_catalogue_description(path) || "No description is recorded for it."))
	var/list/own_designs = sources["designs"][path]
	var/list/facts /*: list(list(null|text)|list(text)) */ = list(list("Filed under", replacetext(wiki_catalogue_path(path, length(own_designs) ? own_designs[1] : null), "/", " / "))) + wiki_catalogue_facts(path)
	blocks += list(wiki_kv(facts))
	var/list/made /*: list(null|text) */ = list()
	var/list/nodes = list()
	var/list/recycle /*: list(null|text) */ = list()
	for(var/datum/design_techweb/D as anything in sources["designs"][path])
		var/list/machines /*: list(text) */ = wiki_design_machines(D)
		made += "[length(machines) ? "Printed in [english_list(machines, and_text = " or ")]" : "Made"] from [wiki_material_text(D.materials) || "nothing listed"], in [D.construction_time / 10] seconds."
		for(var/node_id in D.unlocked_by)
			if(wiki_title(wiki_node_id(node_id)))
				nodes[wiki_node_id(node_id)] = TRUE
		if(length(D.materials))
			recycle |= wiki_material_text(D.materials)
	for(var/datum/xform/X as anything in sources["made"][path])
		var/text = wiki_xform_text(X)
		if(text)
			made |= text
	if(length(made))
		blocks += list(wiki_h("How it is made"), wiki_ul(made))
	if(ispath(path, /obj/mecha))
		blocks += wiki_mecha_build_blocks(path)
	var/list/found /*: list(text) */ = list()
	if(sources["placed"][path])
		found += "Placed on the station at the start of the shift."
	var/list/vendors = list()
	for(var/vendor in sources["vended"][path])
		var/obj/V = vendor
		var/vendor_name = "[initial(V.name)]"
		var/vendor_id = wiki_cat_id(vendor)
		// One entry per vendor name: a variant of a vendor (its event or map copy) sells the same stock under the same name.
		if(!vendors[vendor_name] || wiki_title(vendor_id))
			vendors[vendor_name] = wiki_title(vendor_id) ? wiki_ref(vendor_id, vendor_name) : vendor_name
	var/list/vendor_texts = list()
	for(var/vendor_name in vendors)
		vendor_texts += vendors[vendor_name]
	vendors = vendor_texts
	if(length(vendors))
		found += "Sold by [english_list(vendors)]."
	if(length(found))
		blocks += list(wiki_h("Where to find it"), wiki_ul(found))
	if(length(nodes))
		var/list/links /*: list(list(text = text)) */ = list()
		for(var/id in nodes)
			links += list(wiki_link(id, wiki_title(id)))
		blocks += list(wiki_links("Unlocked by", links))
	var/list/packs /*: list(list(text = text)) */ = list()
	for(var/datum/supply_pack/P as anything in sources["packs"][path])
		packs += list(wiki_link(wiki_pack_id(P), P.name, "[SSsupply.catalog_price(P)] Thalers"))
	if(length(packs))
		blocks += list(wiki_h("Ordering it"), wiki_links("Supply packs", packs))
	if(!length(made) && !length(packs) && !length(found))
		blocks += list(wiki_note("Not printed, made, sold or ordered on the station, and not placed on it at the start of the shift."))
	if(ispath(path, /obj/item/circuitboard))
		var/obj/item/circuitboard/B /*: path /obj/item/circuitboard */ = path
		var/built = initial(B.build_path)
		if(built)
			var/obj/machine /*: path /obj */ = built
			blocks += list(wiki_h("Builds"), wiki_p(wiki_title(wiki_cat_id(built)) ? wiki_ref(wiki_cat_id(built), initial(machine.name)) : "[initial(machine.name)]: fit the board in a machine frame with the parts it asks for, then screw it shut."))
	if(length(recycle))
		blocks += list(wiki_h("Recycling"), wiki_p("Fed to an autolathe or a recycler it gives back up to what it was made of: [english_list(recycle)]."))
	if(ispath(path, /obj/item/stack))
		blocks += list(wiki_note("A stack: use it in hand to see what it builds. Stacks of the same kind merge."))
	return blocks

/proc/wiki_node_body(node_id /*: text */) as /list /*returns: list(list(text = json))*/
	var/datum/techweb_node/N = research_techweb_nodes()[node_id]
	var/list/blocks = list(wiki_p(N.description || "A research node."))
	var/list/facts /*: list(list(text)) */ = list(list("Category", N.category))
	var/total = 0
	for(var/point_type in N.research_costs)
		total += N.research_costs[point_type]
	if(total)
		facts += list(list("Cost", "[total] research points"))
	if(N.starting_node)
		facts += list(list("Known", "From the start of the shift"))
	blocks += list(wiki_kv(facts))
	var/list/prereqs /*: list(list(text = text)) */ = list()
	for(var/id in N.prereq_ids)
		if(wiki_title(wiki_node_id(id)))
			prereqs += list(wiki_link(wiki_node_id(id), wiki_title(wiki_node_id(id))))
	if(length(prereqs))
		blocks += list(wiki_links("Needs", prereqs))
	var/list/unlocks /*: list(list(text = text)) */ = list()
	for(var/id in N.unlock_ids)
		if(wiki_title(wiki_node_id(id)))
			unlocks += list(wiki_link(wiki_node_id(id), wiki_title(wiki_node_id(id))))
	if(length(unlocks))
		blocks += list(wiki_links("Leads to", unlocks))
	var/list/designs /*: list(list(text = text)) */ = list()
	for(var/design_id in N.design_ids)
		var/datum/design_techweb/D = research_techweb_designs()[design_id]
		var/path = D?.build_path ? saved_type_path(D.build_path) : null
		if(path && wiki_title(wiki_cat_id(path)))
			designs += list(wiki_link(wiki_cat_id(path), D.name))
		else if(D)
			designs += list(wiki_link(null, D.name))
	if(length(designs))
		blocks += list(wiki_h("Designs"), wiki_links("Unlocks", designs))
	return blocks

/proc/wiki_pack_body(pack_name /*: text */) as /list /*returns: list(list(text = json))*/
	var/datum/supply_pack/P = supply_supply_pack()[pack_name]
	var/datum/supply_pack/base /*: path /datum/supply_pack */ = /datum/supply_pack
	var/placeholder = initial(base.desc)
	var/list/blocks = list(wiki_p(P.desc && P.desc != placeholder ? P.desc : "A crate from the [P.group] catalog: its contents are listed below."))
	var/list/facts /*: list(list(text)) */ = list(list("Cost", "[SSsupply.catalog_price(P)] Thalers"), list("Group", P.group))
	if(P.access)
		facts += list(list("Locked", "Opens with the right access"))
	if(P.num_contained)
		facts += list(list("Contents", "[P.num_contained] picked at random from the list below"))
	blocks += list(wiki_kv(facts))
	var/list/items /*: list(list(text = text)) */ = list()
	var/list/counts = list()
	for(var/listed in P.contains)
		var/path = wiki_base_path(listed)
		counts[path] = (counts[path] || 0) + max(1, isnum(P.contains[listed]) ? P.contains[listed] : 1)
	for(var/path in counts)
		var/obj/O = path
		var/id = wiki_cat_id(path)
		items += list(wiki_link(wiki_title(id) ? id : null, capitalize(initial(O.name) || (length(counts) == 1 && P.containername ? replacetext(P.containername, " crate", "") : "[path]") || "an unnamed item"), counts[path] > 1 ? "x[counts[path]]" : null, null, path))
	if(length(items))
		blocks += list(wiki_links("Contains", items))
	blocks += list(wiki_note("Order it at a supply console; see [wiki_ref("guide/cargo/ordering", "ordering supplies")]."))
	return blocks

// ---- facts read from the type ----

GLOBAL_LIST_INIT(wiki_item_size_names, list("Tiny", "Small", "Normal", "Bulky", "Huge", "Gigantic")) //: list(text)

/// Labelled facts read from the type's own data: an item's size and blow (its item_combat() trait), a machine's draw (its uses_power() trait).
/proc/wiki_catalogue_facts(path /*: /obj|path */) as /list /*returns: list(list(null|text)|list(text))*/
	. = list()
	if(ispath(path, /obj/item))
		var/obj/item/I /*: path /obj/item */ = path
		var/size = initial(I.w_class)
		if(isnum(size) && size >= 1 && size <= length(GLOB.wiki_item_size_names))
			. += list(list("Size", GLOB.wiki_item_size_names[size]))
		var/datum/type_trait/item_combat/combat = combat_of_type(path)
		if(combat?.force > 0)
			. += list(list("Hits for", "[combat.force] [combat.sharp || combat.edge ? "cutting" : "blunt"] damage"))
	if(ispath(path, /obj/mecha))
		var/obj/mecha/mech /*: path /obj/mecha */ = path
		. += list(list("Speed", "A step every [initial(mech.step_in) / 10] seconds, [initial(mech.step_energy_drain)] energy each"))
	if(ispath(path, /obj/item/mecha_parts/mecha_equipment))
		var/obj/item/mecha_parts/mecha_equipment/E /*: path /obj/item/mecha_parts/mecha_equipment */ = path
		if(initial(E.equip_type))
			. += list(list("Slot", capitalize(replacetext("[initial(E.equip_type)]", "_", " "))))
		if(initial(E.energy_drain))
			. += list(list("Energy per use", "[initial(E.energy_drain)]"))
		if(initial(E.equip_cooldown))
			. += list(list("Cooldown", "[initial(E.equip_cooldown) / 10] seconds"))
	if(ispath(path, /obj/mecha) || ispath(path, /obj/structure) || ispath(path, /obj/machinery))
		var/obj/O = path
		var/datum/type_trait/atom_rules/rules = atom_rules_of_type(path)
		if(rules?.uses_integrity && initial(O.max_integrity) > 0)
			. += list(list("Integrity", "[initial(O.max_integrity)]"))
	if(ispath(path, /obj/machinery))
		var/datum/type_trait/power/power = power_of_type(path)
		if(power && (power.idle || power.active))
			. += list(list("Power draw", "[power.idle] W idle, [power.active] W working"))

/// The appliances a cooking rule's bitfield names.
/proc/wiki_cook_appliances(flags as num) as /list /*returns: list(text)*/
	. = list()
	var/static/list/names /*: list(text = text) */ = list("[MICROWAVE]" = "microwave", "[FRYER]" = "deep fryer", "[OVEN]" = "oven", "[GRILL]" = "grill", "[CANDYMAKER]" = "candy machine", "[CEREALMAKER]" = "cereal maker")
	for(var/flag in names)
		if(flags & text2num(flag))
			. += names[flag]

/// One term of a rule as text: "2 egg", "5u Salt".
/proc/wiki_xterm_text(currency /*: text */, key /*: text */, amount as num) as text
	if(key == STACK_SELF)
		return "[amount] of the stack"
	if(ispath(key, /datum/material))
		var/datum/material/M /*: path /datum/material */ = key
		return "[amount] [initial(M.display_name) || initial(M.name)] sheet\s"
	if(ispath(key, /datum/gas))
		var/datum/gas/G /*: path /datum/gas */ = key
		return "[amount] mol [initial(G.name)]"
	if(ispath(key, /atom))
		var/atom/A /*: path /atom */ = key
		return "[amount] [initial(A.name)]"
	if(currency == XCUR_REAGENT && istext(key))
		return "[amount]u [reagent_display_name(key)]"
	return "[amount] [key]"

/// A rule's inputs as text, from its takes rows (or, for a crafting recipe, its requirement groups: any one of a group).
/proc/wiki_xform_inputs(datum/xform/X) as /list /*returns: list(null|text)*/
	. = list()
	if(length(X.reqs))
		for(var/list/group in X.reqs)
			var/list/options /*: list(null|text) */ = list()
			for(var/key in group)
				options += wiki_xterm_text(null, key, group[key])
			if(length(options))
				. += english_list(options, and_text = " or ")
		return
	for(var/list/row in X.takes)
		if(length(row) >= 3)
			. += wiki_xterm_text(row[1], row[2], row[3])

/// How a rule makes its product, as one line, or null for a rule with nothing to say.
/proc/wiki_xform_text(datum/xform/X) as text
	var/text = wiki_xform_text_base(X)
	var/made = length(X.makes) && length(X.makes[1]) >= 3 ? X.makes[1][3] : 1
	if(text && isnum(made) && made > 1)
		text = "[copytext(text, 1, -1)] (makes [made])."
	return text

/proc/wiki_xform_text_base(datum/xform/X) as text
	var/list/inputs /*: list(null|text) */ = wiki_xform_inputs(X)
	var/from = length(inputs) ? english_list(inputs) : null
	switch(X.regime)
		if(REGIME_COOKING)
			var/list/appliances /*: list(text) */ = wiki_cook_appliances(X.cooks_in)
			var/list/parts /*: list(null|text) */ = inputs.Copy()
			for(var/tag in X.fruit_takes)
				parts += "[X.fruit_takes[tag]] [tag]"
			return "Cooked in [length(appliances) ? "a [english_list(appliances, and_text = " or ")]" : "the kitchen"][length(parts) ? " from [english_list(parts)]" : ""][X.cook_time ? ", [X.cook_time / 10] seconds" : ""]."
		if(REGIME_CRAFTING)
			var/list/tools /*: list(text) */ = list()
			for(var/behaviour in X.tool_behaviors)
				tools += "[behaviour]"
			for(var/tool in X.tool_paths)
				var/obj/T /*: path /obj */ = tool
				tools += "[initial(T.name)]"
			return "Crafted in the crafting window[from ? " from [from]" : ""][length(tools) ? ", with [english_list(tools)]" : ""][X.build_time ? ", [X.build_time / 10] seconds" : ""]."
		if(REGIME_CHOSEN)
			return "Built from a stack (use the stack in hand)[X.title ? ": [X.title]" : ""][from ? ", costing [from]" : ""]."
		if(REGIME_SMELTING)
			return "Smelted[from ? " from [from]" : ""]."
		if(REGIME_GRINDING)
			return "Ground[from ? " from [from]" : ""]."
		if(REGIME_INSTANT)
			return from ? "Forms when [from] are mixed in a container." : null
	return from ? "Made from [from]." : null

/// An exosuit's construction, read from its blueprint (code/content/mecha/mecha_construction_paths.dm): the parts, then each step in order.
/proc/wiki_mecha_build_blocks(mecha_type /*: path */) as /list /*returns: list(list(text = json))*/
	for(var/blueprint_type /*: path /datum/mecha_blueprint */ in subtypesof(/datum/mecha_blueprint))
		var/datum/mecha_blueprint/B = mecha_blueprint_of(blueprint_type)
		if(B?.result != mecha_type)
			continue
		var/list/parts /*: list(null|text) */ = list()
		for(var/part in B.mecha_parts)
			var/obj/P /*: path /obj */ = part
			var/part_id = wiki_cat_id(part)
			parts += wiki_title(part_id) ? wiki_ref(part_id, initial(P.name)) : "[initial(P.name)]"
		var/list/steps /*: list(text) */ = list("Attach [english_list(parts)] to the chassis frame, in any order.")
		for(var/i in length(B.ladder) to 1 step -1)
			var/list/row = B.ladder[i]
			var/key = row["key"]
			var/what
			if(ispath(key, /obj/item/stack))
				var/obj/item/stack/S /*: path /obj/item/stack */ = key
				what = "[row["refund_amt"] || 1] [initial(S.name)]"
			else if(ispath(key, /atom))
				var/atom/A /*: path /atom */ = key
				what = "[initial(A.name)]"
			else
				what = "[key]"
			var/text = replacetext(replacetext(row["fwd_self"], "{HOLDER}", "the chassis"), "You ", "")
			steps += "[capitalize(what)]: [text]"
		return list(wiki_h("How it is built"), wiki_ol(steps))
	return list()

/// The plain type of a listed path: a var-edited literal (/obj/x{anchored = FALSE}) is its base type.
/proc/wiki_base_path(path /*: path */) /*returns: path*/
	var/text = "[path]"
	var/brace = findtext(text, "{")
	// A var-edited literal is not a plain path: initial() reads nothing from it. Its text names the base type (with or without the braces).
	return text2type(brace ? copytext(text, 1, brace) : text) || path

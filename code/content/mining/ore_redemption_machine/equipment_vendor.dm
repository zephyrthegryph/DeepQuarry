// Use this define to register something as a purchasable!
// * n — The proper name of the purchasable
// * o — The object type path of the purchasable to spawn
// * p — The price of the purchasable in mining points
/**********************Mining Equipment Locker**************************/

/obj/machinery/mineral/equipment_vendor
	name = "mining equipment vendor"
	desc = "An equipment vendor for miners, points collected at an ore redemption machine can be spent here."
	icon = 'icons/obj/vending.dmi'
	icon_state = "minevend"
	density = TRUE
	anchored = TRUE
	var/icon_deny = "minevend-deny" as text
	var/icon_vend = "minevend-vend" as text
	var/obj/item/card/id/inserted_id
	var/list/prize_list /* per_type(): one table per vendor type, built by build_prize_list() */ //: list(text = list(text = /datum/data/mining_equipment))
	/// Entries an admin added to this one vendor (new_prize()): name -> /datum/data/mining_equipment, shown under "Extra".
	var/list/extra_prizes //: list(/datum/data/mining_equipment)



/datum/data/mining_equipment
	var/equipment_name = "generic" as text
	var/equipment_path = null //: path|null
	var/cost = 0 as num

/datum/data/mining_equipment/New(name as text, path /*: path|null */, cost as num)
	src.equipment_name = name
	src.equipment_path = path
	src.cost = cost

/obj/machinery/mineral/equipment_vendor/proc/build_prize_list() as /list /*returns: list(text = list(text = /datum/data/mining_equipment))*/
	// Plain nested data: category -> entry name -> /datum/data/mining_equipment (a name/path/cost record), one table per vendor type.
	. = list()
	.["Gear"] = list(
		EQUIPMENT("Brown Webbing",								/obj/item/clothing/accessory/storage/brown_vest,			500),
		EQUIPMENT("Defense Equipment - Plasteel Machete",		/obj/item/material/knife/machete,							500),
		EQUIPMENT("Defense Equipment - Razor Drone Deployer",	/obj/item/grenade/spawnergrenade/manhacks/station/locked,	1000),
		EQUIPMENT("Defense Equipment - Sentry Drone Deployer",	/obj/item/grenade/spawnergrenade/ward,						1500),
		EQUIPMENT("Defense Equipment - Smoke Bomb",				/obj/item/grenade/smokebomb,								100),
		EQUIPMENT("Defense Equipment - Phase Pistol",			/obj/item/gun/energy/locked/phasegun/pistol,				1500),
		EQUIPMENT("Hybrid Equipment - Proto-Kinetic Crusher",	/obj/item/kinetic_crusher,									1000),
		EQUIPMENT("Hybrid Equipment - Proto-Kinetic Dagger",	/obj/item/kinetic_crusher/machete/dagger,					500),
		EQUIPMENT("Hybrid Equipment - Proto-Kinetic Machete",	/obj/item/kinetic_crusher/machete,							1000),
		EQUIPMENT("Hybrid Equipment - Proto-Kinetic Gauntlets",	/obj/item/kinetic_crusher/machete/gauntlets,				1000), //eh this is two-handed so whatever, same price for slight dmg increase!
		EQUIPMENT("Hybrid Equipment - Proto-Kinetic Glaive",	/obj/item/kinetic_crusher/glaive,							10000), //strong spear. Pay up.
		EQUIPMENT("Machete Holster",							/obj/item/clothing/accessory/holster/machete,				350),
		EQUIPMENT("Defense Equipment - PSG-B (Melee)",			/obj/item/personal_shield_generator/belt/melee/loaded, 		5000),
		EQUIPMENT("Defense Equipment - PSG-M (General)",		/obj/item/personal_shield_generator/belt/mining/loaded,		1000),
		EQUIPMENT("PSG-M Upgrade Disk",							/obj/item/borg/upgrade/shield_upgrade,						50),
		EQUIPMENT("Durasteel Fishing Rod",						/obj/item/material/fishing_rod/modern/strong,				5000),
		EQUIPMENT("Titanium Fishing Rod",						/obj/item/material/fishing_rod/modern,						1000),
		EQUIPMENT("Fishing Net",								/obj/item/material/fishing_net,								500),
		EQUIPMENT("Fulton Beacon",								/obj/item/fulton_core,										500),
		EQUIPMENT("Geiger Counter",								/obj/item/geiger,											750),
		EQUIPMENT("GPS Device",									/obj/item/gps/mining,										100),
		EQUIPMENT("Jump Boots",									/obj/item/clothing/shoes/bhop,								2500),
		EQUIPMENT("Mini-Translocator",							/obj/item/perfect_tele/one_beacon,							1200),
		EQUIPMENT("Survival Equipment - Insulated Poncho",		/obj/random/thermalponcho,									750),
		EQUIPMENT("Mining Satchel of Holding",					/obj/item/ore_bag/holding,							1500),
		EQUIPMENT("Industrial Equipment - Sheet-Snatcher",		/obj/item/storage/bag/sheetsnatcher,						500),
		EQUIPMENT("Sheet Snatcher of Holding",					/obj/item/storage/bag/sheetsnatcher/holding,				1000),
		EQUIPMENT("Advanced Ore Scanner",						/obj/item/mining_scanner/advanced,							500),
		EQUIPMENT("Exotic Sample Container",					/obj/item/storage/sample_container,							100),
	)
	.["Consumables"] = list(
		EQUIPMENT("1 Marker Beacon",		/obj/item/stack/marker_beacon,													1),
		EQUIPMENT("10 Marker Beacons",		/obj/item/stack/marker_beacon/ten,												10),
		EQUIPMENT("30 Marker Beacons",		/obj/item/stack/marker_beacon/thirty,											30),
		EQUIPMENT("Fulton Pack",			/obj/item/extraction_pack,														1200),
		EQUIPMENT("Injector (L) - Glucose",	/obj/item/reagent_containers/hypospray/autoinjector/biginjector/glucose,		500),
		EQUIPMENT("Injector (L) - Panacea",	/obj/item/reagent_containers/hypospray/autoinjector/biginjector/purity,			500),
		EQUIPMENT("Injector (L) - Trauma",	/obj/item/reagent_containers/hypospray/autoinjector/biginjector/brute,			500),
		EQUIPMENT("Nanopaste Tube",			/obj/item/stack/nanopaste,														1000),
		EQUIPMENT("Point Transfer Card",	/obj/item/card/mining_point_card,												500),
		EQUIPMENT("Burn Medipen",			/obj/item/reagent_containers/hypospray/autoinjector/burn,						250),
		EQUIPMENT("Detox Medipen",			/obj/item/reagent_containers/hypospray/autoinjector/detox,						250),
		EQUIPMENT("Oxy Medipen",			/obj/item/reagent_containers/hypospray/autoinjector/oxy,						250),
		EQUIPMENT("Trauma Medipen",			/obj/item/reagent_containers/hypospray/autoinjector/trauma,						250),
	)
	.["Kinetic Accelerator"] = list(
		EQUIPMENT("Kinetic Accelerator",		/obj/item/gun/energy/kinetic_accelerator,									900),
		EQUIPMENT("KA AoE Damage",				/obj/item/borg/upgrade/modkit/aoe/mobs,										2000),
		EQUIPMENT("KA Damage Increase",			/obj/item/borg/upgrade/modkit/damage,										1000),
		EQUIPMENT("KA Cooldown Decrease",		/obj/item/borg/upgrade/modkit/cooldown,										1200),
		EQUIPMENT("KA Range Increase",			/obj/item/borg/upgrade/modkit/range,										1000),
		EQUIPMENT("KA Temperature Modulator",	/obj/item/borg/upgrade/modkit/heater,										1000),
		EQUIPMENT("KA Off-Station Modulator",	/obj/item/borg/upgrade/modkit/offsite, 										1750),
		EQUIPMENT("KA Holster",					/obj/item/clothing/accessory/holster/waist/kinetic_accelerator,				350),
		EQUIPMENT("KA Super Chassis",			/obj/item/borg/upgrade/modkit/chassis_mod,									250),
		EQUIPMENT("KA Hyper Chassis",			/obj/item/borg/upgrade/modkit/chassis_mod/orange,							300),
		EQUIPMENT("KA Adjustable Tracer Rounds",/obj/item/borg/upgrade/modkit/tracer/adjustable,							175),
		EQUIPMENT("KA White Tracer Rounds",		/obj/item/borg/upgrade/modkit/tracer,										125),
		EQUIPMENT("Premium Kinetic Accelerator",/obj/item/gun/energy/kinetic_accelerator/premiumka,							12000),
	)
	.["Digging Tools"] = list(
		EQUIPMENT("Resonator",									/obj/item/resonator,										900),
		EQUIPMENT("Silver Pickaxe",								/obj/item/pickaxe/silver,									1200),
		EQUIPMENT("Diamond Pickaxe",							/obj/item/pickaxe/diamond,									2000),
		EQUIPMENT("Super Resonator",							/obj/item/resonator/upgraded,								2500),
		EQUIPMENT("Archeology Equipment - Chisels",				/obj/item/storage/excavation,								500),
		EQUIPMENT("Archeology Equipment - Scanner",				/obj/item/depth_scanner,									1000), // They can get a basic scanner for archeology, but not the anomaly scanner. Keeps job stealing at a minimum while also allowing miners to excavate any cool rocks they come across.
		EQUIPMENT("Fine Excavation Kit - Measuring Tape",		/obj/item/measuring_tape,									125),
		EQUIPMENT("Explosive Excavation Kit - Plastic Charge",	/obj/item/plastique/seismic/locked,							1500),
		EQUIPMENT("Industrial Equipment - Phoron Bore",			/obj/item/gun/magnetic/matfed/phoronbore/loaded,			3000),
		EQUIPMENT("Industrial Equipment - Inducer",				/obj/item/inducer,											3500),
	)
	.["Hardsuit"] = list(
		EQUIPMENT("Hardsuit - Cheap Control Module",		/obj/item/rig/industrial/vendor,								2000),
		EQUIPMENT("Hardsuit - Premium Control Module",		/obj/item/rig/industrial,										5000),
		EQUIPMENT("Hardsuit - Drill",						/obj/item/rig_module/device/drill,								2500),
		EQUIPMENT("Hardsuit - Intelligence Storage",		/obj/item/rig_module/ai_container,								2500),
		EQUIPMENT("Hardsuit - Maneuvering Jets",			/obj/item/rig_module/maneuvering_jets,							1250),
		EQUIPMENT("Hardsuit - Material Scanner",			/obj/item/rig_module/vision/material,							1000),
		EQUIPMENT("Hardsuit - Advanced Optics",				/obj/item/rig_module/vision/mining,								2000),
		EQUIPMENT("Hardsuit - Ore Scanner",					/obj/item/rig_module/device/orescanner,							1000),
		EQUIPMENT("Hardsuit - Plasma Cutter",				/obj/item/rig_module/device/plasmacutter,						800),
		EQUIPMENT("Hardsuit - Anomaly Scanner",				/obj/item/rig_module/device/anomaly_scanner,					2500),
		EQUIPMENT("Hardsuit - Anomaly Drill",				/obj/item/rig_module/device/arch_drill,							2500),
		EQUIPMENT("Hardsuit - Radiation Shield",			/obj/item/rig_module/rad_shield,								2000),
		EQUIPMENT("Hardsuit - Smoke Bomb Deployer",			/obj/item/rig_module/grenade_launcher/smoke,					2000),
		EQUIPMENT("Hardsuit - Proto-Kinetic Gauntlets",		/obj/item/rig_module/gauntlets,									2000),
	)
	.["Shelter Capsules"] = list(
		EQUIPMENT("Shelter Capsule - Shelter (5x5)",				/obj/item/survivalcapsule,									500),
		EQUIPMENT("Shelter Capsule - Pocket Dorm (5x5)",			/obj/item/survivalcapsule/pocketdorm,						500),
		EQUIPMENT("Shelter Capsule - Kitchen (7x7)",				/obj/item/survivalcapsule/kitchen,							3100),
		EQUIPMENT("Shelter Capsule - Luxury Shelter (7x7)",			/obj/item/survivalcapsule/luxury,							3100),
		EQUIPMENT("Shelter Capsule - Alt. Luxury Shelter (7x7)",	/obj/item/survivalcapsule/luxuryalt,						3100),
		EQUIPMENT("Shelter Capsule - Redspace (7x7)",				/obj/item/survivalcapsule/randomized,						5000),
		EQUIPMENT("Shelter Capsule - Sauna (7x7)",					/obj/item/survivalcapsule/sauna,							3100),
		EQUIPMENT("Shelter Capsule - Rec Room + Cards Table (9x9)",	/obj/item/survivalcapsule/recroom,							5000),
		EQUIPMENT("Shelter Capsule - Luxury Rec Room (11x11)",		/obj/item/survivalcapsule/luxuryrecroom,					10000),
		EQUIPMENT("Shelter Capsule - Bar (11x11)",					/obj/item/survivalcapsule/luxurybar,						10000),
		EQUIPMENT("Shelter Capsule - Deluxe Cabin (11x11)",			/obj/item/survivalcapsule/luxurycabin,						10000),
		EQUIPMENT("Shelter Capsule - Cafe (11x11)",					/obj/item/survivalcapsule/cafe,								10000),
	)
	.["Miscellaneous"] = list(
		EQUIPMENT(REAGENT_ABSINTHE,				/obj/item/reagent_containers/food/drinks/bottle/absinthe,					125),
		EQUIPMENT("Cigar",						/obj/item/clothing/mask/smokable/cigarette/cigar/havana,					150),
		EQUIPMENT("Digital Tablet - Standard",	/obj/item/modular_computer/tablet/preset/custom_loadout/standard,			500),
		EQUIPMENT("Digital Tablet - Advanced",	/obj/item/modular_computer/tablet/preset/custom_loadout/advanced,			1000),
		EQUIPMENT("Laser Pointer",				/obj/item/laser_pointer,													900),
		EQUIPMENT("Plush Toy",					/obj/random/plushie,														300),
		EQUIPMENT("Soap",						/obj/item/soap/nanotrasen,													200),
		EQUIPMENT("Thalers - 100",				/obj/item/spacecash/c100,													1000),
		EQUIPMENT("Thalers - 1000",				/obj/item/spacecash/c1000,													10000),
		EQUIPMENT("Umbrella",					/obj/item/melee/umbrella/random,											200),
		EQUIPMENT(REAGENT_WHISKEY,				/obj/item/reagent_containers/food/drinks/bottle/whiskey,					125),
	)
	.["Extra"] = list() // Used in child vendors

/obj/machinery/mineral/equipment_vendor/power_change()
	. = ..()
	if(inserted_id && !powered())
		visible_message(span_notice("The ID slot indicator light flickers on \the [src] as it spits out a card before powering down."))
		inserted_id.forceMove(get_turf(src))
		rel_take(src, nameof(inserted_id))

/obj/machinery/mineral/equipment_vendor/draw(datum/look/look)
	..()
	if(panel_open)
		look.overlay("[initial(icon_state)]-panel")

	if(broken_now())
		look.state("[initial(icon_state)]-broken")
	else if(powered())
		look.state(initial(icon_state))
	else
		look.state("[initial(icon_state)]-off")

/// /obj/machinery/mineral/equipment_vendor's window data.
/obj/machinery/mineral/equipment_vendor/ui_data(datum/act/eval/A)
	var/list/data = list()

	// ID
	if(inserted_id)
		data["has_id"] = TRUE
		data["id"] = list()
		data["id"]["name"] = inserted_id.registered_name
		data["id"]["points"] = get_points(inserted_id)
	else
		data["has_id"] = FALSE
		data["id"] = null

	return data

/obj/machinery/mineral/equipment_vendor/proc/get_points(obj/item/card/id/target) as num
	if(!istype(target))
		return 0
	var/datum/money_account/account = get_account(target.associated_account_number)
	return account?.money || 0

/obj/machinery/mineral/equipment_vendor/proc/remove_points(obj/item/card/id/target, amt as num) as num
	var/datum/money_account/account = get_account(target.associated_account_number)
	return account?.debit(amt, name, "Equipment purchase", name)

/obj/machinery/mineral/equipment_vendor/ui_static_data(datum/act/eval/A)
	var/list/static_data[0]

	// Available items - in static data because we don't wanna compute this list every time! It hardly changes.
	static_data["items"] = list()
	var/list/categories = prize_list.Copy()
	if(LAZYLEN(extra_prizes))
		categories |= "Extra"
	for(var/cat in categories)
		var/list/cat_items = list()
		var/list/prizes = prizes_in(cat)
		for(var/prize_name in prizes)
			var/datum/data/mining_equipment/prize = prizes[prize_name]
			cat_items[prize_name] = list("name" = prize_name, "price" = prize.cost)
		static_data["items"][cat] = cat_items

	return static_data

CAPABILITIES(/obj/machinery/mineral/equipment_vendor)
	cell_grid(w = 1, h = 1, holds = nameof(inserted_id))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/mining_equipment_vendor), maintenance_flags = MACHINE_MAINT_STANDARD))
	per_type(nameof(prize_list), PROC_REF(build_prize_list))
	owns_many(nameof(extra_prizes))
	interface("MiningVendor")
	ui_shape(has_id = bool(), id = nullable(row(name = schema_text(), points = num())), items = map_of(schema_text(), map_of(schema_text(), row(name = schema_text(), price = num()))))
	without("ui_open")
	op("logoff", ui_act("logoff"), then(PROC_REF(ui_act_logoff)))
	op("purchase", ui_act("purchase", arg("cat", schema_text(4096)), arg("name", schema_text(4096))), then(PROC_REF(ui_act_purchase)))
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(crowbar_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	op("part_replacement", item(/obj/item/storage/part_replacer), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), then(TYPE_PROC_REF(/obj/machinery, op_part_replacement)))
	op("voucher", item(/obj/item/mining_voucher), priority(OP_PRIORITY_DEFAULT - 1), label("Redeem voucher"),
		needs(req(PROC_REF(voucher_powered), silent = TRUE)),
		starts(PROC_REF(voucher_inserted)),
		asks(/datum/prompt/choice, fields = list("question" = "Pick your equipment.", "title" = "Mining Voucher Redemption", "choices" = list("Kinetic Accelerator + KA Addon", "Resonator + Advanced Ore Scanner", "Survival Pistol & Machete + Survival Addon","1000 Points"), "timeout" = 0), step = "k346"),
		asks(/datum/prompt/choice, fields = list("question" = "Pick your addon", "title" = "Mining Voucher Redemption", "choices" = list("Cooldown", "Range","Holster"), "timeout" = 0), step = "k362", when_proc = PROC_REF(voucher_wants_ka_addon)),
		asks(/datum/prompt/choice, fields = list("question" = "Pick your survival addon", "title" = "Mining Voucher Redemption", "choices" = list("Shelter Capsule", "Glucose", "Panacea", "Trauma", "Medipens"), "timeout" = 0), step = "k383", when_proc = PROC_REF(voucher_wants_survival_addon)),
		then(PROC_REF(redeem_voucher)))
	op("insert_id", item(/obj/item/card/id), priority(OP_PRIORITY_DEFAULT - 1), label("Insert ID"), then(PROC_REF(interaction_insert_id)))
	on_notice(/datum/notice/hit/explosion, then(PROC_REF(vendor_blast_sparks)))
	owns_one(nameof(inserted_id), on_destroy = ON_DESTROY_SPILL)

/obj/machinery/mineral/equipment_vendor/proc/ui_act_logoff(datum/act/op/A) as num
	var/mob/user = A.actor
	. = TRUE
	if(!inserted_id)
		return
	user.put_in_hands(inserted_id)
	rel_take(src, nameof(/obj/machinery/mineral/equipment_vendor::inserted_id))
	add_fingerprint()

/obj/machinery/mineral/equipment_vendor/proc/ui_act_purchase(datum/act/op/A, cat as text, name_arg as text) as num
	var/mob/user = A.actor
	. = TRUE
	if(!inserted_id)
		flick(icon_deny, src)
		return
	var/category = cat // meow
	var/name = name_arg
	var/list/prizes = prizes_in(category)
	if(!(name in prizes)) // Not trying something that's not in the list, are you?
		flick(icon_deny, src)
		return
	var/datum/data/mining_equipment/prize = prizes[name]
	if(prize.cost > get_points(inserted_id)) // shouldn't be able to access this since the button is greyed out, but..
		to_chat(user, span_danger("You have insufficient Thalers."), type = MESSAGE_TYPE_WARNING)
		flick(icon_deny, src)
		return

	if(!remove_points(inserted_id, prize.cost))
		to_chat(user, span_danger("The account transaction was declined."), type = MESSAGE_TYPE_WARNING)
		flick(icon_deny, src)
		return
	var/obj/item/I = new prize.equipment_path(loc)
	if(isitem(I))
		I.set_persist_storable(FALSE)
	flick(icon_vend, src)
	add_fingerprint()

/// A voucher is only taken by a powered machine (the old handler declined without a word).
/obj/machinery/mineral/equipment_vendor/proc/voucher_powered(datum/act/op/A) /*returns: path*/
	return powered() ? null : MSG(req_silent)

/// The voucher goes into the machine (said before the questions).
/obj/machinery/mineral/equipment_vendor/proc/voucher_inserted(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You insert your voucher into the machine!"))

/obj/machinery/mineral/equipment_vendor/proc/voucher_wants_ka_addon(datum/act/op/A) as num
	return A.step_value("k346") == "Kinetic Accelerator + KA Addon"

/obj/machinery/mineral/equipment_vendor/proc/voucher_wants_survival_addon(datum/act/op/A) as num
	return A.step_value("k346") == "Survival Pistol & Machete + Survival Addon"

/obj/machinery/mineral/equipment_vendor/proc/interaction_insert_id(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(!powered())
		return TRUE
	else if(!inserted_id && move_into(src, nameof(src.inserted_id), I, user))
		tgui_interact(user)
	return TRUE

/obj/machinery/mineral/equipment_vendor/proc/screwdriver_used(datum/act/op/A) as num
	return OP_DECLINE

/obj/machinery/mineral/equipment_vendor/proc/crowbar_used(datum/act/op/A) as num
	return OP_DECLINE

/obj/machinery/mineral/equipment_vendor/dismantle()
	if(inserted_id)
		inserted_id.forceMove(loc) //Prevents deconstructing the ORM from deleting whatever ID was inside it.
		rel_take(src, nameof(inserted_id))
	. = ..()

/**
 * Called when the questions of the voucher op are answered
 *
 * Arguments:
 * * A - the op: the voucher is held, the redeemer is the actor
 */
/obj/machinery/mineral/equipment_vendor/proc/redeem_voucher(datum/act/op/A) as null
	var/obj/item/mining_voucher/voucher = A.held
	var/mob/redeemer = A.actor
	var/selection = A.step_value("k346")
	var/drop_location = drop_location()
	if(QDELETED(voucher))
		return
	if(!Adjacent(redeemer))
		to_chat(redeemer, span_warning("You must stay near the machine to use it."))
		return
	if(QDELETED(voucher))
		to_chat(redeemer, span_warning("The voucher has already been redeemed."))
		return
	switch(selection)

		if("Kinetic Accelerator + KA Addon") //1250-2100 points worth
			var/addon_selection = A.step_value("k362") //Just the basics. Nothing too crazy.
			if(QDELETED(voucher))
				return
			if(!consume(voucher, redeemer))
				return
			new /obj/item/gun/energy/kinetic_accelerator(drop_location)
			switch(addon_selection)
				if("Cooldown")
					new /obj/item/borg/upgrade/modkit/cooldown(drop_location)
				if("Range")
					new /obj/item/borg/upgrade/modkit/range(drop_location)
				if("Holster")
					new /obj/item/clothing/accessory/holster/waist/kinetic_accelerator(drop_location)

		if("Resonator + Advanced Ore Scanner") //1400 points worth
			if(!consume(voucher, redeemer))
				return
			new /obj/item/resonator(drop_location)
			new /obj/item/mining_scanner/advanced(drop_location)

		if("Survival Pistol & Machete + Survival Addon") // ~3000-3500 points worth.
			var/addon_selection = A.step_value("k383") //Just the basics. Nothing too crazy.
			if(QDELETED(voucher))
				return
			if(!consume(voucher, redeemer))
				return
			new /obj/item/gun/energy/locked/phasegun/pistol(drop_location) //1500
			new /obj/item/material/knife/machete(drop_location) //1000
			switch(addon_selection)
				if("Shelter Capsule")
					new /obj/item/survivalcapsule(drop_location) //500
				if("Glucose")
					new /obj/item/reagent_containers/hypospray/autoinjector/biginjector/glucose(drop_location) //500
				if("Panacea")
					new /obj/item/reagent_containers/hypospray/autoinjector/biginjector/purity(drop_location) //500
				if("Trauma")
					new /obj/item/reagent_containers/hypospray/autoinjector/biginjector/brute(drop_location) //500
				if("Medipens")
					var/obj/item/storage/box/medbox = new /obj/item/storage/box(drop_location) //1000
					new /obj/item/reagent_containers/hypospray/autoinjector/burn(medbox)
					new /obj/item/reagent_containers/hypospray/autoinjector/detox(medbox)
					new /obj/item/reagent_containers/hypospray/autoinjector/oxy(medbox)
					new /obj/item/reagent_containers/hypospray/autoinjector/trauma(medbox)
		if("1000 Points") //1000 points
			if(!consume(voucher, redeemer))
				return
			var/obj/item/card/mining_point_card/new_card = new(drop_location)
			new_card.mine_points = 1000

/obj/machinery/mineral/equipment_vendor/proc/new_prize(name as text, path /*: path */, cost as num) as null // Generic proc for adding new entries. Good for abusing for FUN and PROFIT.
	if(!cost)
		cost = 100
	if(!path)
		path = /obj/item/stack/marker_beacon
	if(!name)
		name = "Generic Entry"
	// prize_list is the type's shared per_type() table: this vendor's own entries go in extra_prizes, shown under "Extra".
	rel_add(src, nameof(extra_prizes), new /datum/data/mining_equipment(name, path, cost), key = name) // a name already listed is replaced

/// The prizes of `category` this vendor offers: its type's table, and its own extra entries under "Extra".
/obj/machinery/mineral/equipment_vendor/proc/prizes_in(category as text) as /list /*returns: list(text = /datum/data/mining_equipment)*/
	var/list/listed /*: list(text = /datum/data/mining_equipment) */ = prize_list[category]
	if(category == "Extra" && LAZYLEN(extra_prizes))
		return (listed || list()) + extra_prizes
	return listed


/// A blast throws sparks off the vendor.
/obj/machinery/mineral/equipment_vendor/proc/vendor_blast_sparks(datum/act/A) as null
	fx_sparks(src, 5)


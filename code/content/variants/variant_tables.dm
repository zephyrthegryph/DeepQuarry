// Variant tables readable by type, for the property registry
// (code/datums/properties/). Each consolidated family (README.md) maps its
// parent type to the name of its GLOB table. Only tables keyed by var name
// belong here; the positional crayon and marker tables do not.
// A family added without an entry here still works in game, but the
// registry cannot see its per-variant overrides.
GLOBAL_LIST_INIT(variant_tables, list( //: list(path = text)
	/obj/item/clothing/accessory/altevian_badge/aquila = "variants_accessory_altevian_badge_aquila",
	/obj/item/clothing/accessory/gaiter = "variants_accessory_gaiter",
	/obj/item/clothing/accessory/poncho/roles/cloak/boat = "variants_accessory_poncho_roles_cloak_boat",
	/obj/item/clothing/accessory/poncho/roles/cloak/crop_jacket = "variants_accessory_poncho_roles_cloak_crop_jacket",
	/obj/item/clothing/accessory/poncho/roles/cloak/mantle = "variants_accessory_poncho_roles_cloak_mantle",
	/obj/item/clothing/accessory/poncho/roles/cloak/shroud = "variants_accessory_poncho_roles_cloak_shroud",
	/obj/item/clothing/accessory/poncho/roles/ranger = "variants_accessory_poncho_roles_ranger",
	/obj/item/clothing/accessory/replika = "variants_accessory_replika",
	/obj/item/clothing/accessory/solgov/rank/ec/officer = "variants_accessory_solgov_rank_ec_officer",
	/obj/item/clothing/accessory/solgov/rank/fleet/enlisted = "variants_accessory_solgov_rank_fleet_enlisted",
	/obj/item/clothing/accessory/solgov/rank/fleet/flag = "variants_accessory_solgov_rank_fleet_flag",
	/obj/item/clothing/accessory/solgov/rank/fleet/officer = "variants_accessory_solgov_rank_fleet_officer",
	/obj/item/clothing/accessory/solgov/rank/marine/enlisted = "variants_accessory_solgov_rank_marine_enlisted",
	/obj/item/clothing/accessory/solgov/rank/marine/flag = "variants_accessory_solgov_rank_marine_flag",
	/obj/item/clothing/accessory/solgov/rank/marine/officer = "variants_accessory_solgov_rank_marine_officer",
	/obj/item/clothing/head/beret/solgov = "variants_head_beret_solgov",
	/obj/item/clothing/head/tesh_hood/standard = "variants_head_tesh_hood_standard",
	/obj/item/clothing/suit/captunic/capjacket/altevian_admiral = "variants_suit_captunic_capjacket_altevian_admiral",
	/obj/item/clothing/suit/storage/hooded/hoodie = "variants_suit_storage_hooded_hoodie",
	/obj/item/clothing/suit/storage/snowsuit = "variants_suit_storage_snowsuit",
	/obj/item/clothing/suit/storage/teshari/beltcloak/standard = "variants_suit_storage_teshari_beltcloak_standard",
	/obj/item/clothing/under/cohesion = "variants_under_cohesion",
	/obj/item/clothing/under/explorer/utility = "variants_under_explorer_utility",
	/obj/item/clothing/under/teshari/smock = "variants_under_teshari_smock",
	/obj/item/clothing/under/teshari/smock/dress = "variants_under_teshari_smock_dress",
	/obj/item/clothing/under/teshari/undercoat/standard/worksuit = "variants_under_teshari_undercoat_standard_worksuit",
	/obj/item/clothing/under/turtlebaggy = "variants_under_turtlebaggy",
	/obj/structure/sign/department = "variants_sign_department",
	/obj/structure/sign/directions = "variants_sign_directions",
	/obj/structure/sign/warning = "variants_sign_warning",
	/obj/structure/sign/levels = "variants_sign_levels",
	/obj/item/trash = "variants_trash",
	/obj/fruitspawner = "variants_fruitspawner",
	/obj/item/seeds = "variants_seeds",
	/obj/item/reagent_containers/chem_disp_cartridge = "variants_chem_cartridges",
	/obj/item/reagent_containers/spray = "variants_spray",
	/obj/item/toy/figure = "variants_toy_figures",
	/obj/item/clothing/under/rank = "variants_under_rank",
	/obj/fiftyspawner = "variants_fiftyspawner",
	/obj/item/circuitboard = "variants_circuitboards",
	/obj/item/clothing/under = "variants_under",
	/obj/item/clothing/suit/storage/toggle/labcoat = "variants_labcoat",
	/obj/item/clothing/under/dress = "variants_under_dress",
	/obj/item/clothing/shoes = "variants_shoes",
	/obj/item/clothing/suit/storage/teshari/cloak/standard = "variants_teshari_cloak_standard",
	/obj/item/clothing/under/teshari/undercoat/standard = "teshari_undercoat_variants",
	/obj/item/clothing/under/teshari/undercoat/jobs = "variants_teshari_undercoat_jobs",
	/obj/item/clothing/suit/storage/toggle/hoodie = "variants_hoodie",
	/obj/item/clothing/accessory/scarf = "variants_scarf",
	/obj/item/clothing/accessory/sweater = "variants_sweater",
	/obj/item/clothing/accessory/tie = "variants_tie",
	/obj/item/clothing/under/corp = "variants_under_corp",
	/obj/item/clothing/under/color/fjumpsuit = "variants_under_color_fjumpsuit",
	/obj/item/clothing/accessory/poncho/roles/cloak = "variants_poncho_cloak",
	/obj/item/clothing/under/pants/baggy = "variants_pants_baggy",
	/obj/item/clothing/accessory/armor/tag = "variants_armor_tag",
	/obj/item/clothing/under/skirt/colorable = "variants_skirt_colorable",
	/obj/item/clothing/head = "variants_head",
))

/// The variant table for `path`, searching up the parents: variant key -> list(var name = value).
/proc/variant_table_for(path /*: /obj/item|path|text */) as /list /*returns: list(text = list(text = json|path|/datum))*/
	var/list/tables /*: list(path = text) */ = GLOB.variant_tables
	while(path)
		var/glob_name = tables[path]
		if(glob_name)
			return GLOB.get_var_by_name(glob_name)
		if(path == /datum)
			return null
		path = type_parent_of(path)
	return null

/// The var overrides of variant `key` on `path`, or null.
/proc/variant_vars(path /*: path|text */, key as text) as /list /*returns: list(text = json|path|/datum)*/
	if(isnull(key))
		return null
	var/list/table = variant_table_for(path)
	return table?[key]

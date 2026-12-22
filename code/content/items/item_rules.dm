// Per-type rules of an item: the item_rules() type trait (doc/rewrite/proposals/base_vars.md). Declared in CAPABILITIES
// (configure(item_rules(sprite_sheets_obj = ...))), read with item_rules_of(A).sprite_sheets_obj, written at run time with set_<old var>().
//
//   sprite_sheets_obj   its per-species object sprite sheets
//   actions_types   the action buttons it grants
//   footprint       list(w, h): the cells it takes in a cell grid (code/library/containers/cell_grid.dm), where its w_class says it wrong; null: by w_class

STATIC_ENTRY(item_rules)

/proc/item_rules(sprite_sheets_obj /*: list(text = /file)|text */ = null, actions_types /*: list(path)|text */ = null, storage_cost = null as num, climbing_delay = null, abstract = null as num, digestable = null, footprint /*: list(num) */ = null) as /datum/entry
	return entry_make(ENTRY_ITEM_RULES, null, list("sprite_sheets_obj" = sprite_sheets_obj, "actions_types" = actions_types, "storage_cost" = storage_cost, "climbing_delay" = climbing_delay, "abstract" = abstract, "digestable" = digestable, "footprint" = footprint))

/datum/type_trait/item_rules
	var/list/sprite_sheets_obj = null //: list(text = /icon|/file)
	var/list/actions_types = null //: list(path)
	var/storage_cost = null //: num|null
	var/climbing_delay = 1 as num
	var/abstract = FALSE as num
	/// FALSE: a belly never digests the item.
	var/digestable = TRUE as num
	/// list(w, h) cells in a cell grid, or null to take them from w_class (cell_footprint()).
	var/list/footprint = null //: list(num)

/datum/type_trait/item_rules/copy_values(datum/type_trait/item_rules/into)
	into.sprite_sheets_obj = sprite_sheets_obj
	into.actions_types = actions_types
	into.storage_cost = storage_cost
	into.climbing_delay = climbing_delay
	into.abstract = abstract
	into.digestable = digestable
	into.footprint = footprint

/datum/entry_engine/type_trait/item_rules
	kind = ENTRY_ITEM_RULES
	trait_type = /datum/type_trait/item_rules
	publish_key = ITEM_RULES_KEY
	base_type = /obj/item
	var_names = list("sprite_sheets_obj" = "sprite_sheets_obj", "actions_types" = "actions_types", "storage_cost" = "storage_cost", "climbing_delay" = "climbing_delay", "abstract" = "abstract", "digestable" = "digestable", "footprint" = "footprint")

/// The holder's item_rules values (its own once one was set at run time). Read only.
READS_AS(/proc/item_rules_of, ITEM_RULES_KEY)
/proc/item_rules_of(obj/item/holder) as /datum/type_trait/item_rules
	READS_FROM(holder)
	return type_trait_of(holder, ENTRY_ITEM_RULES)

/// What a type declares (no instance): the old initial().
/proc/item_rules_of_type(type) as /datum/type_trait/item_rules
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_ITEM_RULES)

/obj/item/proc/set_sprite_sheets_obj(value /*: list(text = /file) */) as num
	return set_trait(src, ENTRY_ITEM_RULES, "sprite_sheets_obj", value)

/obj/item/proc/set_actions_types(value /*: list(path) */) as num
	return set_trait(src, ENTRY_ITEM_RULES, "actions_types", value)

/obj/item/proc/set_storage_cost(value /*: num */) as num
	return set_trait(src, ENTRY_ITEM_RULES, "storage_cost", value)

/obj/item/proc/set_climbing_delay(value /*: num */) as num
	return set_trait(src, ENTRY_ITEM_RULES, "climbing_delay", value)

/obj/item/proc/set_abstract(value /*: num */) as num
	return set_trait(src, ENTRY_ITEM_RULES, "abstract", value)

/obj/item/proc/set_digestable(value) as num
	return set_trait(src, ENTRY_ITEM_RULES, "digestable", value)

/obj/item/proc/set_footprint(value /*: text */) as num
	return set_trait(src, ENTRY_ITEM_RULES, "footprint", value)

/// The cells it takes in a cell grid (code/library/containers/cell_grid.dm): its declared footprint, else its w_class's.
/obj/item/grid_footprint()
	var/list/declared /*: list(num) */ = item_rules_of(src).footprint
	if(length(declared) == 2)
		return declared
	return cell_footprint_of_size(w_class)

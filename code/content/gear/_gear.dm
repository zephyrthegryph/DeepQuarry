GLOBAL_LIST_EMPTY_TYPED(loadout_categories, /datum/loadout_category)
GLOBAL_LIST_EMPTY_TYPED(gear_datums, /datum/gear)

/// Made once at world setup for the loadout and shared: never deleted in a round (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/loadout_category)
/datum/loadout_category
	var/category = "" as text
	var/list/gear = list() /* ALLOW(instance_list): d: every loadout category holds its gear (singletons) */ //: list(text = /datum/gear)

/datum/loadout_category/New(cat as text)
	category = cat
	..()

/hook/startup/proc/populate_gear_list() as num

	//create a list of gear datums to sort
	for(var/datum/gear/G /*: path /datum/gear */ as anything in subtypesof(/datum/gear))
		if(initial(G.type_category) == G)
			continue
		var/use_name = initial(G.display_name)
		var/use_category = initial(G.sort_category)

		if(!use_name)
			log_world("## ERROR Loadout - Missing display name: [G]")
			continue

		// Skip subtypes that merely INHERIT their parent's display_name instead of declaring
		// their own — these are abstract intermediate types (e.g. /datum/gear/uniform/dept,
		// which only sets whitelisted/sort_category for its named children) or unnamed leaves.
		// GLOB.gear_datums is keyed by display_name, so instantiating an inheritor overwrites
		// the real item that declared that name. That made "blazer, blue" resolve to the
		// Teshari-only /datum/gear/uniform/dept/undercoat on the write path while the catalog
		// still showed the real /datum/gear/uniform — so adding it was silently rejected for
		// non-Teshari players. Properly-named leaves (parent has a different name) are kept.
		var/datum/gear/parent_gear /*: path /datum/gear */ = G.parent_type
		if(parent_gear && initial(parent_gear.display_name) == use_name)
			continue
		if(isnull(initial(G.cost)))
			log_world("## ERROR Loadout - Missing cost: [G]")
			continue
		if(!initial(G.path))
			log_world("## ERROR Loadout - Missing path definition: [G]")
			continue

		if(!GLOB.loadout_categories[use_category])
			GLOB.loadout_categories[use_category] = new /datum/loadout_category(use_category)
		var/datum/loadout_category/LC = GLOB.loadout_categories[use_category]
		GLOB.gear_datums[use_name] = new G
		LC.gear[use_name] = GLOB.gear_datums[use_name]

	return 1

// /datum/category_item/player_setup_item/loadout/loadout (the Bay loadout tab)
// deleted. /datum/preference_editor/loadout owns the new UI.

/// Made once at world setup for the loadout and shared: never deleted in a round (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/gear)
/datum/gear
	var/display_name as text|null       //Name/index. Must be unique.
	var/description        /* Description of this gear. If left blank will default to the description of the pathed item. */ //: text|null
	var/path /* Path to item. */ //: path|text|null
	var/variant as text|null // variant key for consolidated parent types
	var/cost = 1 as num           //Number of points used. Items in general cost 1 point, storage/armor/gloves/special use costs 2 points.
	var/slot as text|null               //Slot to equip to.
	var/list/allowed_roles /* Roles that can spawn with this item. */ //: list(text)
	var/show_roles = TRUE as num	//Show the role restrictions on this item?
	var/whitelisted as text|null        //Term to check the whitelist for..
	var/sort_category = "General" as text
	var/list/gear_tweaks /* List of datums which will alter the item after it has been spawned. */ //: list(/datum/gear_tweak)
	var/exploitable = 0 as num		//Does it go on the exploitable information list?
	var/type_category = null //: path|null
	var/list/ckeywhitelist /* restricted based on these ckeys? */ //: list(text)
	var/list/character_name /* restricted to these character names? */ //: list(text)
	/// Save migration: the index the removed colour tweak had in this entry's gear_tweaks, so a saved colour there becomes channel
	/// colours (clothing_channel_migrate_meta()). Set where that tweak used to be added; null for entries that never had one.
	var/legacy_colour_index as num|null

CAPABILITIES(/datum/gear)
	owns_many(nameof(gear_tweaks))

// Entity-level pickability rule. The single source of truth for "can this
// player legitimately have this gear in their loadout?" Read at write time
// (loadout editor) and at spawn time (preferences_setup / SSjob.equip_rank); both
// places previously had drift-prone copies of this check.
//
// Static — reads only gear-declared fields plus a few prefs the gear-system cares about
// (species for whitelist, tail style for taur-only items). Override on specific gear
// datums when the rule needs more (e.g. ckey gating for admin items).
/datum/gear/proc/is_pickable_by(datum/preferences/prefs) as num
	if(!prefs)
		return TRUE

	// Species whitelist (gear-declared)
	if(whitelisted)
		var/pref_species = prefs.read_preference(/datum/preference/choiced/species)
		var/datum/species/spec = pref_species ? GLOB.all_species[pref_species] : null
		var/base_species = spec?.base_species
		if(pref_species && whitelisted != pref_species && whitelisted != base_species)
			return FALSE

	// Ckey allowlist (legacy hand-curated gear)
	if(ckeywhitelist && length(ckeywhitelist))
		if(!prefs.client() || !(prefs.client().ckey in ckeywhitelist))
			return FALSE

	// Taur-half check for known taur-locked items. We can't put this on /datum/gear as
	// a declared field without restructuring every taur item, so it lives here as a
	// path-based static rule. Kept in lockstep with the loadout editor's previous helper.
	if(!_is_taur_gear_allowed(prefs))
		return FALSE

	return TRUE

/// Internal: returns FALSE only when `src` is a known taur-restricted item AND the
/// player's tail doesn't match. Returns TRUE for items with no taur restriction (the
/// common case). Mirrors the wolf/horse/drake gates the loadout panel was applying.
/datum/gear/proc/_is_taur_gear_allowed(datum/preferences/prefs) as num
	if(!path)
		return TRUE
	if(ispath(path, /obj/item/clothing/suit/armor/vest/wolftaur))
		var/tail = _resolve_player_tail(prefs)
		return istype(tail, /datum/sprite_accessory/tail/taur/wolf)
	if(ispath(path, /obj/item/clothing/suit/taur))
		var/tail = _resolve_player_tail(prefs)
		return istype(tail, /datum/sprite_accessory/tail/taur/wolf) || istype(tail, /datum/sprite_accessory/tail/taur/horse)
	if(ispath(path, /obj/item/clothing/suit/drake_cloak))
		var/tail = _resolve_player_tail(prefs)
		return istype(tail, /datum/sprite_accessory/tail/taur/drake)
	return TRUE

/datum/gear/proc/_resolve_player_tail(datum/preferences/prefs) as /datum/sprite_accessory/ears
	var/tail_style = prefs.read_preference(/datum/preference/text/human/tail_style)
	if(tail_style && GLOB.tail_styles_list)
		return GLOB.tail_styles_list[tail_style]
	return null

// Each catalog entry owns its gear_tweaks (rel_add of a fresh tweak): one kind for the whole list,
// instead of mixing the GLOB.gear_tweak_* singletons with per-entry variant tweaks.

/datum/gear/New()
	..()
	if(!description)
		var/obj/O /*: path /obj */ = path
		description = initial(O.desc)
	rel_clear(src, nameof(gear_tweaks))
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/custom_name)
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/custom_desc)
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/item_tf_spawn)
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/channels)
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/toggle_digestable)

/datum/gear_data
	var/path //: path|text|null
	var/location //: num|text|null

/datum/gear_data/New(path /*: path|text|null */, location as num|text)
	src.path = path
	src.location = location

/// Resolve the same item and row for slot sprites, mannequin dressing and round entry.
/datum/gear/proc/resolve_gear_data(location, metadata /*: json|path|/datum|null */) as /datum/gear_data
	var/datum/gear_data/gd = new(path, location)
	// propagate variant from gear to gear_data so tweaks can override it.
	gd.variant = variant
	// key metadata by 1-based gear_tweaks index instead of `"[gt]"` (the datum's
	// runtime text rep), so values persist across server restarts. The FluffStation loadout editor
	// also writes by index.
	if(length(gear_tweaks) && metadata)
		for(var/i in 1 to length(gear_tweaks))
			var/datum/gear_tweak/gt = LAZYACCESS(gear_tweaks, i)
			gt.tweak_gear_data(metadata["[i]"], gd)
	return gd

/// `prefs`: whose palette a channel colour linked to a slot follows; without it a linked channel stays as drawn.
/datum/gear/proc/spawn_item(location /*: /mob/living/carbon/human|/obj/item/storage */, metadata /*: json|path|/datum|null */, datum/preferences/prefs) as /atom
	metadata = clothing_channel_resolve_links(src, metadata, prefs)
	var/datum/gear_data/gd = resolve_gear_data(location, metadata)
	var/item = spawn_with_variant(gd.path, gd.location, gd.variant)
	if(!item)
		WARNING("loadout gear [type] ([display_name]) names [gd.path ? "[gd.path]" : "null"], which makes nothing; skipped")
		return null
	if(length(gear_tweaks) && metadata)
		for(var/i in 1 to length(gear_tweaks))
			var/datum/gear_tweak/gt = LAZYACCESS(gear_tweaks, i)
			gt.tweak_item(item, metadata["[i]"])
	var/mob/M = location
	if(istype(M) && exploitable) //Update exploitable info records for the mob without creating a duplicate object at their feet.
		M.amend_exploitable(item)
	return item

/// The index of this entry's channels tweak in gear_tweaks, or 0.
/datum/gear/proc/channels_tweak_index() as num
	for(var/i in 1 to length(gear_tweaks))
		if(istype(LAZYACCESS(gear_tweaks, i), /datum/gear_tweak/channels))
			return i
	return 0

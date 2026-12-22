/proc/meta_gas_list() as /list /*returns: list(path /datum/gas = tuple(num, text, num|null, list(list(/obj/effect/overlay/gas))|null, num, text, num, text|null)|tuple(num, text, num|null, list(list(/obj/effect/overlay/gas))|null, num, text, num, text|null, list(text = num)|null))*/
	. = subtypesof(/datum/gas)
	for(var/gas_path in .)
		var/list/gas_info = new(8)
		var/datum/gas/gas = gas_path

		gas_info[META_GAS_SPECIFIC_HEAT] = initial(gas.specific_heat)
		gas_info[META_GAS_NAME] = initial(gas.name)

		gas_info[META_GAS_MOLES_VISIBLE] = initial(gas.moles_visible)
		if(initial(gas.moles_visible) != null)
			gas_info[META_GAS_OVERLAY] = generate_gas_overlays(0, mapping_max_plane_offset(), gas)

		gas_info[META_GAS_FUSION_POWER] = initial(gas.fusion_power)
		gas_info[META_GAS_DANGER] = initial(gas.dangerous)
		gas_info[META_GAS_ID] = initial(gas.id)
		gas_info[META_GAS_DESC] = initial(gas.desc)
		.[gas_path] = gas_info

/proc/generate_gas_overlays(old_offset as num, new_offset, datum/gas/gas_type) as /list /*returns: list(list(/obj/effect/overlay/gas))*/
	var/list/to_return = list()
	for(var/i in old_offset to new_offset)
		var/list/fill = list()
		to_return += list(fill)
		for(var/j in 1 to TOTAL_VISIBLE_STATES)
			var/obj/effect/overlay/gas/gas = new (null, i)
			gas.set_icon_state(initial(gas_type.gas_overlay))
			gas.set_alpha(log(4, (j+0.4*TOTAL_VISIBLE_STATES) / (0.35*TOTAL_VISIBLE_STATES)) * 255)
			fill += gas
	return to_return

/// Gas key -> numeric Rust gas ID, for every /datum/gas: its type path, its path
/// text and its short id ("o2"). Read through the GAS_IDX() macro.
GLOBAL_LIST_INIT(gas_idx_by_key, build_gas_idx_lookup()) //: list(text = null|num)
/// Numeric gas ID + 1 -> /datum/gas type path. The name table for admin and UI.
GLOBAL_LIST_INIT(gas_path_by_idx, build_gas_path_table()) //: list(path /datum/gas)

/proc/build_gas_idx_lookup() as /list /*returns: list(text|path = num)*/
	. = list()
	for(var/datum/gas/gas_path /*: path /datum/gas */ as anything in subtypesof(/datum/gas))
		var/idx = initial(gas_path.idx)
		if(isnull(idx))
			continue
		.[gas_path] = idx
		.["[gas_path]"] = idx
		if(initial(gas_path.id))
			.[initial(gas_path.id)] = idx

/proc/build_gas_path_table() /*returns: list(path /datum/gas)*/
	. = new /list(GAS_ID_COUNT)
	for(var/datum/gas/gas_path /*: path /datum/gas */ as anything in subtypesof(/datum/gas))
		var/idx = initial(gas_path.idx)
		if(!isnull(idx))
			.[idx + 1] = gas_path

/// Runtime identities are text. Builtin keys remain type paths for old callers.
/proc/gas_key_for_index(index as num) /*returns: text|path*/
	if(!isnum(index) || index < 0 || index != round(index))
		return null
	if(index < GAS_ID_COUNT)
		return GLOB.gas_path_by_idx[index + 1]
	var/slot = index - GAS_ID_COUNT + 1
	if(slot <= length(GLOB.gas_data.custom_keys))
		return GLOB.gas_data.custom_keys[slot]
	return null

/proc/gas_id2path(id) /*returns: text|path*/
	return gas_key_for_index(GAS_IDX(id)) || ""

/// The stable string identity to serialize. Never persist the local numeric index.
/proc/gas_uid(id /*: /datum/gas|num */) as text
	return gas_substance(id)?[META_GAS_ID]

/proc/gas_substance(id) as /list /*returns: tuple(num, text, num|null, list(list(/obj/effect/overlay/gas))|null, num, text, num, text|null)|tuple(num, text, num|null, list(list(/obj/effect/overlay/gas))|null, num, text, num, text|null, list(text = num)|null)*/
	return GLOB.meta_gas_info[gas_id2path(id)]

/// Append a species atomically after validating its canonical identity. Definitions
/// are immutable for the lifetime of the world. Names must be safe for chat/UI.
/proc/register_gas_substance(key as text, display_name as text, specific_heat as num, molar_mass as num, flags = 0 as num, visible_as /*: path */ = null, list/recipe /*: list(text = text) */ = null, luminosity = 0 as num) as num|text
	if(!istext(key) || !istext(display_name) || !isnum(specific_heat) || !isnum(molar_mass) || !isnum(flags) || !isnum(luminosity) || luminosity < 0 || luminosity > 3 || key != lowertext(key) || !length(key) || !length(display_name) || specific_heat <= 0 || molar_mass <= 0 || flags >= 0x1000000 || flags < 0 || flags != round(flags))
		return null
	if(findtext(key, regex("\[^a-z0-9_.:-]")) || findtext(display_name, regex("\[<>]")))
		return null
	var/datum/xgm_gas_data/data = GLOB.gas_data
	if(luminosity > 0 && isnull(visible_as))
		visible_as = /datum/gas/water_vapor
	var/list/appearance_meta
	if(!isnull(visible_as))
		appearance_meta = gas_substance(visible_as)
		if(!appearance_meta?[META_GAS_MOLES_VISIBLE] || GAS_IDX(visible_as) >= GAS_ID_COUNT)
			return null
	var/list/definition = list(
		"key" = key, "name" = display_name, "specific_heat" = specific_heat, "molar_mass" = molar_mass,
		"flags" = flags, "visible_as" = appearance_meta?[META_GAS_ID], "recipe" = recipe, "luminosity" = luminosity)
	var/encoded = json_encode(definition)
	var/existing = GAS_IDX(key)
	if(!isnull(existing))
		if(existing < GAS_ID_COUNT || data.custom_definitions[key] != encoded)
			return null
		return existing
	ensure_auxmos_gas_registry()
	var/index = vg_register_gas_substance(key, specific_heat, molar_mass, flags, appearance_meta?[META_GAS_MOLES_VISIBLE])
	if(isnull(index))
		return null
	if(index != GAS_ID_COUNT + length(data.custom_keys))
		CRASH("Gas registry drift registering [key] at [index]")
	var/list/meta = new(META_GAS_FORMULA)
	// Resolve once so breaths and device captures only read the present species.
	meta[META_GAS_FORMULA] = resolve_airborne_formula(key, recipe)
	meta[META_GAS_ID] = key
	meta[META_GAS_NAME] = display_name
	meta[META_GAS_SPECIFIC_HEAT] = specific_heat
	meta[META_GAS_DANGER] = !!(flags & XGM_GAS_CONTAMINANT)
	meta[META_GAS_FUSION_POWER] = 0
	meta[META_GAS_MOLES_VISIBLE] = appearance_meta?[META_GAS_MOLES_VISIBLE]
	meta[META_GAS_OVERLAY] = appearance_meta?[META_GAS_OVERLAY]
	data.overlays.len = index + 1
	if(appearance_meta)
		data.overlays[index + 1] = appearance_meta[META_GAS_OVERLAY][1]
	GLOB.meta_gas_info[key] = meta
	GLOB.gas_idx_by_key[key] = index
	data.add_custom_keys(key)
	data.set_custom_definitions_at(key, encoded)
	if(luminosity > 0)
		LAZYSET(data.custom_luminosity, key, luminosity)
	data.set_name_at(key, display_name)
	data.specific_heat[key] = specific_heat
	data.molar_mass[key] = molar_mass
	data.molar_specific_volume[key] = 0.001
	data.set_flags_at(key, flags)
	data.gases[key] = key
	return index

/// Records cross the save boundary by key. Returned lists are copies so the
/// immutable registry cannot be mutated through a caller's recipe reference.
/proc/gas_definition(key as text) as /list /*returns: record(recipe = list(text = text)|null, * = json)*/
	var/record = LAZYACCESS(GLOB.gas_data.custom_definitions, key)
	if(record)
		return decode_json_record(record)

/proc/gas_recipe(key as text) as /list /*returns: list(text = text)*/
	var/list/definition = gas_definition(key)
	return definition?["recipe"]

/proc/gas_discoveries() as /list /*returns: list(text)*/
	. = list()
	for(var/key in GLOB.gas_data.custom_keys)
		if(findtext(key, CHEM_VAPOUR_KEY) != 1 && findtext(key, CHEM_MIST_KEY) != 1 && length(gas_recipe(key)))
			. += key

/proc/restore_gas_definition(list/definition) as num|text
	if(!islist(definition) || (definition["recipe"] && !islist(definition["recipe"])))
		return null
	var/key = definition["key"]
	if(!istext(key) || findtext(key, CHEM_VAPOUR_KEY) == 1 || findtext(key, CHEM_MIST_KEY) == 1)
		return null
	if(mist_formula(key, definition["recipe"]) && isnum(definition["flags"]))
		definition["flags"] |= XGM_GAS_AEROSOL
	return register_gas_substance(definition["key"], definition["name"], definition["specific_heat"], definition["molar_mass"], definition["flags"], definition["visible_as"], definition["recipe"], definition["luminosity"])

/// Builtin sets fit in a DM bitset. Other selections use a native selector
/// handle. A handle must be passed through unchanged, never combined with bits.
/proc/gas_filter_mask(list/gases, exclude = FALSE as num, include_flags = 0 as num) as num
	var/mask = 0
	var/dynamic = exclude || include_flags
	for(var/gas in gases)
		var/index = GAS_IDX(gas)
		if(isnull(index))
			continue
		if(index >= GAS_ID_COUNT)
			dynamic = TRUE
			break
		mask |= (1 << index)
	if(!dynamic)
		return mask
	var/list/ids = list()
	for(var/gas in gases)
		var/index = GAS_IDX(gas)
		if(!isnull(index))
			ids += index
	return vg_register_gas_filter(ids, exclude, include_flags)

/*||||||||||||||/----------\||||||||||||||*\
||||||||||||||||[GAS DATUMS]||||||||||||||||
||||||||||||||||\__________/||||||||||||||||
|||| These should never be instantiated. ||||
|||| They exist only to make it easier   ||||
|||| to add a new gas. They are accessed ||||
|||| only by meta_gas_list().            ||||
\*||||||||||||||||||||||||||||||||||||||||*/

//This is a plot created using the values for gas exports. Each gas has a value that works as its kind of soft-cap, which limits you from making billions of credits per sale, based on the base_value variable on the gasses themselves. Most of these gasses as a result have a rather low value when sold, like nitrogen and oxygen at 1500 and 600 respectively at their maximum value. The
/datum/gas
	/// Numeric Rust gas ID (GAS_ID_*, generated from verdigris gas/ids.rs). This
	/// is what crosses the FFI.
	var/idx as num|null
	var/id = "" as text
	var/specific_heat = 0 as num
	var/name = "" as text
	///icon_state in icons/effects/atmospherics.dmi
	var/gas_overlay = "" as text
	var/moles_visible = null as num|null
	///currently used by canisters
	var/dangerous = FALSE as num
	///How much the gas accelerates a fusion reaction
	var/fusion_power = 0 as num
	/// relative rarity compared to other gases, used when setting up the reactions list.
	var/rarity = 0 as num
	///Can gas of this type can purchased through cargo?
	var/purchaseable = FALSE as num
	///How does a single mole of this gas sell for? Formula to calculate maximum value is in code\modules\cargo\exports\large_objects.dm. Doesn't matter for roundstart gasses.
	var/base_value = 0 as num
	var/desc as text|null
	///RGB code for use when a generic color representing the gas is needed. Colors taken from contants.ts
	var/primary_color as text|null


/datum/gas/oxygen
	idx = GAS_ID_OXYGEN
	id = GAS_O2
	specific_heat = 20
	name = "Oxygen"
	rarity = 900
	purchaseable = TRUE
	base_value = 0.2
	desc = "The gas most life forms need to be able to survive. Also an oxidizer."
	primary_color = "#0000ff"

/datum/gas/nitrogen
	idx = GAS_ID_NITROGEN
	id = GAS_N2
	specific_heat = 20
	name = "Nitrogen"
	rarity = 1000
	purchaseable = TRUE
	base_value = 0.1
	desc = "A very common gas that used to pad artificial atmospheres to habitable pressure."
	primary_color = "#ffff00"

/datum/gas/carbon_dioxide //what the fuck is this?
	idx = GAS_ID_CARBON_DIOXIDE
	id = GAS_CO2
	specific_heat = 30
	name = "Carbon Dioxide"
	dangerous = TRUE
	rarity = 700
	purchaseable = TRUE
	base_value = 0.2
	desc = "What the fuck is carbon dioxide?"
	primary_color = COLOR_GRAY

/datum/gas/plasma
	idx = GAS_ID_PLASMA
	id = GAS_PLASMA
	specific_heat = 200
	name = "Plasma"
	// was "plasma" (/tg/ name); the asset on this fork is the legacy
	// FLUFF/ZAS tile_effects.dmi whose icon_state for this gas is "phoron".
	gas_overlay = "phoron"
	moles_visible = MOLES_GAS_VISIBLE
	dangerous = TRUE
	rarity = 800
	base_value = 1.5
	desc = "A flammable gas with many other curious properties. Its research is one of NT's primary objective."
	primary_color = "#ffc0cb"

/datum/gas/water_vapor
	idx = GAS_ID_WATER_VAPOR
	id = GAS_WATER_VAPOR
	specific_heat = 40
	name = "Water Vapor"
	gas_overlay = "water_vapor"
	moles_visible = MOLES_GAS_VISIBLE
	fusion_power = 8
	rarity = 500
	purchaseable = TRUE
	base_value = 0.5
	desc = "Water, in gas form. Makes floors slippery and washes items on them."
	primary_color = "#b0c4de"

/datum/gas/hypernoblium
	idx = GAS_ID_HYPERNOBLIUM
	id = GAS_HYPER_NOBLIUM
	specific_heat = 2000
	name = "Hyper-noblium"
	gas_overlay = "freon"
	moles_visible = MOLES_GAS_VISIBLE
	fusion_power = 10
	rarity = 50
	base_value = 2.5
	desc = "The most noble gas of them all. High quantities of hyper-noblium actively prevents reactions from occurring."
	primary_color = COLOR_TEAL

/datum/gas/nitrous_oxide
	idx = GAS_ID_NITROUS_OXIDE
	id = GAS_N2O
	specific_heat = 40
	name = "Nitrous Oxide"
	gas_overlay = "nitrous_oxide"
	moles_visible = MOLES_GAS_VISIBLE * 2
	fusion_power = 10
	dangerous = TRUE
	rarity = 600
	purchaseable = TRUE
	base_value = 1.5
	desc = "Causes drowsiness, euphoria, and eventually unconsciousness."
	primary_color = "#ffe4c4"

/datum/gas/nitrium
	idx = GAS_ID_NITRIUM
	id = GAS_NITRIUM
	specific_heat = 10
	name = "Nitrium"
	fusion_power = 7
	gas_overlay = "nitrium"
	moles_visible = MOLES_GAS_VISIBLE
	dangerous = TRUE
	rarity = 1
	base_value = 6
	desc = "An experimental performance enhancing gas. Nitrium can have amplified effects as more of it gets into your bloodstream."
	primary_color = "#a52a2a"

/datum/gas/tritium
	idx = GAS_ID_TRITIUM
	id = GAS_TRITIUM
	specific_heat = 10
	name = "Tritium"
	gas_overlay = "tritium"
	moles_visible = MOLES_GAS_VISIBLE
	dangerous = TRUE
	fusion_power = 5
	rarity = 300
	base_value = 2.5
	desc = "A highly flammable and radioactive gas."
	primary_color = "#32cd32"

/datum/gas/bz
	idx = GAS_ID_BZ
	id = GAS_BZ
	specific_heat = 20
	name = "BZ"
	dangerous = TRUE
	fusion_power = 8
	rarity = 400
	purchaseable = TRUE
	base_value = 1.5
	desc = "A powerful hallucinogenic nerve agent able to induce cognitive damage."
	primary_color = "#9370db"

/datum/gas/pluoxium
	idx = GAS_ID_PLUOXIUM
	id = GAS_PLUOXIUM
	specific_heat = 80
	name = "Pluoxium"
	fusion_power = -10
	rarity = 200
	base_value = 2.5
	desc = "A gas that could supply even more oxygen to the bloodstream when inhaled, without being an oxidizer."
	primary_color = "#7b68ee"

/datum/gas/miasma
	idx = GAS_ID_MIASMA
	id = GAS_MIASMA
	specific_heat = 20
	name = "Miasma"
	dangerous = TRUE
	gas_overlay = "miasma"
	moles_visible = MOLES_GAS_VISIBLE * 60
	rarity = 250
	base_value = 1
	desc = "Not necessarily a gas, miasma refers to biological pollutants found in the atmosphere."
	primary_color = COLOR_OLIVE

/datum/gas/freon
	idx = GAS_ID_FREON
	id = GAS_FREON
	specific_heat = 600
	name = "Freon"
	dangerous = TRUE
	gas_overlay = "freon"
	moles_visible = MOLES_GAS_VISIBLE *30
	fusion_power = -5
	rarity = 10
	base_value = 5
	desc = "A coolant gas. Mainly used for its endothermic reaction with oxygen."
	primary_color = "#afeeee"

/datum/gas/hydrogen
	idx = GAS_ID_HYDROGEN
	id = GAS_HYDROGEN
	specific_heat = 15
	name = "Hydrogen"
	dangerous = TRUE
	fusion_power = 2
	rarity = 600
	base_value = 1
	desc = "A highly flammable gas."
	primary_color = "#ffffff"

/datum/gas/healium
	idx = GAS_ID_HEALIUM
	id = GAS_HEALIUM
	specific_heat = 10
	name = "Healium"
	dangerous = TRUE
	gas_overlay = "healium"
	moles_visible = MOLES_GAS_VISIBLE
	rarity = 300
	base_value = 5.5
	desc = "Causes deep, regenerative sleep."
	primary_color = "#fa8072"

/datum/gas/proto_nitrate
	idx = GAS_ID_PROTO_NITRATE
	id = GAS_PROTO_NITRATE
	specific_heat = 30
	name = "Proto Nitrate"
	dangerous = TRUE
	gas_overlay = "proto_nitrate"
	moles_visible = MOLES_GAS_VISIBLE
	rarity = 200
	base_value = 2.5
	desc = "A very volatile gas that reacts differently with various gases."
	primary_color = "#adff2f"

/datum/gas/zauker
	idx = GAS_ID_ZAUKER
	id = GAS_ZAUKER
	specific_heat = 350
	name = "Zauker"
	dangerous = TRUE
	gas_overlay = "zauker"
	moles_visible = MOLES_GAS_VISIBLE
	rarity = 1
	base_value = 7
	desc = "A highly toxic gas, its production is highly regulated on top of being difficult. It also breaks down when in contact with nitrogen."
	primary_color = "#006400"

/datum/gas/halon
	idx = GAS_ID_HALON
	id = GAS_HALON
	specific_heat = 175
	name = "Halon"
	dangerous = TRUE
	gas_overlay = "halon"
	moles_visible = MOLES_GAS_VISIBLE
	rarity = 300
	base_value = 4
	desc = "A potent fire suppressant. Removes oxygen from high temperature fires and cools down the area"
	primary_color = COLOR_PURPLE

/datum/gas/helium
	idx = GAS_ID_HELIUM
	id = GAS_HELIUM
	specific_heat = 15
	name = "Helium"
	fusion_power = 7
	rarity = 50
	base_value = 3.5
	desc = "A very inert gas produced by the fusion of hydrogen and its derivatives."
	primary_color = "#f0f8ff"

/datum/gas/antinoblium
	idx = GAS_ID_ANTINOBLIUM
	id = GAS_ANTINOBLIUM
	specific_heat = 1
	name = "Antinoblium"
	dangerous = TRUE
	gas_overlay = "antinoblium"
	moles_visible = MOLES_GAS_VISIBLE
	fusion_power = 20
	rarity = 1
	base_value = 10
	desc = "We still don't know what it does, but it sells for a lot."
	primary_color = COLOR_MAROON

/obj/effect/overlay/gas
	// restored the pre-LINDA ZAS-era overlay asset (tile_effects.dmi).
	// /tg/'s 'icons/effects/atmospherics.dmi' (with per-gas icon_states
	// "plasma", "tritium", "freon", etc.) isn't shipped on this fork; FLUFF's
	// existing tile_effects.dmi has the legacy phoron/nitrous_oxide/miasma
	// sprites the codebase always used.
	icon = 'icons/effects/tile_effects.dmi'
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	anchored = TRUE  // should only appear in vis_contents, but to be safe
	layer = FLY_LAYER
	plane = ABOVE_GAME_PLANE
	appearance_flags = TILE_BOUND
	vis_flags = NONE
	// The visual offset we are "on".
	// Can't use the traditional loc because we are stored in nullspace, and we can't set plane before init because of the helping that SET_PLANE_EXPLICIT does IN init
	var/plane_offset = 0 as num

CAPABILITIES(/obj/effect/overlay/gas)
	setup(PROC_REF(position_overlay_plane))
	param(nameof(plane_offset), pos = 1)

/obj/effect/overlay/gas/proc/position_overlay_plane() as null
	SET_PLANE_W_SCALAR(src, initial(plane), plane_offset)


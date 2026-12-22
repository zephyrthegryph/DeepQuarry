// Airborne identity is shared by phase changes, filters, inhalation and recovery.
// Purity is the proportion of distinct reagent species, including contaminants.
// Arbitrary holder data (e.g. a donor datum) never crosses into the gas registry.

/proc/airborne_key(id as text, droplets = FALSE as num) as text
	if(id == REAGENT_ID_CLEANER)
		return droplets ? GAS_CLEANER_MIST : GAS_CLEANER_VAPOUR
	return "[droplets ? CHEM_MIST_KEY : CHEM_VAPOUR_KEY][md5(id)]"

/// Only the first discharge of a new substance extends the registry.
/proc/airborne_species(id as text) as text
	var/builtin = GLOB.reagent_vapour_gases[id]
	if(!isnull(builtin))
		return builtin
	var/datum/reagent/R = SSchemistry.ready().chemical_reagents[id]
	if(!R)
		return null
	var/key = airborne_key(id)
	var/mist = airborne_key(id, TRUE)
	if(!isnull(GAS_IDX(key)) && !isnull(GAS_IDX(mist)))
		return key
	var/heat = max(R.specific_heat, 0.001) / CHEM_GAS_MOLES_PER_UNIT
	var/mass = GLOB.mist_ingredient_masses[id] || CHEM_MOLAR_MASS_DEFAULT
	var/label = html_encode(R.name)
	if(isnull(register_gas_substance(mist, "[label] mist", heat, mass, XGM_GAS_CONTAMINANT | XGM_GAS_AEROSOL, /datum/gas/water_vapor, list("reagent" = id))))
		return null
	if(isnull(register_gas_substance(key, "[label] vapour", heat, mass, XGM_GAS_CONTAMINANT, recipe = list("reagent" = id))))
		return null
	SSair.refresh_matter_recipes()
	return key

/// Only immutable registry records may supply effects. Never expose a mutable recipe from a caller.
/proc/resolve_airborne_formula(key as text, list/recipe /*: list(text = text) */) as /list /*returns: list(text = num)*/
	if(key == GAS_CLEANER_MIST || key == GAS_CLEANER_VAPOUR)
		return list(REAGENT_ID_CLEANER = 1)
	var/id = recipe?["reagent"]
	if(istext(id) && (key == airborne_key(id) || key == airborne_key(id, TRUE)) && SSchemistry.ready().chemical_reagents[id])
		return list((id) = 1)
	var/list/formula = mist_formula(key, recipe)
	return formula?.Copy()

/// Read-only parts by volume, shared with the gas definition.
/proc/airborne_formula(key as text) as /list /*returns: list(text = num)*/
	if(istext(key))
		var/list/meta = GLOB.meta_gas_info[key]
		if(length(meta) >= META_GAS_FORMULA)
			return meta[META_GAS_FORMULA]

/// Puts `moles` of the atmos gas `gas` at `kelvin` into this turf's air, mixing by heat capacity. Returns the moles the air took (0 for a turf with no air).
/turf/proc/vent_gas(gas as text, moles as num, kelvin as num) as num
	if(moles <= 0)
		return 0
	var/datum/gas_mixture/air = return_air()
	if(!air)
		return 0
	var/list/definition = gas_substance(gas)
	if(!definition)
		return 0
	var/old_capacity = air.heat_capacity()
	var/old_kelvin = air.return_temperature()
	var/added_capacity = moles * definition[META_GAS_SPECIFIC_HEAT]
	air.adjust_gas(gas, moles)
	if(kelvin > 0 && old_capacity + added_capacity > 0)
		heat_set(air, (old_capacity * old_kelvin + added_capacity * kelvin) / (old_capacity + added_capacity))
	SSair?.add_to_active(src)
	return moles

/// Vent each component independently, including impurities.
/proc/vent_vapour_at(turf/where, list/vapour /*: list(text = list(null|num)) */, source /*: /obj/machinery|text */) as num
	. = 0
	if(!where || !length(vapour))
		return
	for(var/id in vapour)
		var/list/row /*: list(null|num) */ = vapour[id]
		var/gas = airborne_species(id)
		if(isnull(gas))
			if(GLOB.chem_trace)
				log_world("CHEM: [source] refused unknown volatile [id]")
			continue
		var/taken = where.vent_gas(gas, row[1] * CHEM_GAS_MOLES_PER_UNIT, row[3])
		if(taken <= 0)
			if(GLOB.chem_trace)
				log_world("CHEM: [source] vented [round(row[1], 0.001)]u of [id] at [where]: the tile has no air, so it is gone")
			continue
		. += row[1]
		if(GLOB.chem_trace)
			log_world("CHEM: [source] vented [round(row[1], 0.001)]u of [id] at [where] as [round(taken, 0.001)] mol of [gas] at [round(row[3] - T0C, 0.1)] C")

/// Consume flammable species directly from the same atmosphere as the hotspot.
/proc/chem_vapour_ignite_at(turf/T, kelvin as num) as num
	if(kelvin < VAPOUR_IGNITION_TEMPERATURE)
		return FALSE
	var/datum/gas_mixture/air = T.return_air()
	if(!air || air.get_moles(/datum/gas/oxygen) < 0.5)
		return FALSE
	var/list/gases = air.get_gases()
	var/list/burning = list()
	var/fuel = 0
	var/energy = 0
	for(var/key in gases)
		var/list/formula = airborne_formula(key)
		if(length(formula) != 1)
			continue
		var/per_unit = GLOB.reagent_vapour_fuels[formula[1]]
		if(per_unit)
			var/units = gases[key] / CHEM_GAS_MOLES_PER_UNIT
			fuel += units
			energy += units * per_unit
			burning.Add(key)
	if(fuel < VAPOUR_FLAMMABLE_UNITS)
		return FALSE
	for(var/key in burning)
		air.adjust_moles(key, -gases[key])
	heat_set(air, air.return_temperature() + energy / max(air.heat_capacity(), 1))
	if(istype(T, /turf/open))
		var/turf/open/O = T
		if(!O.active_hotspot)
			new /obj/effect/hotspot(O, 100, VAPOUR_FLASH_TEMPERATURE)
	SSair?.add_to_active(T)
	if(GLOB.chem_trace)
		log_world("CHEM: [round(fuel, 0.001)]u of flammable vapour ignited at [T] and released [round(energy)] J")
	return TRUE

// contains the Radiation Absorption Device (RAD) and Atmospheric Protective Equipment (APE) modules
// you shits ready for some COPY AND PASTE?
/obj/item/rig_module/rad_shield/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Protects the wearer from incoming ionizing radiation at a very high power cost; use it in short bursts.") + additional_information)

/obj/item/rig_module/rad_shield
	name = "radiation absorption device"
	desc = "The acronym of this device - R.A.D. - and its full name both convey the application of the module."
	icon_state = "radsoak"
	toggleable = TRUE
	disruptable = TRUE
	disruptive = FALSE

	use_power_cost = 25
	active_power_cost = 25
	passive_power_cost = 0
	module_cooldown = 30

	activate_string = "Enable Supplemental Radiation Shielding"
	deactivate_string = "Disable Supplemental Radiation Shielding"

	interface_name = "radiation absorption system"
	interface_desc = "Provides passive protection against radiation, at the cost of power."
	var/stored_rad_armor = 0 as num //: num

/obj/item/rig_module/rad_shield/activate(skip_engage = 0 as num, mob/user)

	if(!..())
		return FALSE

	var/mob/living/carbon/human/H = holder.wearer()
	var/obj/item/clothing/shoes/boots = holder.boots
	var/obj/item/clothing/suit/chest = holder.chest
	var/obj/item/clothing/head/helmet/space/rig/helmet = holder.helmet
	var/obj/item/clothing/gloves/gauntlets/rig/gloves = holder.gloves

	var/list/items_to_update /*: list(/obj/item/clothing/gloves/gauntlets/rig|/obj/item/clothing/head/helmet/space/rig|/obj/item/clothing/shoes|/obj/item/clothing/suit|/obj/item/rig) */ = list()

	to_chat(H, span_boldnotice("You activate your suit's powered radiation shielding."))
	stored_rad_armor = holder.get_armor().value("rad")
	if(boots)
		boots.set_armor_value("rad", 100)
		items_to_update += boots
	if(chest)
		chest.set_armor_value("rad", 100)
		items_to_update += chest
	if(helmet)
		helmet.set_armor_value("rad", 100)
		items_to_update += helmet
	if(gloves)
		gloves.set_armor_value("rad", 100)
		items_to_update += gloves
	holder.set_armor_value("rad", 100)
	items_to_update += holder
	for(var/obj/item/part in items_to_update)
		add_trait(part, TRAIT_RADIATION_PROTECTED_CLOTHING, MOD_TRAIT)
	H?.worn_protection_changed()

/obj/item/rig_module/rad_shield/deactivate(forced = FALSE as num, mob/user)

	if(!..())
		return FALSE

	var/mob/living/carbon/human/H = holder.wearer()
	var/obj/item/clothing/shoes/boots = holder.boots
	var/obj/item/clothing/suit/chest = holder.chest
	var/obj/item/clothing/head/helmet/space/rig/helmet = holder.helmet
	var/obj/item/clothing/gloves/gauntlets/rig/gloves = holder.gloves

	var/list/items_to_update /*: list(/obj/item/clothing/gloves/gauntlets/rig|/obj/item/clothing/head/helmet/space/rig|/obj/item/clothing/shoes|/obj/item/clothing/suit|/obj/item/rig) */ = list()

	to_chat(H, span_danger("You deactivate your suit's powered radiation shielding."), type = MESSAGE_TYPE_WARNING)

	if(boots)
		boots.set_armor_value("rad", stored_rad_armor)
		items_to_update += boots
	if(chest)
		chest.set_armor_value("rad", stored_rad_armor)
		items_to_update += chest
	if(helmet)
		helmet.set_armor_value("rad", stored_rad_armor)
		items_to_update += helmet
	if(gloves)
		gloves.set_armor_value("rad", stored_rad_armor)
		items_to_update += gloves
	holder.set_armor_value("rad", stored_rad_armor)
	items_to_update += holder

	stored_rad_armor = 0

	for(var/obj/item/part in items_to_update)
		remove_trait(part, TRAIT_RADIATION_PROTECTED_CLOTHING, MOD_TRAIT)
	H?.worn_protection_changed()

/obj/item/rig_module/rad_shield/advanced
	name = "advanced radiation absorption device"
	desc = "The acronym of this device - R.A.D. - and its full name both convey the application of the module. It has a changelog inscribed \
	on the underside of the casing."
	use_power_cost = 5
	active_power_cost = 5

/obj/item/rig_module/atmos_shield/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Protects the wearer from atmospheric pressure and temperature at a very high power cost; use it in short bursts.") + additional_information)

/obj/item/rig_module/atmos_shield
	name = "atmospheric protection enhancement suite"
	desc = "The acronym of this suite - A.P.E. - unlike its loosely related cousin, the R.A.D., is remarkably unintuitive."
	icon_state = "atmosoak"

	toggleable = TRUE
	disruptable = TRUE
	disruptive = FALSE

	use_power_cost = 25
	active_power_cost = 25
	passive_power_cost = 0
	module_cooldown = 30

	activate_string = "Enable Powered Atmospheric Shielding"
	deactivate_string = "Disable Powered Atmospheric Shielding"

	interface_name = "atmospheric protection enhancements"
	interface_desc = "Provides passive protection against the atmosphere, at the cost of power."
	var/stored_max_pressure = 0 as num
	var/stored_max_temp = 0 as num

/obj/item/rig_module/atmos_shield/activate(skip_engage = 0 as num, mob/user)

	if(!..())
		return FALSE

	var/mob/living/carbon/human/H = holder.wearer()
	var/obj/item/clothing/shoes/boots = holder.boots
	var/obj/item/clothing/suit/chest = holder.chest
	var/obj/item/clothing/head/helmet/space/rig/helmet = holder.helmet
	var/obj/item/clothing/gloves/gauntlets/rig/gloves = holder.gloves

	stored_max_pressure = protection_of(holder).max_pressure
	stored_max_temp = protection_of(holder).max_heat

	to_chat(H, span_boldnotice("You activate your suit's powered atmospheric shielding."))

	if(boots)
		boots.set_max_pressure_protection(INFINITY)
		boots.set_max_heat_protection_temperature(INFINITY)
	if(chest)
		chest.set_max_pressure_protection(INFINITY)
		chest.set_max_heat_protection_temperature(INFINITY)
	if(helmet)
		helmet.set_max_pressure_protection(INFINITY)
		helmet.set_max_heat_protection_temperature(INFINITY)
	if(gloves)
		gloves.set_max_pressure_protection(INFINITY)
		gloves.set_max_heat_protection_temperature(INFINITY)
	holder.set_max_pressure_protection(INFINITY)
	holder.set_max_heat_protection_temperature(INFINITY)
	H?.worn_protection_changed()

/obj/item/rig_module/atmos_shield/deactivate(forced = FALSE as num, mob/user)

	if(!..())
		return FALSE

	var/mob/living/carbon/human/H = holder.wearer()
	var/obj/item/clothing/shoes/boots = holder.boots
	var/obj/item/clothing/suit/chest = holder.chest
	var/obj/item/clothing/head/helmet/space/rig/helmet = holder.helmet
	var/obj/item/clothing/gloves/gauntlets/rig/gloves = holder.gloves

	to_chat(H, span_boldnotice("You deactivate your suit's powered atmospheric shielding."))

	if(boots)
		boots.set_max_pressure_protection(stored_max_pressure)
		boots.set_max_heat_protection_temperature(stored_max_temp)
	if(chest)
		chest.set_max_pressure_protection(stored_max_pressure)
		chest.set_max_heat_protection_temperature(stored_max_temp)
	if(helmet)
		helmet.set_max_pressure_protection(stored_max_pressure)
		helmet.set_max_heat_protection_temperature(stored_max_temp)
	if(gloves)
		gloves.set_max_pressure_protection(stored_max_pressure)
		gloves.set_max_heat_protection_temperature(stored_max_temp)
	holder.set_max_pressure_protection(stored_max_pressure)
	holder.set_max_heat_protection_temperature(stored_max_temp)

	stored_max_pressure = 0
	stored_max_temp = 0
	H?.worn_protection_changed()

/obj/item/rig_module/atmos_shield/advanced
	name = "advanced atmospheric protection enhancement suite"
	desc = "The acronym of this device - A.P.E. -  unlike its loosely related cousin, the R.A.D., is remarkably unintuitive. It has a changelog inscribed \
	on the underside of the casing."
	use_power_cost = 5
	active_power_cost = 5

/obj/item/rig_module/faraday_shield/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Grounds the wearer against electrical attacks (Teslas and the like) provided the body is fully covered by the suit, \
	at a very high power cost; use it in short bursts.") + additional_information)

/obj/item/rig_module/faraday_shield
	name = "Faraday Protection Shield"
	desc = "The acronym of this device - F.P.S. - does not represent the application of the device."
	icon_state = "elecsoak"
	toggleable = TRUE
	disruptable = TRUE
	disruptive = FALSE

	use_power_cost = 25
	active_power_cost = 25
	passive_power_cost = 0
	module_cooldown = 30

	activate_string = "Enable Supplemental Faraday Shielding"
	deactivate_string = "Disable Supplemental Faraday Shielding"

	interface_name = "faraday shielding system"
	interface_desc = "Provides passive protection against electrical assaults, at the cost of power."
	var/stored_siemens_coefficient = 0 as num
	var/stored_gloves_siemens_coefficient = 0 as num

/obj/item/rig_module/faraday_shield/activate(skip_engage = 0 as num, mob/user)
	if(!..())
		return FALSE

	var/mob/living/carbon/human/H = holder.wearer()
	var/obj/item/clothing/shoes/boots = holder.boots
	var/obj/item/clothing/suit/chest = holder.chest
	var/obj/item/clothing/head/helmet/space/rig/helmet = holder.helmet
	var/obj/item/clothing/gloves/gauntlets/rig/gloves = holder.gloves

	to_chat(H, span_boldnotice("You activate your suit's powered faraday shielding."))
	stored_siemens_coefficient = protection_of(holder).siemens
	if(gloves)
		stored_gloves_siemens_coefficient = protection_of(gloves).siemens
	if(boots)
		boots.set_siemens_coefficient(0)
	if(chest)
		chest.set_siemens_coefficient(0)
	if(helmet)
		helmet.set_siemens_coefficient(0)
	if(gloves)
		gloves.set_siemens_coefficient(0)
	holder.set_siemens_coefficient(0)
	H?.worn_protection_changed()

/obj/item/rig_module/faraday_shield/deactivate(forced = FALSE as num, mob/user)

	if(!..())
		return 0

	var/mob/living/carbon/human/H = holder.wearer()
	var/obj/item/clothing/shoes/boots = holder.boots
	var/obj/item/clothing/suit/chest = holder.chest
	var/obj/item/clothing/head/helmet/space/rig/helmet = holder.helmet
	var/obj/item/clothing/gloves/gauntlets/rig/gloves = holder.gloves

	to_chat(H, span_boldnotice("You deactivate your suit's powered faraday shielding."))

	if(boots)
		boots.set_siemens_coefficient(stored_siemens_coefficient)
	if(chest)
		chest.set_siemens_coefficient(stored_siemens_coefficient)
	if(helmet)
		helmet.set_siemens_coefficient(stored_siemens_coefficient)
	if(gloves)
		gloves.set_siemens_coefficient(stored_gloves_siemens_coefficient)
	holder.set_siemens_coefficient(stored_siemens_coefficient)

	stored_siemens_coefficient = 0
	H?.worn_protection_changed()

/obj/item/rig_module/faraday_shield/advanced
	name = "advanced faraday protection shield suite"
	desc = "The acronym of this device - F.P.S. - does not represent the application of the device. It has a changelog inscribed \
	on the underside of the casing."
	use_power_cost = 5
	active_power_cost = 5

/obj/item/clothing/proc/describe_armor(armor_type as text, descriptive_attack_type as text) as text
	var/points = get_armor().value(armor_type)
	if(points)
		switch(points)
			if(1 to 20)
				return "It provides negligibly small defense against [descriptive_attack_type]."
			if(21 to 30)
				return "It provides very small defense against [descriptive_attack_type]."
			if(31 to 40)
				return "It offers a small amount of protection against [descriptive_attack_type]."
			if(41 to 50)
				return "It offers a moderate defense against [descriptive_attack_type]."
			if(51 to 60)
				return "It provides a strong defense against [descriptive_attack_type]."
			if(61 to 70)
				return "It is very strong against [descriptive_attack_type]."
			if(71 to 80)
				return "This gives extremely strong defense against [descriptive_attack_type]."
			if(81 to 99)
				return "Wearing this would make you nigh-invulerable against [descriptive_attack_type]."
			if(100)
				return "You would be immune to [descriptive_attack_type] if you wore this."

/obj/item/clothing/proc/describe_slowdown() as text
	switch(worn_factor(STAT_ITEM_ENCUMBRANCE))
		if(-INFINITY to -0.1)
			return "It looks like it might actually make you faster!"
		if(null)
			return "It doesn't look like it'll impede your mobility."
		if(0)
			return "It doesn't look like it'll impede your mobility."
		if(0.5)
			return "It might slow you down a little bit."
		if(1)
			return "It'll slow you down noticeably, but not too much."
		if(1.5)
			return "You'll be moving a fair bit slower than everyone else."
		if(2)
			return "Your speed will be noticeably impaired by its weight and inflexibility."
		if(3)
			return "You'd have a pretty hard time moving in it."
		if(4)
			return "It looks heavy enough to seriously impede your mobility."
		if(5)
			return "It's heavy enough that moving in it will be extremely difficult!"
		else
			return "It's difficult to tell how much it'll influence your speed."

/obj/item/clothing/get_mechanics_info(list/additional_information /*: list(text) */)
	var/armor_stats = "\
	<br>"

	var/static/list/armor_descriptions /*: list(text = text) */ = list(MELEE = "blunt force", BULLET = "ballistics", LASER = "lasers", ENERGY = "energy", BOMB = "explosions", BIO = "biohazards", ARMOR_RAD = "radiation", FIRE = "fire", ACID = "acid", ARMOR_COLD = "cold")
	var/datum/armor/worn_armor = get_armor()
	for(var/key in armor_descriptions)
		if(worn_armor.value(key))
			armor_stats += "[describe_armor(key, armor_descriptions[key])] \n"

	armor_stats += "\n"

	armor_stats += "[describe_slowdown()] \n"

	if(flags & AIRTIGHT)
		armor_stats += "It is airtight. \n"

	if(protection_of(src).min_pressure != null)
		armor_stats += "It is rated for pressures as low as [protection_of(src).min_pressure] kPa. \n"
	if(protection_of(src).max_pressure)
		armor_stats += "It is rated for pressures as high as [protection_of(src).max_pressure] kPa. \n"

	if(flags & THICKMATERIAL)	//stops syringes
		armor_stats += "The material is exceptionally thick. \n"

	if(protection_of(src).min_cold)
		armor_stats += "It is rated for temperatures as low as [protection_of(src).min_cold] Kelvin. \n"
	if(protection_of(src).max_heat)
		armor_stats += "It is rated for temperatures as high as [protection_of(src).max_heat] Kelvin. \n"

	var/list/covers /*: list(text) */ = list()
	var/list/slots /*: list(text) */ = list()

	for(var/name in GLOB.string_part_flags)
		if(worn_of(src).covers & GLOB.string_part_flags[name])
			covers += name

	var/datum/type_trait/item_worn/worn = worn_of(src)
	for(var/name in GLOB.string_slot_flags)
		if(worn.slots & GLOB.string_slot_flags[name])
			slots += name

	if(covers.len)
		armor_stats += "It covers the [english_list(covers)]. \n"

	if(slots.len)
		armor_stats += "It can be worn on your [english_list(slots)]. \n"

	return armor_stats

#define MATERIAL_ARMOR_COEFFICENT 0.05

// Putting these at /clothing/ level saves a lot of code duplication in armor/helmets/gauntlets/etc
/obj/item/clothing
	var/datum/material/material = null // Why isn't this a datum?
	var/applies_material_color = TRUE as num
	var/unbreakable = FALSE as num
	var/default_material = null as text|null // Set this to something else if you want material attributes on init.
	var/material_armor_modifier = 1 as num // Adjust if you want seperate types of armor made from the same material to have different protectiveness (e.g. makeshift vs real armor)
	var/material_slowdown_modifier = 0 as num
	var/material_slowdown_multiplier = 0.5 as num

/// Material clothing takes its material once its parents' init is done.
/obj/item/clothing/proc/take_default_material() as null
	if(default_material) // May still be null if a material was not specified as a default.
		set_material(default_material)

/obj/item/clothing/get_material()
	return material

// Debating if this should be made an /obj/item/ proc.
/obj/item/clothing/proc/set_material(new_material as text) as null
	material = get_material_by_name(new_material)
	if(!material)
		spent(src)
	else
		name = "[material.display_name] [initial(name)]"
		set_max_integrity(max(1, round(material.toughness * MATERIAL_HP_PER_TOUGHNESS / 10)) * MATERIAL_WEAR_UNIT)
		update_integrity(max_integrity)
		if(applies_material_color)
			set_color(material.icon_colour)
		material.apply_material_behaviors(src) // light + a self-processing rad/tox component.
		update_armor()
		record_material_composition()

/// How many sheets of its material this armour is made of (what it is worth when crushed or recycled).
/obj/item/clothing/proc/material_sheets() as num
	return 2

/// The armour is made of its material, so it breaks down into that material, not into the cloth of a plain garment: its sheets' worth of the material (an alloy's parts each in proportion).
/obj/item/clothing/proc/record_material_composition() as null
	var/list/matter = material.get_matter()
	var/sheets = material_sheets()
	for(var/material_id in matter)
		matter[material_id] *= sheets
	if(length(matter) == 1)
		set_bulk_material(matter[1], matter[matter[1]])
	else
		set_material_mix(matter)

// This is called when someone wearing the object gets hit in some form (melee, bullet_act(), etc).
// Note that this cannot change if someone gets hurt, as it merely reacts to being hit.
/obj/item/clothing/proc/clothing_impact(obj/source, damage as num) as null
	if(material && damage)
		material_impact(source, damage)

/obj/item/clothing/proc/material_impact(obj/source, damage as num) as null
	if(!material || unbreakable)
		return

	// Substance-alloy armour discharges its effect when the wearer is struck — through the
	// shared form-trigger emitter (IMPACT+PRESSURE), the same conditions a strike presents on a
	// blade or bullet, instead of a one-off raw signal that only fired IMPACT.
	material_response_impact(get_turf(src), source)

	if(istype(source, /obj/item/projectile))
		var/obj/item/projectile/P = source
		if(P.pass_flags & PASSGLASS)
			if(material.opacity - 0.3 <= 0)
				return // Lasers ignore 'fully' transparent material.

	var/wear = 0
	if(material.is_brittle())
		wear = get_integrity()
	else if(!prob(material.strength))
		wear = MATERIAL_WEAR_UNIT
	if(material.trait(MT_SHAPE_MEMORY) > 0)
		var/turf/turf = get_turf(src)
		var/datum/gas_mixture/air = turf?.return_air()
		if(air && air.return_temperature() >= MATERIAL_SHAPE_MEMORY_TEMPERATURE)
			wear -= MATERIAL_WEAR_UNIT

	// Wear is not a blow from outside, so the armour's own armour doesn't apply.
	if(wear > 0)
		take_damage(wear, BRUTE, null, FALSE)
	else if(wear < 0)
		repair_damage(-wear)

/// Material armour worn out by hits shatters. Fire and acid destroy it outright.
/obj/item/clothing/atom_destruction(damage_flag as num|text)
	if(!material || damage_flag == FIRE || damage_flag == ACID)
		return ..()
	shatter()

/obj/item/clothing/proc/shatter() as null
	if(!material)
		return
	if(loc?.release_refusal(src))
		return
	var/turf/T = get_turf(src)
	T.visible_message(span_danger("\The [src] [material.destruction_desc]!"), chat_type = MESSAGE_TYPE_WARNING)
	if(isliving(loc))
		var/mob/living/M = loc
		M.drop_from_inventory(src)
		if(material.shard_type == SHARD_SHARD) // Wearing glass armor is a bad idea.
			var/obj/item/material/shard/S = material.place_shard(T)
			M.embed(S)

	play_sfx(src, SFX_SHATTER)
	consume(src)

// Might be best to make ablative vests a material armor using a new material to cut down on this copypaste.
/obj/item/clothing/suit/armor/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(!material) // No point checking for reflection.
		return ..()

	if(material_reactive_absorb(damage))
		user.visible_message(span_danger("The reactive lattice in [src] flashes and disrupts [attack_text]!"))
		return TRUE

	if(material.negation && prob(material.negation)) // Strange and Alien materials, or just really strong materials.
		user.visible_message(span_danger("\The [src] completely absorbs [attack_text]!"))
		return TRUE

	if(material.spatial_instability && prob(material.spatial_instability))
		act_message(user, src, others = span_danger("%T% flashes %U% clear of [attack_text]!"))
		var/list/turfs = new/list()
		for(var/turf/T in exterior_orange(round(material.spatial_instability / 10) + 1, user))
			if(istype(T,/turf/space)) continue
			if(T.density) continue
			if(T.x>world.maxx-6 || T.x<6)	continue
			if(T.y>world.maxy-6 || T.y<6)	continue
			turfs += T
		if(!turfs.len) turfs += pick(/turf in exterior_orange(6))
		var/turf/picked = pick(turfs)
		if(!isturf(picked)) return

		fx_sparks(user.loc, 5, FALSE)
		play_sfx(src, SFX_EFFECTS_TELEPORT, 1.25, vary = TRUE)

		user.forceMove(picked)
		return PROJECTILE_FORCE_MISS

	if(material.reflectivity)
		if(istype(damage_source, /obj/item/projectile/energy) || istype(damage_source, /obj/item/projectile/beam))
			var/obj/item/projectile/P = damage_source

			if(P.reflected) // Can't reflect twice
				return ..()

			var/reflectchance = (40 * material.reflectivity) - round(damage/3)
			reflectchance *= material_armor_modifier
			if(!(def_zone in list(BP_TORSO, BP_GROIN)))
				reflectchance /= 2
			if(P.starting && prob(reflectchance))
				act_message(user, src, others = span_danger("%U%'s [src.name] reflects [attack_text]!"))

				// Find a turf near or on the original location to bounce to
				var/new_x = P.starting.x + pick(0, 0, 0, 0, 0, -1, 1, -2, 2)
				var/new_y = P.starting.y + pick(0, 0, 0, 0, 0, -1, 1, -2, 2)
				var/turf/curloc = get_turf(user)

				// redirect the projectile
				P.redirect(new_x, new_y, curloc, user)
				P.reflected = 1

				return PROJECTILE_CONTINUE // complete projectile permutation

/proc/calculate_material_armor(amount as num) as num
	var/result = 1 - MATERIAL_ARMOR_COEFFICENT * amount / (1 + MATERIAL_ARMOR_COEFFICENT * abs(amount))
	result = result * 100
	result = abs(result - 100)
	return round(result)

#undef MATERIAL_ARMOR_COEFFICENT

/obj/item/clothing/proc/update_armor() as null
	if(material)
		var/melee_armor = 0, bullet_armor = 0, laser_armor = 0, energy_armor = 0, bomb_armor = 0

		melee_armor = calculate_material_armor(material.protectiveness() * material_armor_modifier)

		bullet_armor = calculate_material_armor((material.protectiveness() * (material.strength / 100) * material_armor_modifier) * 0.7)

		laser_armor = calculate_material_armor((material.protectiveness() * (material.reflectivity + 1) * material_armor_modifier) * 0.7)
		if(material.opacity != 1)
			laser_armor *= max(material.opacity - 0.3, 0) // Glass and such has an opacity of 0.3, but lasers should go through glass armor entirely.

		energy_armor = calculate_material_armor((material.protectiveness() * material_armor_modifier) * 0.4)

		bomb_armor = calculate_material_armor((material.protectiveness() * material_armor_modifier) * 0.5)

		// Makes sure the numbers stay capped.
		for(var/number in list(melee_armor, bullet_armor, laser_armor, energy_armor, bomb_armor))
			number = between(0, number, 100)

		set_armor_value("melee", melee_armor)
		set_armor_value("bullet", bullet_armor)
		set_armor_value("laser", laser_armor)
		set_armor_value("energy", energy_armor)
		set_armor_value("bomb", bomb_armor)

		if(!isnull(material.conductivity))
			set_siemens_coefficient(between(0, material.conductivity / 10, 10))
		worn_protection_changed()

		var/slowdownModified = between(0, round(material.weight / 10, 0.1), 6)

		var/slowdownUncapped = (material_slowdown_multiplier * slowdownModified) - material_slowdown_modifier

		set_worn_factor(STAT_ITEM_ENCUMBRANCE, max(slowdownUncapped, 0))

/obj/item/clothing/suit/armor/material
	name = "armor"
	default_material = MAT_STEEL

/obj/item/clothing/suit/armor/material/makeshift
	name = "sheet armor"
	desc = "This appears to be two 'sheets' of a material held together by cable.  If the sheets are strong, this could be rather protective."
	icon_state = "material_armor_makeshift"

/obj/item/clothing/accessory/material/makeshift/light //Craftable with 4 material sheets, less slowdown, less armour
	name = "light armor plate"
	desc = "A thin plate of padded material, designed to fit into a plate carrier. Attaches to a plate carrier."
	icon = 'icons/obj/clothing/modular_armor.dmi'
	icon_state = "armor_light"
	slot = ACCESSORY_SLOT_ARMOR_C
	material_armor_modifier = 0.8
	material_slowdown_modifier = 0.5 //Subtracted from total slowdown
	material_slowdown_multiplier = 0.4 //Multiplied by total slowdown

CAPABILITIES(/obj/item/clothing/accessory/material/makeshift/light)
	configure(item_worn(covers = CHEST))

/obj/item/clothing/accessory/material/makeshift/light/material_sheets()
	return 4

/obj/item/clothing/accessory/material/makeshift/heavy //Craftable with 8 material sheets, more slowdown, more armour
	name = "heavy armor plate"
	desc = "A thick plate of padded material, designed to fit into a plate carrier. Attaches to a plate carrier."
	icon = 'icons/obj/clothing/modular_armor.dmi'
	icon_state = "armor_medium"
	slot = ACCESSORY_SLOT_ARMOR_C
	material_armor_modifier = 1.2
	material_slowdown_modifier = 0
	material_slowdown_multiplier = 0.5

CAPABILITIES(/obj/item/clothing/accessory/material/makeshift/heavy)
	configure(item_worn(covers = CHEST))

/obj/item/clothing/accessory/material/makeshift/heavy/material_sheets()
	return 8

/obj/item/clothing/accessory/material/custom //Not yet craftable, advanced version made with science!
	name = "custom armor plate"
	desc = "A composite plate of custom machined material, designed to fit into a plate carrier. Attaches to a plate carrier."
	icon = 'icons/obj/clothing/modular_armor.dmi'
	icon_state = "armor_tactical"
	slot = ACCESSORY_SLOT_ARMOR_C
	material_armor_modifier = 1.2
	material_slowdown_modifier = 0.5
	material_slowdown_multiplier = 0.4

CAPABILITIES(/obj/item/clothing/accessory/material/custom)
	configure(item_worn(covers = CHEST))

/obj/item/clothing/accessory/material/custom/material_sheets()
	return 8

/obj/item/clothing/accessory/material/makeshift/armguards
	name = "arm guards"
	desc = "A pair of arm pads reinforced with material. Attaches to a plate carrier."
//	accessory_icons = list(slot_tie_str = 'icons/mob/modular_armor.dmi', slot_wear_suit_str = 'icons/mob/modular_armor.dmi')
	icon = 'icons/obj/clothing/modular_armor.dmi'
	icon_override = 'icons/mob/modular_armor.dmi'
	icon_state = "armguards_material"
	gender = PLURAL
	slot = ACCESSORY_SLOT_ARMOR_A
	material_armor_modifier = 0.8
	material_slowdown_modifier = 0.8
	material_slowdown_multiplier = 0.4

CAPABILITIES(/obj/item/clothing/accessory/material/makeshift/armguards)
	configure(item_worn(covers = ARMS))

/obj/item/clothing/accessory/material/makeshift/legguards
	name = "leg guards"
	desc = "A pair of leg guards reinforced with material. Attaches to a plate carrier."
//	accessory_icons = list(slot_tie_str = 'icons/mob/modular_armor.dmi', slot_wear_suit_str = 'icons/mob/modular_armor.dmi')
	icon = 'icons/obj/clothing/modular_armor.dmi'
	icon_override = 'icons/mob/modular_armor.dmi'
	icon_state = "legguards_material"
	gender = PLURAL
	slot = ACCESSORY_SLOT_ARMOR_L
	material_armor_modifier = 0.8
	material_slowdown_modifier = 0.8
	material_slowdown_multiplier = 0.4

CAPABILITIES(/obj/item/clothing/accessory/material/makeshift/legguards)
	configure(item_worn(covers = LEGS))

/obj/item/clothing/suit/armor/material/makeshift/durasteel
	default_material = MAT_DURASTEEL

/obj/item/clothing/suit/armor/material/makeshift/glass
	default_material = MAT_GLASS

// Used to craft sheet armor, and possibly other things in the Future(tm).
/obj/item/material/armor_plating
	name = "armor plating"
	desc = "A sheet designed to protect something."
	icon = 'icons/obj/items.dmi'
	icon_state = "armor_plate"
	unbreakable = TRUE
	force_divisor = 0.05 // Really bad as a weapon.
	thrown_force_divisor = 0.2
	var/wired = FALSE as num

/obj/item/material/armor_plating/insert
	unbreakable = FALSE
	name = "plate insert"
	desc = "used to craft armor plates for a plate carrier. Trim with a welder for light armor or add a second for heavy armor"

CAPABILITIES(/obj/item/material/armor_plating)
	op("plate_item", item(/obj/item), priority(OP_PRIORITY_PART + 1), then(PROC_REF(armor_plating_item)))

/// Old attackby: wire the plate, or join two plates into makeshift armour.
/obj/item/material/armor_plating/proc/armor_plating_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	if(istype(O, /obj/item/stack/cable_coil))
		var/obj/item/stack/cable_coil/S = O
		if(wired)
			to_chat(user, span_warning("This already has enough wires on it."))
			return OP_PASS
		if(S.use(20))
			to_chat(user, span_notice("You attach several wires to \the [src].  Now it needs another plate."))
			wired = TRUE
			set_icon_state("[initial(icon_state)]_wired")
			return OP_PASS
		else
			to_chat(user, span_notice("You need more wire for that."))
			return OP_PASS
	if(istype(O, /obj/item/material/armor_plating))
		var/obj/item/material/armor_plating/second_plate = O
		if(!wired && !second_plate.wired)
			to_chat(user, span_warning("You need something to hold the two pieces of plating together."))
			return OP_PASS
		if(second_plate.material != src.material)
			to_chat(user, span_warning("Both plates need to be the same type of material."))
			return OP_PASS
		user.drop_from_inventory(src)
		user.drop_from_inventory(second_plate)
		var/obj/item/clothing/suit/armor/material/makeshift/new_armor = new(null, src.material.name)
		user.put_in_hands(new_armor)
		consume(second_plate, user)
		consume(src, user)
		return OP_PASS
	return OP_DECLINE

/// Old attackby: make plating inserts for modular armour. The old body ran its parent's first, so this does too.
/obj/item/material/armor_plating/insert/armor_plating_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/O = A.held
	. = ..()

	if(istype(O, /obj/item/material/armor_plating/insert))
		var/obj/item/material/armor_plating/insert/second_plate = O
		if(second_plate.material != src.material)
			to_chat(user, span_warning("Both plates need to be the same type of material."))
			return OP_PASS
		to_chat(user, span_notice("You bond the two plates together."))
		user.drop_from_inventory(src)
		user.drop_from_inventory(second_plate)
		var/obj/item/clothing/accessory/material/makeshift/heavy/new_armor = new(null, src.material.name)
		user.put_in_hands(new_armor)
		consume(second_plate, user)
		consume(src, user)
		return OP_PASS

	if(istype(O, /obj/item/stack/material))
		var/obj/item/stack/material/S = O
		if(S.material == get_material_by_name(MAT_LEATHER))
			if(S.use(2))
				to_chat(user, span_notice("You curve the plate inwards, and add a strap for adjustment."))
				user.drop_from_inventory(src)
				var/obj/item/clothing/accessory/material/makeshift/legguards/new_armor = new(null, src.material.name)
				user.put_in_hands(new_armor)
				consume(src, user)
				return OP_PASS

/obj/item/material/armor_plating/insert/proc/welder_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	var/obj/item/weldingtool/S = tool.get_welder()
	if(S.remove_fuel(0,user))
		if(!src || !S.isOn()) return ITEM_INTERACT_SUCCESS
		to_chat(user, span_notice("You trim down the edges to size."))
		user.drop_from_inventory(src)
		var/obj/item/clothing/accessory/material/makeshift/light/new_armor = new(null, src.material.name)
		user.put_in_hands(new_armor)
		replace_with(src, new_armor)
	return OP_OK

CAPABILITIES(/obj/item/material/armor_plating/insert)
	op("use_wirecutter", tool(TOOL_WIRECUTTER), wait(0), then(PROC_REF(wirecutter_used)))
	op("use_welder", tool(TOOL_WELDER), wait(0), costs(RES_FUEL, 0), then(PROC_REF(welder_used)))

/obj/item/material/armor_plating/insert/proc/wirecutter_used(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You split the plate down the middle, and joint it at the elbow."))
	user.drop_from_inventory(src)
	var/obj/item/clothing/accessory/material/makeshift/armguards/new_armor = new(null, src.material.name)
	user.put_in_hands(new_armor)
	replace_with(src, new_armor)
	return OP_OK

// Used to craft the makeshift helmet
/obj/item/clothing/head/helmet/bucket
	name = "bucket"
	desc = "It's a bucket with a large hole cut into it.  You could wear it on your head and look really stupid."
	icon_state = "bucket"

/obj/item/clothing/head/helmet/bucket/wood
	name = "wooden bucket"
	icon_state = "woodbucket"

CAPABILITIES(/obj/item/clothing/head/helmet/bucket)
	configure(atom_rules(armor_spec = "melee=5"))
	configure(item_worn(hides = HIDEEARS|HIDEEYES|BLOCKHAIR))
	op("bucket_helmet_material", item(/obj/item/stack/material), label("Reinforce"), then(PROC_REF(bucket_helmet_material)))

/// Old attackby: two sheets of material make a makeshift helmet.
/obj/item/clothing/head/helmet/bucket/proc/bucket_helmet_material(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/stack/material/S = A.held
	if(S.use(2))
		to_chat(user, span_notice("You apply some [S.material.use_name] to \the [src].  Hopefully it'll make the makeshift helmet stronger."))
		var/obj/item/clothing/head/helmet/material/makeshift/helmet = new(null, S.material.name)
		user.put_in_hands(helmet)
		consume(src, user)
		return OP_PASS
	to_chat(user, span_warning("You don't have enough material to build a helmet!"))
	return OP_PASS

/obj/item/clothing/head/helmet/material
	name = "helmet"
	default_material = MAT_STEEL

CAPABILITIES(/obj/item/clothing/head/helmet/material)
	configure(item_worn(hides = HIDEEARS|HIDEEYES|BLOCKHAIR))

/obj/item/clothing/head/helmet/material/makeshift
	name = "bucket"
	desc = "A bucket with plating applied to the outside.  Very crude, but could potentially be rather protective, if \
	it was plated with something strong."
	icon_state = "material_armor_makeshift"

/obj/item/clothing/head/helmet/material/makeshift/durasteel
	default_material = MAT_DURASTEEL

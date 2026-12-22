/datum/material/wisp
	name = MAT_WISP
	icon_colour = "#F13C00"
	stack_type = /obj/item/stack/material/wisp
	icon_base = "solid"
	icon_reinf = "reinf_mesh"
	toughness = 15
	weight = 10
	ignition_point = T0C+600
	heat_resistance = 20.6
	opacity = 0.5
	reflectivity = 30
	supply_conversion_value = 6
	conductivity = 2

/obj/item/stack/material/wisp
	name = "Strange Wisp"
	desc = "The by-product of mob grinding."
	icon = 'icons/obj/crafting.dmi'
	icon_state = "wisp"
	default_type = MAT_WISP
	no_variants = FALSE
	pass_color = TRUE
	strict_color_stacking = TRUE

/datum/material/frostscale
	name = MAT_FROSCALE
	icon_colour = "#0000CC"
	stack_type = /obj/item/stack/material/frostscale
	icon_base = "solid"
	icon_reinf = "reinf_mesh"
	toughness = 125
	weight = 50
	ignition_point = T0C+20
	heat_resistance = 1.6
	opacity = 0.5
	reflectivity = 0
	supply_conversion_value = 8
	conductivity = 2

/obj/item/stack/material/frostscale
	name = "Frost Scale"
	desc = "The by-product of mob grinding."
	icon = 'icons/obj/crafting.dmi'
	icon_state = "scale"
	color = "#0000CC"
	default_type = MAT_FROSCALE
	no_variants = FALSE
	pass_color = TRUE
	strict_color_stacking = TRUE

/datum/material/crystalscale
	name = MAT_CRYSCALE
	icon_colour = "#006633"
	stack_type = /obj/item/stack/material/crystalscale
	icon_base = "solid"
	icon_reinf = "reinf_mesh"
	toughness = 125
	weight = 10
	radiation_resistance = 25 //less then lead because it's lighter then lead.
	opacity = 0.25
	reflectivity = 0.6
	supply_conversion_value = 4
	conductivity = 2

/obj/item/stack/material/crystalscale
	name = "Crystak Scale"
	desc = "The by-product of mob grinding."
	icon = 'icons/obj/crafting.dmi'
	icon_state = "scale"
	color = "#006633"
	default_type = MAT_CRYSCALE
	no_variants = FALSE
	pass_color = TRUE
	strict_color_stacking = TRUE

/datum/material/dreamscale
	name = MAT_DREAMSCALE
	icon_colour = "#006633"
	stack_type = /obj/item/stack/material/dreamscale
	icon_base = "solid"
	icon_reinf = "reinf_mesh"
	toughness = 100
	weight = 30
	ignition_point = T0C+200
	heat_resistance = 10.6
	reflectivity = 0.3
	supply_conversion_value = 1

/obj/item/stack/material/dreamscale
	name = "Dream Scale"
	desc = "The by-product of mob grinding."
	icon = 'icons/obj/crafting.dmi'
	icon_state = "scale"
	default_type = MAT_DREAMSCALE
	no_variants = FALSE
	pass_color = TRUE
	strict_color_stacking = TRUE

/datum/material/shellchitin
	name = MAT_SHELLCHITIN
	icon_colour = "#006633"
	stack_type = /obj/item/stack/material/shellchitin
	icon_base = "solid"
	icon_reinf = "reinf_mesh"
	toughness = 125
	weight = 70
	ignition_point = T0C+300
	heat_resistance = 15.6
	reflectivity = 0
	supply_conversion_value = 1

/obj/item/stack/material/shellchitin
	name = "Shell Chitin"
	desc = "The by-product of mob grinding."
	icon = 'icons/obj/crafting.dmi'
	icon_state = "shell"
	default_type = MAT_SHELLCHITIN
	no_variants = FALSE
	pass_color = TRUE
	strict_color_stacking = TRUE
	// Mob-grinding by-product with no autolathe design — crafted, not lathe-printed.
	exotic_no_autolathe_reprint = TRUE

//Putting this here for now because in intial PRs, I enjoy making/altering as few files as possible.
//Solar ray stuff
/obj/item/clothing/suit/armor/firecloak
	name = "solar cloak"
	desc = "A strange cloak made from remnants of solar rays."
	icon = 'icons/inventory/accessory/item.dmi'
	icon_state = "seccloak"
	color = "#F13C00"

CAPABILITIES(/obj/item/clothing/suit/armor/firecloak)
	configure(atom_rules(armor_spec = "melee=40;bullet=30;laser=30;energy=10;bomb=10"))
	configure(item_worn(covers = UPPER_TORSO|LOWER_TORSO|LEGS|ARMS))
	configure(item_protection(cold_parts = UPPER_TORSO|LOWER_TORSO|LEGS|ARMS))

/obj/item/clothing/suit/armor/firecloak/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(istype(damage_source, /obj/item/projectile))
		return FALSE
	if(attacker && attacker != user)
		shoot_fire(attacker)
	else
		return FALSE

/obj/item/clothing/suit/armor/firecloak/proc/shoot_fire(mob/target) as null
	var/obj/item/projectile/P = new /obj/item/projectile/fire(get_turf(src))
	P.launch_projectile(target, BP_TORSO, src)

/obj/item/material/sword/rapier/solar
	name = "solar rapier"
	desc = "A slender, fancy and sharply pointed sword, wisps of fire swirling around it."
	icon_state = "rapier"
	item_state = "rapier"
	applies_material_colour = 0
	force_divisor = 0.50
	color = "#F13C00"

CAPABILITIES(/obj/item/material/sword/rapier/solar)
	configure(item_worn(slots = SLOT_BELT))

/obj/item/material/sword/rapier/solar/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text)
	. = ..()
	target.adjust_fire_stacks(10)
	target.ignite_mob()

//Icicle
/obj/item/gun/energy/icelauncher
	name = "Strange Pistol"
	desc = "A homemade and somehow functional icicle launcher."
	icon = 'icons/obj/gun.dmi'
	icon_state = "ziplas"
	item_state = "ziplas"
	color = "#0000CC"
	w_class = ITEMSIZE_SMALL
	charge_cost = 300 //You got 5 shot
	battery_lock = 1
	projectile_type = /obj/item/projectile/icicle //But it hurts a lot
	cell_type = /obj/item/cell/device/weapon

CAPABILITIES(/obj/item/gun/energy/icelauncher)
	configure(item_worn(slots = SLOT_BELT|SLOT_BACK))

/obj/item/clothing/shoes/boots/frost
	name = "frost boots"
	desc = "Handmade boots of scavanged bits."
	icon_state = "winterboots"
	color = "#0000CC"
	snow_speed = -1

CAPABILITIES(/obj/item/clothing/shoes/boots/frost)
	configure(item_tooling(climbing = TRUE))
	configure(item_worn(flags = NOSLIP))
	configure(item_protection(cold_parts = FEET, min_cold = SHOE_MIN_COLD_PROTECTION_TEMPERATURE, heat_parts = FEET, max_heat = SHOE_MAX_HEAT_PROTECTION_TEMPERATURE))

//Turtle
/obj/item/material/twohanded/sledgehammer/gravity
	name = "Gravity Sledgehammer"
	desc = "A sledgehammer in bits of a gravity turtle's shell."
	unwielded_force_divisor = 0.25
	force_divisor = 0.40 //
	dulled_divisor = 0.80	//Still metal on a stick
	w_class = ITEMSIZE_LARGE
	force_wielded = 25
	applies_material_colour = 1

CAPABILITIES(/obj/item/material/twohanded/sledgehammer/gravity)
	configure(item_worn(slots = SLOT_BACK))

/obj/item/material/twohanded/sledgehammer/gravity/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text)
	. = ..()
	var/atom/target_zone = get_edge_target_turf(user,get_dir(user, target))
	if(!target.anchored)
		target.throw_at(target_zone, 6, 2, user, FALSE)
	user.visible_message(span_warning("\The [src] discharges with a thunderous boom!"))
	play_sfx(src, SFX_WEAPONS_RESONATOR_BLAST)

//Eel stuff
/obj/item/material/twohanded/fireaxe/scythe/harvester
	name = "Scaled Scythe"
	desc = "A scythe cladded in dream eel scales, allowing for better defense at the cost of offense."
	force_wielded = 18
	force_divisor = 0.3 // 18 with hardness 60 (steel)
	unwielded_force_divisor = 0.10
	var/defend_chance = 50 as num
	var/projectile_parry_chance = 50 as num

/obj/item/clothing/suit/armor/alien/dreamercloak
	name = "Dreamer Cloak"
	desc = "A strange cloak, something about it feels off."
	icon = 'icons/inventory/accessory/item.dmi'
	icon_state = "seccloak" //custom sprite for this for sure.
	block_chance = 35

CAPABILITIES(/obj/item/clothing/suit/armor/alien/dreamercloak)
	configure(atom_rules(armor_spec = ""))
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = -0.5)))

//uggg, why isnt this apart of the base material melee weapons
/obj/item/material/twohanded/fireaxe/scythe/harvester/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(.)
		return .
	if(default_parry_check(user, attacker, damage_source) && prob(defend_chance))
		act_message(user, src, others = span_danger("%U% parries [attack_text] with %T%!"))
		return 1
	if(unique_parry_check(user, attacker, damage_source) && prob(projectile_parry_chance))
		act_message(user, src, others = span_danger("%U% deflects [attack_text] with %T%!"))
		return 1

	return 0

/obj/item/clothing/gloves/toxinregen
	name = "purging gloves"
	desc = "A pair of gloves with a small storage of green liquid on the outside.  On the inside, a a hypodermic needle can be seen \
	on each glove."
	icon_state = "regen"
	item_state = "graygloves"

/obj/item/clothing/gloves/toxinregen/equipped(mob/user, slot as text)
	var/mob/living/carbon/human/H = ishuman(wearer) ? wearer : null
	if(H && H.get_equipped_item(SLOT_ID_GLOVES) == src)
		if(H.can_feel_pain())
			to_chat(H, span_danger("You feel a stabbing sensation in your hands as you slide \the [src] on!"), type = MESSAGE_TYPE_WARNING)
			H.custom_pain("You feel a sharp pain in your hands!",1)
	..()

/obj/item/clothing/gloves/toxinregen/dropped(mob/user, equipping as num, slot as text)
	var/mob/living/carbon/human/H = ishuman(wearer) ? wearer : null
	if(H)
		if(H.can_feel_pain())
			to_chat(H, span_danger("You feel the hypodermic needles as you slide \the [src] off!"), type = MESSAGE_TYPE_WARNING)
			H.custom_pain("Your hands hurt like hell!",1)
	..()

/// TRUE while worn (equipped() sets it): the slow step purges the wearer's toxins; taken off, it parks.
/obj/item/clothing/gloves/toxinregen/var/tmp/purging = FALSE as num

CAPABILITIES(/obj/item/clothing/gloves/toxinregen)
	configure(item_protection(siemens = 0, cold_parts = HANDS, min_cold = GLOVES_MIN_COLD_PROTECTION_TEMPERATURE, heat_parts = HANDS, max_heat = GLOVES_MAX_HEAT_PROTECTION_TEMPERATURE))
	every(2 SECONDS, then(PROC_REF(purge_step)), when = nameof(purging))

/// Works every 2 s while worn.
/obj/item/clothing/gloves/toxinregen/proc/purge_step(datum/act/A) as null
	var/mob/living/carbon/human/H = ishuman(wearer) ? wearer : null
	if(!H || H.get_equipped_item(SLOT_ID_GLOVES) != src)
		set_purging(FALSE)
		return
	if(!H || H.stat == DEAD || nutrition_of(H) <= 10)
		return
	H.mend(TREAT_ANTITOXIN, 0.5) // organic tag: synthetic bodies are unaffected

/obj/item/clothing/gloves/toxinregen/equipped(mob/user, slot as text)
	. = ..()
	if(ismob(wearer))
		set_purging(TRUE)

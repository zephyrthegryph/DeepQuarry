/obj/item/mecha_parts/mecha_equipment/weapon/ballistic/mortar
	name = "\improper HEP RC 4 \"Skyfall\""
	desc = "A Hephaestus exosuit-mounted mortar for use on planetary-or-similar bodies."
	icon_state = "mecha_mortar"
	equip_cooldown = 30
	fire_sound = SFX_WEAPONS_GUNSHOT_CANNON
	fire_volume = 100
	projectiles = 3
	deviation = 0.6
	projectile = /obj/item/projectile/arc/fragmentation/mortar
	projectile_energy_cost = 600

	step_delay = 2

/obj/item/mecha_parts/mecha_equipment/weapon/ballistic/mortar/action_checks(atom/target)
	var/turf/MT = get_turf(chassis)
	var/turf/TT = get_turf(target)
	if(!MT.is_outdoors() || !TT.is_outdoors())
		to_chat(chassis?.slot_item(MECHA_SLOT_PILOT), span_notice("\The [src]'s control system prevents you from firing due to a blocked firing arc."))
		return 0
	return ..()

/obj/item/mecha_parts/mecha_equipment/weapon/ballistic/mortar/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This weapon cannot be fired indoors, underground, or on-station.") + additional_information)

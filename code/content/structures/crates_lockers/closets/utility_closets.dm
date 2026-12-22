/* Utility Closets
 * Contains:
 *		Emergency Closet
 *		Fire Closet
 *		Tool Closet
 *		Radiation Closet
 *		Bombsuit Closet
 *		Hydrant
 *		First Aid
 */

/*
 * Emergency Closet
 */
/obj/structure/closet/emcloset
	name = "emergency closet"
	desc = "It's a storage unit for emergency breathmasks and O2 tanks."
	closet_appearance_type = /datum/decl/closet_appearance/oxygen

CAPABILITIES(/obj/structure/closet/emcloset)
	rolls(nameof(starts_with), PROC_REF(roll_starts_with))

/// Rolled before init (rolls()): one of four emergency kits.
/obj/structure/closet/emcloset/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	var/static/list/kits = list(
		"small" = list(
			/obj/item/storage/toolbox/emergency,
			/obj/item/tank/emergency/oxygen = 2,
			/obj/item/clothing/mask/breath = 2,
			/obj/item/clothing/suit/space/emergency = 2,
			/obj/item/clothing/head/helmet/space/emergency = 2,
			/obj/item/suit_cooling_unit/emergency = 2),
		"aid" = list(
			/obj/item/storage/toolbox/emergency,
			/obj/item/storage/firstaid/o2,
			/obj/item/tank/emergency/oxygen/engi = 2,
			/obj/item/clothing/mask/breath = 2,
			/obj/item/clothing/suit/space/emergency = 2,
			/obj/item/clothing/head/helmet/space/emergency = 2,
			/obj/item/suit_cooling_unit/emergency = 2),
		"tank" = list(
			/obj/item/storage/toolbox/emergency,
			/obj/item/tank/emergency/oxygen/double = 2,
			/obj/item/clothing/mask/breath = 2,
			/obj/item/clothing/suit/space/emergency = 2,
			/obj/item/clothing/head/helmet/space/emergency = 2,
			/obj/item/suit_cooling_unit = 2),
		"both" = list(
			/obj/item/storage/toolbox/emergency,
			/obj/item/storage/firstaid/o2,
			/obj/item/tank/emergency/oxygen/double = 2,
			/obj/item/clothing/mask/breath = 2,
			/obj/item/clothing/suit/space/emergency = 2,
			/obj/item/clothing/head/helmet/space/emergency = 2,
			/obj/item/suit_cooling_unit = 2))
	var/list/kit = kits[R.weighted(list("small" = 55, "aid" = 25, "tank" = 10, "both" = 10))]
	return kit.Copy() // the closet's own starts_with

/obj/structure/closet/emcloset/legacy
	starts_with = list(
		/obj/item/tank/oxygen,
		/obj/item/clothing/mask/gas/clear)

/*
 * Fire Closet
 */
/obj/structure/closet/firecloset
	name = "fire-safety closet"
	desc = "It's a storage unit for fire-fighting supplies."
	closet_appearance_type = /datum/decl/closet_appearance/oxygen/fire

	starts_with = list(
		/obj/item/clothing/suit/fire,
		/obj/item/clothing/mask/gas/clear,
		/obj/item/tank/oxygen/red,
		/obj/item/extinguisher,
		/obj/item/clothing/head/hardhat/red)
	var/add_emergency_toolbox = TRUE as num

/obj/structure/closet/firecloset/full
	starts_with = list(
		/obj/item/clothing/suit/fire,
		/obj/item/clothing/mask/gas/clear,
		/obj/item/flashlight,
		/obj/item/tank/oxygen/red,
		/obj/item/extinguisher,
		/obj/item/clothing/head/hardhat/red)

/obj/structure/closet/firecloset/full/generated_station
	starts_with = list()
	add_emergency_toolbox = FALSE

/obj/structure/closet/firecloset/full/double
	starts_with = list(
		/obj/item/clothing/suit/fire = 2,
		/obj/item/clothing/mask/gas/clear = 2,
		/obj/item/flashlight = 2,
		/obj/item/tank/oxygen/red = 2,
		/obj/item/extinguisher = 2,
		/obj/item/clothing/head/hardhat/red = 2)

/obj/structure/closet/firecloset/full/atmos
	name = "atmos fire-safety closet"
	desc = "It's a storage unit for atmospheric fire-fighting supplies."
	closet_appearance_type = /datum/decl/closet_appearance/oxygen/fire/atmos

	starts_with = list(
		/obj/item/clothing/suit/fire/heavy,
		/obj/item/tank/oxygen/red,
		/obj/item/extinguisher/atmo,
		/obj/item/flashlight,
		/obj/item/clothing/head/hardhat/firefighter/atmos)

/*
 * Tool Closet
 */
/obj/structure/closet/toolcloset
	name = "tool closet"
	desc = "It's a storage unit for tools."
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/engineering/tools

CAPABILITIES(/obj/structure/closet/toolcloset)
	rolls(nameof(starts_with), PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/toolcloset/proc/roll_starts_with(datum/roller/R) /*returns: path|list(path)|list(path = num)*/
	. = islist(starts_with) ? list() + starts_with : starts_with
	. = list()
	if(R.chance(40))
		. += /obj/item/clothing/suit/storage/hazardvest
	if(R.chance(70))
		. += /obj/item/flashlight
	if(R.chance(70))
		. += /obj/item/tool/screwdriver
	if(R.chance(70))
		. += /obj/item/tool/wrench
	if(R.chance(70))
		. += /obj/item/weldingtool
	if(R.chance(70))
		. += /obj/item/tool/crowbar
	if(R.chance(70))
		. += /obj/item/tool/wirecutters
	if(R.chance(70))
		. += /obj/item/t_scanner
	if(R.chance(20))
		. += /obj/item/storage/belt/utility
	if(R.chance(30))
		. += /obj/item/stack/cable_coil/random
	if(R.chance(30))
		. += /obj/item/stack/cable_coil/random
	if(R.chance(30))
		. += /obj/item/stack/cable_coil/random
	if(R.chance(20))
		. += /obj/item/multitool
	if(R.chance(5))
		. += /obj/item/clothing/gloves/yellow
	if(R.chance(40))
		. += /obj/item/clothing/head/hardhat
	if(R.chance(30))
		. += VARIANT(/obj/item/reagent_containers/spray/windowsealant)

/*
 * Radiation Closet
 */
/obj/structure/closet/radiation
	name = "radiation suit closet"
	desc = "It's a storage unit for rad-protective suits."
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/engineering/tools/radiation

	starts_with = list(
		/obj/item/clothing/suit/radiation = 2,
		/obj/item/clothing/head/radiation = 2,
		/obj/item/geiger = 2)

/*
 * Bombsuit closet
 */
/obj/structure/closet/bombcloset
	name = "\improper EOD closet"
	desc = "It's a storage unit for explosion-protective suits."
	closet_appearance_type = /datum/decl/closet_appearance/bomb

	starts_with = list(
		/obj/item/clothing/suit/bomb_suit,
		/obj/item/clothing/under/color/black,
		/obj/item/clothing/shoes/black,
		/obj/item/clothing/head/bomb_hood)

/obj/structure/closet/bombcloset/double
	starts_with = list(
		/obj/item/clothing/suit/bomb_suit = 2,
		/obj/item/clothing/under/color/black = 2,
		/obj/item/clothing/shoes/black = 2,
		/obj/item/clothing/head/bomb_hood = 2)

/obj/structure/closet/bombclosetsecurity
	name = "\improper EOD closet"
	desc = "It's a storage unit for explosion-protective suits."
	closet_appearance_type = /datum/decl/closet_appearance/bomb/security

	starts_with = list(
		/obj/item/clothing/suit/bomb_suit/security,
		/obj/item/clothing/under/rank/security,
		VARIANT(/obj/item/clothing/shoes/brown),
		/obj/item/clothing/head/bomb_hood/security)

/*
 * Hydrant
 */
/obj/structure/closet/hydrant //wall mounted fire closet
	name = "fire-safety closet"
	desc = "It's a storage unit for fire-fighting supplies."
	icon = 'icons/obj/closets/bases/wall.dmi'
	closet_appearance_type = /datum/decl/closet_appearance/wall/hydrant
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	anchored = TRUE
	density = FALSE
	wall_mounted = 1
	store_mobs = 0

	starts_with = list(
		/obj/item/clothing/suit/fire/firefighter,
		/obj/item/clothing/mask/gas/clear,
		/obj/item/flashlight,
		/obj/item/tank/oxygen/red,
		/obj/item/extinguisher,
		/obj/item/clothing/head/hardhat/red)

/*
 * First Aid
 */
/obj/structure/closet/medical_wall //wall mounted medical closet
	name = "first-aid closet"
	desc = "It's wall-mounted storage unit for first aid supplies."
	icon = 'icons/obj/closets/bases/wall.dmi'
	closet_appearance_type = /datum/decl/closet_appearance/wall/medical
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	anchored = TRUE
	density = FALSE
	wall_mounted = 1
	store_mobs = 0


CAPABILITIES(/obj/structure/closet/firecloset)
	initial_contents(/obj/item/storage/toolbox/emergency, when = nameof(add_emergency_toolbox))

CAPABILITIES(/obj/structure/closet/hydrant)
	initial_contents(/obj/item/storage/toolbox/emergency)

/obj/structure/closet/shuttleemerg //wall mounted fire closet
	name = "emergency repairs closet"
	desc = "It's a storage unit for emergency repair supplies."
	closet_appearance_type = /datum/decl/closet_appearance/wall/autolok/shuttleemerg
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	anchored = 1
	density = 0
	wall_mounted = 1

	starts_with = list(
		/obj/item/module/power_control,
		/obj/item/storage/toolbox/mechanical ,
		/obj/item/flashlight,
		/obj/item/tank/oxygen/red,
		/obj/item/storage/briefcase/inflatable,
		/obj/item/clothing/head/helmet/space/emergency,
		/obj/item/clothing/suit/space/emergency)

/obj/structure/closet/medical
	name = "medical supply closet"
	desc = "May or may not contain medical junk."
	closet_appearance_type = /datum/decl/closet_appearance/medical_yw

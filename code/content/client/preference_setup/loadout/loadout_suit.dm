/datum/gear/suit/pcarrier // No protection until inserted with plates, purely for cosmetic purposes.
	display_name = "Plate Carrier selection"
	path = /obj/item/clothing/suit/armor/pcarrier
	allowed_roles = list(JOB_HEAD_OF_SECURITY, JOB_WARDEN, JOB_DETECTIVE, JOB_SECURITY_OFFICER, JOB_PATHFINDER, JOB_FIELD_MEDIC, JOB_PILOT, JOB_EXPLORER)
	cost = 2

/datum/gear/suit/pcarrier/New()
	..()
	var/list/pcarriers /*: list(text = path) */ = list(
	"Black Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier,
	"Navy Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/navy,
	"Blue Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/blue,
	"Light Blue Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/press,
	"Green Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/green,
	"Tan Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/tan,
	"Alternate Black Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/modarm,
	"Alternate Tan Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/modarm/tan,
	"Alternate Green Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/modarm/green,
	"Alternate Navy Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/modarm/blue,
	"Alternate Light Blue Plate Carrier" = /obj/item/clothing/suit/armor/pcarrier/modarm/lightblue
	)
	var/path_tweak = new /datum/gear_tweak/path(pcarriers) // gear_tweaks is SHARED (_gear.dm): a plain tweak list, not an owned roster
	rel_add(src, nameof(gear_tweaks), path_tweak)


/datum/gear/suit/winterhood
	display_name = "Winter Hood"
	path = /obj/item/clothing/head/hood/winter
	cost = 0

/datum/gear/suit/martianminer
	display_name = "Martian Miner Coat"
	path = /obj/item/clothing/suit/storage/vest/martian_miner/unarmored
	cost = 1

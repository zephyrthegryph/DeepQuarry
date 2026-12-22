/obj/structure/closet/secure_closet/captains
	name = "site manager's locker"
	req_access = list(ACCESS_CAPTAIN)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/command

	starts_with = list(
		/obj/item/storage/backpack/dufflebag/captain,
		/obj/item/clothing/head/helmet,
		/obj/item/clothing/suit/storage/vest,
		/obj/item/cartridge/captain,
		/obj/item/storage/lockbox/medal,
		/obj/item/radio/headset/heads/captain,
		/obj/item/radio/headset/alt/heads/captain,
		/obj/item/radio/headset/earbud/heads/captain,
		/obj/item/gun/energy/gun,
		/obj/item/melee/telebaton,
		/obj/item/flash,
		/obj/item/storage/box/ids)


/obj/structure/closet/secure_closet/hop
	name = "head of personnel's locker"
	req_access = list(ACCESS_HOP)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/command/hop

	starts_with = list(
		/obj/item/clothing/suit/storage/vest,
		/obj/item/clothing/head/helmet,
		/obj/item/cartridge/hop,
		/obj/item/radio/headset/heads/hop,
		/obj/item/radio/headset/alt/heads/hop,
		/obj/item/radio/headset/earbud/heads/hop,
		/obj/item/storage/box/ids = 2,
		/obj/item/gun/energy/gun/compact,
		/obj/item/storage/box/commandkeys,
		/obj/item/storage/box/servicekeys,
		/obj/item/flash,
		/obj/item/storage/box/monkeycubes/pets/NT_standard,
		/obj/item/storage/box/monkeycubes/pets/NT_special)

/obj/structure/closet/secure_closet/hop2
	name = "head of personnel's attire"
	req_access = list(ACCESS_HOP)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/command/hop

	starts_with = list(
		VARIANT(/obj/item/clothing/under/rank/head_of_personnel),
		/obj/item/clothing/under/dress/dress_hop,
		/obj/item/clothing/under/dress/dress_hr,
		/obj/item/clothing/under/lawyer/female,
		/obj/item/clothing/under/lawyer/black,
		/obj/item/clothing/under/lawyer/black/skirt,
		/obj/item/clothing/under/lawyer/red,
		/obj/item/clothing/under/lawyer/red/skirt,
		/obj/item/clothing/under/lawyer/oldman,
		VARIANT(/obj/item/clothing/under/rank/neo_hop),
		VARIANT(/obj/item/clothing/under/rank/neo_hop_skirt),
		VARIANT(/obj/item/clothing/under/rank/neo_hop_parade_masc),
		VARIANT(/obj/item/clothing/under/rank/neo_hop_parade_fem),
		VARIANT(/obj/item/clothing/under/rank/neo_hop_turtle),
		VARIANT(/obj/item/clothing/under/rank/neo_hop_turtle_skirt),
		/obj/item/clothing/under/rank/neo_gorka/command,
		VARIANT(/obj/item/clothing/suit/storage/toggle/labcoat/neo_hopformal),
		VARIANT(/obj/item/clothing/suit/storage/toggle/labcoat/neo_civ_dep),
		VARIANT(/obj/item/clothing/shoes/brown),
		/obj/item/clothing/shoes/black,
		/obj/item/clothing/shoes/laceup,
		/obj/item/clothing/shoes/laceup/brown,
		/obj/item/clothing/shoes/white,
		VARIANT(/obj/item/clothing/under/rank/head_of_personnel_whimsy),
		/obj/item/clothing/head/caphat/hop,
		/obj/item/clothing/under/suit_jacket/teal,
		/obj/item/clothing/under/suit_jacket/teal/skirt,
		/obj/item/clothing/glasses/sunglasses,
		/obj/item/clothing/suit/storage/hooded/wintercoat/hop,
		/obj/item/clothing/head/caphat/hop/beret,
		/obj/item/clothing/head/caphat/hop/beret/white)


/obj/structure/closet/secure_closet/hos
	name = "head of security's locker"
	req_access = list(ACCESS_HOS)
	grid_w = 8
	grid_h = 7 // was 2.6 * MOB_MEDIUM storage units
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/security/hos

	starts_with = list(
		/obj/item/clothing/head/helmet/HoS,
		/obj/item/clothing/head/helmet/HoS/hat,
		/obj/item/clothing/suit/storage/vest/hos,
		/obj/item/clothing/under/rank/head_of_security/jensen,
		/obj/item/clothing/under/rank/head_of_security/corp,
		/obj/item/clothing/suit/storage/vest/hoscoat/jensen,
		/obj/item/clothing/suit/storage/vest/hoscoat,
		/obj/item/clothing/head/helmet/dermal,
		/obj/item/cartridge/hos,
		/obj/item/radio/headset/heads/hos,
		/obj/item/radio/headset/alt/heads/hos,
		/obj/item/radio/headset/earbud/heads/hos,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/taperoll/police,
		/obj/item/shield/riot,
		/obj/item/shield/riot/tele,
		/obj/item/storage/box/holobadge/hos,
		/obj/item/clothing/accessory/badge/holo/hos,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/tool/crowbar/red,
		/obj/item/storage/box/flashbangs,
		/obj/item/storage/belt/security,
		/obj/item/flash,
		/obj/item/melee/baton/loaded,
		/obj/item/gun/magnetic/railgun/heater/pistol/hos,
		/obj/item/rcd_ammo/large,
		/obj/item/cell/device/weapon,
		/obj/item/clothing/accessory/holster/waist,
		/obj/item/melee/telebaton,
		/obj/item/clothing/head/beret/sec/corporate/hos,
		/obj/item/clothing/suit/storage/hooded/wintercoat/security,
		/obj/item/clothing/suit/storage/hooded/wintercoat/security/hos,
		/obj/item/clothing/shoes/boots/winter/security,
		/obj/item/flashlight/maglight,
		/obj/item/clothing/mask/gas/half,
		/obj/item/clothing/mask/gas/sechailer/swat/hos,
		/obj/item/clothing/accessory/bodycam)


CAPABILITIES(/obj/structure/closet/secure_closet/hos)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/hos/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(50))
		. += /obj/item/storage/backpack/security
	else
		. += /obj/item/storage/backpack/satchel/sec
	if(R.chance(50))
		. += /obj/item/storage/backpack/dufflebag/sec

/obj/structure/closet/secure_closet/warden
	name = "warden's locker"
	grid_w = 8
	grid_h = 6 // was 42 storage units
	req_access = list(ACCESS_ARMORY)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/security/warden

	starts_with = list(
		/obj/item/clothing/under/rank/security/aces,
		/obj/item/clothing/suit/storage/vest/aces,
		/obj/item/clothing/suit/storage/vest/warden,
		/obj/item/clothing/under/rank/warden,
		/obj/item/clothing/under/rank/warden/corp,
		/obj/item/clothing/suit/storage/vest/wardencoat,
		/obj/item/clothing/suit/storage/vest/wardencoat/alt,
		/obj/item/clothing/suit/storage/vest/wardencoat/alt2, // 
		/obj/item/clothing/head/helmet/dermal,
		/obj/item/clothing/head/helmet/warden,
		/obj/item/clothing/head/helmet/warden/hat,
		/obj/item/clothing/under/rank/neo_warden_red,
		/obj/item/clothing/under/rank/neo_warden_red_skirt,
		/obj/item/clothing/under/rank/neo_warden_blue,
		/obj/item/clothing/suit/storage/vest/wardencoat/neo_armsco_trench,
		/obj/item/clothing/suit/storage/vest/wardencoat/neo_bluewarden,
		/obj/item/clothing/suit/storage/vest/wardencoat/neo_warden_heavy,
		/obj/item/clothing/under/rank/neo_gorka/sec,
		/obj/item/cartridge/security,
		/obj/item/radio/headset/headset_sec,
		/obj/item/radio/headset/alt/headset_sec,
		/obj/item/radio/headset/earbud/headset_sec,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/taperoll/police,
		/obj/item/clothing/accessory/badge/holo/warden,
		/obj/item/storage/box/flashbangs,
		/obj/item/storage/belt/security,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/melee/baton/loaded,
		/obj/item/gun/energy/gun,
		/obj/item/cell/device/weapon,
		/obj/item/storage/box/holobadge,
		/obj/item/clothing/head/beret/sec/corporate/warden,
		/obj/item/clothing/suit/storage/hooded/wintercoat/security,
		/obj/item/clothing/shoes/boots/winter/security,
		/obj/item/flashlight/maglight,
		/obj/item/megaphone,
		/obj/item/clothing/mask/gas/sechailer/swat/warden,
		/obj/item/gun/projectile/revolvershotgun,
		/obj/item/ammo_magazine/m12gdrumjack/beanbag,
		/obj/item/ammo_magazine/m12gdrumjack/beanbag,
		/obj/item/ticket_printer,
		/obj/item/retail_scanner/security,
		/obj/item/clothing/accessory/bodycam

		)

CAPABILITIES(/obj/structure/closet/secure_closet/warden)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/warden/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(50))
		. += /obj/item/storage/backpack/security
	else
		. += /obj/item/storage/backpack/satchel/sec
	if(R.chance(50))
		. += /obj/item/storage/backpack/dufflebag/sec

/obj/structure/closet/secure_closet/security
	name = "security officer's locker"
	req_access = list(ACCESS_BRIG)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/security

	starts_with = list(
		/obj/item/clothing/suit/storage/vest/officer,
		/obj/item/clothing/head/helmet,
		/obj/item/clothing/mask/gas/sechailer/swat/officer,
		/obj/item/cartridge/security,
		/obj/item/radio/headset/headset_sec,
		/obj/item/storage/belt/security,
		/obj/item/flash,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/grenade/flashbang,
		/obj/item/melee/baton/loaded,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/taperoll/police,
		/obj/item/hailer,
		/obj/item/flashlight/flare,
		/obj/item/clothing/under/rank/security/corp,
		/obj/item/ammo_magazine/m45/rubber, // Removal, //it has been restored
		/obj/item/gun/energy/taser,
		/obj/item/cell/device/weapon,
		/obj/item/holowarrant,
		/obj/item/retail_scanner/security,
		/obj/item/clothing/glasses/hud/security,
		/obj/item/ticket_printer,
		/obj/item/gunbox/sec_officer,
		/obj/item/clothing/mask/gas/sechailer,
		/obj/item/flashlight/maglight)

CAPABILITIES(/obj/structure/closet/secure_closet/security)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/security/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(50))
		. += /obj/item/storage/backpack/security
	else
		. += /obj/item/storage/backpack/satchel/sec
	if(R.chance(50))
		. += /obj/item/storage/backpack/dufflebag/sec
	if(R.chance(30))
		. += /obj/item/poster/nanotrasen

CAPABILITIES(/obj/structure/closet/secure_closet/security/cargo)
	initial_contents(/obj/item/clothing/accessory/armband/cargo)
	initial_contents(/obj/item/encryptionkey/headset_cargo)

CAPABILITIES(/obj/structure/closet/secure_closet/security/engine)
	initial_contents(/obj/item/clothing/accessory/armband/engine)
	initial_contents(/obj/item/encryptionkey/headset_eng)

CAPABILITIES(/obj/structure/closet/secure_closet/security/science)
	initial_contents(/obj/item/clothing/accessory/armband/science)
	initial_contents(/obj/item/encryptionkey/headset_sci)

CAPABILITIES(/obj/structure/closet/secure_closet/security/med)
	initial_contents(/obj/item/clothing/accessory/armband/medblue)
	initial_contents(/obj/item/encryptionkey/headset_med)


/obj/structure/closet/secure_closet/detective
	name = "detective's cabinet"
	req_access = list(ACCESS_FORENSICS_LOCKERS)
	closet_appearance_type = /datum/decl/closet_appearance/cabinet/secure

	open_sound = SFX_EFFECTS_WOODEN_CLOSET_OPEN
	close_sound = SFX_EFFECTS_WOODEN_CLOSET_CLOSE

	starts_with = list(
		/obj/item/clothing/accessory/badge/holo/detective,
		/obj/item/clothing/gloves/forensic, //replaces black gloves
		/obj/item/gunbox,
		/obj/item/gunbox/stun,
		/obj/item/storage/belt/detective,
		/obj/item/storage/box/evidence,
		/obj/item/radio/headset/headset_sec,
		/obj/item/radio/headset/alt/headset_sec,
		/obj/item/radio/headset/earbud/headset_sec,
		/obj/item/clothing/suit/storage/vest/detective,
		/obj/item/taperoll/police,
		/obj/item/clothing/accessory/holster/armpit,
		/obj/item/flashlight/maglight,
		/obj/item/reagent_containers/food/drinks/flask/detflask,
		/obj/item/storage/briefcase/crimekit,
		/obj/item/taperecorder,
		/obj/item/storage/bag/detective,
		/obj/item/rectape/random = 3,
		/obj/item/retail_scanner/security,
		/obj/item/clothing/glasses/hud/security
		)

/obj/structure/closet/secure_closet/injection
	name = "lethal injections locker"
	req_access = list(ACCESS_CAPTAIN)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/courtroom

	starts_with = list(
		/obj/item/reagent_containers/syringe/ld50_syringe/choral = 2)

REGISTRY_MEMBERSHIP(/obj/structure/closet/secure_closet/brig, REGISTRY_BRIG_CLOSETS)

/obj/structure/closet/secure_closet/brig
	name = "brig locker"
	req_access = list(ACCESS_BRIG)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/brig
	anchored = TRUE
	var/id = null as text|null

	starts_with = list(
		/obj/item/clothing/under/color/prison,
		/obj/item/clothing/shoes/orange)

/obj/structure/closet/secure_closet/posters
	name = "morale storage"
	req_access = list(ACCESS_SECURITY)
	anchored = TRUE

	starts_with = list(
		/obj/item/poster/nanotrasen,
		/obj/item/poster/nanotrasen,
		/obj/item/poster/nanotrasen,
		/obj/item/poster/nanotrasen,
		/obj/item/poster/nanotrasen)

/obj/structure/closet/secure_closet/courtroom
	name = "courtroom locker"
	req_access = list(ACCESS_LAWYER)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/courtroom

	starts_with = list(
		VARIANT(/obj/item/clothing/shoes/brown),
		/obj/item/paper/Court = 3,
		/obj/item/pen,
		/obj/item/clothing/suit/judgerobe,
		VARIANT(/obj/item/clothing/head/powdered_wig),
		/obj/item/storage/briefcase)


/obj/structure/closet/secure_closet/wall
	name = "wall locker"
	req_access = list(ACCESS_SECURITY)
	closet_appearance_type = /datum/decl/closet_appearance/wall
	density = TRUE

	//too small to put a man in
	large = 0


/obj/structure/closet/secure_closet/hos
	name = "head of security's attire"
	req_access = list(ACCESS_HOS)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/security/hos
	grid_w = 8
	grid_h = 7 // was 2.5 * MOB_MEDIUM storage units
	starts_with = list(
		/obj/item/clothing/head/helmet/HoS,
		/obj/item/clothing/head/helmet/HoS/hat,
		/obj/item/clothing/suit/storage/vest/hos,
		/obj/item/clothing/under/rank/head_of_security/jensen,
		/obj/item/clothing/under/rank/head_of_security/corp,
		/obj/item/clothing/suit/storage/vest/hoscoat/jensen/alt,
		/obj/item/clothing/suit/storage/vest/hoscoat/jensen,
		/obj/item/clothing/suit/storage/vest/hoscoat,
		/obj/item/clothing/under/rank/neo_hos_red,
		/obj/item/clothing/under/rank/neo_hos_red_skirt,
		/obj/item/clothing/under/rank/neo_hos_blackred,
		/obj/item/clothing/under/rank/neo_hos_blackred_skirt,
		/obj/item/clothing/under/rank/neo_hos_parade,
		/obj/item/clothing/under/rank/neo_hos_parade_fem,
		/obj/item/clothing/under/rank/neo_hos_blue,
		/obj/item/clothing/under/rank/neo_hos_blackblue,
		/obj/item/clothing/under/rank/neo_hos_blackblue_skirt,
		/obj/item/clothing/under/rank/neo_hos_parade_blue,
		/obj/item/clothing/under/rank/neo_hos_parade_blue_fem,
		/obj/item/clothing/under/rank/neo_gorka/hos,
		VARIANT(/obj/item/clothing/suit/storage/toggle/labcoat/neo_hos_parade),
		VARIANT(/obj/item/clothing/suit/storage/toggle/labcoat/neo_hosformal_blue),
		/obj/item/clothing/suit/storage/vest/wardencoat/neo_armsco_trench,
		/obj/item/clothing/head/helmet/HoS/hat/blue,
		/obj/item/clothing/head/helmet/dermal,
		/obj/item/radio/headset/heads/hos,
		/obj/item/radio/headset/alt/heads/hos,
		/obj/item/radio/headset/earbud/heads/hos,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/storage/belt/security,
		/obj/item/clothing/accessory/holster/waist,
		/obj/item/clothing/head/beret/sec/corporate/hos,
// /obj/item/clothing/suit/storage/hooded/wintercoat/security,
		/obj/item/clothing/suit/storage/hooded/wintercoat/security/hos,
		/obj/item/clothing/shoes/boots/winter/security,
		/obj/item/clothing/mask/gas/sechailer/swat/hos,
		/obj/item/clothing/mask/gas/half,
		/obj/item/clothing/head/helmet/HoS/hat/red,
		/obj/item/clothing/suit/storage/vest/hoscoat/neo_hos_parade_jacket,
		VARIANT(/obj/item/clothing/accessory/poncho/roles/cloak/neo_pcloak))

/obj/structure/closet/secure_closet/hos2
	name = "head of security's gear"
	req_access = list(ACCESS_HOS)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/security/hos
	grid_w = 8
	grid_h = 7 // was 2.5 * MOB_MEDIUM storage units
	starts_with = list(
		/obj/item/cartridge/hos,
		/obj/item/taperoll/police,
		/obj/item/shield/riot/tele,
		/obj/item/storage/box/holobadge/hos,
		/obj/item/clothing/accessory/badge/holo/hos,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/tool/crowbar/red,
		/obj/item/storage/box/flashbangs,
		/obj/item/flash,
		/obj/item/melee/baton/loaded,
//		/obj/item/storage/secure/briefcase/nsfw_pack_hos,
//YW Removal,
		/obj/item/gun/projectile/caseless/prototype/loaded,
		/obj/item/ammo_magazine/m5mmcaseless,
		/obj/item/gun/energy/x01,
		/obj/item/cell/device/weapon,
		/obj/item/melee/telebaton,
// /obj/item/clothing/head/beret/sec/corporate/hos,
// /obj/item/clothing/suit/storage/hooded/wintercoat/security,
// /obj/item/clothing/shoes/boots/winter/security,
		/obj/item/ticket_printer,
		/obj/item/gun/energy/taser,
		/obj/item/flashlight/maglight,
		/obj/item/personal_shield_generator/security/loaded)

//Custom NT Security Lockers, Only found at central command
/obj/structure/closet/secure_closet/nanotrasen_security
	name = "NanoTrasen security officer's locker"
	req_access = list(ACCESS_BRIG)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/nanotrasen/security
	grid_w = 8
	grid_h = 9 // was 3.5 * MOB_MEDIUM storage units
	starts_with = list(
		/obj/item/clothing/suit/storage/vest/nanotrasen,
		/obj/item/clothing/head/helmet,
		/obj/item/cartridge/security,
		/obj/item/radio/headset/headset_sec,
		/obj/item/radio/headset/alt/headset_sec,
		/obj/item/radio/headset/earbud/headset_sec,
		/obj/item/storage/belt/security,
		/obj/item/flash,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/grenade/flashbang,
		/obj/item/melee/baton/loaded,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/taperoll/police,
		/obj/item/hailer,
		/obj/item/flashlight/flare,
		/obj/item/clothing/accessory/storage/black_vest,
		/obj/item/gun/energy/taser,
		/obj/item/cell/device/weapon,
		/obj/item/flashlight/maglight,
		/obj/item/clothing/head/soft/nanotrasen,
		/obj/item/clothing/head/beret/nanotrasen,
		/obj/item/clothing/under/nanotrasen/security,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/shoes/boots/jackboots,
		/obj/item/clothing/shoes/boots/jackboots/toeless)

CAPABILITIES(/obj/structure/closet/secure_closet/nanotrasen_security)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/nanotrasen_security/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(25))
		. += /obj/item/storage/backpack/security
	else
		. += /obj/item/storage/backpack/satchel/sec
	if(R.chance(75))
		. += /obj/item/storage/backpack/dufflebag/sec

/obj/structure/closet/secure_closet/nanotrasen_commander
	name = "NanoTrasen commander's locker"
	req_access = list(ACCESS_BRIG)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/nanotrasen/commander
	grid_w = 8
	grid_h = 9 // was 3.5 * MOB_MEDIUM storage units
	starts_with = list(
		/obj/item/clothing/head/helmet/HoS,
		/obj/item/clothing/suit/storage/vest/hos,
		/obj/item/clothing/under/rank/head_of_security/jensen,
		/obj/item/clothing/suit/storage/vest/hoscoat/jensen/alt,
		/obj/item/clothing/suit/storage/vest/hoscoat/jensen,
		/obj/item/clothing/suit/storage/vest/hoscoat,
		/obj/item/clothing/head/helmet/dermal,
		/obj/item/cartridge/hos,
		/obj/item/radio/headset/heads/hos,
		/obj/item/radio/headset/alt/heads/hos,
		/obj/item/radio/headset/earbud/heads/hos,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/taperoll/police,
		/obj/item/shield/riot,
		/obj/item/shield/riot/tele,
		/obj/item/storage/box/holobadge/hos,
		/obj/item/clothing/accessory/badge/holo/hos,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/tool/crowbar/red,
		/obj/item/storage/box/flashbangs,
		/obj/item/storage/belt/security,
		/obj/item/flash,
		/obj/item/melee/baton/loaded,
		/obj/item/gun/energy/gun,
		/obj/item/cell/device/weapon,
		/obj/item/clothing/accessory/holster/waist,
		/obj/item/melee/telebaton,
		/obj/item/clothing/head/beret/sec/corporate/hos,
		/obj/item/flashlight/maglight,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/shoes/boots/jackboots,
		/obj/item/clothing/shoes/boots/jackboots/toeless,
		/obj/item/clothing/under/nanotrasen/security/commander)

CAPABILITIES(/obj/structure/closet/secure_closet/nanotrasen_commander)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/nanotrasen_commander/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(25))
		. += /obj/item/storage/backpack/security
	else
		. += /obj/item/storage/backpack/satchel/sec
	if(R.chance(75))
		. += /obj/item/storage/backpack/dufflebag/sec

/obj/structure/closet/secure_closet/nanotrasen_warden
	name = "NanoTrasen warden's locker"
	req_access = list(ACCESS_BRIG)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/nanotrasen/warden
	grid_w = 8
	grid_h = 9 // was 3.5 * MOB_MEDIUM storage units
	starts_with = list(
		/obj/item/clothing/suit/storage/vest/warden,
		/obj/item/clothing/under/nanotrasen/security/warden,
		/obj/item/clothing/suit/storage/vest/wardencoat/alt,
		/obj/item/clothing/suit/storage/vest/wardencoat/alt2,
		/obj/item/clothing/head/helmet/warden,
		/obj/item/cartridge/security,
		/obj/item/radio/headset/headset_sec,
		/obj/item/radio/headset/alt/headset_sec,
		/obj/item/radio/headset/earbud/headset_sec,
		/obj/item/clothing/glasses/sunglasses/sechud,
		/obj/item/taperoll/police,
		/obj/item/clothing/accessory/badge/holo/warden,
		/obj/item/storage/box/flashbangs,
		/obj/item/storage/belt/security,
		VARIANT(/obj/item/reagent_containers/spray/pepper),
		/obj/item/melee/baton/loaded,
		/obj/item/gun/energy/gun,
		/obj/item/cell/device/weapon,
		/obj/item/storage/box/holobadge,
		/obj/item/clothing/head/beret/sec/corporate/warden,
		/obj/item/flashlight/maglight,
		/obj/item/megaphone,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/shoes/boots/jackboots,
		/obj/item/clothing/shoes/boots/jackboots/toeless)

CAPABILITIES(/obj/structure/closet/secure_closet/nanotrasen_warden)
	initial_contents(pick_one(list(/obj/item/storage/backpack/security = 25, /obj/item/storage/backpack/satchel/sec = 75)))
	initial_contents(/obj/item/storage/backpack/dufflebag/sec, chance = 75)

/obj/structure/closet/secure_closet/captains
	starts_with = list(
		/obj/item/storage/backpack/dufflebag/captain,
		/obj/item/clothing/head/helmet,
		/obj/item/clothing/suit/storage/vest,
		/obj/item/cartridge/captain,
		/obj/item/storage/lockbox/medal,
		/obj/item/radio/headset/heads/captain,
		/obj/item/radio/headset/alt/heads/captain,
		/obj/item/radio/headset/earbud/heads/captain,
		/obj/item/gunbox/captain,
		/obj/item/melee/telebaton,
		/obj/item/flash,
		/obj/item/storage/box/ids,
		/obj/item/melee/rapier,
		/obj/item/clothing/accessory/holster/machete/rapier)

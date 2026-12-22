/obj/structure/closet/secure_closet/cargotech
	name = "cargo technician's locker"
	req_access = list(ACCESS_CARGO)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/cargo

	starts_with = list(
		/obj/item/clothing/under/rank/cargotech,
		/obj/item/clothing/under/rank/cargotech/skirt,
		/obj/item/clothing/under/rank/cargotech/jeans,
		/obj/item/clothing/under/rank/cargotech/jeans/female,
		/obj/item/clothing/suit/storage/hooded/wintercoat/cargo,
		/obj/item/clothing/shoes/boots/winter/supply,
		/obj/item/clothing/shoes/black,
		/obj/item/radio/headset/cargo,
		/obj/item/radio/headset/alt/cargo,
		/obj/item/radio/headset/earbud/cargo,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/gloves/fingerless,
		/obj/item/clothing/head/soft)

CAPABILITIES(/obj/structure/closet/secure_closet/cargotech)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/cargotech/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(75))
		. += /obj/item/storage/backpack
	else
		. += /obj/item/storage/backpack/satchel/norm
	if(R.chance(25))
		. += /obj/item/storage/backpack/dufflebag

/obj/structure/closet/secure_closet/quartermaster
	name = "quartermaster's locker"
	req_access = list(ACCESS_QM)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/cargo/qm

	starts_with = list(
		/obj/item/clothing/under/rank/cargo,
		/obj/item/clothing/under/rank/cargo/skirt,
		/obj/item/clothing/under/rank/cargo/jeans,
		/obj/item/clothing/under/rank/cargo/jeans/female,
		VARIANT(/obj/item/clothing/shoes/brown),
		/obj/item/radio/headset/qm,
		/obj/item/radio/headset/alt/qm,
		/obj/item/radio/headset/earbud/qm,
		VARIANT(/obj/item/clothing/under/rank/neo_qm),
		VARIANT(/obj/item/clothing/under/rank/neo_qm_skirt),
		VARIANT(/obj/item/clothing/under/rank/neo_qm_jacket),
		VARIANT(/obj/item/clothing/under/rank/neo_qm_white),
		VARIANT(/obj/item/clothing/under/rank/neo_qm_white_skirt),
		VARIANT(/obj/item/clothing/under/rank/neo_qm_turtle),
		VARIANT(/obj/item/clothing/under/rank/neo_qm_turtle_skirt),
		/obj/item/clothing/under/rank/neo_gorka/qm,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/gloves/fingerless,
		/obj/item/tank/emergency/oxygen,
		/obj/item/clothing/mask/gas/clear,
		/obj/item/clothing/glasses/meson,
		/obj/item/clothing/head/soft,
		/obj/item/clothing/suit/storage/hooded/wintercoat/cargo,
		/obj/item/clothing/suit/storage/hooded/wintercoat/cargo/qm,
		/obj/item/clothing/head/beret/qm,
		/obj/item/clothing/shoes/boots/winter/supply)

CAPABILITIES(/obj/structure/closet/secure_closet/quartermaster)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/quartermaster/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(75))
		. += /obj/item/storage/backpack
	else
		. += /obj/item/storage/backpack/satchel/norm
	if(R.chance(25))
		. += /obj/item/storage/backpack/dufflebag

/obj/structure/closet/secure_closet/miner
	name = "miner's equipment"
	req_access = list(ACCESS_MINING)
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/mining

	starts_with = list(
		/obj/item/radio/headset/miner,
		VARIANT(/obj/item/clothing/under/rank/miner),
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/shoes/black,
		/obj/item/analyzer,
		/obj/item/ore_bag,
		/obj/item/storage/belt/miner,
		/obj/item/flashlight/lantern,
		/obj/item/shovel,
		/obj/item/pickaxe/drill,
		/obj/item/kinetic_crusher,
		/obj/item/clothing/glasses/material,
		/obj/item/clothing/suit/storage/hooded/wintercoat/miner,
		/obj/item/clothing/shoes/boots/winter/mining,
		/obj/item/emergency_beacon,
		/obj/item/stack/marker_beacon/thirty,
		/obj/item/storage/sample_container)

CAPABILITIES(/obj/structure/closet/secure_closet/miner)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/secure_closet/miner/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(50))
		. += /obj/item/storage/backpack/industrial
	else
		. += /obj/item/storage/backpack/satchel/eng
	. += /obj/item/gps/mining

/obj/structure/closet/lumber
	name = "Lumberjack's equipment"
	desc = "It's a storage unit for Lumberjack equpiment, though it seems the lock is broken."
	closet_appearance_type = /datum/decl/closet_appearance/secure_closet/lumber

	starts_with = list(
		/obj/item/radio/headset/miner,
		/obj/item/clothing/under/overalls,
		/obj/item/clothing/gloves/light_brown,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/shoes/black,
		/obj/item/material/knife/machete/hatchet,
		/obj/item/gun/energy/kinetic_accelerator,
		/obj/item/flashlight/lantern,
		/obj/item/shovel,
		/obj/item/clothing/glasses/material,
		/obj/item/clothing/suit/storage/hooded/wintercoat/miner,
		/obj/item/clothing/shoes/boots/winter/mining,
		/obj/item/stack/marker_beacon/thirty)

CAPABILITIES(/obj/structure/closet/lumber)
	initial_contents(PROC_REF(roll_starts_with))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/closet/lumber/proc/roll_starts_with(datum/roller/R) as /list /*returns: list(path)*/
	. = list()
	if(R.chance(50))
		. += /obj/item/storage/backpack/industrial
	else
		. += /obj/item/storage/backpack/satchel/eng


/obj/structure/closet/cabinet
	name = "cabinet"
	desc = "Old will forever be in fashion."
	icon = 'icons/obj/closets/bases/cabinet.dmi'
	closet_appearance_type = /datum/decl/closet_appearance/cabinet

	open_sound = SFX_EFFECTS_WOODEN_CLOSET_OPEN
	close_sound = SFX_EFFECTS_WOODEN_CLOSET_CLOSE
	vore_sound = SFX_EFFECTS_WOODHIT

/obj/structure/closet/acloset
	name = "strange closet"
	desc = "It looks alien!"
	closet_appearance_type = /datum/decl/closet_appearance/alien

	open_sound = SFX_MACHINES_CLICK
	close_sound = SFX_MACHINES_CLICK

/obj/structure/closet/gimmick
	name = "administrative supply closet"
	desc = "It's a storage unit for things that have no right being here."
	closet_appearance_type = /datum/decl/closet_appearance/tactical
	anchored = FALSE

/obj/structure/closet/gimmick/russian
	name = "russian surplus closet"
	desc = "It's a storage unit for Russian standard-issue surplus."
	closet_appearance_type = /datum/decl/closet_appearance/tactical

	starts_with = list(
		/obj/item/clothing/head/ushanka = 5,
		VARIANT(/obj/item/clothing/under/soviet) = 5)


/obj/structure/closet/gimmick/tacticool
	name = "tacticool gear closet"
	desc = "It's a storage unit for Tacticool gear."
	closet_appearance_type = /datum/decl/closet_appearance/tactical

	starts_with = list(
		/obj/item/clothing/glasses/eyepatch,
		/obj/item/clothing/glasses/sunglasses,
		/obj/item/clothing/gloves/swat = 2,
		/obj/item/clothing/head/helmet/swat = 2,
		/obj/item/clothing/mask/gas = 2,
		/obj/item/clothing/shoes/boots/swat = 2,
		/obj/item/clothing/suit/armor/swat = 2,
		/obj/item/clothing/under/syndicate/tacticool = 2)


/obj/structure/closet/thunderdome
	name = "\improper Thunderdome closet"
	desc = "Everything you need!"
	closet_appearance_type = /datum/decl/closet_appearance/thunderdomered
	anchored = TRUE

/obj/structure/closet/thunderdome/tdred
	name = "red-team Thunderdome closet"

	starts_with = list(
		/obj/item/clothing/suit/armor/tdome/red = 3,
		/obj/item/melee/energy/sword = 3,
		/obj/item/gun/energy/laser = 3,
		/obj/item/melee/baton = 3,
		/obj/item/storage/box/flashbangs = 3,
		/obj/item/clothing/head/helmet/thunderdome = 3)

/obj/structure/closet/thunderdome/tdgreen
	name = "green-team Thunderdome closet"
	closet_appearance_type = /datum/decl/closet_appearance/thunderdomegreen

	starts_with = list(
		/obj/item/clothing/suit/armor/tdome/green = 3,
		/obj/item/melee/energy/sword = 3,
		/obj/item/gun/energy/laser = 3,
		/obj/item/melee/baton = 3,
		/obj/item/storage/box/flashbangs = 3,
		/obj/item/clothing/head/helmet/thunderdome = 3)

/obj/structure/closet/alien
	name = "alien container"
	desc = "Contains secrets of the universe."
	icon = 'icons/obj/closets/abductor.dmi'
	anchored = TRUE
	closet_appearance_type = null // special icons

/obj/structure/closet/tent
	name = "tent"
	desc = "An old fashioned tent that can easily fit a couple of people."
	icon = 'icons/obj/closets/tent.dmi'
	closet_appearance_type = null
	anchored = 1
	open_sound = SFX_EFFECTS_RUSTLE3
	close_sound = SFX_EFFECTS_RUSTLE4
	vore_sound = SFX_EFFECTS_RUSTLE1

/obj/structure/closet/tent/B
	icon = 'icons/obj/closets/tentB.dmi'

/transformation/crafting/tent
CAPABILITIES(/transformation/crafting/tent)
	configure(transformation(name = "tent (green)", makes = list(item_term(/obj/structure/closet/tent, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 10)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/tentb
CAPABILITIES(/transformation/crafting/tentb)
	configure(transformation(name = "tent (tan)", makes = list(item_term(/obj/structure/closet/tent/B, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 10)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


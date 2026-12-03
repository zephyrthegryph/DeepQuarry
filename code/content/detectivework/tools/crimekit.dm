//crime scene kit
/obj/item/storage/briefcase/crimekit
	starts_with = list(
		/obj/item/storage/box/swabs = 1,
		/obj/item/storage/box/fingerprints = 1,
		VARIANT(/obj/item/reagent_containers/spray/luminol) = 1,
		/obj/item/uv_light = 1,
		/obj/item/forensics/sample_kit = 1,
		/obj/item/forensics/sample_kit/powder = 1,
	)
	name = "crime scene kit"
	desc = "A stainless steel-plated carrycase for all your forensic needs. Feels heavy."
	icon = 'icons/obj/forensics.dmi'
	icon_state = "case"
	grid_w = 12
	grid_h = 4

CAPABILITIES(/obj/item/storage/briefcase/crimekit)
	configure(item_sounds(drop = SFX_ITEMS_DROP_TOOLBOX, pickup = SFX_ITEMS_PICKUP_TOOLBOX))


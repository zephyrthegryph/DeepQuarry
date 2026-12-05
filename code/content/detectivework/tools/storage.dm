/obj/item/storage/box/swabs
	name = "box of swab kits"
	desc = "Sterilized equipment within. Do not contaminate."
	icon = 'icons/obj/forensics.dmi'
	icon_state = "dnakit"
	grid_w = 12


CAPABILITIES(/obj/item/storage/box/swabs)
	configure(storage(accepts = list(/obj/item/forensics/swab)))

/obj/item/storage/box/swabs
	starts_with = list(
		/obj/item/forensics/swab = 14,
	)

/obj/item/storage/box/evidence
	name = "evidence bag box"
	desc = "A box claiming to contain evidence bags."
	grid_w = 7
	grid_h = 1


CAPABILITIES(/obj/item/storage/box/evidence)
	configure(storage(accepts = list(/obj/item/evidencebag)))

/obj/item/storage/box/evidence
	starts_with = list(
		/obj/item/evidencebag = 7,
	)

/obj/item/storage/box/fingerprints
	name = "box of fingerprint cards"
	desc = "Sterilized equipment within. Do not contaminate."
	icon = 'icons/obj/forensics.dmi'
	icon_state = "dnakit"
	grid_w = 12


CAPABILITIES(/obj/item/storage/box/fingerprints)
	configure(storage(accepts = list(/obj/item/sample/print)))

/obj/item/storage/box/fingerprints
	starts_with = list(
		/obj/item/sample/print = 14,
	)

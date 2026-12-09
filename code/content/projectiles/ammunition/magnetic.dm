/obj/item/magnetic_ammo
	name = "flechette magazine"
	desc = "A magazine containing steel flechettes."
	icon = 'icons/obj/ammo.dmi'
	icon_state = "caseless-mag"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 1050)
	var/remaining = 9 as num

CAPABILITIES(/obj/item/magnetic_ammo)
	configure(item_handling(preserve = 1))

/obj/item/magnetic_ammo/examine(mob/user)
	. = ..()
	. += "There [(remaining == 1)? "is" : "are"] [remaining] flechette\s left!"

/obj/item/magnetic_ammo/pistol
	name = "flechette magazine (small)"
	desc = "A magazine containing smaller steel flechettes, intended for a pistol."
	icon_state = "caseless-mag-short"

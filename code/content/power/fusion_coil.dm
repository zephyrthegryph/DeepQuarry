MATERIAL_MIX(/obj/item/fusion_coil, list(MAT_STEEL = 6000, MAT_COPPER = 4000, MAT_PLASTIC = 2000))
/obj/item/fusion_coil
	name = "fusion coil"
	desc = "A special heavy-duty battery used to recharge SMES units. It dumps its entire power reserve into the SMES unit at once, and cannot be recharged locally. Safety systems on the coil itself mean it can't be used on charged SMES units if it would put them over their capacity."
	icon = 'icons/obj/power_cells.dmi'
	icon_state = "fc_spent"
	var/light_color_danger = "#D04E4C" as text
	item_state = "egg6"

	//these things are big and heavy, they're awkward to transport, and you can't throw them very far
	w_class = ITEMSIZE_LARGE

	var/coil_charged = TRUE as num	//have we been discharged into something yet?
	var/coil_damaged = FALSE as num	//have we been damaged? one hit is fine, but two direct hits will explode us if we're charged
	var/coil_charge = 4800000 as num	//how much power do we dump into the SMES on use? restores the main (if unupgraded) by 20%, or engine by 80%

CAPABILITIES(/obj/item/fusion_coil)
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 1)))
	configure(movable_motion(throw_range = 4, throw_speed = 4))
	configure(light_glow(color = "#30B5E6"))
	configure(item_combat(force = 15))
	configure(item_sounds(drop = SFX_ITEMS_DROP_METALBOOTS, pickup = SFX_ITEMS_PICKUP_GASCAN))

/obj/item/fusion_coil/draw(datum/look/look)
	..()
	look.state("fc_spent")


	if(coil_damaged)
		look.overlay(mutable_appearance(icon, "fc_unstable"))
		look.overlay(emissive_appearance(icon, "fc_unstable"))
		look.glow(1, 3, light_color_danger)
		return

	if(coil_charged)
		look.overlay(mutable_appearance(icon, "fc_charged"))
		look.overlay(emissive_appearance(icon, "fc_charged"))
		look.glow(1, 2, glow_of(src).color)
		return

	look.glow(GLOW_OFF)

/obj/item/fusion_coil/bullet_act(obj/item/projectile/P, def_zone as text)
	. = ..()

	if(P.nodamage) //the projectile does no damage, abort!
		return

	if(!coil_charged)
		return

	if(coil_damaged)
		visible_message(span_danger("\The [src] explodes in a blinding flash!"), chat_type = MESSAGE_TYPE_WARNING)
		explosion(src.loc, 0, 1, 3)
		destroyed(src)
		return

	visible_message(span_danger("\The [src] sparks and sputters!"), chat_type = MESSAGE_TYPE_WARNING)
	fx_sparks(src.loc, 5, FALSE)
	play_sfx(src, SFX_SPARKS)
	set_coil_damaged(TRUE)
	coil_charge = (coil_charge / 2)

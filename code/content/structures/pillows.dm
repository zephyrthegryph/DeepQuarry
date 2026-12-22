//Pillows with sprites ported from skyrat

/obj/item/bedsheet/pillow
	name = "pillow"
	desc = "A surprisingly soft stuffed pillow."
	icon = 'icons/obj/pillows.dmi'
	icon_state = "pillow_pink_square"
	var/pile_type = /obj/structure/bed/pillowpile //: path /obj/structure/bed

/// Old attack_self: set the pillow down.
/obj/item/bedsheet/pillow/proc/pillow_self(datum/act/op/A) as null
	var/mob/user = A.actor
	user.drop_item()
	if(icon_state == initial(icon_state))
		set_icon_state("[icon_state]_placed")
	add_fingerprint(user)

/obj/item/bedsheet/pillow/pickup(mob/user)
	..()
	set_icon_state(initial(icon_state))

CAPABILITIES(/obj/item/bedsheet/pillow)
	configure(movable_motion(throw_range = 7))
	configure(item_worn(slots = 0))
	// the pillow's own uses replace the sheet's (lay_out, use_item)
	op("lay_out", in_hand(), label("Place"), then(PROC_REF(pillow_self)))
	op("use_item", item(/obj/item), then(PROC_REF(pillow_interaction_item)))

/// Old attackby.
/obj/item/bedsheet/pillow/proc/pillow_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/component = A.held
	if (istype(component,src))
		to_chat(user, span_notice("You assemble a pillow pile!"))
		user.drop_item()
		consume(component, user)
		var/turf/T = get_turf(src)
		new pile_type(T)
		consume(src, user)
	else
		to_chat(user, span_notice("You can't assemble a pillow pile out of mismatched stuff, it'd look hideous!"))
	return OP_PASS

//Pillow Piles, they're piles of pillows! 	layer = BELOW_MOB_LAYER

/obj/structure/bed/pillowpile
	name = "pillow pile"
	desc = "A massive pile of pillows!"
	icon = 'icons/obj/pillows.dmi'
	icon_state = "pillowpile_large_pink"
	var/pillowpilefront = /obj/structure/bed/pillowpilefront //: path /obj/structure/bed
	var/sourcepillow = "/obj/item/bedsheet/pillow" as text
	/// The separate front-overlay piece this pile spawned.
	var/obj/structure/bed/pillowpilefront/front
	flippable = FALSE

CAPABILITIES(/obj/structure/bed/pillowpile)
	setup(PROC_REF(link_front_pillow))
	owns_one(nameof(front), /obj/structure/bed/pillowpilefront, starts = PROC_REF(make_front))
	bed_hands_off()
	without("drag_buckle")   // its own Use replaced every inherited interaction
	op("disassemble", hand(), label("Disassemble"), begins(MSG(pillowpile/disassembling)), wait(3 SECONDS), then(PROC_REF(disassembled)))

/obj/structure/bed/pillowpilefront
	name = "pillow pile"
	desc = "A massive pile of pillows!"
	icon = 'icons/obj/pillows.dmi'
	icon_state = "pillowpile_large_pink_overlay"
	layer = ABOVE_MOB_LAYER
	plane = MOB_PLANE
	var/sourcepillow = "/obj/item/bedsheet/pillow" as text
	/// The pile this is the front of.
	var/obj/structure/bed/pillowpile/pile

/obj/structure/bed/pillowpile/proc/link_front_pillow() as null
	rel_set(front, nameof(front.pile), src)

// The front piece is the pile's other half: the pile owns it (implicit OWN, deleted with the
// pile); the front names the pile one-sided (cleared if the pile goes first).

/// Draws none of what the types above draw.
/obj/structure/bed/pillowpilefront/look_parts(datum/look/look)
	return

/// Draws none of what the types above draw.
/obj/structure/bed/pillowpile/look_parts(datum/look/look)
	return

CAPABILITIES(/obj/structure/bed/pillowpilefront)
	ref_one(nameof(pile))
	bed_hands_off()
	without("drag_buckle")   // its own Use replaced every inherited interaction
	op("disassemble", hand(), label("Disassemble"), begins(MSG(pillowpilefront/disassembling)), wait(3 SECONDS), then(PROC_REF(disassembled)))

MSG_DEF_SELF(pillowpile/disassembling, span_notice("Now disassembling the large pillow pile..."))
MSG_DEF_SELF(pillowpilefront/disassembling, span_notice("Now disassembling the front of the pillow pile..."))

/obj/structure/bed/pillowpile/proc/disassembled(datum/act/op/A) as null
	var/mob/user = A.actor
	to_chat(user, span_notice("You dissasembled the large pillow pile!"))
	// The pile was two pillows: the front (deleted with the pile) gives its one back too.
	if(front && !QDELETED(front))
		replace_with(front, front.sourcepillow)
	replace_with(src, sourcepillow)

/obj/structure/bed/pillowpilefront/proc/disassembled(datum/act/op/A) as null
	var/mob/user = A.actor
	to_chat(user, span_notice("You dissasembled the the front of the pillow pile!"))
	replace_with(src, sourcepillow)

//Colours

//teal

/obj/item/bedsheet/pillow/teal
	icon_state = "pillow_teal_square"
	pile_type = /obj/structure/bed/pillowpile/teal

/obj/structure/bed/pillowpile/teal
	icon_state = "pillowpile_large_teal"
	pillowpilefront = /obj/structure/bed/pillowpilefront/teal
	sourcepillow = "/obj/item/bedsheet/pillow/teal"

/obj/structure/bed/pillowpilefront/teal
	icon_state = "pillowpile_large_teal_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/teal"

//yellow

/obj/item/bedsheet/pillow/yellow
	icon_state = "pillow_yellow_square"
	pile_type = /obj/structure/bed/pillowpile/yellow

/obj/structure/bed/pillowpile/yellow
	icon_state = "pillowpile_large_yellow"
	pillowpilefront = /obj/structure/bed/pillowpilefront/yellow
	sourcepillow = "/obj/item/bedsheet/pillow/yellow"

/obj/structure/bed/pillowpilefront/yellow
	icon_state = "pillowpile_large_yellow_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/yellow"

//white

/obj/item/bedsheet/pillow/white
	icon_state = "pillow_white_square"
	pile_type = /obj/structure/bed/pillowpile/white

/obj/structure/bed/pillowpile/white
	icon_state = "pillowpile_large_white"
	pillowpilefront = /obj/structure/bed/pillowpilefront/white
	sourcepillow = "/obj/item/bedsheet/pillow/white"

/obj/structure/bed/pillowpilefront/white
	icon_state = "pillowpile_large_white_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/white"

//black

/obj/item/bedsheet/pillow/black
	icon_state = "pillow_black_square"
	pile_type = /obj/structure/bed/pillowpile/black

/obj/structure/bed/pillowpile/black
	icon_state = "pillowpile_large_black"
	pillowpilefront = /obj/structure/bed/pillowpilefront/black
	sourcepillow = "/obj/item/bedsheet/pillow/black"

/obj/structure/bed/pillowpilefront/black
	icon_state = "pillowpile_large_black_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/black"

//green

/obj/item/bedsheet/pillow/green
	icon_state = "pillow_green_square"
	pile_type = /obj/structure/bed/pillowpile/green

/obj/structure/bed/pillowpile/green
	icon_state = "pillowpile_large_green"
	pillowpilefront = /obj/structure/bed/pillowpilefront/green
	sourcepillow = "/obj/item/bedsheet/pillow/green"

/obj/structure/bed/pillowpilefront/green
	icon_state = "pillowpile_large_green_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/green"

//red

/obj/item/bedsheet/pillow/red
	icon_state = "pillow_red_square"
	pile_type = /obj/structure/bed/pillowpile/red

/obj/structure/bed/pillowpile/red
	icon_state = "pillowpile_large_red"
	pillowpilefront = /obj/structure/bed/pillowpilefront/red
	sourcepillow = "/obj/item/bedsheet/pillow/red"

/obj/structure/bed/pillowpilefront/red
	icon_state = "pillowpile_large_red_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/red"

//orange

/obj/item/bedsheet/pillow/orange
	icon_state = "pillow_orange_square"
	pile_type = /obj/structure/bed/pillowpile/orange

/obj/structure/bed/pillowpile/orange
	icon_state = "pillowpile_large_orange"
	pillowpilefront = /obj/structure/bed/pillowpilefront/orange
	sourcepillow = "/obj/item/bedsheet/pillow/orange"

/obj/structure/bed/pillowpilefront/orange
	icon_state = "pillowpile_large_orange_overlay"
	sourcepillow = "/obj/item/bedsheet/pillow/orange"

//crafting

/transformation/crafting/pillowpink
CAPABILITIES(/transformation/crafting/pillowpink)
	configure(transformation(name = "pillow (pink)", makes = list(item_term(/obj/item/bedsheet/pillow, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pillowteal
CAPABILITIES(/transformation/crafting/pillowteal)
	configure(transformation(name = "pillow (teal)", makes = list(item_term(/obj/item/bedsheet/pillow/teal, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pillowwhite
CAPABILITIES(/transformation/crafting/pillowwhite)
	configure(transformation(name = "pillow (white)", makes = list(item_term(/obj/item/bedsheet/pillow/white, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pillowblack
CAPABILITIES(/transformation/crafting/pillowblack)
	configure(transformation(name = "pillow (black)", makes = list(item_term(/obj/item/bedsheet/pillow/black, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pillowgreen
CAPABILITIES(/transformation/crafting/pillowgreen)
	configure(transformation(name = "pillow (green)", makes = list(item_term(/obj/item/bedsheet/pillow/green, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pillowyellow
CAPABILITIES(/transformation/crafting/pillowyellow)
	configure(transformation(name = "pillow (yellow)", makes = list(item_term(/obj/item/bedsheet/pillow/yellow, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pillowred
CAPABILITIES(/transformation/crafting/pillowred)
	configure(transformation(name = "pillow (red)", makes = list(item_term(/obj/item/bedsheet/pillow/red, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/transformation/crafting/pilloworange
CAPABILITIES(/transformation/crafting/pilloworange)
	configure(transformation(name = "pillow (orange)", makes = list(item_term(/obj/item/bedsheet/pillow/orange, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/material/cloth = 6)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


/// The front half of the pile (owns_one(starts =)), on the pile's turf.
/obj/structure/bed/pillowpile/proc/make_front(current /*: /datum|path|null */) as /obj/structure/bed
	return new pillowpilefront(get_turf(src))

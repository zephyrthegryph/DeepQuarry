/datum/category_item/catalogue/technology/janicart
	name = "Zoomboni Janipro"
	desc = "A ridable station cleaning cart. A janitorial luxury afforded only to the most affluent supply departments back in the early 2100s. Comes with fuzzy dice on the key fob. Welcome back old friend."
	value = CATALOGUER_REWARD_TRIVIAL

/obj/vehicle/train/engine/janicart
	move_delay = 0.5
	name = "janicart"
	desc = "A ridable station cleaning cart. Has a large water tank to feed its floor scrubbers, the opening is big enough to fit a mop through to wet it. It also has a hook to hang a trashbag from. You're riding in style now!"
	icon_state = "pussywagon"
	on = 0
	powered = 1
	locked = 0

	load_item_visible = 1
	load_offset_x = 0
	mob_offset_y = 7
	flags = OPENCONTAINER

	var/scrubbing = FALSE as num //Floor cleaning enabled
	var/amount_per_transfer_from_this = 5 as num //shit I dunno, adding this so syringes stop runtime erroring. --NeoFite
	var/tmp/obj/item/storage/bag/trash/mybag
	var/callme = "janitor cart" as text //how do people refer to it?

	key_type = /obj/item/key/janicart


/obj/item/key/janicart
	name = "key"
	desc = "A keyring with a small steel key, and a pink fob reading \"Pussy Wagon\"."
	icon = 'icons/obj/vehicles.dmi'
	icon_state = "keys"
	w_class = ITEMSIZE_TINY

//-------------------------------------------
// Standard procs
//-------------------------------------------

CAPABILITIES(/obj/vehicle/train/engine/janicart)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/janicart)))
	setup(PROC_REF(stop_initial_janicart))
	rolls(nameof(callme), PROC_REF(roll_callme)) // one cart in five gets a nickname
	reagents(600)
	op("janicart_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Interaction janicart item"), then(PROC_REF(interaction_janicart_item)))
	op("janicart_hand", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Interaction janicart hand"), then(PROC_REF(interaction_janicart_hand)))
	op("janicart_toggle_brush", menu(button = "Toggle brushes"), label("Toggle brushes"), needs(req_on_holder_turf(), req_capable()), then(PROC_REF(janicart_toggle_brush)))
	owns_one(nameof(cell), starts = /obj/item/cell/high, on_destroy = ON_DESTROY_CONTAINED)
	owns_one(nameof(key), starts = nameof(key_type), on_destroy = ON_DESTROY_CONTAINED)
	ref_one(nameof(mybag))

/obj/vehicle/train/engine/janicart/proc/stop_initial_janicart() as null
	turn_off()	//so engine verbs are correctly set

// Nothing to unlatch (old verbs -= unlatch_v on Initialize).
/obj/vehicle/train/engine/janicart/pred_train_unlatchable(mob/actor, atom/target, obj/item/held)
	return FALSE

/// Old attackby: wet a mop, or hook on a trash bag.
/obj/vehicle/train/engine/janicart/proc/interaction_janicart_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/mop))
		if(reagents.total_volume > 1)
			reagents.trans_to_obj(W, 2)
			to_chat(user, span_notice("You wet \the [W] in the [callme]."))
			play_sfx(src, SFX_EFFECTS_SLOSH)
		else
			to_chat(user, span_notice("This [callme] is out of water!"))
		return OP_OK
	if(istype(W, /obj/item/storage/bag/trash))
		to_chat(user, span_notice("You hook the trashbag onto the [callme]."))
		user.drop_item()
		W.forceMove(src)
		rel_set(src, nameof(mybag), W)
		return OP_OK
	return OP_DECLINE

/// Old attack_hand: take the trash bag off first; otherwise the train's climb/unload.
/obj/vehicle/train/engine/janicart/proc/interaction_janicart_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!mybag())
		return OP_DECLINE
	mybag().forceMove(get_turf(user))
	user.put_in_hands(mybag())
	rel_clear(src, nameof(mybag))
	return OP_OK

//-------------------------------------------
// Interaction procs
//-------------------------------------------
/obj/vehicle/train/engine/janicart/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += "This [callme] contains [reagents.total_volume] unit\s of water!"
		if(mybag())
			. += "\A [mybag()] is hanging on the [callme]."

/// Old verb "Toggle brushes".
/obj/vehicle/train/engine/janicart/proc/janicart_toggle_brush(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!ishuman(user))
		return

	scrubbing = !scrubbing
	if (scrubbing)
		to_chat(user, span_notice("You turn the [callme]'s brushes on."))
	else
		to_chat(user, span_notice("You turn the [callme]'s brushes off."))

/obj/vehicle/train/engine/janicart/latch(obj/vehicle/train/T, mob/user)
	return // nothing latchs to this!

/obj/vehicle/train/engine/janicart/draw(datum/look/look)
	..()
	if(!open)
		look.overlay(look_overlay_image('icons/obj/vehicles.dmi', "pussywagon_overlay", layer = FLY_LAYER, plane = MOB_PLANE, dir = dir))

/obj/vehicle/train/engine/janicart/Moved(atom/old_loc, direction as num, forced = FALSE as num)
	. = ..()
	var/turf/tile = get_turf(src)
	if(scrubbing)
		if(tile && reagents.total_volume > 0)
			if(reagents.has_reagent(REAGENT_ID_WATER) || reagents.has_reagent(REAGENT_ID_CLEANER))
				tile.wash(CLEAN_SCRUB)
			for(var/atom/movable/AM in turf_contents_of_type(tile, /atom/movable))
				if(istype(AM, /mob/living))
					var/mob/living/L = AM
					if(L.is_incorporeal() || L?.buckled_to() == src) // Don't scrub shadekin our our rider
						continue
					reagents.splash(L,5) // only 5u so it's not gamebreaking
			reagents.trans_to_turf(tile, 1, 10)	//10 is the multiplier for the reaction effect. probably needed to wet the floor properly.
		else
			scrubbing = FALSE
			if(ishuman(load))
				var/mob/living/carbon/human/D = load
				to_chat(D, span_notice("The [callme]'s brushes turn off, as it runs out of cleaner."))

/// Accessor for the mybag var.
/obj/vehicle/train/engine/janicart/proc/mybag() as /obj/item/storage/bag/trash
	return mybag

/// What people call it: usually "janitor cart", now and then a nickname.
/obj/vehicle/train/engine/janicart/proc/roll_callme(datum/roller/R) as text
	if(!R.chance(20))
		return callme
	return R.choose(list("pimpin' ride","thang","pussy wagon","janihound deflector","raunchy love mobile","sanitation stallion","magic carpet","crime mobile","get away car"))

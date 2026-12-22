/obj/item/clothing/mask/chewable
	name = "chewable item master"
	desc = "If you are seeing this, ahelp it."
	icon = 'icons/inventory/face/item.dmi'

	var/type_butt = null //: path|null
	var/chem_volume = 0 as num
	var/chewtime = 0 as num
	var/brand as text|null
	var/wrapped = FALSE as num // a wrapped one has no slot_flags until unwrapped (each wrapped type sets slot_flags = null)
	flags = NOREACT // so it doesn't react until you light it



/// TRUE while worn in the mask slot by a mob with a mouth.
/obj/item/clothing/mask/chewable/var/chewing = FALSE as num
CAPABILITIES(/obj/item/clothing/mask/chewable)
	configure(item_worn(covers = 0))
	setup(PROC_REF(configure_wrapped_slots))
	configure(item_sounds(drop = SFX_ITEMS_DROP_FOOD))
	reagents(nameof(chem_volume))
	every(1 SECOND, then(PROC_REF(chewable_step)), when = nameof(chewing))
	op("unwrap", in_hand(), label("Unwrap"), then(PROC_REF(unwrapped)))

/// Using it in the hand unwraps it; the clothing's own self-use still follows, as the old ..() did.
/obj/item/clothing/mask/chewable/proc/unwrapped(datum/act/op/A) as num
	var/mob/user = A.actor
	if(wrapped)
		set_wrapped(FALSE)
		to_chat(user, span_notice("You unwrap \the [name]."))
		play_sfx(src.loc, SFX_ITEMS_DROP_WRAPPER)
		set_slot_flags(SLOT_EARS | SLOT_MASK)
	return OP_DECLINE

/obj/item/clothing/mask/chewable/draw(datum/look/look)
	..()
	if(wrapped)
		look.overlay("[initial(icon_state)]_wrapper")


/obj/item/clothing/mask/chewable/equipped(mob/living/user, slot as text)
	..()
	if(slot == SLOT_ID_MASK)
		var/mob/living/carbon/human/C = user
		if(C.check_has_mouth())
			set_chewing(TRUE)
		else
			to_chat(user, span_notice("You don't have a mouth, and can't make much use of \the [src]."))

/obj/item/clothing/mask/chewable/dropped(mob/user, equipping as num, slot as text)
	set_chewing(FALSE)
	..()

/obj/item/clothing/mask/chewable/proc/chew() as null
	chewtime--
	if(reagents && reagents.total_volume)
		if(ishuman(loc))
			var/mob/living/carbon/human/C = loc
			if (src == C.get_equipped_item(SLOT_ID_MASK) && C.check_has_mouth())
				reagents.trans_to_mob(C, REM, CHEM_INGEST, 0.2)
		else
			set_chewing(FALSE)

/obj/item/clothing/mask/chewable/proc/chewable_step(datum/act/timer/A) as null
	chew()
	if(chewtime < 1)
		spitout()

/obj/item/clothing/mask/chewable/tobacco
	name = "wad"
	desc = "A chewy wad of tobacco. Cut in long strands and treated with syrup so it doesn't taste like an ash-tray when you stuff it into your face."
	icon_state = "chew"
	type_butt = /obj/item/trash/spitwad
	w_class = ITEMSIZE_TINY
	chem_volume = 50
	chewtime = 300
	brand = "tobacco"

CAPABILITIES(/obj/item/clothing/mask/chewable/tobacco)
	configure(movable_motion(throw_speed = 0.5))
	configure(item_worn(slots = SLOT_EARS | SLOT_MASK))

/obj/item/clothing/mask/chewable/proc/spitout(transfer_color = 1 as num, no_message = 0 as num) as null
	if(type_butt)
		var/obj/item/butt = new type_butt(src.loc)
		transfer_fingerprints_to(butt)
		if(transfer_color)
			butt.set_color(color)
		if(brand)
			butt.desc += " This one is \a [brand]."
		if(ismob(loc))
			var/mob/living/M = loc
			if(!no_message)
				to_chat(M, span_notice("The [name] runs out of flavor."))
			if(M.get_equipped_item(SLOT_ID_MASK))
				M.remove_from_mob(src) //un-equip it so the overlays can update
				if(!M.equip_to_slot_if_possible(butt, SLOT_ID_MASK))
					M.put_in_hands(butt)
	consume(src)

/obj/item/clothing/mask/chewable/tobacco/cheap
	name = "chewing tobacco"
	desc = "A chewy wad of tobacco. Cut in long strands and treated with syrup so it tastes less like an ash-tray when you stuff it into your face."

CAPABILITIES(/obj/item/clothing/mask/chewable/tobacco/cheap)
	configure(reagents(add = list(REAGENT_ID_NICOTINE = 2)))

/obj/item/clothing/mask/chewable/tobacco/fine
	name = "deluxe chewing tobacco"
	desc = "A chewy wad of fine tobacco. Cut in long strands and treated with syrup so it doesn't taste like an ash-tray when you stuff it into your face."

CAPABILITIES(/obj/item/clothing/mask/chewable/tobacco/fine)
	configure(reagents(add = list(REAGENT_ID_NICOTINE = 3)))

/obj/item/clothing/mask/chewable/tobacco/nico
	name = "nicotine gum"
	desc = "A chewy wad of synthetic rubber, laced with nicotine. Possibly the least disgusting method of nicotine delivery."
	icon_state = "nic_gum"
	type_butt = /obj/item/trash/spitgum
	wrapped = TRUE

CAPABILITIES(/obj/item/clothing/mask/chewable/tobacco/nico)
	configure(item_worn(slots = TRAIT_NONE))
	configure(reagents(add = list(REAGENT_ID_NICOTINE = 2), tint = TRUE))

/obj/item/storage/chewables
	name = "box of chewing wads master"
	desc = "A generic brand of Waffle Co Wads, unflavored chews. Why do these exist?"
	icon = 'icons/obj/cigarettes.dmi'
	icon_state = "cigpacket"
	item_state = "cigpacket"
	use_sound = SFX_ITEMS_STORAGE_PILLBOTTLE
	w_class = ITEMSIZE_SMALL
	starts_with = list(/obj/item/clothing/mask/chewable/tobacco = 6)

CAPABILITIES(/obj/item/storage/chewables)
	setup(PROC_REF(make_exact_fit))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 2))
	configure(item_sounds(drop = SFX_ITEMS_DROP_SHOVEL))

//Tobacco Tins

/obj/item/storage/chewables/tobacco
	name = "tin of Al Mamun Smooth chewing tobacco"
	desc = "Packaged and shipped straight from Kishar, popularised by the biosphere farmers of Kanondaga."
	icon_state = "chew_generic"
	item_state = "cigpacket"
	starts_with = list(/obj/item/clothing/mask/chewable/tobacco/cheap = 6)
	grid_w = 6
	grid_h = 1

/obj/item/storage/chewables/tobacco/fine
	name = "tin of Suamalie chewing tobacco"
	desc = "Once reserved for the first-class tourists of Oasis, this premium blend has been released for the public to enjoy."
	icon_state = "chew_fine"
	item_state = "Dpacket"
	starts_with = list(/obj/item/clothing/mask/chewable/tobacco/fine = 6)

/obj/item/storage/box/fancy/chewables/tobacco/nico
	name = "box of Nico-Tine gum"
	desc = "A government doctor approved brand of nicotine gum. Cut out the middleman for your addiction fix."
	icon = 'icons/obj/cigarettes.dmi'
	icon_state = "chew_nico"
	item_state = "Epacket"
	starts_with = list(/obj/item/clothing/mask/chewable/tobacco/nico = 6)
	grid_w = 6
	grid_h = 1
	use_sound = SFX_ITEMS_STORAGE_BOX
	var/open = 0 as num
	var/open_state //: text|null
	var/closed_state //: text|null

CAPABILITIES(/obj/item/storage/box/fancy/chewables/tobacco/nico)
	configure(item_sounds(drop = SFX_ITEMS_DROP_BOX))


/obj/item/storage/box/fancy/chewables/tobacco/nico/draw(datum/look/look)
	. = ..()
	if(open)
		look.state(held_count() == 0 ? "[initial(icon_state)]_empty" : (open_state || "[initial(icon_state)]0"))
		if(held_count() >= 1)
			look.overlay("chew_nico[held_count()]")
	else
		look.state(held_count() == 0 ? "[initial(icon_state)]_empty" : (closed_state || initial(icon_state)))

/obj/item/storage/box/fancy/chewables/tobacco/nico/open(mob/user as mob)
	if(open)
		return
	set_open(TRUE)
	..()

/obj/item/storage/box/fancy/chewables/tobacco/nico/close(mob/user as mob)
	set_open(FALSE)
	..()

/obj/item/clothing/mask/chewable/candy
	name = "wad"
	desc = "A chewy wad of wadding material."
	icon_state = "chew"
	type_butt = /obj/item/trash/spitgum
	w_class = ITEMSIZE_TINY
	chem_volume = 50
	chewtime = 300

CAPABILITIES(/obj/item/clothing/mask/chewable/candy)
	configure(movable_motion(throw_speed = 0.5))
	configure(item_worn(slots = SLOT_EARS | SLOT_MASK))
	configure(reagents(add = list(REAGENT_ID_SUGAR = 2)))

/// A wrapped candy's random fruit flavour (rolls()) and how much of it it holds; the candy takes the colour of what it holds.
/obj/item/clothing/mask/chewable/candy/var/flavour //: text|null
/obj/item/clothing/mask/chewable/candy/var/flavour_amount = 0 as num

/// The rolled flavour (reagents(contents_from =)).
/obj/item/clothing/mask/chewable/candy/proc/flavour_contents() as /list /*returns: list(text = num)*/
	return flavour ? list("[flavour]" = flavour_amount) : null


/obj/item/clothing/mask/chewable/candy/gum
	name = "chewing gum"
	desc = "A chewy wad of fine synthetic rubber and artificial flavoring. Be sure to unwrap it, genius."
	icon_state = "gum"
	item_state = "gum"
	wrapped = TRUE
	flavour_amount = 10

CAPABILITIES(/obj/item/clothing/mask/chewable/candy/gum)
	configure(item_worn(slots = TRAIT_NONE))
	rolls(nameof(flavour), pick_one(list(REAGENT_ID_BANANA, REAGENT_ID_BERRYJUICE, REAGENT_ID_GRAPEJUICE, REAGENT_ID_LEMONJUICE, REAGENT_ID_LIMEJUICE, REAGENT_ID_ORANGEJUICE, REAGENT_ID_WATERMELONJUICE)))
	configure(reagents(contents_proc = PROC_REF(flavour_contents), tint = TRUE))


/obj/item/storage/box/gum
	name = "\improper Frooty-Choos flavored gum"
	desc = "A small pack of chewing gum in various flavors."
	icon = 'icons/obj/food_snacks.dmi'
	icon_state = "gum_pack"
	item_state = "candy"
	w_class = ITEMSIZE_TINY
	starts_with = list(/obj/item/clothing/mask/chewable/candy/gum = 5)
	use_sound = SFX_ITEMS_DROP_PAPER
	grid_w = 3
	grid_h = 1
	foldable = null
	trash = VARIANT(/obj/item/trash/gumpack)


CAPABILITIES(/obj/item/storage/box/gum)
	configure(atom_rules(description_fluff = "Frooty-Choos is NanoTrasen's top-selling brand of artificially flavoured fruit-adjacent non-swallowable chew-product. This extremely specific definition places sales figures safely away from competing 'gum' brands."))
	configure(item_worn(slots = SLOT_EARS))
	configure(item_sounds(drop = SFX_ITEMS_DROP_WRAPPER))
	configure(storage(accepts = list(
		/obj/item/clothing/mask/chewable/candy/gum,
		/obj/item/trash/spitgum)))

/obj/item/clothing/mask/chewable/candy/lolli
	name = "lollipop"
	desc = "A simple artificially flavored sphere of sugar on a handle, colloquially known as a sucker. Allegedly one is born every minute. Make sure to unwrap it, genius."
	type_butt = /obj/item/trash/lollibutt
	icon_state = "lollipop"
	item_state = "lollipop"
	wrapped = TRUE
	flavour_amount = 20
	var/list/victims = null //: list(/mob/living = /turf)

/obj/item/clothing/mask/chewable/candy/lolli/chewable_step(datum/act/timer/A)
	chew()
	if(chewtime < 1)
		spitout(0)

/obj/item/clothing/mask/chewable/candy/lolli/container_resist(mob/living/M)
	if(istype(M, /mob/living/voice)) return
	if(victims)
		own_take_member(src, nameof(victims), M)
	to_chat(M, span_warning("You manage to pull yourself free of \the [src]."))
	M.forceMove(get_turf(src))

/obj/item/clothing/mask/chewable/candy/lolli/chew()
	if(victims && victims.len && prob(2))
		for(var/mob/living/F in victims)
			var/message = pick(
				"The tongue swishes you around and presses you against the candy!",
				"You get tossed about in the mouth, between candy and tongue!",
				"The sweet drool of your captor permeates you...",
				"The candy sticks to you, not allowing you to leave the mouth at all!",
				"You get squeezed under the candy, against the tongue!")
			to_chat(F, span_notice(message))
	return ..()

/obj/item/clothing/mask/chewable/candy/lolli/spitout()
	if(victims && victims.len)
		var/mob/living/M = loc
		if(!isliving(M))
			return ..()
		if(pref_allowed(M, M, PREF_SPONT_PRED, PREF_ROLE_PRED) && pref_allowed(M, M, PREF_FOOD_VORE, PREF_ROLE_PRED) && vore_selected_of(M))
			for(var/mob/living/F in victims)
				if(!pref_allowed(F, M, PREF_SPONT_PREY, PREF_ROLE_PREY) || !pref_allowed(F, M, PREF_FOOD_VORE, PREF_ROLE_PREY))
					to_chat(F, span_warning("You manage to pull yourself free of \the [src] at the last second!"))
					to_chat(M, span_notice("[F] barely escapes from your mouth!"))
					F.forceMove(get_turf(src))
				else if(!move_into(vore_selected_of(M), BELLY_SLOT_INTERIOR, F, M))
					F.forceMove(get_turf(src))
				own_take_member(src, nameof(victims), F)
	return ..()

CAPABILITIES(/obj/item/clothing/mask/chewable/candy/lolli)
	configure(item_worn(slots = TRAIT_NONE))
	rolls(nameof(flavour), pick_one(list(REAGENT_ID_BANANA, REAGENT_ID_BERRYJUICE, REAGENT_ID_GRAPEJUICE, REAGENT_ID_LEMONJUICE, REAGENT_ID_LIMEJUICE, REAGENT_ID_ORANGEJUICE, REAGENT_ID_WATERMELONJUICE)))
	configure(reagents(contents_proc = PROC_REF(flavour_contents), tint = TRUE))
	op("stick_on", item(/obj/item/holder), passes(), then(PROC_REF(stuck_on)))
	owns_many(nameof(victims), on_destroy = ON_DESTROY_SPILL)

/// A small living thing in a holder can be stuck to the lollipop (unwrapped); the click goes on.
/obj/item/clothing/mask/chewable/candy/lolli/proc/stuck_on(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/holder))
		if(!(istype(W, /obj/item/holder/micro) || istype(W, /obj/item/holder/mouse)))
			return OP_DECLINE

		if(wrapped)
			to_chat(user, span_warning("You cannot stick [W] to \the [src] without unwrapping it!"))
			return OP_OK

		var/obj/item/holder/H = W

		if(!victims)
			rel_set(src, nameof(victims), list())

		var/mob/living/M = H.held_mob

		move_into(src, nameof(src.victims), M, user) // out of the holder
		rel_clear(H, nameof(H.held_mob))
		consume(H, user)

		to_chat(user, span_notice("You stick [M] to \the [src]."))
		to_chat(M, span_warning("[user] sticks you to \the [src]!"))
		return OP_OK
	return OP_OK

/obj/item/clothing/mask/chewable/candy/lolli/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		if(victims && victims.len)
			. += span_notice("It has [english_list(victims)] stuck on it.")


/obj/item/storage/box/pocky
	name = "\improper Totemo yoi Pocky"
	desc = "A bundle of chocolate-coated bisquit sticks."
	icon = 'icons/obj/food_snacks.dmi'
	icon_state = "pockys"
	item_state = "pocky"
	w_class = ITEMSIZE_TINY
	starts_with = list(/obj/item/clothing/mask/chewable/candy/pocky = 8)
	use_sound = SFX_ITEMS_DROP_PAPER
	grid_w = 2
	foldable = null
	trash = VARIANT(/obj/item/trash/pocky)


CAPABILITIES(/obj/item/storage/box/pocky)
	configure(item_sounds(drop = SFX_ITEMS_DROP_WRAPPER))
	configure(storage(accepts = list(/obj/item/clothing/mask/chewable/candy/pocky)))

/obj/item/clothing/mask/chewable/candy/pocky
	name = "chocolate pocky"
	desc = "A chocolate-coated biscuit stick."
	icon_state = "pockystick"
	item_state = "pocky"
	type_butt = null

CAPABILITIES(/obj/item/clothing/mask/chewable/candy/pocky)
	configure(reagents(add = list(REAGENT_ID_CHOCOLATE = 5)))

/obj/item/clothing/mask/chewable/candy/pocky/chewable_step(datum/act/timer/A)
	chew()
	if(chewtime < 1)
		if(ismob(loc))
			to_chat(loc, span_notice("There's no more of \the [name] left!"))
		spitout(0)


/obj/item/clothing/mask/chewable/proc/configure_wrapped_slots() as null
	if(wrapped)
		set_slot_flags(null)

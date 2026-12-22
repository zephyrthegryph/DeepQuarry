MSG_DEF_SELF(madokaspear/unwield_it_first, "unwield it first")

/* Two-handed Weapons
 * Contains:
 * 		Twohanded
 *		Fireaxe
 *		Double-Bladed Energy Swords
 */

/*##################################################################
##################### TWO HANDED WEAPONS BE HERE~ -Agouri :3 ########
####################################################################*/

//Rewrote TwoHanded weapons stuff and put it all here. Just copypasta fireaxe to make new ones ~Carn
//This rewrite means we don't have two variables for EVERY item which are used only by a few weapons.
//It also tidies stuff up elsewhere.

/*
 * Twohanded
 */
/obj/item/oldtwohanded
	var/wielded = 0 as num
	var/force_wielded = 0 as num
	var/wieldsound = null //: /sound|text|null
	var/unwieldsound = null //: /sound|text|null
	var/base_icon as text|null


/obj/item/oldtwohanded/proc/unwield() as null
	set_wielded(0)
	set_force(combat_of_type(type).force)
	name = "[initial(name)]"

/obj/item/oldtwohanded/proc/wield() as null
	set_wielded(1)
	set_force(force_wielded)
	name = "[initial(name)] (Wielded)"




/obj/item/oldtwohanded/dropped(mob/user, equipping as num, slot as text)
	//handles unwielding a twohanded weapon when dropped as well as clearing up the offhand
	..()
	if(user)
		var/obj/item/held_item = user.get_inactive_hand()
		if(istype(held_item, /obj/item/oldtwohanded))
			var/obj/item/oldtwohanded/O = held_item
			O.unwield()
	return	unwield()

/obj/item/oldtwohanded/draw(datum/look/look)
	..()
	var/drawn_state = look.state_so_far(src)
	drawn_state = look.state("[base_icon][wielded]")
	look.held_state(drawn_state)

/obj/item/oldtwohanded/pickup(mob/user)
	unwield()

CAPABILITIES(/obj/item/oldtwohanded)
	extend(/datum/act/equip, needs(req_is(nameof(wielded), FALSE, because = MSG(madokaspear/unwield_it_first))))
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/oldtwohanded/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor

	if(wielded) //Trying to unwield it
		unwield()
		to_chat(user, span_notice("You are now carrying the [name] with one hand."))
		if (src.unwieldsound)
			playsound(src.loc, unwieldsound, 50, 1)

		var/obj/item/oldtwohanded/offhand/O = user.get_inactive_hand()
		if(O && istype(O))
			O.unwield()

	else //Trying to wield it
		if(user.get_inactive_hand())
			to_chat(user, span_warning("You need your other hand to be empty"))
			return TRUE
		wield()
		to_chat(user, span_notice("You grab the [initial(name)] with both hands."))
		if (src.wieldsound)
			playsound(src.loc, wieldsound, 50, 1)

		var/obj/item/oldtwohanded/offhand/O = new(user) ////Let's reserve his other hand~
		O.name = "[initial(name)] - offhand"
		O.desc = "Your second grip on the [initial(name)]"
		user.put_in_inactive_hand(O)

	return TRUE

///////////OFFHAND///////////////
/obj/item/oldtwohanded/offhand
	w_class = ITEMSIZE_HUGE
	icon_state = "offhand"
	name = "offhand"

/obj/item/oldtwohanded/offhand/unwield()
	spent(src)

/obj/item/oldtwohanded/offhand/wield()
	spent(src)

/// Shows the mapped sprite, none of the parent's states.
/obj/item/oldtwohanded/offhand/draw(datum/look/look)
	..()
	look.state(null)

//spears, bay edition
/obj/item/oldtwohanded/spear
	icon_state = "spearglass0"
	base_icon = "spearglass"
	name = "spear"
	desc = "A haphazardly-constructed yet still deadly weapon of ancient design."
	w_class = ITEMSIZE_LARGE
	force_wielded = 22 // Was 13, Buffed - RR

CAPABILITIES(/obj/item/oldtwohanded/spear)
	configure(item_combat(injury_kind = INJURY_PIERCE))
	configure(movable_motion(throw_speed = 3))
	configure(item_worn(slots = SLOT_BACK))
	configure(item_thrown(force = 20))
	configure(item_combat(force = 14, edge = 0, sharp = 1, attack_verbs = list("attacked", "poked", "jabbed", "torn", "gored")))
	configure(item_sounds(hit = SFX_WEAPONS_BLADESLICE))

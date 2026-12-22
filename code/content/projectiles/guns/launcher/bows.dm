/obj/item/arrow/standard
	name = "arrow"
	desc = "It's got a tip for you - get the point?"
	icon = 'icons/obj/guns/projectile/bows.dmi'
	icon_state = "arrow"
	item_state = "bolt"
	w_class = ITEMSIZE_NORMAL

/obj/item/arrow/energy
	name = "hardlight arrow"
	desc = "An arrow made out of energy! Classic?"
	icon = 'icons/obj/guns/projectile/bows.dmi'
	icon_state = "hardlight"
	item_state = "bolt"
	w_class = ITEMSIZE_NORMAL

CAPABILITIES(/obj/item/arrow/energy)
	configure(item_combat(injury_kind = INJURY_CUT, embed_chance = 0))
	configure(item_thrown(force = 10, catchable = FALSE))
	configure(item_combat(sharp = TRUE, edge = TRUE))

/obj/item/arrow/energy/throw_impact(atom/hit_atom)
	. = ..()
	consume(src)

/obj/item/arrow/energy/equipped()
	if(isliving(loc))
		var/mob/living/L = loc
		L.drop_from_inventory(src)
	consume(src) // An equipped hardlight arrow dissipates after its compulsory drop.

/obj/item/gun/launcher/crossbow/bow
	name = "shortbow"
	desc = "A common shortbow, capable of firing arrows at high speed towards a target. Useful for hunting while keeping quiet."
	icon = 'icons/obj/guns/projectile/bows.dmi'
	icon_override = 'icons/obj/guns/projectile/bows.dmi'
	icon_state = "bow"
	item_state = "bow"
	fire_sound = SFX_WEAPONS_PUNCHMISS // TODO: Decent THWOK noise.
	fire_sound_text = "a solid thunk"
	fire_delay = 25
	release_force = 20
	release_speed = 15
	var/drawn = FALSE as num
	is_bow = TRUE

	///Var for attack_self chain
	var/hardlight = FALSE as num

/obj/item/gun/launcher/crossbow/bow/update_release_force(obj/item/projectile)
	return 0

/obj/item/gun/launcher/crossbow/bow/proc/unload(mob/user) as null
	var/obj/item/arrow/A = bolt
	rel_take(src, nameof(bolt))
	set_drawn(FALSE)
	A.forceMove(get_turf(user))
	user.put_in_hands(A)

/obj/item/gun/launcher/crossbow/bow/consume_next_projectile(mob/user)
	if(!drawn)
		to_chat(user, span_warning("\The [src] is not drawn back!"))
		return null
	return bolt

/obj/item/gun/launcher/crossbow/bow/handle_post_fire(mob/user, atom/target)
	rel_take(src, nameof(bolt))
	set_drawn(FALSE)
	..()

CAPABILITIES(/obj/item/gun/launcher/crossbow/bow)
	configure(item_worn(slots = SLOT_BACK))
	op("interaction_hand", hand(), then(PROC_REF(interaction_hand)))
	op("draw_bow", ai(), wait(2.5 SECONDS), then(PROC_REF(drawn_fully)))

/// Old attack_hand.
/obj/item/gun/launcher/crossbow/bow/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(loc == user && bolt && !drawn)
		act_message(user, src, MSG_SELF(span_infoplain("You remove [bolt] from %T%.")), \
			MSG_OTHERS(span_infoplain(span_bold("%U%") + " removes [bolt] from %T%.")))
		unload(user)
	else
		return OP_DECLINE
	return TRUE

/// Old attack_self (the gun self-use chain: /obj/item/gun/proc/gun_self()).
/obj/item/gun/launcher/crossbow/bow/gun_operate(datum/act/op/A, callback as num)
	var/mob/user = A.actor
	. = ..()
	if(. == OP_OK)
		return OP_OK
	if(hardlight)
		return OP_DECLINE
	if(drawn)
		act_message(user, src, MSG_SELF(span_infoplain("You relax the tension on %T%'s string.")), \
			MSG_OTHERS(span_infoplain(span_bold("%U%") + " relaxes the tension on %T%'s string.")))
		set_drawn(FALSE)
	else
		draw_string(user)

/obj/item/gun/launcher/crossbow/bow/draw_string(mob/user)
	if(!bolt)
		to_chat(user, span_infoplain("You don't have anything nocked to [src]."))
		return

	if(user.restrained())
		return

	rel_set(src, nameof(current_user), user)
	act_message(user, src, MSG_SELF(span_notice("You begin to draw back the string of %T%.")), \
		MSG_OTHERS(span_infoplain(span_bold("%U%") + " begins to draw back the string of %T%.")))
	perform_op(user, src, "draw_bow", null, ORIGIN_SYSTEM, AUTH_PHYSICAL)

/obj/item/gun/launcher/crossbow/bow/proc/drawn_fully(datum/act/op/A) as null
	var/mob/user = A.actor
	set_drawn(TRUE)
	act_message(user, src, MSG_SELF(span_infoplain("You draw the string on %T% back fully!")), \
		MSG_OTHERS(span_infoplain(span_bold("%U%") + "draws the string on %T% back fully!")))

/// Old attackby. It never called ..(): any item stops here, but afterattack still follows.
/obj/item/gun/launcher/crossbow/bow/gun_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/W = A.held
	. = OP_PASS
	if(!bolt && istype(W,/obj/item/arrow/standard))
		if(!move_into(src, nameof(src.bolt), W, user))
			return
		act_message(user, src, MSG_SELF(span_infoplain("You slide [bolt] into %T%.")), MSG_OTHERS(span_infoplain("%U% slides [bolt] into %T%.")))

/obj/item/gun/launcher/crossbow/bow/appearance_draw_suffix()
	if(drawn)
		return "_firing"
	if(bolt)
		return "_loaded"
	return ""
/// The look (the draw sweep: from its template).
/obj/item/gun/launcher/crossbow/bow/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][appearance_draw_suffix()]")



/obj/item/gun/launcher/crossbow/bow/hardlight
	name = "hardlight bow"
	icon_state = "bow_hardlight"
	item_state = "bow_hardlight"
	desc = "An energy bow, capable of producing arrows from an internal power supply."
	hardlight = TRUE

CAPABILITIES(/obj/item/gun/launcher/crossbow/bow/hardlight)
	owns_one(nameof(bolt))

/obj/item/gun/launcher/crossbow/bow/hardlight/unload(mob/user)
	rel_clear(src, nameof(bolt))

/// Old attack_self (the gun self-use chain: /obj/item/gun/proc/gun_self()).
/obj/item/gun/launcher/crossbow/bow/hardlight/gun_operate(datum/act/op/A, callback as num)
	var/mob/user = A.actor
	. = ..()
	if(. == OP_OK)
		return OP_OK
	if(drawn)
		act_message(user, src, MSG_SELF(span_infoplain("You relax the tension on %T%'s string.")), \
			MSG_OTHERS(span_infoplain(span_bold("%U%") + " relaxes the tension on %T%'s string.")))
		set_drawn(FALSE)
		return
	// Automatically knock the arrow as it forms
	if(!bolt)
		act_message(user, src, MSG_SELF(span_infoplain("You fabricate a new hardlight projectile with %T%.")), \
			MSG_OTHERS(span_infoplain(span_bold("%U%") + " fabricates a new hardlight projectile with %T%.")))
		rel_set(src, nameof(bolt), new /obj/item/arrow/energy(src))
	draw_string(user)

/obj/item/gun/launcher/crossbow/bow/glamour
	name = "glamour bow"
	desc = "A glamour bow, capable of firing arrows at high speed towards a target. Useful for hunting while keeping quiet."
	icon = 'icons/obj/guns/projectile/bows.dmi'
	icon_override = 'icons/obj/guns/projectile/bows.dmi'
	icon_state = "gbow"
	item_state = "gbow"

/obj/item/arrow/standard/glamour
	name = "glamour arrow"
	icon = 'icons/obj/guns/projectile/bows.dmi'
	icon_state = "garrow"

CAPABILITIES(/obj/item/arrow/standard/glamour)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(item_combat(edge = TRUE))

/obj/item/melee/energy
	var/active = 0 as num
	var/active_force as num|null
	var/active_throwforce as num|null
	var/active_armourpen as num|null
	var/active_w_class as num|null
	var/active_embed_chance = 0 as num		//In the off chance one of these is supposed to embed, you can just tweak this var
	/// What the lit blade inflicts.
	var/active_injury_kind = INJURY_CUT as num
	/// Mixed harm of the lit blade (see /obj/item/var/injury_kinds), or null.
	var/alist/active_injury_kinds //: alist(num = num)
	flags = NOCONDUCT | NOBLOODY
	var/lrange = 2 as num
	var/lpower = 2 as num
	var/lcolor = "#0099FF" as text|null
	var/colorable = FALSE as num
	var/rainbow = FALSE as num
	// If it uses energy.
	var/use_cell = FALSE as num
	var/hitcost = 120 as num
	var/obj/item/cell/bcell = null
	var/cell_type = /obj/item/cell/device //: path /obj/item/cell
	item_icons = list(
			slot_l_hand_str = 'icons/mob/items/lefthand_melee.dmi',
			slot_r_hand_str = 'icons/mob/items/righthand_melee.dmi',
			)
	///Var for attack_self handling
	var/special_handling = FALSE as num

/obj/item/melee/energy/sword/green
	colorable = FALSE
	lcolor = "#008000"

/obj/item/melee/energy/sword/red
	colorable = FALSE
	lcolor = "#FF0000"

/obj/item/melee/energy/sword/blue
	colorable = FALSE
	lcolor = "#0000FF"

/obj/item/melee/energy/sword/purple
	colorable = FALSE
	lcolor = "#800080"

/obj/item/melee/energy/sword/white
	colorable = FALSE
	lcolor = "#FFFFFF"

/obj/item/melee/energy/proc/activate(mob/living/user) as null
	if(active)
		return
	set_active(1)
	if(rainbow)
		set_item_state("[icon_state]_blade_rainbow")
	else
		set_item_state("[icon_state]_blade")
	set_embed_chance(active_embed_chance)
	set_force(active_force)
	set_throwforce(active_throwforce)
	set_armor_penetration(active_armourpen)
	set_sharp(TRUE)
	set_edge(TRUE)
	set_injury_kind(active_injury_kind)
	set_injury_kinds(active_injury_kinds)
	set_w_class(active_w_class)
	play_sfx(src, SFX_WEAPONS_SABERON)
	set_glow(src, GLOW(lrange, lpower, lcolor))

/obj/item/melee/energy/proc/deactivate(mob/living/user) as null
	if(!active)
		return
	play_sfx(src, SFX_WEAPONS_SABEROFF)
	set_item_state("[icon_state]")
	set_active(0)
	set_embed_chance(combat_of_type(type).embed_chance)
	set_force(combat_of_type(type).force)
	set_throwforce(thrown_of_type(type).force)
	set_armor_penetration(combat_of_type(type).armor_penetration)
	set_sharp(combat_of_type(type).sharp)
	set_edge(combat_of_type(type).edge)
	set_injury_kind(combat_of_type(type).injury_kind)
	set_injury_kinds(null)
	set_w_class(initial(w_class))
	set_glow(src, GLOW(0, 0, null))

/obj/item/melee/energy/proc/use_charge(cost as num) as num
	if(active)
		if(bcell)
			if(bcell.checked_use(cost))
				return 1
			else
				return 0
	return null

/obj/item/melee/energy/examine(mob/user)
	. = ..()
	if(use_cell && Adjacent(user))
		if(bcell)
			. += span_notice("The blade is [round(bcell.percent())]% charged.")
		else
			. += span_warning("The blade does not have a power source installed.")
	if(colorable)
		. += span_notice("Alt-click to recolor it.")


CAPABILITIES(/obj/item/melee/energy)
	cell_grid(w = 1, h = 2, holds = nameof(bcell), access = needs(req(PROC_REF(grid_screwdriver_held))))
	configure(item_combat(sharp = FALSE, edge = FALSE, armor_penetration = 0))
	op("item", item(/obj/item), then(PROC_REF(interaction_item)))
	op("recolor", hand(), ungated(), gesture(GESTURE_ALT), label("Recolor"), when(nameof(colorable)),
		asks(/datum/prompt/yes_no, fields = list("title" = "Confirm Recolor", "question" = "Are you sure you want to recolor your blade?", "timeout" = 0), step = "sure"),
		asks(/datum/prompt/color/blade_recolor, fields = list("title" = "Choose Energy Color", "default" = "lcolor"), step = "colour", when_proc = PROC_REF(recolor_confirmed)),
		then(PROC_REF(blade_recolored)))
	owns_one(nameof(bcell), /obj/item/cell)
	op("power", in_hand(), when(not(nameof(special_handling))), label("Toggle energy weapon"), then(PROC_REF(energy_power_requested)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), wait(0), then(PROC_REF(screwdriver_used)))
	op("use_multitool", tool(TOOL_MULTITOOL), wait(0), then(PROC_REF(multitool_used)))

/obj/item/melee/energy/proc/energy_power_requested(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(use_cell)
		if((!bcell || bcell.charge < hitcost) && !active)
			to_chat(user, span_notice("\The [src] does not seem to have power."))
			return OP_OK

	if (active)
		if (CLUMSY_HARM_CHANCE(user))
			act_message(user, src, MSG_SELF(span_danger("You accidentally cut yourself with %T%.")), \
				MSG_OTHERS(span_danger("%U% accidentally cuts %THEIR% with %T%.")))
			user.injure(INJURY_CUT, 5, source = src)
			user.injure(INJURY_BURN, 5, source = src)
		deactivate(user)
	else
		activate(user)


	add_fingerprint(user)
	return OP_OK

/obj/item/melee/energy/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(active && use_cell)
		if(!use_charge(hitcost))
			deactivate(user)
			visible_message(span_notice("\The [src]'s blade flickers, before deactivating."))
			return ITEM_INTERACT_FAILURE
	return ..()


/// Old attackby: a cell of its kind goes in (anything else goes on to the hit).
/obj/item/melee/energy/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(use_cell)
		if(istype(W, cell_type))
			if(!bcell)
				if(!move_into(src, nameof(src.bcell), W, user))
					return OP_DECLINE
				to_chat(user, span_notice("You install a cell in [src]."))
			else
				to_chat(user, span_notice("[src] already has a cell."))
	return OP_DECLINE

/obj/item/melee/energy/proc/multitool_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!colorable || active)
		return OP_DECLINE
	set_rainbow(!rainbow)
	to_chat(user, span_notice("You manipulate the color controller in [src]."))
	return OP_OK

/obj/item/melee/energy/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!use_cell || !bcell)
		return OP_DECLINE
	bcell.forceMove(get_turf(loc))
	rel_take(src, nameof(bcell))
	to_chat(user, span_notice("You remove the cell from \the [src]."))
	deactivate()
	return OP_OK

/obj/item/melee/energy/get_cell()
	return bcell

/// The look: the blade over the hilt, in the blade's colour (white for the rainbow blade).
/obj/item/melee/energy/draw(datum/look/look)
	..()
	var/base = initial(icon_state) // the type's own state, never the live one: a draw that read it saw the previous draw's result (altevian "_active")
	if(rainbow)
		look.set_color("FFFFFF")
		look.overlay(look_appearance(icon, "[base]_blade_rainbow", color = "FFFFFF"), active)
	else
		look.set_color(lcolor)
		look.overlay(look_appearance(icon, "[base]_blade", color = lcolor), active)

/// The recolour was confirmed: the colour picker is next.
/obj/item/melee/energy/proc/recolor_confirmed(datum/act/op/A) as num
	var/datum/prompt/R = A.step_answers?["sure"]
	return !!R?.value

/// Old click_alt: a colourable blade takes the picked colour, after a yes.
/obj/item/melee/energy/proc/blade_recolored(datum/act/op/A) as num
	var/datum/prompt/R = A.step_answers?["colour"]
	if(!R)
		return OP_OK
	if(R.value)
		set_lcolor(sanitize_hexcolor(R.value))
	if(active)
		set_glow(src, GLOW(lrange, lpower, lcolor))
	return OP_OK

/*
 * Energy Axe
 */
/obj/item/melee/energy/axe
	name = "energy axe"
	desc = "An energised battle axe."
	icon_state = "eaxe"
	item_state = "eaxe"
	colorable = FALSE
	lcolor = null
	//active_force = 150 //holy...
	active_force = 60
	active_armourpen = 65
	active_throwforce = 35
	active_w_class = ITEMSIZE_HUGE
	w_class = ITEMSIZE_NORMAL
	active_injury_kinds = alist(INJURY_BURN = 1/3, INJURY_CUT = 2/3)

CAPABILITIES(/obj/item/melee/energy/axe)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	configure(item_thrown(force = 10))
	configure(item_combat(force = 20, armor_penetration = 20, attack_verbs = list("attacked", "chopped", "cleaved", "torn", "cut"), sharp = TRUE, edge = TRUE, can_cleave = TRUE))

/obj/item/melee/energy/axe/activate(mob/living/user)
	..()
	to_chat(user, span_notice("\The [src] is now energised."))

/obj/item/melee/energy/axe/deactivate(mob/living/user)
	..()
	to_chat(user, span_notice("\The [src] is de-energised. It's just a regular axe now."))

/obj/item/melee/energy/axe/charge
	name = "charge axe"
	desc = "An energised axe."
	active_force = 35
	active_throwforce = 20
	active_armourpen = 30

	use_cell = TRUE
	hitcost = 120

CAPABILITIES(/obj/item/melee/energy/axe/charge)
	configure(item_combat(force = 15))

CAPABILITIES(/obj/item/melee/energy/axe/charge/loaded)
	owns_one(nameof(bcell), starts = /obj/item/cell/device/weapon, on_destroy = ON_DESTROY_CONTAINED)

/*
 * Energy Sword
 */
/obj/item/melee/energy/sword
	name = "energy sword"
	desc = "May the force be within you."
	icon_state = "esword"
	item_state = "esword"
	active_force = 30
	active_armourpen = 50
	active_throwforce = 20
	active_w_class = ITEMSIZE_HUGE
	w_class = ITEMSIZE_SMALL
	flags = NOBLOODY
	colorable = TRUE

	projectile_parry_chance = 65

CAPABILITIES(/obj/item/melee/energy/sword)
	configure(atom_rules(description_antag = "The energy sword is a very strong melee weapon, capable of severing limbs easily, if they are targeted.  It can also has a chance \
	to block projectiles and melee attacks while it is on and being held.  The sword can be toggled on or off by using it in your hand.  While it is off, \
	it can be concealed in your pocket or bag."))
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	configure(item_thrown(force = 5))
	configure(item_combat(force = 3))
	configure(item_sounds(drop = SFX_ITEMS_DROP_SWORD, pickup = SFX_ITEMS_PICKUP_SWORD))

/obj/item/melee/energy/sword/dropped(mob/user, equipping as num, slot as text)
	..()
	if(!istype(loc,/mob))
		deactivate(user)

/obj/item/melee/energy/sword/activate(mob/living/user)
	if(!active)
		to_chat(user, span_notice("\The [src] is now energised."))

	..()
	set_attack_verb(list("attacked", "slashed", "stabbed", "sliced", "torn", "ripped", "diced", "cut"))

/obj/item/melee/energy/sword/deactivate(mob/living/user)
	if(active)
		to_chat(user, span_notice("\The [src] deactivates!"))
	..()
	set_attack_verb(list())

/obj/item/melee/energy/sword/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(active && default_parry_check(user, attacker, damage_source) && prob(60))
		act_message(user, src, others = span_danger("%U% parries [attack_text] with %T%!"))

		fx_sparks(user.loc, 5, FALSE)
		play_sfx(src, SFX_WEAPONS_BLADE1)
		return 1
	if(active && unique_parry_check(user, attacker, damage_source) && prob(projectile_parry_chance))
		act_message(user, src, others = span_danger("%U% deflects [attack_text] with %T%!"))

		fx_sparks(user.loc, 5, FALSE)
		play_sfx(src, SFX_WEAPONS_BLADE1)
		return 1

	return 0

/obj/item/melee/energy/sword/unique_parry_check(mob/user, mob/attacker, atom/damage_source)
	if(user.incapacitated() || !istype(damage_source, /obj/item/projectile/))
		return 0

	var/bad_arc = reverse_direction(user.dir)
	if(!check_shield_arc(user, bad_arc, damage_source, attacker))
		return 0

	return 1

/obj/item/melee/energy/sword/pirate
	name = "energy cutlass"
	desc = "Arrrr matey."
	icon_state = "cutlass"
	item_state = "cutlass"
	colorable = TRUE

/*
 *Ionic Rapier
 */

/obj/item/melee/energy/sword/ionic_rapier
	name = "ionic rapier"
	desc = "Designed specifically for disrupting electronics at close range, it is extremely deadly against synthetics, but almost harmless to pure organic targets."
	icon_state = "ionrapier"
	item_state = "ionrapier"
	active_force = 5
	active_armourpen = 80
	active_throwforce = 3
	active_embed_chance = 0
	flags = NOBLOODY
	lrange = 2
	lpower = 2
	lcolor = "#0000FF"
	projectile_parry_chance = 30	// It's not specifically designed for cutting and slashing, but it can still, maybe, save your life.

CAPABILITIES(/obj/item/melee/energy/sword/ionic_rapier)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(item_combat(sharp = TRUE, edge = TRUE, armor_penetration = 0))

/obj/item/melee/energy/sword/ionic_rapier/afterattack(atom/movable/AM, mob/living/user, proximity as num)
	if(istype(AM, /obj) && proximity && active)
		// EMP stuff.
		var/obj/O = AM
		O.emp_act(EMP_LIGHT) // A weaker severity is used because this has infinite uses.
		play_sfx(O, SFX_EFFECTS_EMPULSE)
		user.setClickCooldown(user.get_attack_speed(src)) // A lot of objects don't set click delay.
	return ..()

/obj/item/melee/energy/sword/ionic_rapier/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text)
	. = ..()
	if(HAS_SYNTHETIC_BIOLOGY(target) && active)
		// Do some extra damage.  Not a whole lot more since emp_act() is pretty nasty on FBPs already.
		target.emp_act(EMP_LIGHT) // A weaker severity is used because this has infinite uses.
		play_sfx(target, SFX_EFFECTS_EMPULSE)
		target.injure(INJURY_BURN, combat_of(src).force * 3, source = src) // 15 Burn, for 20 total.
		play_sfx(target, SFX_WEAPONS_BLADE1, 2)

		// Make lesser robots really mad at us.
		if(kind_of(target).mob_class & MOB_CLASS_SYNTHETIC)
			if((target.ai_brain != null))
				target.taunt(user)
			target.injure(INJURY_BURN, combat_of(src).force * 6, source = src) // 30 Burn, for 50 total.

/obj/item/melee/energy/sword/ionic_rapier/lance
	name = "zero-point lance"
	desc = "Designed specifically for disrupting electronics at relatively close range, however it is still capable of dealing some damage to living beings."
	active_force = 20
	active_armourpen = 15

CAPABILITIES(/obj/item/melee/energy/sword/ionic_rapier/lance)
	configure(item_combat(reach = 2))

/*
 * Charge blade. Uses a cell, and costs energy per strike.
 */

/obj/item/melee/energy/sword/charge
	name = "charge sword"
	desc = "A small, handheld device which emits a high-energy 'blade'."
	active_force = 25
	active_armourpen = 25
	projectile_parry_chance = 40
	colorable = TRUE

	hitcost = 75

CAPABILITIES(/obj/item/melee/energy/sword/charge/loaded)
	owns_one(nameof(bcell), starts = /obj/item/cell/device/weapon, on_destroy = ON_DESTROY_CONTAINED)

//Energy Blade (ninja uses this)

//Can't be activated or deactivated, so no reason to be a subtype of energy
/obj/item/melee/energy/blade
	name = "energy blade"
	desc = "A concentrated beam of energy in the shape of a blade. Very stylish... and lethal."
	icon_state = "blade"
	item_state = "blade"
	anchored = TRUE    // Never spawned outside of inventory, should be fine.
	w_class = ITEMSIZE_HUGE//So you can't hide it in your pocket or some such.
	flags = NOBLOODY
	var/mob/living/creator
	projectile_parry_chance = 60
	lcolor = "#00FF00"
	special_handling = TRUE

/// Declared setup: prepare blade glow, after its parents initialize.
/obj/item/melee/energy/blade/proc/prepare_blade_glow() as null

	set_glow(src, GLOW(lrange, lpower, lcolor))

CAPABILITIES(/obj/item/melee/energy/blade)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(movable_motion(throw_range = 1, throw_speed = 1))
	setup(PROC_REF(prepare_blade_glow))
	configure(item_worn(flags = DROPDEL | NOSTRIP))
	configure(item_thrown(force = 1))
	configure(item_combat(force = 40, armor_penetration = 100, sharp = TRUE, edge = TRUE, attack_verbs = list("attacked", "slashed", "stabbed", "sliced", "torn", "ripped", "diced", "cut")))
	without("power") // special_handling: a summoned blade is never toggled, only dismissed
	after_init(1, then(PROC_REF(check_held))) // after the hand that made it has taken it
	op("dismiss", in_hand(), label("Dismiss energy blade"), then(PROC_REF(blade_dismiss_requested)))
	ref_one(nameof(creator), /mob/living)

/obj/item/melee/energy/blade/proc/blade_dismiss_requested(datum/act/op/A) as num
	A.actor.drop_from_inventory(src)
	expire(0.1 SECONDS)
	return OP_OK

/// Goes away once it leaves its creator's hands: checked after it is made, dropped or moved
/// between hands, never polled.
/obj/item/melee/energy/blade/proc/check_held(datum/act/A) as null
	if(!creator() || loc != creator() || !creator().item_is_in_hands(src))
		// Tidy up a bit.
		if(isliving(loc))
			var/mob/living/carbon/human/host = loc
			if(istype(host))
				for(var/obj/item/organ/external/organ in host.organs)
					for(var/obj/item/O in organ.implants)
						if(O == src)
							rel_remove(organ, nameof(organ.implants), src)
			rel_remove(host, nameof(host.pinned), src)
			rel_remove(host, nameof(host.embedded), src)
			host.drop_from_inventory(src)
		expire(1)

/obj/item/melee/energy/blade/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(default_parry_check(user, attacker, damage_source) && prob(60))
		act_message(user, src, others = span_danger("%U% parries [attack_text] with %T%!"))

		fx_sparks(user.loc, 5, FALSE)
		play_sfx(src, SFX_WEAPONS_BLADE1)
		return 1
	if(unique_parry_check(user, attacker, damage_source) && prob(projectile_parry_chance))
		act_message(user, src, others = span_danger("%U% deflects [attack_text] with %T%!"))

		fx_sparks(user.loc, 5, FALSE)
		play_sfx(src, SFX_WEAPONS_BLADE1)
		return 1

	return 0

/obj/item/melee/energy/blade/unique_parry_check(mob/user, mob/attacker, atom/damage_source)

	if(user.incapacitated() || !istype(damage_source, /obj/item/projectile/))
		return 0

	var/bad_arc = reverse_direction(user.dir)
	if(!check_shield_arc(user, bad_arc, damage_source, attacker))
		return 0

	return 1

//Energy Spear

/obj/item/melee/energy/spear
	name = "energy spear"
	desc = "Concentrated energy forming a sharp tip at the end of a long rod."
	icon_state = "espear"
	w_class = ITEMSIZE_LARGE
	active_force = 25
	active_armourpen = 75
	active_throwforce = 30
	active_w_class = ITEMSIZE_HUGE
	colorable = TRUE

	lcolor = "#800080"

CAPABILITIES(/obj/item/melee/energy/spear)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(movable_motion(throw_range = 11, throw_speed = 7))
	configure(item_thrown(force = 10))
	configure(item_combat(armor_penetration = 0, sharp = TRUE, edge = TRUE, force = 5, reach = 2))

/obj/item/melee/energy/spear/activate(mob/living/user)
	if(!active)
		to_chat(user, span_notice("\The [src] is now energised."))
	..()
	set_attack_verb(list("jabbed", "stabbed", "impaled"))

/obj/item/melee/energy/spear/deactivate(mob/living/user)
	if(active)
		to_chat(user, span_notice("\The [src] deactivates!"))
	..()
	set_attack_verb(list("whacked", "beat", "slapped", "thonked"))

/obj/item/melee/energy/spear/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(active && default_parry_check(user, attacker, damage_source) && prob(50))
		act_message(user, src, others = span_danger("%U% parries [attack_text] with %T%!"))
		fx_sparks(user.loc, 5, FALSE)
		play_sfx(src, SFX_WEAPONS_BLADE1)
		return 1
	return 0

// === merged from energy_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/item/melee/energy/sword/imperial
	name = "energy gladius"
	desc = "A broad, short energy blade.  You'll be glad to have this in a fight."
	icon_state = "impsword"
	icon = 'icons/obj/weapons_vr.dmi'
	item_icons = list(slot_l_hand_str = 'icons/mob/items/lefthand_melee_vr.dmi', slot_r_hand_str = 'icons/mob/items/righthand_melee_vr.dmi')
	colorable = FALSE
	lcolor = "#FFFFFF"

/obj/item/melee/energy/sword/altevian
	name = "plasma blade cutter"
	desc = "A device that's primarily used to cut through hull plating and interior structure, but also doubles as a deadly weapon. It's normally seen in the hands of altevian engineers as they carry out salvage work."
	icon_state = "altevian-cutter"
	item_state = "altevian-cutter"
	icon = 'icons/obj/weapons_vr.dmi'
	item_icons = list(slot_l_hand_str = 'icons/mob/items/lefthand_melee_vr.dmi', slot_r_hand_str = 'icons/mob/items/righthand_melee_vr.dmi')
	colorable = FALSE
	lcolor = "#FFFFFF"

/obj/item/melee/energy/sword/altevian/draw(datum/look/look)
	..()
	look.state(active ? "[initial(icon_state)]_active" : initial(icon_state))

/obj/item/melee/energy/blade/dropped(mob/user, equipping as num, slot as text)
	. = ..()
	after(src, 0, PROC_REF(check_held))

/obj/item/melee/energy/blade/equipped(mob/user, slot as text)
	. = ..()
	after(src, 0, PROC_REF(check_held))


/// Relation view: creator (reads null once it is gone).
/obj/item/melee/energy/blade/proc/creator() as /mob/living
	return creator

/datum/prompt/color/blade_recolor
	timeout = 0
	ask_flags = ASK_NEAR_SUBJECT | ASK_CAPABLE
	recheck_on_open = TRUE

/// The original picker delivered raw text to the effect's sanitize_hexcolor call.
/datum/prompt/color/blade_recolor/normalize(given as text)
	return istext(given) ? given : null

/datum/prompt/color/blade_recolor/present(mob/user)
	var/datum/tgui_color_picker/prompt/picker = new(user, question, title || "Pick a color", default || "#000000", timeout, TRUE, GLOB.tgui_always_state)
	rel_set(picker, nameof(picker.prompt), src)
	picker.tgui_interact(user)
	return picker

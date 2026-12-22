/obj/item
	name = "item"
	icon = 'icons/obj/weapons.dmi' //'icons/obj/items.dmi' //It was accidentally set to weapons.dmi 11 months ago...leaving it as is until further analysis
	w_class = ITEMSIZE_NORMAL

	// r_speed removed (dead, 0 refs)
	// burn_point removed (dead, 0 refs)
	pass_flags = PASSTABLE
	pressure_resistance = 5
//	causeerrorheresoifixthis
	// --- Phased player melee (windup -> swing -> recovery). See code/modules/mob/living/melee_swing.dm ---


	var/tmp/list/actions /* list of /datum/action's that this item has. */ //: list(/datum/action)

	//This flag is used to determine when items in someone's inventory cover others. IE helmets making it so you can't see glasses, etc.
	//It should be used purely for appearance. For gameplay effects caused by items covering body parts, use body_parts_covered.


	var/canremove = TRUE as num //Mostly for Ninja code at this point but basically will not allow the item to be removed if set to 0. /N


	var/icon_override = null  /* Used to override hardcoded clothing dmis in human clothing proc. */ //: /icon|/file|null

	//** These specify item/icon overrides for _slots_

	var/list/item_state_slots /* overrides the default item_state for particular slots. */ //: list(text = text)

	// Used to specify the icon file to be used when the item is worn. If not set the default icon for that slot will be used.
	// If icon_override or sprite_sheets are set they will take precendence over this, assuming they apply to the slot in question.
	// Only SLOT_ID_HAND_L/SLOT_ID_HAND_R are implemented at the moment. Others to be implemented as needed.
	var/list/item_icons //: list(text = /file|/icon)

	//** These specify item/icon overrides for _species_

	/* Species-specific sprites, concept stolen from Paradise//vg/.
	ex:
	sprite_sheets = list(
		SPECIES_TAJARAN = 'icons/cat/are/bad'
		)
	If index term exists and icon_override is not set, this sprite sheet will be used.
	*/
	var/list/sprite_sheets //: list(text = /file)

	// Species-specific sprite sheets for inventory sprites
	// Works similarly to worn sprite_sheets, except the alternate sprites are used when the clothing/refit_for_species() proc is called.

	var/addblends as text|null // Icon overlay for ADD highlights when applicable.


	// Pickup/Drop/Equip/Throw Sounds



	var/persist_storable = TRUE as num		//If this is true, this item can be stored in the item bank.
									//This is automatically set to false when an item is removed from storage

	var/list/possessed_voice /* Allows for items to be possessed/inhabited by voices. */ //: list(/mob/living/voice)
	var/list/tool_qualities //: list(text)
	var/datum/identification/identity = null // owned: identification datum, refers back to its holder

	var/d_mult = 1 as num //digest stage descriptions
	var/gurgled = FALSE as num
	var/gurgled_color as text|null


/// Most items start on a turf or in a container with no tool table. Check both in one setup step.
/obj/item/proc/setup_item_defaults() as null
	if(tool_qualities)
		tool_qualities = intern_list(tool_qualities)
	make_declared_actions()

/// The actions a type declares (actions_types) are made when the item is first held or worn (equipped()), not at construction: each is a datum, a relation
/// entry and an observer, and most items are never carried. An item made straight into a mob's hands or slots makes them now.
/obj/item/proc/make_declared_actions() as null
	if(ismob(loc))
		ensure_declared_actions()

/// Makes the declared actions the item does not have yet. Safe to call again.
/obj/item/proc/ensure_declared_actions() as null
	var/list/declared /*: list(path) */ = item_rules_of(src).actions_types
	if(!declared)
		return
	for(var/path in declared)
		var/have = FALSE
		for(var/datum/action/existing as anything in actions)
			if(existing.type == path)
				have = TRUE
				break
		if(!have)
			add_item_action(path)

/// The chance (0-100) this item lodges in a body it hits: the one its type declares, or, left on the size default (-1), the one its weight and edge give. Worked out
/// when asked: an item made once and never swung would otherwise take a private copy of its combat trait at construction just to hold this number.
/obj/item/proc/embed_chance_now() as num
	var/datum/type_trait/item_combat/combat = combat_of(src)
	if(combat.embed_chance >= 0)
		return combat.embed_chance
	return max(5, round(combat.force / (combat.sharp ? w_class : w_class * 3)))

// the base item: leaves its machine's parts list, its wearer's inventory and its granted actions.
// Machine components are normally located inside their owner: a component
// destroyed on its own (upgrade, explosion, bulk teardown) leaves the owner's
// component_parts, or that list would keep it as a hard delete.

/obj/item/on_destroy(force as num)
	if(ismob(loc))
		var/mob/m = loc
		m.drop_from_inventory(src)
		// Through doMove(), so the mob's containment ledger sees the exit and its slot
		// hooks run (a raw loc write left body parts stuck in their slots).
		moveToNullspace()

	// Handle celaning up our actions list
	for(var/datum/action/action as anything in actions)
		remove_item_action(action)

	..()

/obj/item/click_ctrl(mob/user)
	SHOULD_NOT_OVERRIDE(TRUE)

	//If the item is on the ground & not anchored we allow the player to drag it
	. = item_ctrl_click(user)
	if(. & CLICK_ACTION_ANY)
		return (isturf(loc) && !anchored) ? NONE : . //allow the object to get dragged on the floor

/// Subtypes only override this proc for ctrl click purposes. obeys same principles as ctrl_click()
/obj/item/proc/item_ctrl_click(mob/user) as num
	SHOULD_CALL_PARENT(FALSE)
	return NONE

/// Called when an action associated with our item is deleted
/obj/item/proc/on_action_deleted(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/source = A.target

	if(!(source in actions))
		CRASH("An action ([source.type]) was deleted that was associated with an item ([src]), but was not found in the item's actions list.")

	rel_remove(src, nameof(actions), source)

/// Adds an item action to our list of item actions.
/// Item actions are actions linked to our item, that are granted to mobs who equip us.
/// This also ensures that the actions are properly tracked in the actions list and removed if they're deleted.
/// Can be be passed a typepath of an action or an instance of an action.
/obj/item/proc/add_item_action(action_or_action_type /*: /datum/action/item_action/activate */) as /datum/action
	var/datum/action/action
	if(ispath(action_or_action_type, /datum/action))
		action = new action_or_action_type(src)
	else if(istype(action_or_action_type, /datum/action))
		action = action_or_action_type
	else
		CRASH("item add_item_action got a type or instance of something that wasn't an action.")

	rel_add(src, nameof(actions), action)
	observe(action, /datum/notice/qdeleting, src, then(PROC_REF(on_action_deleted)))
	if(ismob(loc))
		// We're being held or are equipped by someone while adding an action?
		// Then they should also probably be granted the action, given it's in a correct slot
		var/mob/holder = loc
		give_item_action(action, holder, holder.inventory_slot_id(src))

	return action

/// Removes an instance of an action from our list of item actions.
/obj/item/proc/remove_item_action(datum/action/action) as null
	if(!action)
		return

	unobserve(action, /datum/notice/qdeleting, src)
	rel_remove(src, nameof(actions), action)
	spent(action)

// Check if target is reasonable for us to operate on.
/obj/item/proc/check_allowed_items(atom/target, not_inside, target_self) as num
	if(((src in target) && !target_self) || ((!istype(target.loc, /turf)) && (!istype(target, /turf)) && (not_inside)))
		return FALSE
	else
		return TRUE

/obj/item/proc/update_twohanding() as null
	update_held_icon()

/obj/item/proc/is_held_twohanded(mob/living/M) as num
	var/check_hand
	if(M.get_equipped_item(SLOT_ID_HAND_L) == src && !M.get_equipped_item(SLOT_ID_HAND_R))
		check_hand = BP_R_HAND //item in left hand, check right hand
	else if(M.get_equipped_item(SLOT_ID_HAND_R) == src && !M.get_equipped_item(SLOT_ID_HAND_L))
		check_hand = BP_L_HAND //item in right hand, check left hand
	else
		return FALSE

	//would check is_broken() and is_malfunctioning() here too but is_malfunctioning()
	//is probabilistic so we can't do that and it would be unfair to just check one.
	if(ishuman(M))
		var/mob/living/carbon/human/H = M
		var/obj/item/organ/external/hand = H.organs_by_name[check_hand]
		if(istype(hand) && hand.is_usable())
			return TRUE
	var/mob/living/simple_mob/S = M
	if(istype(S) && S.has_hands) //Are they a mob? And do they have hands?
		return TRUE

	return FALSE

/// The item's hands changed (wielded, swapped, picked up): a type that derives state from how it is held (wielded, force, hand sprite) overrides this
/// and writes it through its tracked setters; the holder watches the item and draws the result. Nothing to do here.
/obj/item/proc/update_held_icon() as null
	return

/obj/item/proc/move_to_top_effect(datum/act/op/A) as num
	var/mob/user = A.actor

	if(!istype(src.loc, /turf) || user.stat || user.restrained() )
		return OP_OK

	var/turf/T = src.loc

	src.moveToNullspace()

	src.forceMove(T)
	return OP_OK

// See inventory_sizes.dm for the defines.
/obj/item/examine(mob/user, infix as text, suffix as text)
	var/size = "unknown"
	switch(w_class)
		if(ITEMSIZE_TINY)
			size = "tiny"
		if(ITEMSIZE_SMALL)
			size = "small"
		if(ITEMSIZE_NORMAL)
			size = "normal-sized"
		if(ITEMSIZE_LARGE)
			size = "bulky"
		if(ITEMSIZE_HUGE)
			size = "huge"
		if(ITEMSIZE_NO_CONTAINER)
			size = "massive"
		else
			if(w_class > ITEMSIZE_HUGE && w_class < ITEMSIZE_NO_CONTAINER)
				size = "giant"
			else if (w_class > ITEMSIZE_NO_CONTAINER)
				size = "enormous"
	return ..(user, "", "It is \a [size] item.")

// Every item's defaults (the ops of CAPABILITIES(/obj/item), code/modules/mob/living/silicon/robot/component.dm): an empty hand picks it up, and a
// pickup-mode storage bag collects it. They come after everything else the item offers for those inputs.

/// A pickup-mode storage bag used on the item collects it (or its whole tile).
/obj/item/proc/interaction_collected(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/storage/bag = A.held
	return bag.try_collect(src, user) ? OP_PASS : OP_DECLINE

/// The pick up op: the old default, an empty hand picks the item up.
/obj/item/proc/interaction_pick_up_item(datum/act/op/A) as num
	pick_up_by_hand(A.actor)
	return OP_OK

/obj/item/proc/pick_up_by_hand(mob/living/user) as null
	if(anchored)
		if(!attack_self(user))
			to_chat(user, span_notice("This is anchored and you can't lift it."))
		return
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		var/obj/item/organ/external/temp = H.organs_by_name[BP_R_HAND]
		if (user.hand)
			temp = H.organs_by_name[BP_L_HAND]
		if(temp && !temp.is_usable())
			to_chat(user, span_notice("You try to move your [temp.name], but cannot!"))
			return
		if(!temp)
			to_chat(user, span_notice("You try to use your hand, but realize it is no longer attached!"))
			return
	if(istype(src, /obj/item/holder))
		var/obj/item/holder/D = src
		if(D.held_mob == user) return // No picking your own micro self up

	var/old_loc = src.loc
	if (istype(src.loc, /obj/item/storage))
		var/obj/item/storage/S = src.loc
		if(!S.remove_from_storage(src, null, user))
			return

	src.pickup(user)
	if (src.loc == user)
		if(!user.unEquip(src))
			return
	else
		if(isliving(src.loc))
			return

	if(user.put_in_active_hand(src))
		if(isturf(old_loc))
			var/obj/effect/temporary_effect/item_pickup_ghost/ghost = new(old_loc)
			ghost.assumeform(src)
			ghost.animate_towards(user)
	// EDIT START. This handles possessed items.
	if(src.possessed_voice && src.possessed_voice.len > 1 && possession_warn_new(user.ckey)) // Is this item possessed?
		tgui_alert_async(user,{"
		THIS ITEM IS POSSESSED BY A PLAYER CURRENTLY IN THE ROUND. This could be by anomalous means or otherwise.
		If this is not something you wish to partake in, it is highly suggested you place the item back down.
		If this is fine to you, ensure that the other player is fine with you doing things to them beforehand!
		"},"OOC Warning")
	// EDIT END.
	return

MSG_DEF_SELF(item/module_unavailable, "not possible right now")

/obj/item/proc/item_in_robot_module(datum/act/A) /*returns: path*/
	return read_once(istype(loc, /obj/item/robot_module)) ? null : MSG(item/module_unavailable)

/// Preserve the silicon module menu: items outside a module retain a disabled Equip row.
/// A module item equips for a robot; other silicons retain their successful no-op.
/obj/item/proc/item_silicon_equip_module(datum/act/op/A) as num
	var/mob/living/silicon/S = A.actor
	return S.equip_item_from_module(src)

/obj/item/proc/talk_into(mob/M as mob, text as text) as num
	return

/obj/item/proc/moved(mob/user as mob, old_loc as turf) as null
	return

/obj/item/proc/get_volume_by_throwforce_and_or_w_class() as num // This is used for figuring out how loud our sounds are for throwing.
	if(thrown_of(src).force && w_class)
		return CLAMP((thrown_of(src).force + w_class) * 5, 30, 100)// Add the item's throwforce to its weight class and multiply by 5, then clamp the value between 30 and 100
	else if(w_class)
		return CLAMP(w_class * 8, 20, 100) // Multiply the item's weight class by 8, then clamp the value between 20 and 100
	else
		return 0

/obj/item/throw_impact(atom/hit_atom)
	..()
	material_response_impact(get_turf(hit_atom) || get_turf(src), hit_atom)
	if(isliving(hit_atom) && !hit_atom.is_incorporeal()) //Living mobs handle hit sounds differently.
		var/volume = get_volume_by_throwforce_and_or_w_class()
		if (thrown_of(src).force > 0)
			if (sounds_of(src).throw_hit)
				playsound(hit_atom, sounds_of(src).throw_hit, volume, TRUE, -1)
			else if(sounds_of(src).hit)
				playsound(hit_atom, sounds_of(src).hit, volume, TRUE, -1)
			else
				play_sfx(hit_atom, SFX_WEAPONS_GENHIT, volume = volume, extrarange = -1)
		else
			play_sfx(hit_atom, SFX_WEAPONS_THROWTAP, vary = volume)
	else
		playsound(src, sounds_of(src).drop, 30)

// apparently called whenever an item is removed from a slot, container, or anything else.
// TO NOTE:
// Putting an item from your HAND into a POCKET = equipping
// Putting an item from your HAND to ANY INVENTORY SLOT = equipping
// DROPPING an item (from hand or inventory slot) = NOT equipping
// Putting an item from your POCKET into a HAND = NOT equipping
// If you have an item you want an effect when DROPPED but NOT put in the user's inventory, do a loc == user check.
// This whole things needs to be completely replaced by tg's dropped stuff but we're a long way off from that.
/obj/item/proc/dropped(mob/user, equipping as num, slot as text) as null
	SHOULD_CALL_PARENT(TRUE)
	if(user)
		PUBLISH_CHANGE(user, MOB_KEY_HANDS)
	set_appearance_flags(appearance_flags & (~NO_CLIENT_COLOR))
	// Remove any item actions we temporary gave out.
	for(var/datum/action/action_item_has as anything in actions)
		action_item_has.Remove(user)

	if(!equipping) //We ONLY send these signals when we ACTUALLY drop the item. Because our item code is stupid, swapping items between your hand is 'dropping' them.
		PUBLISH(src, item_dropped, user = user)
		// Its button ops stop being the user's abilities (op_ability.dm); a move to another slot keeps them (equipped() syncs again).
		user?.op_abilities_source_changed(src, leaving = TRUE)
		if((worn_of(src).flags & DROPDEL) && loc != user && !QDELETED(src))
			spent(src, user)

	if(item_my_augment(src) && !QDELETED(src))
		forceMove(item_my_augment(src))

/// A mob has just picked an item up (its loc is not yet changed).
ACTION(picked_up_item, obj/item/item, FIXED, notice = /datum/notice/picked_up_item)

// called just as an item is picked up (loc is not yet changed)
/obj/item/proc/pickup(mob/user) as null
	PUBLISH(src, item_pickup, taker = user)
	PUBLISH(user, item_pickup, taker = src)
	PUBLISH(user, picked_up_item, item = src)
	set_pixel_x(0)
	set_pixel_y(0)
	return

// called when this item is removed from a storage item, which is passed on as S. The loc variable is already set to the new destination before this is called.
/obj/item/proc/on_exit_storage(obj/item/storage/S as obj) as null
	return

// called when this item is added into a storage item, which is passed on as S. The loc variable is already set to the storage item.
/obj/item/proc/on_enter_storage(obj/item/storage/S as obj) as null
	return

// called when "found" in pockets and storage items. Returns 1 if the search should end.
/obj/item/proc/on_found(mob/finder as mob) as num
	return

/// A mob has just equipped an item. Called on [/mob] from base of [/obj/item/equipped()]: (/obj/item/equipped_item, slot)
ACTION(mob_equipped_item, obj/item/equipped_item, slot /*: text */, FIXED, notice = /datum/notice/mob_equipped_item)

// called after an item is placed in an equipment slot
// user is mob that equipped it
// slot uses the slot_X defines found in setup.dm
// for items that can be placed in multiple slots
// note this isn't called during the initial dressing of a player
/obj/item/proc/equipped(mob/user, slot as text) as null
	if(user)
		PUBLISH_CHANGE(user, MOB_KEY_HANDS)
	// Give out actions our item has to people who equip it.
	ensure_declared_actions()
	for(var/datum/action/action as anything in actions)
		give_item_action(action, user, slot)
	hud_layerise()
	user.position_hud_item(src,slot)
	if(user.client)	client_screen_include(user.client, src)
	if(user?.pulling_target() == src) user.stop_pulling()
	if(item_fits_slot_flags(src, slot))
		if(sounds_of(src).equip && !muffled_by_belly(user))
			playsound(src, sounds_of(src).equip, 20)
		else if(!muffled_by_belly(user))
			playsound(src, sounds_of(src).drop, 20)
	else if(slot == SLOT_ID_HAND_L || slot == SLOT_ID_HAND_R)
		if(!muffled_by_belly(user))
			playsound(src, sounds_of(src).pickup, 20)
	PUBLISH(src, item_equipped, equipper = user, slot = slot)
	PUBLISH(user, mob_equipped_item, equipped_item = src, slot = slot)
	user.on_equipment_changed()
	// Its button ops are the wearer's abilities while it is carried (op_ability.dm).
	user.op_abilities_source_changed(src)
	if(!istype(loc, /mob/living))
		return
	var/mob/living/M = loc
	M.update_held_icons()

/// Gives one of our item actions to a mob, when equipped to a certain slot
/obj/item/proc/give_item_action(datum/action/action, mob/to_who, slot as text) as null
	// Some items only give their actions buttons when in a specific slot.
	if(!item_action_slot_check(slot, to_who))
		// There is a chance we still have our item action currently,
		// and are moving it from a "valid slot" to an "invalid slot".
		// So call Remove() here regardless, even if excessive.
		action.Remove(to_who)
		return

	action.Grant(to_who)

//sometimes we only want to grant the item's action if it's equipped in a specific slot.
/obj/item/proc/item_action_slot_check(slot, mob/user) as num
	if(slot == SLOT_BACK || slot == LEGS) //these aren't true slots, so avoid granting actions there
		return FALSE
	return TRUE

// As above but for items being equipped to an active module on a robot.
/obj/item/proc/equipped_robot(mob/user) as null
	return

/// Can M take this item off `slot`? A pure check: it tells nobody and changes nothing (admission.md wave 4).
/obj/item/proc/mob_can_unequip(mob/M, slot as text) as num
	return M ? M.can_unequip_item(src, slot) : 0

//This proc is executed when someone clicks the on-screen UI button.
//The default action is attack_self().
//Checks before we get to here are: mob is alive, mob is not restrained, paralyzed, asleep, resting, laying, item is on the mob.
/obj/item/proc/ui_action_click(mob/user, actiontype /*: path */) as num
	attack_self(user)

/// Whether the item's ability `actiontype` is a toggle that is on now (TRUE or FALSE), or null when the ability is not a toggle: the Abilities
/// tab shows the state on the button.
/obj/item/proc/action_toggle_state(actiontype /*: path */) as num
	return null

//RETURN VALUES
//handle_shield should return a positive value to indicate that the attack is blocked and should be prevented.
//If a negative value is returned, it should be treated as a special return value for bullet_act() and handled appropriately.
//For non-projectile attacks this usually means the attack is blocked.
//Otherwise should return 0 to indicate that the attack is not affected in any way.
/obj/item/proc/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text) as num
	return FALSE

/obj/item/proc/get_loc_turf() as /atom
	var/atom/L = loc
	while(L && !isturf(L))
		L = L.loc
	return loc

/obj/item/proc/eyestab(mob/living/carbon/M as mob, mob/living/carbon/user as mob) as num

	var/mob/living/carbon/human/H = M
	var/mob/living/carbon/human/U = user
	if(istype(H))
		for(var/obj/item/protection in list(H.get_equipped_item(SLOT_ID_HEAD), H.get_equipped_item(SLOT_ID_MASK), H.get_equipped_item(SLOT_ID_EYES)))
			if(protection && (worn_of(protection).covers & EYES))
				// you can't stab someone in the eyes wearing a mask!
				to_chat(user, span_warning("You're going to need to remove the eye covering first."))
				return ITEM_INTERACT_FAILURE

	if(!M.has_eyes())
		to_chat(user, span_warning("You cannot locate any eyes on [M]!"))
		return ITEM_INTERACT_FAILURE

	//this should absolutely trigger even if not aim-impaired in some way
	var/hit_zone = get_zone_with_miss_chance(hud_of(U)?.zone_sel?.selecting, M, U.get_accuracy_penalty(U))
	if(!hit_zone)
		U.do_attack_animation(M)
		play_sfx(src, SFX_WEAPONS_PUNCHMISS)
		visible_message(span_danger("\The [U] attempts to stab \the [M] in the eyes, but misses!"))
		return ITEM_INTERACT_FAILURE

	add_attack_logs(user,M,"Attack eyes with [name]")

	user.setClickCooldown(user.get_attack_speed())
	user.do_attack_animation(M)

	add_fingerprint(user)
		/*
		to_chat(M, span_warning("You stab yourself in the eye."))
		M.sdisabilities |= BLIND
		M.status_adjust(STAT_WEAKENED, 4)
		*/

	if(istype(H))

		var/obj/item/organ/internal/eyes/eyes = H.organ_in(O_EYES)

		if(H != user)
			for(var/mob/O in (exterior_viewers(M) - user - M))
				O.show_message(span_danger("[M] has been stabbed in the eye with [src] by [user]."), 1)
			to_chat(M, span_danger("[user] stabs you in the eye with [src]!"))
			to_chat(user, span_danger("You stab [M] in the eye with [src]!"))
		else
			act_message(user, src, MSG_SELF(span_danger("You stab yourself in the eyes with %T%!")), \
				MSG_OTHERS(span_danger("%U% has stabbed themself with %T%!")))

		H.injure(INJURY_CUT, rand(3, 4), eyes, src, flags = INJURE_SILENT)
		if(eyes.damage >= eyes.min_bruised_damage)
			if(M.stat != 2)
				if(!(eyes.is_robotic())) //robot eyes bleeding might be a bit silly
					to_chat(M, span_danger("Your eyes start to bleed profusely!"))
			if(prob(50))
				if(M.stat != 2)
					to_chat(M, span_warning("You drop what you're holding and clutch at your eyes!"))
					M.drop_item()
				M.status_adjust(STAT_BLURRY, 10)
				M.status_at_least(STAT_PARALYZED, 1)
				M.status_at_least(STAT_WEAKENED, 4)
			if (eyes.damage >= eyes.min_broken_damage)
				if(M.stat != 2)
					to_chat(M, span_warning("You go blind!"))
		H.injure(INJURY_BLUNT, 7, BP_HEAD, src)
	else
		M.injure(INJURY_PIERCE, 7, BP_HEAD, src)
	M.status_adjust(STAT_BLURRY, rand(3,4))
	return ITEM_INTERACT_SUCCESS

/obj/item/reveal_blood()
	if(get_was_bloodied(src) && !get_fluorescent(src))
		assign_fluorescent(src, 1)
		assign_blood_color(src, COLOR_LUMINOL)

/// An item shows its own blood and gurgle residue as layers of its look, drawn from the tracked blood colour, the forensics record and the gurgled state.
/obj/item/draw(datum/look/look)
	..()
	look.watch(forensic_data)
	if(forensic_data?.has_blooddna() && !istype(src, /obj/item/melee/energy))
		look.overlay(item_stain_image(type, icon, icon_state, get_blood_color(src) || SYNTH_BLOOD_COLOUR))
	// Blood washed away still glows under a UV light: the light holds the item at fluorescent 2 while it scans it. An unlit item draws nothing here.
	if(get_fluorescent(src) == 2 && get_was_bloodied(src) && !forensic_data?.has_blooddna() && !istype(src, /obj/item/melee/energy))
		look.overlay(item_stain_image(type, icon, icon_state, get_blood_color(src) || SYNTH_BLOOD_COLOUR))
	if(gurgled)
		look.overlay(GLOB.gurgled_overlays[gurgled_color || "green"])
	// Digestion eats the item one quarter at a time: a layer of residue per stage.
	// Arguments are evaluated even when an overlay is disabled. Only extract
	// a sprite mask for an item that actually needs the residue.
	if(d_mult < 1)
		var/image/residue = item_digest_image(icon, icon_state, gurgled_color || "green")
		for(var/stage in d_mult to 1 step 0.25)
			look.overlay(residue)

/obj/item/add_blood(mob/living/carbon/human/M as mob)
	if (!..())
		return 0

	if(istype(src, /obj/item/melee/energy))
		return

	if(istype(M))
		add_blooddna(M.dna,M)

	return 1 //we applied blood to the item

/obj/item/proc/showoff(mob/user) as null
	for (var/mob/M in exterior_seen(user))
		M.show_message(span_filter_notice("[user] holds up [src]. <a HREF='byond://?src=[REF(M)];lookitem=[REF(src)]'>Take a closer look.</a>"),1)

/mob/living/carbon/proc/showoff() as null
	var/obj/item/I = get_active_hand()
	if(I && !item_rules_of(I).abstract)
		I.showoff(src)

/mob/living/carbon/proc/showoff_op(datum/act/op/A) as null
	showoff()

/// The shared remote-view gate for optical device interactions.
/obj/item/proc/zoom_view_allowed(mob/user, atom/target, obj/item/held) as num|text
	return user?.is_remote_viewing() ? "You are too distracted to do that." : TRUE

/// For zooming with scope or binoculars. Uses the /datum/remote_view/item_zoom view for disabling when you move or drop the item
/obj/item/proc/zoom(mob/living/M, tileoffset = 14 as num,viewsize = 9 as num) as num //tileoffset is client view offset in the direction the user is facing. viewsize is how far out this thing zooms. 7 is normal view
	SHOULD_NOT_SLEEP(TRUE)
	if(!M?.client)
		return FALSE
	if(!isliving(M))
		return FALSE
	if(isbelly(M.loc) || istype(M.loc,/obj/item/dogborg/sleeper))
		return FALSE
	if(zoom_view_allowed(M, src, null) != TRUE)
		return FALSE

	var/devicename
	if(handling_of(src).zoom_name)
		devicename = handling_of(src).zoom_name
	else
		devicename = src.name

	var/can_zoom = TRUE
	if((M.stat && !STATE_PEEK(src, item_misc, zoom)) || !(ishuman(M)))
		to_chat(M, span_filter_notice("You are unable to focus through the [devicename]."))
		can_zoom = FALSE
	else if(!STATE_PEEK(src, item_misc, zoom) && (GLOB.global_hud.darkMask[1] in M.client.screen))
		to_chat(M, span_filter_notice("Your visor gets in the way of looking through the [devicename]."))
		can_zoom = FALSE
	else if(!STATE_PEEK(src, item_misc, zoom) && M.get_active_hand() != src)
		to_chat(M, span_filter_notice("You are too distracted to look through the [devicename], perhaps if it was in your active hand this might work better."))
		can_zoom = FALSE

	if(!STATE_PEEK(src, item_misc, zoom) && can_zoom)
		M.begin_remote_view(/datum/remote_view/item_zoom, M, viewsize, /datum/remote_view_config/zoomed_item, src, tileoffset, TRUE)
		return
	PUBLISH(src, remote_view_clear)

/obj/item/proc/pwr_drain() as num
	return 0 // Process Kill

// Used for non-adjacent melee attacks with specific weapons capable of reaching more than one tile.
// This uses changeling range string A* but for this purpose its also applicable.
/obj/item/proc/attack_can_reach(atom/us, atom/them, range as num) as num
	if(us.Adjacent(them))
		return TRUE // Already adjacent.
	if(AStar(get_turf(us), get_turf(them), /turf/proc/AdjacentTurfsRangedSting, /turf/proc/Distance, max_nodes=25, max_node_depth=range))
		return TRUE
	return FALSE

// Check if an object should ignite others, like a lit lighter or candle.
/obj/item/proc/is_hot() as num
	return FALSE

// Called when you swap hands away from the item
/obj/item/proc/in_inactive_hand(mob/user) as null
	return

//Used for selecting a random pixel placement, usually on initialize. Checks for pixel_x/y to not interfere with mapped in items.
/obj/item/proc/randpixel_xy() as num
	if(!pixel_x && !pixel_y)
		set_pixel_x(rand(-handling_of(src).randpixel, handling_of(src).randpixel))
		set_pixel_y(rand(-handling_of(src).randpixel, handling_of(src).randpixel))
		return TRUE
	else
		return FALSE

//Worn icon generation for on-mob sprites
/obj/item/proc/make_worn_icon(body_type as text,slot_name as text,inhands as num,default_icon /*: /file|/icon */,default_layer as num,icon/clip_mask = null, mob/living/carbon/human/wearer = null) as /image
	//Get the required information about the base icon
	var/icon/icon2use = get_worn_icon_file(body_type = body_type, slot_name = slot_name, default_icon = default_icon, inhands = inhands)
	if(istext(icon2use)) // a sheet named by its path: an image takes a file, not the text of one
		icon2use = file(icon2use)
	var/state2use = get_worn_icon_state(slot_name = slot_name)
	var/layer2use = get_worn_layer(default_layer = default_layer)

	//Snowflakey inhand icons in a specific slot
	if(inhands && icon2use == icon_override)
		switch(slot_name)
			if(slot_r_hand_str)
				state2use += "_r"
			if(slot_l_hand_str)
				state2use += "_l"

	// testing("[src] (\ref[src]) - Slot: [slot_name], Inhands: [inhands], Worn Icon:[icon2use], Worn State:[state2use], Worn Layer:[layer2use]")
	// Send icon data to unit test when it is running, hello old testing(). I'm like, your great great grandkid! THE FUTURE IS NOW OLD MAN!
	#ifdef UNIT_TESTS
	var/mob/living/carbon/human/H = loc
	if(ishuman(H))
		PUBLISH(H, unittest_data, data_ = list("set_slot",slot_name,icon2use,state2use,inhands,type,H.species?.name))
	#endif

	//Generate the base onmob icon: the sheet's own state, or a copy when an ICON_ADD shader blends into it (one copy per sheet, state and shader)
	var/image/standing
	var/recoloured = clothing_channel_worn(icon2use, state2use, inhands ? null : addblends)
	if(recoloured)
		standing = image(recoloured)
	else if(!inhands && addblends && icon2use)
		standing = image(worn_addblend_icon(icon2use, state2use, addblends))
	else
		standing = image(icon = icon2use, icon_state = state2use)
	standing.alpha = alpha
	standing.color = color
	standing.layer = layer2use

	if(istype(clip_mask)) //For taur bodies/tails clipping off parts of uniforms and suits.
		standing.filters += filter(type = "alpha", icon = clip_mask)

	//Apply any special features
	if(!inhands)
		standing = apply_blood(standing, wearer)			//Some items show blood when bloodied
		standing = apply_accessories(standing)		//Some items sport accessories like webbing

	//Apply overlays to our...overlay
	apply_overlays(standing)

	//Return our icon
	return standing

/// The sprite the item shows in a simple mob's hand: its in-hand sheet and state, tinted like the item.
/obj/item/proc/held_look_image(right_hand as num) as /image
	var/slot_str = right_hand ? slot_r_hand_str : slot_l_hand_str
	//determine icon state to use
	var/t_state
	if(LAZYACCESS(item_state_slots, slot_str))
		t_state = item_state_slots[slot_str]
	else if(item_state)
		t_state = item_state
	else
		t_state = icon_state
	//determine icon to use
	var/t_icon
	if(LAZYACCESS(item_icons, slot_str))
		t_icon = item_icons[slot_str]
	else if(icon_override)
		t_state += right_hand ? "_r" : "_l"
		t_icon = icon_override
	else
		t_icon = right_hand ? INV_R_HAND_DEF_ICON : INV_L_HAND_DEF_ICON
	var/image/standing = image(icon = t_icon, icon_state = t_state)
	standing.color = color
	return standing

//Returns the icon object that should be used for the worn icon
/obj/item/proc/get_worn_icon_file(body_type as text,slot_name as text,default_icon /*: /file|/icon */,inhands as num) /*returns: /file|/icon|text|null*/

	//1: icon_override var
	if(icon_override)
		return icon_override

	///Local var to remember if we failed the species specific sprite or not. Also stores species specific sheet - if any - for use to use the default species icon.
	var/species_sheet

	//2: species-specific sprite sheets (skipped for inhands)
	if(LAZYLEN(sprite_sheets) && !inhands)
		species_sheet = sprite_sheets[body_type]
		if(species_sheet)
			if(icon_exists(species_sheet, icon_state)) //Checks to make sure our custom sheet actually HAS the icon_state
				return species_sheet

	//3: slot-specific sprite sheets
	if(LAZYLEN(item_icons))
		var/sheet = item_icons[slot_name]
		if(sheet)
			/* //Alerts that we are equipping an item that has no item_state for the slot-specific icon sheet. Commented out because it's not really too important.
			if(!icon_exists(sheet, icon_state))
				log_debug("Item [src] is equippable on the [slot_name] but has no sprite for it!")
			*/
			if(!species_sheet || (species_sheet && body_type != SPECIES_TESHARI && body_type != SPECIES_VOX && body_type != SPECIES_WEREBEAST)) //These three are too different to use a default slot specific sheet. Other species look fine using the standard human sprites.
				return sheet

	//4: item's default icon
	if(worn_of(src).worn_icon)
		return worn_of(src).worn_icon

	//5: Use our species_sheet as a fallback if we have one. A 'default' sprite is better than nothing at all (or a misaligned sprite)
	//We ONLY do this if our species is 'abnormally shaped' i.e. tesh/vox/werebeast.
	//It should be noted that if this is true, we FAILED to confirm the icon exists in our file. I.E: We're going to use the 'no name' item_state in the .dmi
	//Otherwise, the human sprite (default_icon) looks fine on MOST species.
	if(species_sheet && (body_type == SPECIES_TESHARI || body_type == SPECIES_VOX || body_type == SPECIES_WEREBEAST))
		return species_sheet

	//6: provided default_icon
	if(default_icon)
		return default_icon

	//7: give up
	return

//Returns the state that should be used for the worn icon
/obj/item/proc/get_worn_icon_state(slot_name as text) as text

	//1: slot-specific sprite sheets
	if(LAZYLEN(item_state_slots))
		var/state = item_state_slots[slot_name]
		if(state)
			return state

	//2: item_state variable
	if(item_state)
		return item_state

	//3: icon_state variable
	if(icon_state)
		return icon_state

//Returns the layer that should be used for the worn icon (as a FLOAT_LAYER layer, so negative)
/obj/item/proc/get_worn_layer(default_layer = 0 as num) as num

	//1: worn_layer variable
	if(!isnull(STATE_PEEK(src, item_misc, worn_layer))) //Can be zero, so...
		return BODY_LAYER+STATE_PEEK(src, item_misc, worn_layer)

	//2: your default
	return BODY_LAYER+default_layer

/// A worn sprite with an ICON_ADD shader blended in, built once per sheet, state and shader.
DECLARE_SHARED_CACHE(worn_addblend_icons, GLOBAL_PROC_REF(build_worn_addblend_icon), SC_NEVER) //: list(text = /icon|/file)

/proc/worn_addblend_icon(source_icon /*: /icon */, state as text, addblends as text) as /icon
	READS_FROM()
	// A sheet is a file; an icon made at runtime has no key of its own and is blended each time.
	if(!isfile(source_icon) && !istext(source_icon))
		return build_worn_addblend_icon(source_icon, state, addblends)
	return CACHED_KEY(worn_addblend_icons, "[source_icon]|[state]|[addblends]", source_icon, state, addblends)

/proc/build_worn_addblend_icon(source_icon /*: /icon */, state as text, addblends as text) as /icon
	READS_FROM()
	var/icon/standing_icon = icon(icon = source_icon, icon_state = state)
	standing_icon.Blend(icon("icon" = source_icon, "icon_state" = addblends), ICON_ADD)
	return standing_icon

//STUB
/// A garment shows the blood it carries in the mask of the one who wears it (the wearer, when the caller draws one; a hat on a robot has none).
/obj/item/proc/apply_blood(image/standing, mob/living/carbon/human/wearer) as /image
	return standing

//STUB
/obj/item/proc/apply_accessories(image/standing) as /image
	return standing

/obj/item/proc/apply_overlays(image/standing) as /image
	if(!motion_of(src).blocks_emissive)
		return standing

	var/mutable_appearance/blocker_overlay = mutable_appearance(standing.icon, standing.icon_state, EMISSIVE_MOB_LAYER, PLANE_EMISSIVE, 255, KEEP_APART)
	blocker_overlay.color = GLOB.em_block_color
	return look_composed_image(standing, list(blocker_overlay))

/obj/item/proc/item_hovered(datum/act/input/A) as null
	var/mob/user = A.actor
	if(A.entered)
		user?.client?.note_hover(src)
		if(QDELETED(src))
			return
		if(isturf(loc) || (src in user) || isstorage(loc))
			after(src, ITEM_TOOLTIP_DELAY, PROC_REF(openTip), key = "tip_timer_[REF(user)]", with = list(A.native?["location"], A.native?["control"], A.params, user, tooltip_of(user)?.epoch))
	else
		cancel_after(src, "tip_timer_[REF(user)]")
		closeToolTip(user, src)

/obj/item/proc/openTip(location, control, params, user /*: /mob */, epoch as num) as null
	openToolTip(user, src, params, title = name, content = desc, epoch = epoch)

// These procs are for RPEDs and part ratings. The concept for this was borrowed from /vg/station.
// Gets the rating of the item, used in stuff like machine construction.
/obj/item/proc/get_rating() as num
	return FALSE

// Like the above, but used for RPED sorting of parts.
/obj/item/proc/rped_rating() as num
	return get_rating()

/// How are you described if at all when in pockets (or other 'usually not visible' places)
/obj/item/proc/pocket_description(mob/haver, mob/examiner) as text
	return null // most things are hidden

#define CELLS 8								//Amount of cells per row/column in grid
#define CELLSIZE (world.icon_size/CELLS)	//Size of a cell in pixels

/*
Automatic alignment of items to an invisible grid, defined by CELLS and CELLSIZE.
Since the grid will be shifted to own a cell that is perfectly centered on the turf, we end up with two 'cell halves'
on edges of each row/column.
Each item defines a center_of_mass, which is the pixel of a sprite where its projected center of mass toward a turf
surface can be assumed. For a piece of paper, this will be in its center. For a bottle, it will be (near) the bottom
of the sprite.
auto_align() will then place the sprite so the defined center_of_mass is at the bottom left corner of the grid cell
closest to where the cursor has clicked on.
Note: This proc can be overwritten to allow for different types of auto-alignment.
*/


/proc/auto_align(obj/item/W, click_parameters as text, animate = FALSE as num) as null
	if(!handling_of(W).center_x && !handling_of(W).center_y)
		W.randpixel_xy()
		return

	if(!click_parameters)
		return

	var/list/mouse_control /*: list(text = text) */ = params2list(click_parameters)

	var/mouse_x = text2num(mouse_control["icon-x"])
	var/mouse_y = text2num(mouse_control["icon-y"])

	if(isnum(mouse_x) && isnum(mouse_y))
		var/cell_x = max(0, min(CELLS-1, round(mouse_x/CELLSIZE)))
		var/cell_y = max(0, min(CELLS-1, round(mouse_y/CELLSIZE)))

		var/target_x = (CELLSIZE * (0.5 + cell_x)) - handling_of(W).center_x
		var/target_y = (CELLSIZE * (0.5 + cell_y)) - handling_of(W).center_y
		if(animate)
			var/dist_x = abs(W.pixel_x - target_x)
			var/dist_y = abs(W.pixel_y - target_y)
			var/dist = sqrt((dist_x*dist_x)+(dist_y*dist_y))
			animate(W, pixel_x=target_x, pixel_y=target_y,time=dist*0.5)
		else
			W.set_pixel_x(target_x)
			W.set_pixel_y(target_y)

#undef CELLS
#undef CELLSIZE

// this gets called when the item gets chucked by the vending machine
/obj/item/proc/vendor_action(obj/machinery/vending/V) as null
	return

/obj/item/proc/on_holder_escape(obj/item/holder/H) as null
	return

/obj/item/proc/get_welder() as /obj/item/weldingtool
	return

/// The multitool this item is or carries (its buffer is read through it), else null. Test for the quality with has_tool_quality(TOOL_MULTITOOL).
/obj/item/proc/get_multitool() as /obj/item/multitool
	return

/obj/item/proc/toggle_digestable_effect(datum/act/op/A) as num
	var/mob/user = A.actor
	set_digestable(!item_rules_of(src).digestable)
	if(!item_rules_of(src).digestable)
		to_chat(user, span_notice("[src] is now protected from digestion."))
	return OP_OK

REGISTRY_MEMBERSHIP(/obj/item, REGISTRY_ITEM_TF_SPAWNPOINTS)

/obj/item/proc/item_tf_spawnpoint_set() as null
	if(!STATE_PEEK(src, item_misc, item_tf_spawn_allowed))
		STATE_SET(src, item_misc, item_tf_spawn_allowed, TRUE)
		registry_join(REGISTRY_ITEM_TF_SPAWNPOINTS, src)

/obj/item/proc/item_tf_spawnpoint_used() as null
	if(STATE_PEEK(src, item_misc, item_tf_spawn_allowed))
		STATE_SET(src, item_misc, item_tf_spawn_allowed, FALSE)
		registry_leave(REGISTRY_ITEM_TF_SPAWNPOINTS, src)

// Ported from TG, used when dropping items on tables/closets.
/obj/item/proc/do_drop_animation(atom/moving_from) as null
	if(!istype(loc, /turf))
		return

	var/turf/current_turf = get_turf(src)
	var/direction = get_dir(moving_from, current_turf)
	var/from_x = moving_from.pixel_x
	var/from_y = moving_from.pixel_y

	if(direction & NORTH)
		from_y -= 32
	else if(direction & SOUTH)
		from_y += 32
	if(direction & EAST)
		from_x -= 32
	else if(direction & WEST)
		from_x += 32
	if(!direction)
		from_y += 10
		from_x += 6 * (prob(50) ? 1 : -1)

	var/old_x = pixel_x
	var/old_y = pixel_y
	var/old_alpha = alpha
	var/matrix/old_transform = transform
	var/matrix/animation_matrix = new(old_transform)
	animation_matrix.Turn(pick(-30, 30))
	animation_matrix.Scale(0.7)

	set_pixel_x(from_x)
	set_pixel_y(from_y)
	set_alpha(0)
	transform = animation_matrix

	animate(src, alpha = old_alpha, pixel_x = old_x, pixel_y = old_y, transform = old_transform, time = 3, easing = CUBIC_EASING)

/obj/item/wash(clean_types as num)
	. = ..()
	if(STATE_PEEK(src, item_clean, cleanname))
		name = STATE_PEEK(src, item_clean, cleanname)
	if(STATE_PEEK(src, item_clean, cleandesc))
		desc = STATE_PEEK(src, item_clean, cleandesc)

// === merged from items_vr.dm during hard-fork de-suffix (verified no override-order change) ===
REGISTRY_MEMBERSHIP(/obj/item, REGISTRY_LISTENING_OBJECTS)

/// Records that `ckey` has been told this item is possessed (lazy state field warned_of_possession); TRUE the first time only.
/obj/item/proc/possession_warn_new(ckey as text) as num
	var/list/warned = STATE_PEEK(src, item_misc, warned_of_possession)
	if(!warned)
		warned = list()
		STATE_SET(src, item_misc, warned_of_possession, warned)
	if(ckey in warned)
		return FALSE
	warned |= ckey
	return TRUE

/obj/item/proc/inhabit_item(mob/candidate, candidate_name as text, mob/living/candidate_original_form, is_item_tf = FALSE as num) as null
	//This makes it so that any object in the game can have something put in it like the cursed sword!
	//This means the proc can also be manually called by admin commands.
	//Handle moving the person into the object.
	var/mob/living/voice/new_voice = new /mob/living/voice(src) 	//Make the voice mob the person is going to be.
	new_voice.transfer_identity(candidate) 			//Now make the voice mob load from the ghost's active character in preferences.
	rel_set(new_voice, nameof(new_voice.mind), candidate.mind) //Transfer the mind, if any.
	bind_player(new_voice, candidate.ckey, as_ckey = TRUE)					//Finally, bring the client over.
	rel_clear(candidate, nameof(/mob::mind)) // Remove the mind from the mob to avoid issues with multi TF interactions
	rel_set(new_voice, nameof(new_voice.tf_mob_holder), candidate_original_form) //Save what mob they are! We'll need this for OOC escape and transformation back to their normal form.
	if(candidate_name) 								//Were we given a candidate_name? Great! Name them that.
		new_voice.name = "[candidate_name]"
	else
		new_voice.name = "[name]" 					//No name given? Give them the name of the object they're inhabiting.
	new_voice.set_real_name("[new_voice.real_name]") //We still know their real name though!
	rel_add(src, nameof(possessed_voice), new_voice)
	registry_join(REGISTRY_LISTENING_OBJECTS, src)
	src.item_tf_spawnpoint_used() // Item TF spawnpoints
	if(!istype(src, /obj/item/communicator) && is_item_tf)
		new_voice.item_tf = is_item_tf 					// allows items to use /me
		new_voice.set_emote_type(1)
	// Let the inhabitor know what happened to them
	if(istype(src, /obj/item/mindbinder))
		to_chat(new_voice,span_notice("Your mind has been stored in [src]!"))
	else
		to_chat(new_voice,span_notice("You have become [src]!"))

/obj/item/proc/muffled_by_belly(mob/user) as num
	if(isbelly(user.loc))
		var/obj/belly/B = user.loc
		if(B.mode_flags & DM_FLAG_MUFFLEITEMS)
			return TRUE
	return FALSE


/// The hidden uplink in the item's contents (its uplink slot), or null; a global helper keeps the proc off the base type. The uplink is a
/// thing the item holds, so it goes with the item's contents: no var on /obj/item.
/proc/item_hidden_uplink(obj/item/I) as /obj/item/uplink/hidden
	return I ? locate_within(I, /obj/item/uplink/hidden) : null

/// The host organ (the item side of the augment relation view); a global helper keeps the proc off the base type.
/proc/item_my_augment(obj/item/I) as /obj/item/organ
	return link_get(I, LK_AUGMENT_HOST)

// An item's master is the thing holding it (an assembly's valve, a chair's kit): a sparse link (LK_ITEM_MASTER).
/proc/item_master(obj/item/I) as /obj
	return link_get(I, LK_ITEM_MASTER)

/proc/set_item_master(obj/item/I, obj/master) as /datum
	return link_set_one(I, LK_ITEM_MASTER, master)

// ---- what an item sounds like: the item_sounds() type trait ----
//
// The sounds an item makes are per-type data, declared in its CAPABILITIES block, not vars on /obj/item: a card's block holds
// configure(item_sounds(pickup = SFX_ITEMS_PICKUP_CARD, drop = SFX_ITEMS_DROP_CARD)).
// hit (a strike), use (used as a tool), throw_hit (thrown into a mob), equip (worn), pickup and drop. A subtype names only what it changes;
// TRAIT_NONE silences a sound it inherits. Read with sounds_of(I).hit ... (sounds_of_type(path) for a type's declaration); an item whose
// sound changes at run time (a lit welder) writes it with set_hitsound() / set_usesound() / ..., which give it its own copy and publish
// ITEM_SOUNDS_KEY.

STATIC_ENTRY(item_sounds)

/proc/item_sounds(hit = null as text, use = null as text, throw_hit = null as text, equip = null as text, pickup = null as text, drop = null as text) as /datum/entry
	return entry_make(ENTRY_ITEM_SOUNDS, null, list("hit" = hit, "use" = use, "throw_hit" = throw_hit, "equip" = equip, "pickup" = pickup, "drop" = drop))

/datum/type_trait/item_sounds
	var/hit //: text|/sound|list(text|/sound)|null
	var/use //: text|/sound|list(text|/sound)|null
	var/throw_hit //: text|/sound|list(text|/sound)|null
	var/equip //: text|/sound|list(text|/sound)|null
	var/pickup //: text|/sound|list(text|/sound)|null
	var/drop //: text|/sound|list(text|/sound)|null

/datum/type_trait/item_sounds/copy_values(datum/type_trait/item_sounds/into)
	into.hit = hit
	into.use = use
	into.throw_hit = throw_hit
	into.equip = equip
	into.pickup = pickup
	into.drop = drop

/datum/entry_engine/type_trait/item_sounds
	kind = ENTRY_ITEM_SOUNDS
	trait_type = /datum/type_trait/item_sounds
	publish_key = ITEM_SOUNDS_KEY
	base_type = /obj/item
	var_names = list("hitsound" = "hit", "usesound" = "use", "mob_throw_hit_sound" = "throw_hit", "equip_sound" = "equip", "pickup_sound" = "pickup", "drop_sound" = "drop")

/// The sounds `I` makes (its own once one was set at run time). Read only.
READS_AS(/proc/sounds_of, ITEM_SOUNDS_KEY)
/proc/sounds_of(obj/item/I) as /datum/type_trait/item_sounds
	READS_FROM(I)
	return type_trait_of(I, ENTRY_ITEM_SOUNDS)

/// The sounds an item type declares (no instance): the old initial(hitsound).
/proc/sounds_of_type(type /*: path */) as /datum/type_trait/item_sounds
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_ITEM_SOUNDS)

/// Writes one of the item's sounds at run time (its own copy of the trait).
/obj/item/proc/set_item_sound(field as text, value) as num
	return set_trait(src, ENTRY_ITEM_SOUNDS, field, value)

/obj/item/proc/set_hitsound(value) as num
	return set_item_sound("hit", value)

/obj/item/proc/set_usesound(value /*: /file|text */) as num
	return set_item_sound("use", value)

/obj/item/proc/set_mob_throw_hit_sound(value) as num
	return set_item_sound("throw_hit", value)

/obj/item/proc/set_equip_sound(value) as num
	return set_item_sound("equip", value)

/obj/item/proc/set_pickup_sound(value as text) as num
	return set_item_sound("pickup", value)

/obj/item/proc/set_drop_sound(value /*: /file|text */) as num
	return set_item_sound("drop", value)

// ---- what an item protects its wearer from: the item_protection() type trait ----
//
// The body parts an item shields from heat and cold and down/up to which temperature, the pressures it holds, and how much gas,
// chemicals and current pass it are per-type data in its CAPABILITIES block (configure(item_protection(...))), not vars on /obj/item.
// heat_parts / cold_parts are body-part flags; max_heat / min_cold are kelvin, max_pressure / min_pressure kPa (null: no protection);
// gas_transfer, permeability and siemens are coefficients. Read with protection_of(I).siemens (protection_of_type(path) for a type's
// declaration). A value that changes at run time (a sealed suit, cut gloves) is written with set_<old var>(), which gives the item its own
// copy and publishes ITEM_PROTECTION_KEY.

STATIC_ENTRY(item_protection)

/proc/item_protection(heat_parts = null as num|text, cold_parts = null as num|text, max_heat = null as num, min_cold = null as num, max_pressure = null as num|text, min_pressure = null as num|text, gas_transfer = null as num, permeability = null as num, siemens = null as num) as /datum/entry
	return entry_make(ENTRY_ITEM_PROTECTION, null, list("heat_parts" = heat_parts, "cold_parts" = cold_parts, "max_heat" = max_heat, "min_cold" = min_cold, "max_pressure" = max_pressure, "min_pressure" = min_pressure, "gas_transfer" = gas_transfer, "permeability" = permeability, "siemens" = siemens))

/datum/type_trait/item_protection
	var/heat_parts = 0 as num
	var/cold_parts = 0 as num
	var/max_heat as num|null
	var/min_cold //: num|null
	var/max_pressure as num|null
	var/min_pressure //: num|text|null
	var/gas_transfer = 1 as num
	var/permeability = 1 as num
	var/siemens = 1 as num

/datum/type_trait/item_protection/copy_values(datum/type_trait/item_protection/into)
	into.heat_parts = heat_parts
	into.cold_parts = cold_parts
	into.max_heat = max_heat
	into.min_cold = min_cold
	into.max_pressure = max_pressure
	into.min_pressure = min_pressure
	into.gas_transfer = gas_transfer
	into.permeability = permeability
	into.siemens = siemens

/datum/entry_engine/type_trait/item_protection
	kind = ENTRY_ITEM_PROTECTION
	trait_type = /datum/type_trait/item_protection
	publish_key = ITEM_PROTECTION_KEY
	base_type = /obj/item
	var_names = list("heat_protection" = "heat_parts", "cold_protection" = "cold_parts", "max_heat_protection_temperature" = "max_heat", "min_cold_protection_temperature" = "min_cold", "max_pressure_protection" = "max_pressure", "min_pressure_protection" = "min_pressure", "gas_transfer_coefficient" = "gas_transfer", "permeability_coefficient" = "permeability", "siemens_coefficient" = "siemens")

/// What `I` protects from (its own values once one was set at run time). Read only.
READS_AS(/proc/protection_of, ITEM_PROTECTION_KEY)
/proc/protection_of(obj/item/I) as /datum/type_trait/item_protection
	READS_FROM(I)
	return type_trait_of(I, ENTRY_ITEM_PROTECTION)

/// What an item type declares it protects from (no instance): the old initial(siemens_coefficient).
/proc/protection_of_type(type /*: path */) as /datum/type_trait/item_protection
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_ITEM_PROTECTION)

/// Writes one of the item's protection values at run time (its own copy of the trait).
/obj/item/proc/set_item_protection(field as text, value as num) as num
	return set_trait(src, ENTRY_ITEM_PROTECTION, field, value)

/obj/item/proc/set_heat_protection(value as num) as num
	return set_item_protection("heat_parts", value)

/obj/item/proc/set_cold_protection(value as num) as num
	return set_item_protection("cold_parts", value)

/obj/item/proc/set_max_heat_protection_temperature(value as num) as num
	return set_item_protection("max_heat", value)

/obj/item/proc/set_min_cold_protection_temperature(value as num) as num
	return set_item_protection("min_cold", value)

/obj/item/proc/set_max_pressure_protection(value as num) as num
	return set_item_protection("max_pressure", value)

/obj/item/proc/set_min_pressure_protection(value as num) as num
	return set_item_protection("min_pressure", value)

/obj/item/proc/set_gas_transfer_coefficient(value as num) as num
	return set_item_protection("gas_transfer", value)

/obj/item/proc/set_permeability_coefficient(value as num) as num
	return set_item_protection("permeability", value)

/obj/item/proc/set_siemens_coefficient(value as num) as num
	return set_item_protection("siemens", value)

SETTER(/obj/item, sprite_sheets)
/obj/item/proc/set_sprite_sheets(list/value) as num
	var/list/replacement = value?.Copy()
	if(TRACKED_UNCHANGED(sprite_sheets, replacement))
		return FALSE
	sprite_sheets = replacement
	tracked_changed(src, nameof(sprite_sheets))
	return TRUE

CAPABILITIES(/obj/item)
	section(lazy_state, "Rare state, one lazy row per feature in an engine table (storage contract): item_clean, item_material, item_misc")
	lazy_state(item_clean, /datum/item_clean_state)
	lazy_state(item_material, /datum/item_material_state)
	lazy_state(item_misc, /datum/item_misc_state)
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_GENERIC))
	item_rules()
	item_handling(center_x = 16, center_y = 16, randpixel = 6, preserve = 0, no_attack_log = 0, no_random_knockdown = FALSE, cavity_implantable = TRUE) // how it is placed and handled: a type trait (code/game/objects/items/item_handling.dm)
	setup(PROC_REF(setup_item_defaults))
	hover(PROC_REF(item_hovered))
	// The thing this one is attached to (an assembly's valve, a gun's attachment, an electric chair's kit): a sparse link, not a var on /obj/item (item_master()).
	links(LINK_END(/obj/item, LK_ITEM_MASTER), LINK_END(/obj, LK_ITEM_ATTACHED), sparse = TRUE, b_many = TRUE)
	item_protection(heat_parts = 0, cold_parts = 0, gas_transfer = 1, permeability = 1, siemens = 1) // what it protects from: a type trait (code/content/items/items.dm)
	item_sounds(hit = SFX_SWING_HIT, pickup = SFX_GENERIC_PICKUP, drop = SFX_GENERIC_DROP) // what it sounds like: a type trait (code/content/items/items.dm)
	item_thrown(force = 0, catchable = TRUE) // how it flies: a type trait (code/game/objects/items/item_thrown.dm)
	item_worn(slots = 0, hides = 0, covers = 0, flags = 0) // how it is worn: a type trait (code/game/objects/items/item_worn.dm)
	item_tooling(speed = 1, pry = 0, climbing = FALSE) // how it works as a tool: a type trait (code/game/objects/items/item_tooling.dm)
	item_combat(force = 0, sharp = FALSE, edge = FALSE, armor_penetration = 0, windup = 0, recovery = 0, can_cleave = FALSE, attack_speed = DEFAULT_ATTACK_COOLDOWN, reach = 1) // how it fights: a type trait (code/game/objects/items/item_combat.dm)
	// an item on a floor or in a hand is picked up, put down or used, not struck by another; its own ops answer before any blow
	without("melee_hit")
	owns_one(nameof(economic_adoption), /datum/economic_adoption)
	owns_one(nameof(identity), /datum/identification, early = TRUE)
	owns_one(nameof(mind_host), /datum/mind_host)
	owns_many(nameof(possessed_voice))
	// Every item's defaults: a kit customises it (ahead of the rest, last on a suit that may refuse it), an empty
	// hand picks it up, a pickup-mode bag collects it, a cyborg equips it from its module, and two menu entries.
	op("kit_customize", item(/obj/item/kit), label("Customise"), priority(OP_PRIORITY_PART), when(req(PROC_REF(kit_goes_first))), then(PROC_REF(interaction_kit_customize)))
	op("kit_customize_last", item(/obj/item/kit), label("Customise"), priority(OP_PRIORITY_DEFAULT - 1), when(req(PROC_REF(kit_goes_last))), then(PROC_REF(interaction_kit_customize)))
	op("move_to_top", menu(inspect_only = TRUE), label("Move To Top"), needs(req_adjacent(), req_capable()), then(PROC_REF(move_to_top_effect)))
	op("toggle_digestable", menu(inspect_only = TRUE), label("Toggle Digestable"), needs(req_adjacent(), req_capable(), carried()), then(PROC_REF(toggle_digestable_effect)))
	op("pick_up_item", hand(), label("Pick up"), when(req_empty_hand()), priority(OP_PRIORITY_DEFAULT - 10), then(PROC_REF(interaction_pick_up_item)))
	op("collect_item", item(/obj/item/storage), label("Collect"), priority(OP_PRIORITY_DEFAULT), then(PROC_REF(interaction_collected)))
	op("gen_silicon_item_silicon_equip_module", remote(), label("Equip"), priority(OP_PRIORITY_DEFAULT - 50), when(all_of(req(/mob/living/silicon, of = ON_ACTOR), req_on_origin(ORIGIN_CLICK, req(/mob/living/silicon/robot, of = ON_ACTOR)))), needs(req(PROC_REF(item_in_robot_module))), then(PROC_REF(item_silicon_equip_module)))
	ref_many(nameof(actions))
	links(LINK_END(/obj/item, LK_AUGMENT_HOST), LINK_END(/obj/item/organ, LK_AUGMENT_TOOLS), sparse = TRUE, b_many = TRUE) // the host organ of an integrated tool (item_my_augment())

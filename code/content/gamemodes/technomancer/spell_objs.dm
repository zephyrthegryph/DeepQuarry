/obj/item/spell
	name = "glowing particles"
	desc = "Your hands appear to be glowing brightly."
	icon = 'icons/obj/spells.dmi'
	icon_state = "generic"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_spells.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_spells.dmi',
		)
	var/mob/living/owner
	var/obj/item/technomancer_core/core = null
	var/cast_methods = null as num|null			// Controls how the spell is casted.
	var/aspect = null as text|null				// Used for combining spells.
	var/toggled = 0 as num					// Mainly used for overlays.
	var/cooldown = 0 as num 				// If set, will add a cooldown overlay and adjust click delay.  Must be a multiple of 5 for overlays.
	var/cast_sound = null			/* Sound file played when this is used. */ //: /sound|text|null

// Proc: on_use_cast()
// Parameters: 1 (user - the technomancer casting the spell)
// Description: Override this for clicking the spell in your hands.
/obj/item/spell/proc/on_use_cast(mob/user) as num
	return

// Proc: on_throw_cast()
// Parameters: 1 (hit_atom - the atom hit by the spell object)
// Description: Override this for throwing effects.
/obj/item/spell/proc/on_throw_cast(atom/hit_atom) as null
	return

// Proc: on_ranged_cast()
// Parameters: 2 (hit_atom - the atom clicked on by the user, user - the technomancer that clicked hit_atom)
// Description: Override this for ranged effects.
/obj/item/spell/proc/on_ranged_cast(atom/hit_atom, mob/user) as num
	return

// Proc: on_melee_cast()
// Parameters: 3 (hit_atom - the atom clicked on by the user, user - the technomancer that clicked hit_atom, def_zone - unknown)
// Description: Override this for effects that occur at melee range.
/obj/item/spell/proc/on_melee_cast(atom/hit_atom, mob/living/user, def_zone as text, stance = I_HURT as text) as num
	return

// Proc: on_combine_cast()
// Parameters: 2 (I - the item trying to merge with the spell, user - the technomancer who initiated the merge)
// Description: Override this for combining spells, like Aspect spells.
/obj/item/spell/proc/on_combine_cast(obj/item/I, mob/user) as null
	return

// Proc: on_innate_cast()
// Parameters: 1 (user - the entity who is casting innately (without using hands).)
// Description: Override this for casting without using hands (and as a result not using spell objects).
/obj/item/spell/proc/on_innate_cast(mob/user) as null
	return

// Proc: on_scepter_use_cast()
// Parameters: 1 (user - the holder of the Scepter that clicked.)
// Description: Override this for spell casts which have additional functionality when a Scepter is held in the offhand, and the
// scepter is being clicked by the technomancer in their hand.
/obj/item/spell/proc/on_scepter_use_cast(mob/user) as null
	return

// Proc: on_scepter_use_cast()
// Parameters: 2 (hit_atom - the atom clicked by user, user - the holder of the Scepter that clicked.)
// Description: Similar to the above proc, however this is for when someone with a Scepter clicks something far away with the scepter
// while holding a spell in the offhand that reacts to that.
/obj/item/spell/proc/on_scepter_ranged_cast(atom/hit_atom, mob/user) as null
	return

// Proc: pay_energy()
// Parameters: 1 (amount - how much to test and drain if there is enough)
// Description: Use this to make spells cost energy.  It returns false if the technomancer cannot pay for the spell for any reason, and
// if they are able to pay, it is deducted automatically.
/obj/item/spell/proc/pay_energy(amount as num) as num
	if(!core)
		return 0
	return core.pay_energy(amount)

// Proc: give_energy()
// Parameters: 1 (amount - how much to give to the technomancer)
// Description: Redirects the call to the core's give_energy().
/obj/item/spell/proc/give_energy(amount as num) as num
	if(!core)
		return 0
	return core.give_energy(amount)

// Proc: adjust_instability()
// Parameters: 1 (amount - how much instability to give)
// Description: Use this to quickly add or subtract instability from the caster of the spell.  Owner is set by New().
/obj/item/spell/proc/adjust_instability(amount as num) as num
	if(!owner_ref() || !core)
		return 0
	amount = round(amount * core.instability_modifier, 0.1)
	owner_ref().adjust_instability(amount)

// Proc: get_technomancer_core()
// Parameters: 0
// Description: Returns the technomancer's core, assuming it is being worn properly.
/mob/living/proc/get_technomancer_core() as /obj/item/technomancer_core
	return null

/mob/living/carbon/human/get_technomancer_core()
	var/obj/item/equipped_item = get_equipped_item(SLOT_ID_BACK)
	if(istype(equipped_item, /obj/item/technomancer_core))
		var/obj/item/technomancer_core/core = equipped_item
		return core
	return null

CAPABILITIES(/obj/item/spell)
	configure(obj_rules(show_examine = FALSE))
	setup(PROC_REF(link_to_core), mapload = TRUE)
	ref_one(nameof(owner))
	ref_one(nameof(core))
	configure(item_worn(flags = DROPDEL | NOSTRIP))
	configure(item_thrown(force = 0))
	configure(item_combat(force = 0))
	param(nameof(coreless), pos = 1)
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/// A spell that needs no core (its constructor param).
/obj/item/spell/var/coreless = FALSE as num

/// A spell belongs to the caster it is made on, and needs their core unless coreless: without one it is discarded.
/obj/item/spell/proc/link_to_core(mapload as num) as num
	if(isliving(loc))
		rel_set(src, nameof(owner), loc)
	if(owner_ref() && !coreless)
		rel_set(src, nameof(core), owner_ref().get_technomancer_core())
		if(!core)
			to_chat(owner_ref(), span_warning("You need a Core to do that."))
			return INITIALIZE_HINT_QDEL

// Proc: Destroy()
// Parameters: 0
// Description: Nulls object references so it can qdel() cleanly.
// the caster forgets the spell.
/obj/item/spell/on_destroy(force as num)
	owner_ref()?.unref_spell(src)
	..()

// Proc: unref_spells()
// Parameters: 0
// Description: Nulls object references on specific mobs so it can qdel() cleanly.
/mob/proc/unref_spell(obj/item/spell/the_spell) as null
	return


// Proc: draw()
// Parameters: 1
// Description: Applys an overlay if it is a passive spell.
/obj/item/spell/draw(datum/look/look)
	..()
	look.overlay("toggled", when = toggled, icon = 'icons/obj/spells.dmi')

// Proc: run_checks()
// Parameters: 0
// Description: Ensures spells should not function if something is wrong.  If a core is missing, it will try to find one, then fail
// if it still can't find one.  It will also check if the core is being worn properly, and finally checks if the owner is a technomancer.
/obj/item/spell/proc/run_checks() as num
	if(!owner_ref())
		return 0
	if(!core)
		rel_set(src, nameof(core), locate_within(owner_ref(), /obj/item/technomancer_core))
		if(!core)
			to_chat(owner_ref(), span_danger("You need to be wearing a core on your back!"), type = MESSAGE_TYPE_WARNING)
			return 0
	if(core.loc != owner_ref() || owner_ref().get_equipped_item(SLOT_ID_BACK) != core) //Make sure the core's being worn.
		to_chat(owner_ref(), span_danger("You need to be wearing a core on your back!"), type = MESSAGE_TYPE_WARNING)
		return 0
	if(!antag_technomancers().is_antagonist(owner_ref().mind) && !core.universal) // Now make sure the person using this is the actual antag. // Universal cores
		to_chat(owner_ref(), span_danger("You can't seem to figure out how to make the machine work properly."), type = MESSAGE_TYPE_WARNING)
		return 0
	return 1

// Proc: check_for_scepter()
// Parameters: 0
// Description: Terrible code to check if a scepter is in the offhand, returns 1 if yes.
/obj/item/spell/proc/check_for_scepter() as num
	if(!src || !owner_ref()) return 0
	if(owner_ref().get_equipped_item(SLOT_ID_HAND_R) == src)
		if(istype(owner_ref().get_equipped_item(SLOT_ID_HAND_L), /obj/item/scepter))
			return 1
	else
		if(istype(owner_ref().get_equipped_item(SLOT_ID_HAND_R), /obj/item/scepter))
			return 1
	return 0

// Proc: get_other_hand()
// Parameters: 1 (I - item being compared to determine what the offhand is)
// Description: Helper for Aspect spells.
/mob/living/carbon/human/proc/get_other_hand(obj/item/I) as /obj/item
	if(get_equipped_item(SLOT_ID_HAND_R) == I)
		return get_equipped_item(SLOT_ID_HAND_L)
	else
		return get_equipped_item(SLOT_ID_HAND_R)

// Proc: attack_self()
// Parameters: 1 (user - the Technomancer that invoked this proc)
// Description: Tries to call on_use_cast() if it is allowed to do so.  Don't override this, override on_use_cast() instead.

/// Old attack_self.
/obj/item/spell/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(run_checks() && (cast_methods & CAST_USE))
		on_use_cast(user)
	return TRUE

// Proc: attackby()
// Parameters: 2 (W - the item this spell object is hitting, user - the technomancer who clicked the other object)
// Description: Tries to combine the spells, if W is a spell, and has CHROMATIC aspect.
/// Old attackby.
/obj/item/spell/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/spell))
		var/obj/item/spell/spell = W
		if(run_checks() & (cast_methods & CAST_COMBINE))
			spell.on_combine_cast(src, user)
	else
		return OP_DECLINE
	return OP_PASS

// Proc: afterattack()
// Parameters: 4 (target - the atom clicked on by user, user - the technomancer who clicked with the spell, proximity_flag - argument
// telling the proc if target is adjacent to user, click_parameters - information on where exactly the click occured on the screen.)
// Description: Tests to make sure it can cast, then casts a combined, ranged, or melee spell based on what it can do and the
// range the click occured.  Melee casts have higher priority than ranged if both are possible.  Sets cooldown at the end.
// Don't override this for spells, override the on_*_cast() spells shown above.
/obj/item/spell/afterattack(atom/target, mob/user, proximity_flag as num, click_parameters as text, stance = I_HURT as text)
	if(!run_checks())
		return
	if(!proximity_flag)
		if(cast_methods & CAST_RANGED)
			on_ranged_cast(target, user)
	else
		if(istype(target, /obj/item/spell))
			var/obj/item/spell/spell = target
			if(spell.cast_methods & CAST_COMBINE)
				spell.on_combine_cast(src, user)
				return
		if(cast_methods & CAST_MELEE)
			on_melee_cast(target, user, null, stance)
		else if(cast_methods & CAST_RANGED) //Try to use a ranged method if a melee one doesn't exist.
			on_ranged_cast(target, user)
	if(cooldown)
		var/effective_cooldown = round(cooldown * core.cooldown_modifier, 5)
		user.setClickCooldown(effective_cooldown)
		flick("cooldown_[effective_cooldown]",src)

// Proc: place_spell_in_hand()
// Parameters: 1 (path - the type path for the spell that is desired.)
// Description: Returns immediately, this is here to override for other mobs as needed.
/mob/living/proc/place_spell_in_hand(path /*: path */) as num
	return

// Proc: place_spell_in_hand()
// Parameters: 1 (path - the type path for the spell that is desired.)
// Description: Gives the spell to the human mob, if it is allowed to have spells, hands are not full, etc.  Otherwise it deletes itself.
/mob/living/carbon/human/place_spell_in_hand(path /*: path */)
	if(!path || !ispath(path))
		return 0

	var/obj/item/spell/S = new path(src)

	//No hands needed for innate casts.
	if(S.cast_methods & CAST_INNATE)
		if(S.run_checks())
			S.on_innate_cast(src)

	if(get_equipped_item(SLOT_ID_HAND_L) && get_equipped_item(SLOT_ID_HAND_R)) //Make sure our hands aren't full.
		if(istype(get_equipped_item(SLOT_ID_HAND_R), /obj/item/spell)) //If they are full, perhaps we can still be useful.
			var/obj/item/spell/r_spell = get_equipped_item(SLOT_ID_HAND_R)
			if(r_spell.aspect == ASPECT_CHROMATIC) //Check if we can combine the new spell with one in our hands.
				r_spell.on_combine_cast(S, src)
		else if(istype(get_equipped_item(SLOT_ID_HAND_L), /obj/item/spell))
			var/obj/item/spell/l_spell = get_equipped_item(SLOT_ID_HAND_L)
			if(l_spell.aspect == ASPECT_CHROMATIC) //Check the other hand too.
				l_spell.on_combine_cast(S, src)
		else //Welp
			to_chat(src, span_warning("You require a free hand to use this function."))
			return 0

	if(S.run_checks())
		put_in_hands(S)
		return 1
	else
		spent(S)
		return 0

// Proc: throw_impact()
// Parameters: 1 (hit_atom - the atom that got hit by the spell as it was thrown)
// Description: Calls on_throw_cast() on whatever was hit, then deletes itself incase it missed.
/obj/item/spell/throw_impact(atom/hit_atom)
	..()
	if(cast_methods & CAST_THROW)
		on_throw_cast(hit_atom)

	// If we miss or hit an obstacle, we still want to delete the spell.
	expire(2 SECONDS)

/// Owner (a relation view).
/obj/item/spell/proc/owner_ref() as /mob/living
	return owner

// core is the technomancer core its caster wears: a one-sided relation view (implicit REL).

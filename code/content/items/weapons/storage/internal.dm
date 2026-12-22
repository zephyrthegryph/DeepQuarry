//A storage item intended to be used by other items to provide storage functionality.
//Types that use this should consider overriding emp_act() and hear_talk(), unless they shield their contents somehow.
MSG_DEF_SELF(internal/it_cant_be_worn, "it can't be worn")

/obj/item/storage/internal
	var/obj/item/master_item

CAPABILITIES(/obj/item/storage/internal)
	configure(item_handling(preserve = 1))
	extend(/datum/act/equip, needs(req_type(list(), because = MSG(internal/it_cant_be_worn))))
	configure(item_worn(flags = ABSTRACT))
	ref_one(nameof(master_item), /obj/item)
	keeps_if(PROC_REF(has_item_owner))
	setup(PROC_REF(link_item_owner))

/// Admission precedes the typed link: map-spawned internal storage has no item
/// owner and is discarded without ever linking its turf as an item.
/obj/item/storage/internal/proc/has_item_owner() as num
	return istype(loc, /obj/item)

/obj/item/storage/internal/proc/link_item_owner() as null
	rel_set(src, nameof(master_item), loc)
	name = master_item().name

/// Internal storage is part of its owner and is never worn on its own.

//Helper procs to cleanly implement internal storages - storage items that provide inventory slots for other items.
//These procs are completely optional, it is up to the master item to decide when it's storage get's opened by calling open()
//However they are helpful for allowing the master item to pretend it is a storage item itself.
//If you are using these you will probably want to override attackby() as well.
//See /obj/item/clothing/suit/storage for an example.

//items that use internal storage have the option of calling this to emulate default storage MouseDrop behaviour.
//returns 1 if the master item's parent's MouseDrop() should be called, 0 otherwise. It's strange, but no other way of
//doing it without the ability to call another proc's parent, really.
/obj/item/storage/internal/proc/handle_mousedrop(mob/user, obj/over_object) as num
	if (ishuman(user) || issmall(user)) //so monkeys can take off their backpacks -- Urist

		if (istype(user.loc,/obj/mecha)) // stops inventory actions in a mech
			return 0

		if(over_object == user && Adjacent(user)) // this must come before the screen objects only block
			src.open(user)
			return 0

		if (!( istype(over_object, /atom/movable/screen) ))
			return 1

		//makes sure master_item is equipped before putting it in hand, so that we can't drag it into our hand from miles away.
		//there's got to be a better way of doing this...
		if (!(master_item().loc == user) || (master_item().loc && master_item().loc.loc == user))
			return 0

		if (!( user.restrained() ) && !( user.stat ))
			switch(over_object.name)
				if("r_hand")
					user.unEquip(master_item())
					user.put_in_r_hand(master_item())
				if("l_hand")
					user.unEquip(master_item())
					user.put_in_l_hand(master_item())
			master_item().add_fingerprint(user)
			return 0
	return 0

//items that use internal storage have the option of calling this to emulate default storage attack_hand behaviour.
//returns 1 if the master item's parent's attack_hand() should be called, 0 otherwise.
//It's strange, but no other way of doing it without the ability to call another proc's parent, really.
/obj/item/storage/internal/proc/handle_attack_hand(mob/user) as num

	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		if(H.get_equipped_item(SLOT_ID_POCKET_L) == master_item() && !H.get_active_hand())	//Prevents opening if it's in a pocket.
			H.put_in_hands(master_item())
			return 0
		if(H.get_equipped_item(SLOT_ID_POCKET_R) == master_item() && !H.get_active_hand())
			H.put_in_hands(master_item())
			return 0

	src.add_fingerprint(user)
	if (master_item().loc == user)
		src.open(user)
		return 0

	for(var/mob/M in exterior_range(1, master_item().loc))
		if (cell_grid_view_of(src, M))
			src.close(M)
	return 1

/obj/item/storage/internal/Adjacent(atom/neighbor)
	return master_item().Adjacent(neighbor)

/// Relation view: master item (reads null once it is gone).
/obj/item/storage/internal/proc/master_item() as /obj/item
	return master_item

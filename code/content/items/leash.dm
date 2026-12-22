/atom/movable/screen/alert/leash_dom
	name = "Leash Holder"
	desc = "You're holding a leash, with someone on the end."
	icon_state = "leash_master"

CAPABILITIES(/atom/movable/screen/alert/leash_dom)
	click_on(PROC_REF(dom_clicked))

/// Clicking the alert lets the pet go.
/atom/movable/screen/alert/leash_dom/proc/dom_clicked(datum/act/input/A) as num
	var/obj/item/leash/owner = master_ref
	if(owner)
		owner.unleash()
	return TRUE

/atom/movable/screen/alert/leash_pet
	name = "Leashed"
	desc = "You're on the hook now!"
	icon_state = "leash_pet"

CAPABILITIES(/atom/movable/screen/alert/leash_pet)
	click_on(PROC_REF(pet_clicked))

/// Clicking the alert struggles against the leash.
/atom/movable/screen/alert/leash_pet/proc/pet_clicked(datum/act/input/A) as num
	var/obj/item/leash/owner = master_ref
	if(owner)
		owner.struggle_leash()
	return TRUE

///// RELATIONS /////
// A leash is two references, and they are its whole state: the pet (`pet`) and the mob holding it (`holder`). leash_pet(), leash_master() and
// leash_item() read them. Deleting any of the three ends the leash, and dropping either reference drops the other; the hooks below (declared in
// CAPABILITIES(/obj/item/leash)) do the alerts, the slowdown and the movement listeners.

/// The name of the leash's pet var (the reverse-index key leash_item() reads).
#define LEASH_PET_VAR "pet"

/obj/item/leash
	/// The mob on the end of this leash. Read with leash_pet().
	var/mob/living/pet
	/// The mob holding this leash. Read with leash_master().
	var/mob/living/holder
	/// Is the leash on a pet? The every() below runs while it is.
	var/leashed = FALSE as num


/// Was LEASH_PET().
/obj/item/leash/proc/leash_pet() as /mob/living
	return pet

/// Was LEASH_MASTER().
/obj/item/leash/proc/leash_master() as /mob/living
	return holder

/// The leash this mob is on, or null (the leash names the pet, so this reads the reverse index).
/mob/living/proc/leash_item() as /obj/item/leash
	var/list/leashes /*: list(/datum) */ = rel_sources_via(src, LEASH_PET_VAR)
	return length(leashes) ? leashes[1] : null

/// The pet is free: the alert, the slowdown and the movement listener go.
/obj/item/leash/proc/release_pet(mob/living/old_pet) as null
	unobserve(old_pet, /datum/notice/moved, src)
	if(QDELETED(old_pet))
		return
	old_pet.clear_alert("leashed")
	old_pet.remove_body_effect(/datum/body_effect/leash)

/// The holder lets go: the alert and the movement listener go.
/obj/item/leash/proc/release_holder(mob/living/old_holder) as null
	unobserve(old_holder, /datum/notice/moved, src)
	if(!QDELETED(old_holder))
		old_holder.clear_alert("leash")

/// The pet reference went: no pet, no leash, so the holder lets go too.
/obj/item/leash/proc/pet_ended(mob/living/old_pet) as null
	set_leashed(FALSE)
	release_pet(old_pet)
	if(holder)
		rel_set(src, nameof(holder), null)

/// The holder reference went: no holder, no leash, so the pet is free.
/obj/item/leash/proc/holder_ended(mob/living/old_holder) as null
	set_leashed(FALSE)
	release_holder(old_holder)
	if(pet)
		rel_set(src, nameof(pet), null)

/// The leash is deleted: whoever is on it or holding it is let go (the hooks are not told when their own holder is destroyed).
/obj/item/leash/on_destroy(force as num)
	if(pet)
		release_pet(pet)
	if(holder)
		release_holder(holder)
	..()

/// The leash is on `new_pet`, held by `new_holder`: the alerts, the slowdown and the movement listeners.
/obj/item/leash/proc/leash_linked(mob/living/new_pet, mob/living/new_holder) as null
	new_pet.apply_body_effect(/datum/body_effect/leash)
	new_pet.throw_alert("leashed", /atom/movable/screen/alert/leash_pet, new_master = src)
	observe(new_pet, /datum/notice/moved, src, then(TYPE_PROC_REF(/obj/item/leash, on_pet_move)))
	set_leashed(TRUE)
	new_holder.throw_alert("leash", /atom/movable/screen/alert/leash_dom, new_master = src)
	observe(new_holder, /datum/notice/moved, src, then(TYPE_PROC_REF(/obj/item/leash, on_master_move)))

///// OBJECT /////
//The leash object itself
/obj/item/leash
	name = "leash"
	desc = "A simple tether that can easily be hooked onto a collar. Usually used to keep pets nearby."
	icon = 'icons/obj/leash.dmi'
	icon_state = "leash"
	item_state = "leash"
	w_class = ITEMSIZE_SMALL

/// Every 2 s while leashed: the pet and holder must still be there, sentient, not absorbed and collared.
/obj/item/leash/proc/leash_step(datum/act/A) as null
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_pet || !leash_master) //If there is no pet, there is no dom. Loop breaks.
		clear_leash()
		return

	if(!leash_pet.mind) //in the extremely niche case a sentient simplemob is leashed, and then ghosts, use this
		clear_leash()
		return

	if(leash_pet.absorbed) //Glrk'd
		clear_leash()
		return
	if(!is_wearing_collar(leash_pet) && istype(leash_pet, /mob/living/carbon/human)) //The pet has slipped their collar and is not the pet anymore.
		act_message(leash_pet, null, MSG_SELF(span_warning("You have slipped out of your collar!")), \
			MSG_OTHERS(span_warning("%U% has slipped out of %THEIR% collar!")))
		clear_leash()
		return

//Called when someone is clicked with the leash
/obj/item/leash/attack(mob/living/C, mob/living/user, target_zone as text, attack_modifier as num) //C is the target, user is the one with the leash
	if(C?.leash_item()) //If the pet is already leashed, do not leash them. For the love of god.
		// If they re-click, remove the leash
		if (C == leash_pet() && user == leash_master())
			unleash()
			return ITEM_INTERACT_SUCCESS
		else
			// Dear god not the double leashing
			to_chat(user, span_notice("[C] has already been leashed."))
			return ITEM_INTERACT_FAILURE

	if(!C.mind)
		return ITEM_INTERACT_FAILURE

	if(C == user)
		to_chat(user, span_notice("You cannot leash yourself!"))
		return ITEM_INTERACT_FAILURE

	if(istype(C, /mob/living/carbon/human) && !is_wearing_collar(C))
		to_chat(user, span_notice("[C] needs a collar before you can attach a leash to it."))
		return ITEM_INTERACT_FAILURE
	return ITEM_INTERACT_FAILURE

/// Putting a leash on: the holder works on the pet, the pet agrees, the leash clicks on. The requirement is checked again where the wait ends: the holder
/// still has the leash and the pet isn't leashed by someone else meanwhile.
/// The click that reaches the op is a leashable pet (the attack() above says why the others are not).
/obj/item/leash/proc/leashable_pet(datum/act/op/A) /*returns: path*/
	var/mob/living/pet = A.target
	if(!read_once(pet.mind) || pet == A.actor)
		return MSG(req_failed)
	return (!istype(pet, /mob/living/carbon/human) || is_wearing_collar(pet)) ? null : MSG(req_failed)

/// A cuffed pet is leashed faster.
/obj/item/leash/proc/leash_time(datum/act/op/A) as num
	var/mob/living/carbon/human/human_pet = A.target
	return (istype(human_pet) && human_pet.get_equipped_item(SLOT_ID_HANDCUFFED)) ? 0.5 SECONDS : 3.5 SECONDS

/obj/item/leash/proc/leash_started(datum/act/op/A) /*returns: path*/
	var/mob/living/C = A.target
	var/mob/living/user = A.actor
	if(leash_refusal(user, C))
		to_chat(user, span_notice("[C] has already been leashed."))
		return MSG(req_silent)
	act_message(C, null, MSG_SELF(span_danger("\The [user] tries to put a leash on you")), MSG_OTHERS(span_danger("\The [user] is attempting to put the leash on %U%!")))
	add_attack_logs(user, C, "Leashed (attempt)")

/// Null while `holder` may leash `pet` with this leash, else why not.
/obj/item/leash/proc/leash_refusal(mob/living/holder, mob/living/pet) as text
	if(QDELETED(holder) || QDELETED(pet))
		return "gone"
	if(read_once(loc) != holder)
		return "not holding the leash"
	if(read_once(pet.leash_item()))
		return "already leashed"
	return null

/// The pet is asked. Re-checked on the answer: still face to face.
/datum/prompt/yes_no/leash_offer
	title = "Become Leashed"
	no_first = TRUE
	timeout = 0
	ask_flags = ASK_FACE_TO_FACE

/// The pet is the one asked.
/obj/item/leash/proc/leash_pet_of(datum/act/op/A) as /datum
	return A.target

/obj/item/leash/proc/leash_question(datum/act/op/A) as text
	return "Would you like to be leashed by [A.actor]? You can OOC escape to escape"

/obj/item/leash/proc/leash_accepted(datum/act/op/A) as num
	var/mob/living/pet = A.target
	var/mob/living/holder = A.actor
	if(leash_refusal(holder, pet))
		return OP_FAILED
	attach(pet, holder)
	return OP_OK

/// Links the leash between `pet` and `holder`. This leash may still be on someone else: that one ends here.
/obj/item/leash/proc/attach(mob/living/new_pet, mob/living/new_holder) as num
	clear_leash()
	if(new_pet.leash_item()) // already on another leash: refused
		return FALSE
	rel_set(src, nameof(pet), new_pet)
	rel_set(src, nameof(holder), new_holder)
	leash_linked(new_pet, new_holder)
	act_message(new_pet, new_holder, MSG_SELF(span_danger("The leash clicks onto your collar!")), MSG_OTHERS(span_danger("%T% puts a leash on %U%!")))
	to_chat(new_pet, span_userdanger("You have been leashed!"))
	to_chat(new_pet, span_danger("(You can use OOC escape to detach the leash)"), type = MESSAGE_TYPE_INFO)
	return TRUE

//Called when the leash is used in hand
//Tugs the pet closer
CAPABILITIES(/obj/item/leash)
	configure(movable_motion(throw_range = 4))
	configure(item_worn(slots = SLOT_TIE))
	configure(item_thrown(force = 1))
	configure(item_combat(force = 1))
	every(2 SECONDS, then(PROC_REF(leash_step)), when = nameof(leashed))
	ref_one(nameof(pet), /mob/living, on_unlink = PROC_REF(pet_ended))
	ref_one(nameof(holder), /mob/living, on_unlink = PROC_REF(holder_ended))
	op("tug", in_hand(), label("Tug leash"), then(PROC_REF(leash_tug_requested)))
	op("leash_on", at_target(/mob/living), answers(INTENT_USE, INTENT_ATTACK), when(req(PROC_REF(leashable_pet))), needs(req_adjacent()),
		starts(PROC_REF(leash_started)), wait(PROC_REF(leash_time)),
		asks(/datum/prompt/yes_no/leash_offer, fields = list("question" = computed(PROC_REF(leash_question))), step = "consent", answerer = PROC_REF(leash_pet_of), ends_on_no = TRUE), then(PROC_REF(leash_accepted)))
	// The pet unhooks itself, or the holder takes the leash off: the leash is the op's target, so walking away from it ends the work.
	op("unhook", ai(), wait(3.5 SECONDS), then(PROC_REF(released)))
	op("unleash", ai(), wait(1.5 SECONDS), then(PROC_REF(released)))

/obj/item/leash/proc/leash_tug_requested(datum/act/op/A) as num
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_pet || !leash_master) //No pet, no tug.
		return OP_OK
	if(leash_pet.absorbed) //Glrk'd.
		clear_leash()
		return OP_OK
	//Yank the pet. Yank em in close.
	apply_tug_mob_to_mob(leash_pet, leash_master, 1)
	return OP_OK

/obj/item/leash/proc/on_master_move(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/mob/living/leash_pet = src?.leash_pet()
	//Make sure the dom still has a pet
	if(!src?.leash_master() || !leash_pet)
		return
	if(leash_pet.absorbed)
		clear_leash()
		return
	after(src, 0.2 SECONDS, PROC_REF(after_master_move))

/obj/item/leash/proc/after_master_move() as null
	//If the master moves, pull the pet in behind
	//Also, the timer means that the distance check for master happens before the pet, to prevent both from proccing.
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_master || !leash_pet) //Just to stop error messages
		return
	apply_tug_mob_to_mob(leash_pet, leash_master, 2)

	//Knock the pet over if they get further behind. Shouldn't happen too often.
	after(src, 0.3 SECONDS, PROC_REF(leash_trip_check)) //This way running normally won't just yank the pet to the ground.

/obj/item/leash/proc/leash_trip_check() as null
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_master || !leash_pet || leash_pet.absorbed) //Just to stop error messages. Break the loop early if something removed the master
		clear_leash()
		return
	if(exterior_dist(leash_pet, leash_master) > 3 && !leash_pet.has_status(STAT_STUNNED))
		act_message(leash_pet, null, MSG_SELF(span_warning("You are pulled to the ground by your leash!")), \
			MSG_OTHERS(span_warning("%U% is pulled to the ground by %THEIR% leash!")))
		leash_pet.apply_effect(5, STUN, 0)

	//This code is to check if the pet has gotten too far away, and then break the leash.
	after(src, 0.3 SECONDS, PROC_REF(leash_snap_check)) //Wait to snap the leash

/obj/item/leash/proc/leash_snap_check() as null
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_master || !leash_pet || leash_pet.absorbed) //Just to stop error messages
		clear_leash()
		return
	if(exterior_dist(leash_pet, leash_master) > 5)
		act_message(leash_pet, null, MSG_SELF(span_warning("Your leash pops from your collar!")), \
			MSG_OTHERS(span_warning("The leash snaps free from %U%'s collar!")))
		leash_pet.apply_effect(5, STUN, 0)
		leash_pet.body?.add_restriction(src, STAT_AIRWAY, 0.2, 5 SECONDS) // the collar yanks the throat shut
		clear_leash()

/obj/item/leash/proc/on_pet_move(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	//This should only work if there is a pet and a master.
	if(!src?.leash_master() || !src?.leash_pet())
		return

	//If the pet gets too far away, they get tugged back
	after(src, 0.3 SECONDS, PROC_REF(after_pet_move)) //A short timer so the pet kind of bounces back after they make the step

/obj/item/leash/proc/after_pet_move() as null
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_master || !leash_pet || leash_pet.absorbed)
		return
	for(var/i in 3 to exterior_dist(leash_pet, leash_master)) // Move the pet to a minimum of 2 tiles away from the master, so the pet trails behind them.
		step(leash_pet, exterior_get_dir(leash_pet, leash_master)) // the canonical direction across a page seam; Move() crosses it

/obj/item/leash/dropped(mob/user, equipping as num, slot as text)
	//Drop the leash, and the leash effects stop
	. = ..()
	var/mob/living/leash_pet = src?.leash_pet()
	if(!leash_pet || !src?.leash_master() || leash_pet.absorbed) //There is no pet. Stop this silliness
		clear_leash()
		return
	//Dropping procs any time the leash changes slots. So, we will wait a tick and see if the leash was actually dropped
	after(src, 0.1 SECONDS, PROC_REF(drop_effects), with = list(user))

/obj/item/leash/proc/drop_effects(mob/user) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/mob/living/leash_master = src?.leash_master()
	if(leash_master && (leash_master.item_is_in_hands(src) || leash_master.isEquipped(src)))
		return  //Dom still has the leash as it turns out. Cancel the proc.
	if(leash_master)
		act_message(leash_master, src, MSG_SELF(span_notice("You drop %T%.")), MSG_OTHERS(span_notice("%U% drops %T%.")))
	//DOM HAS DROPPED LEASH. PET IS FREE. SCP HAS BREACHED CONTAINMENT.
	clear_leash()

/// Ends the leash. Unlinking either edge unlinks the other (see above).
/obj/item/leash/proc/clear_leash() as null
	rel_set(src, nameof(pet), null)
	rel_set(src, nameof(holder), null)

/obj/item/leash/proc/struggle_leash() as num
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_pet)
		return
	if(leash_pet.absorbed)
		clear_leash()
		return
	act_message(leash_pet, null, MSG_SELF(span_danger("You attempt to unhook your leash")), MSG_OTHERS(span_danger("%U% is attempting to unhook %THEIR% leash!")))
	add_attack_logs(leash_master,leash_pet,"Self-unleash (attempt)")

	perform_op(leash_pet, src, "unhook", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
	return TRUE

/obj/item/leash/proc/unleash() as num
	var/mob/living/leash_pet = src?.leash_pet()
	var/mob/living/leash_master = src?.leash_master()
	if(!leash_pet || !leash_master)
		return
	act_message(leash_pet, null, MSG_SELF(span_danger("\The [leash_master] tries to remove leash from you")), MSG_OTHERS(span_danger("\The [leash_master] is attempting to remove the leash on %U%!")))
	add_attack_logs(leash_master,leash_pet,"Unleashed (attempt)")

	perform_op(leash_master, src, "unleash", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
	return TRUE

/// A timed unhook finished (by the pet or the holder): the pet is free.
/obj/item/leash/proc/released(datum/act/op/A) as num
	var/mob/living/leash_pet = leash_pet()
	if(leash_pet)
		to_chat(leash_pet, span_userdanger("You have been released!"))
	clear_leash()
	return OP_OK

/obj/item/leash/proc/is_wearing_collar(mob/living/carbon/human/human) as num
	if (!istype(human))
		return FALSE
	for (var/obj/item/clothing/worn in human.get_worn_clothing())
		if (istype(worn, /obj/item/clothing/accessory/collar) || (locate_in_list(worn.accessories, /obj/item/clothing/accessory/collar)))
			return TRUE
	return FALSE

/datum/body_effect/leash
	stacks = MODIFIER_STACK_FORBID
	name = "Leash"
	factors = alist(STAT_SLOWDOWN = 5)

// Utility functions
/obj/item/proc/apply_tug_mob_to_mob(mob/living/tug_pet, mob/living/tug_master, distance = 2 as num) as null
	apply_tug_position(tug_pet, tug_pet.x, tug_pet.y, tug_master.x, tug_master.y, distance)

// TODO: improve this for bigger distances, where it's easy to hide behind something and break the tugging
/obj/item/proc/apply_tug_position(tug_pet /*: /mob/living */, tug_pet_x as num, tug_pet_y as num, tug_master_x as num, tug_master_y as num, distance = 2 as num) as null
	if(tug_pet_x > tug_master_x + distance)
		step(tug_pet, WEST, 1) //"1" is the speed of movement. We want the tug to be faster than their slow current walk speed.
		if(tug_pet_y > tug_master_y)//Check the other axis, and tug them into alignment so they are behind the master
			step(tug_pet, SOUTH, 1)
		if(tug_pet_y < tug_master_y)
			step(tug_pet, NORTH, 1)
	if(tug_pet_x < tug_master_x - distance)
		step(tug_pet, EAST, 1)
		if(tug_pet_y > tug_master_y)
			step(tug_pet, SOUTH, 1)
		if(tug_pet_y < tug_master_y)
			step(tug_pet, NORTH, 1)
	if(tug_pet_y > tug_master_y + distance)
		step(tug_pet, SOUTH, 1)
		if(tug_pet_x > tug_master_x)
			step(tug_pet, WEST, 1)
		if(tug_pet_x < tug_master_x)
			step(tug_pet, EAST, 1)
	if(tug_pet_y < tug_master_y - distance)
		step(tug_pet, NORTH, 1)
		if(tug_pet_x > tug_master_x)
			step(tug_pet, WEST, 1)
		if(tug_pet_x < tug_master_x)
			step(tug_pet, EAST, 1)

/obj/item/leash/cable
	name = "cable leash"
	desc = "A simple tether that can easily be hooked onto a collar. This one is made from wiring cable."
	icon = 'icons/obj/leash.dmi'
	icon_state = "cable"

/transformation/crafting/leash
CAPABILITIES(/transformation/crafting/leash)
	configure(transformation(name = "cable leash", makes = list(item_term(/obj/item/leash/cable, 1)),
		crafted = crafted(reqs = list(list(/obj/item/stack/cable_coil = 3)),
			build_time = 6 SECONDS,
			category = CAT_MISC)))


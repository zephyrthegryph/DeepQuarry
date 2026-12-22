////////////////////////////////////////////////////////////////////////////////
/// Food.
////////////////////////////////////////////////////////////////////////////////
/obj/item/reagent_containers/food
	max_transfer_amount = null
	volume = 50 //Sets the default container amount for all food items.
	var/filling_color = "#FFFFFF" as text //Used by sandwiches and custom food.

	var/food_can_insert_micro = FALSE as num
	var/list/food_inserted_micros //: list(/mob/living)
	resistance_flags = FLAMMABLE

// What every food has: a hot thing held over an open one with blood in it tests the blood, anyone who can cook gives it a name, and a tiny person or a mouse
// in a holder is stuffed into it (when it takes them: food_can_insert_micro and stuffing_refusal()). Whoever is stuffed in is in its contents, and drops
// out when it is destroyed.
CAPABILITIES(/obj/item/reagent_containers/food)
	rolls(ROLL_PIXEL, PROC_REF(roll_jitter)) // food with a centre of mass lands a little off the tile centre
	configure(item_sounds(drop = SFX_ITEMS_DROP_FOOD, pickup = SFX_ITEMS_PICKUP_FOOD))
	owns_many(nameof(food_inserted_micros), on_destroy = ON_DESTROY_SPILL)
	op("blood_test", item(/obj/item), priority(OP_PRIORITY_TAKE_OUT), when(req(TYPE_PROC_REF(/obj/item/reagent_containers, blood_test_fits))), label("Test the blood"),
		then(TYPE_PROC_REF(/obj/item/reagent_containers, blood_tested)))
	op("rename", item(/obj/item/pen), label("Rename food"), needs(req(PROC_REF(can_cook), because = MSG(food/cannot_cook))),
		asks(/datum/prompt/text, fields = list("question" = computed(PROC_REF(rename_question)), "title" = "Food Naming", "default" = computed(PROC_REF(rename_default)), "max_len" = MAX_NAME_LEN)),
		then(PROC_REF(renamed)))
	extend("rename", needs(req_actor_kind(list(/mob/living/carbon/human, /mob/living/silicon/robot), because = MSG(food/cannot_cook))))
	op("climb_in", item(/mob/living), gesture(GESTURE_DRAG), by(0), when(req(PROC_REF(small_self_drag))), label("Climb in"), then(PROC_REF(climbed_in)))
	op("stuff", item(/obj/item/holder), priority(OP_PRIORITY_PART), when(req(PROC_REF(takes_micro))), label("Put in"),
		needs(req(PROC_REF(stuffing_free), because = MSG(food/closed_to_micros))), then(PROC_REF(micro_stuffed)))

MSG_DEF_SELF(food/cannot_cook, "You can't cook!")
MSG_DEF_SELF(food/closed_to_micros, "You cannot stuff anything into it without opening it first.")

/// Anyone alive who has hands for it, or a robot, can give a food a name.
/obj/item/reagent_containers/food/proc/can_cook(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	return (user.stat != DEAD) ? null : MSG(food/cannot_cook)

/obj/item/reagent_containers/food/proc/rename_question(datum/act/op/A) as text
	return "What would you like to name \the [src]? Leave blank to reset."

/obj/item/reagent_containers/food/proc/rename_default(datum/act/op/A) as text
	return initial(name)

/// The name that was given, or the original one when it was left blank.
/obj/item/reagent_containers/food/proc/renamed(datum/act/op/A) as num
	var/datum/request/R = A.answer
	var/n_name = sanitizeSafe("[R?.value]")
	if(!n_name)
		n_name = initial(name)
	name = n_name
	return OP_OK

/// The held holder carries a tiny person or a mouse, and this food takes them.
/obj/item/reagent_containers/food/proc/takes_micro(datum/act/op/A) /*returns: path*/
	return (food_can_insert_micro && (istype(A.held, /obj/item/holder/micro) || istype(A.held, /obj/item/holder/mouse))) ? null : /datum/msg/req_failed

/// Whether a micro may be put in now: a food that is shut (a wrapper, a lid) does not take them.
/obj/item/reagent_containers/food/proc/stuffing_free(datum/act/op/A) /*returns: path*/
	return null

/// What is said when whoever is stuffed in is put in: the one stuffing, and the one stuffed.
/obj/item/reagent_containers/food/proc/micro_stuffed_messages(mob/user, mob/living/micro) as null
	to_chat(user, "Stuffed [micro] into \the [src].")
	balloon_alert(user, "stuffs [micro] into \the [src].")
	to_chat(micro, span_warning("[user] stuffs you into \the [src]."))

/// The micro in the held holder goes into the food (out of the holder, and the holder is used up).
/obj/item/reagent_containers/food/proc/micro_stuffed(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/holder/holder = A.held
	var/mob/living/living_mob = holder.held_mob
	move_into(src, nameof(src.food_inserted_micros), living_mob, user) // out of the holder
	rel_clear(holder, nameof(holder.held_mob))
	consume(holder, user)
	micro_stuffed_messages(user, living_mob)
	return OP_OK

/obj/item/reagent_containers/food/container_resist(mob/living/M)
	if(istype(M, /mob/living/voice)) return // Stops sentient food from astral projecting
	if(food_inserted_micros)
		own_take_member(src, nameof(food_inserted_micros), M)
	if(isdisposalpacket(loc))
		M.forceMove(loc)
	else
		M.forceMove(get_turf(src))
	to_chat(M, span_warning("You climb out of \the [src]."))

/// A tiny person who drags themselves onto the food.
/obj/item/reagent_containers/food/proc/small_self_drag(datum/act/op/A) /*returns: path*/
	var/mob/living/user = A.actor
	return (istype(user) && A.dragged == user && food_can_insert_micro && user.get_effective_size(TRUE) <= 0.50) ? null : /datum/msg/req_failed

/// They climb in.
/obj/item/reagent_containers/food/proc/climbed_in(datum/act/op/A) as num
	var/mob/user = A.actor
	move_into(src, nameof(src.food_inserted_micros), user, user)
	to_chat(user, span_warning("You climb into \the [src]."))
	return OP_OK

/// Food with a centre of mass that was not placed off-centre lands up to 6 pixels off the tile centre.
/obj/item/reagent_containers/food/proc/roll_jitter(datum/roller/R) as /list /*returns: list(null|num)*/
	if(!(handling_of(src).center_x || handling_of(src).center_y) || pixel_x || pixel_y)
		return list(pixel_x, pixel_y)
	return list(R.number(-6, 6), R.number(-6, 6))

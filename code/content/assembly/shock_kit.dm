/obj/item/assembly/shock_kit
	name = "electrohelmet assembly"
	desc = "This appears to be made from both an electropack and a helmet."
	icon_state = "shock_kit"
	var/obj/item/clothing/head/helmet/part1 = null
	var/obj/item/radio/electropack/part2 = null
	var/status = 0 as num
	w_class = ITEMSIZE_HUGE
	special_handling = TRUE

CAPABILITIES(/obj/item/assembly/shock_kit)
	owns_one(nameof(part1), /obj/item/clothing/head/helmet)
	owns_one(nameof(part2), /obj/item/radio/electropack)
	op("use_wrench", tool(TOOL_WRENCH), wait(0), needs(req(PROC_REF(disassembly_refusal))), then(PROC_REF(wrench_used)))


/// A secured kit is not taken apart, nor one its holder will not let go of.
/obj/item/assembly/shock_kit/proc/disassembly_refusal(datum/act/op/A) /*returns: text|path|/datum/msg*/
	if(read_once(status))
		return "it is secured"
	return read_once(loc?.release_refusal(src, A.actor))

/// The kit comes apart into its two parts.
/obj/item/assembly/shock_kit/proc/wrench_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/turf/T = loc
	if(ismob(T))
		T = T.loc
	part1.forceMove(T)
	part2.forceMove(T)
	set_item_master(part1, null)
	set_item_master(part2, null)
	rel_take(src, nameof(part1))
	rel_take(src, nameof(part2))
	consume(src, user)
	return OP_OK

/obj/item/assembly/shock_kit/screwdriver_used(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	set_status(!status)
	to_chat(user, span_notice("[src] is now [status ? "secured" : "unsecured"]!"))
	playsound(src, sounds_of(tool).use, 50, 1)
	add_fingerprint(user)
	return OP_OK

/// Overrides assembly's interaction_self(): trigger both shock kit parts instead of opening the UI.
/obj/item/assembly/shock_kit/interaction_self(datum/act/op/A)
	var/mob/user = A.actor
	part1.attack_self(user, status)
	part2.attack_self(user, status)
	add_fingerprint(user)
	return OP_OK

/obj/item/assembly/shock_kit/receive_signal()
	if(istype(loc, /obj/structure/bed/chair/e_chair))
		var/obj/structure/bed/chair/e_chair/C = loc
		C.shock()
	return

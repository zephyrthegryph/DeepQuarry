/obj/item/emergency_beacon
	name = "personal emergency beacon"
	desc = "The hardy PersonaL Emergency Beacon, or PLEB, is a simple device that, once activated, sends out a wideband distress signal that can punch through almost all forms of interference. They are commonly issued to miners and remote exploration teams who may find themselves in need of means to call for assistance whilst being out of conventional communications range."
	icon = 'icons/obj/device.dmi'
	icon_state = "e_beacon_off"
	var/beacon_active = FALSE as num
	var/list/levels_for_distress //: list(num|text)
	var/obj/item/gps/gps = null

/// The z-levels it calls for (derives(), at init): a map template's name stands for its loaded level; none means the station's.
/obj/item/emergency_beacon/proc/distress_levels() as /list /*returns: list(num)*/
	. = list()
	if(!levels_for_distress)
		. += 1
		return
	for(var/current in levels_for_distress)
		. += isnum(current) ? current : GLOB.map_templates_loaded[current]

/obj/item/gps/emergency_beacon
	gps_tag = "EMERGENCY BEACON"


CAPABILITIES(/obj/item/emergency_beacon)
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	owns_one(nameof(gps), /obj/item/gps, starts = /obj/item/gps/emergency_beacon)
	// the old attack_self: on solid ground, after a yes, the beacon is spiked in a moment later
	op("activate", in_hand(), label("Activate"), needs(req_is(nameof(beacon_active), FALSE, because = MSG(emergency_beacon/active)), req(PROC_REF(on_solid_ground))),
		asks(/datum/prompt/yes_no, fields = list("title" = "name", "question" = "Would you like to activate this personal emergency beacon?", "timeout" = 0), ends_on_no = TRUE),
		wait(3 SECONDS), // short, so they can still abort if they want to
		then(PROC_REF(activate_done)))
	// an active beacon is spiked in: it can't be picked up, and a wrench takes it apart
	op("spiked", hand(), when(nameof(beacon_active)), then(PROC_REF(interaction_hand)))
	op("disassemble", tool(TOOL_WRENCH), wait(0), label("Disassemble"), when(nameof(beacon_active)), then(PROC_REF(interaction_item)))
	derives(nameof(levels_for_distress), PROC_REF(distress_levels))

MSG_DEF_SELF(emergency_beacon/active, "It is already active, or is otherwise malfunctioning. There's nothing you can do but wait. And possibly pray.")

/// Requirement: the actor stands on solid ground.
/obj/item/emergency_beacon/proc/on_solid_ground(datum/act/op/A) as text
	return beacon_ground_refusal(A.actor)

/proc/beacon_ground_refusal(mob/user) as text
	READS_FROM() // where the actor stands is asked when the beacon is activated
	var/T = user.loc
	if(!isturf(T))
		return "You cannot activate the beacon when you are not on a turf!"
	if(isnonsolidturf(T))
		return "You cannot activate the beacon when you are not on sufficiently solid ground!"
	return null

/obj/item/emergency_beacon/proc/activate_done(datum/act/op/A) as null
	var/mob/user = A.actor
	if(beacon_active)
		return
	act_message(user, src, MSG_SELF(span_warning("You activate %T%, spiking it into the ground!")), MSG_OTHERS(span_warning("%U% activates %T%!")))
	set_beacon_active(TRUE)
	set_icon_state("e_beacon_active")
	user.drop_item()
	set_anchored(TRUE)
	gps.set_tracking(TRUE)
	admin_chat_message(message = "'[user?.ckey || "Unknown"]' activated a personal emergency beacon", color = "#FF2222")
	var/message = "This is an automated distress signal from a MIL-DTL-93352-compliant personal emergency beacon transmitting on [PUB_FREQ*0.1]kHz. \
	This beacon was activated in '\the [get_area(src)]' at [position_text()]. Due to the limited signal strength, no further information can be provided at this time. \
	Per the Interplanetary Convention on Space SAR, those receiving this message must attempt rescue, \
	or relay the message to those who can."

	for(var/zlevel in levels_for_distress)
		GLOB.priority_announcement.Announce(message, new_title = "Automated Personal Distress Signal", new_sound = ANNOUNCER_MSG_DISTRESS_SIGNAL, zlevel = zlevel)

/// Where the distress call says the beacon is: "X.., Y..", the canonical place a locator reads (gps_place(): on the exterior route the cell a
/// rescuer can fly to, not the backing storage under a page; else the turf's own coordinates). Off the map (nullspace) the coordinates are blank.
/obj/item/emergency_beacon/proc/position_text() as text
	var/turf/T = get_turf(src)
	if(!T)
		return "X, Y"
	var/list/at /*: tuple(text, text, num) */ = gps_place(T)
	if(exterior_position(T))
		log_mapping("exterior: [global.log_info_line(src)] reports its distress position as canonical X[at[1]], Y[at[2]] on level [at[3]]")
	return "X[at[1]], Y[at[2]]"

/// Old attack_hand: block pickup while the beacon is active (the requirement refuses it); otherwise fall through to pickup.
/obj/item/emergency_beacon/proc/interaction_hand(datum/act/op/A) as num
	to_chat(A.actor, span_warning("It's already active and cannot be moved."))
	return OP_OK

/// Old attackby: wrench it apart once active.
/obj/item/emergency_beacon/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	gps.set_tracking(FALSE)
	act_message(user, src, others = "%U% disassembles %T%.")
	consume(src, user)
	return OP_OK



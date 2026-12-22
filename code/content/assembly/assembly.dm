/obj/item/assembly
	name = "assembly"
	desc = "A small electronic device that should never exist."
	icon = 'icons/obj/assemblies/new_assemblies.dmi'
	icon_state = ""
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 100)

	/// What holds it and answers its pulses (process_activation()): an assembly_holder, or a transfer valve it is attached to.
	var/tmp/obj/item/holder
	var/cooldown = FALSE as num //To prevent spam
	var/wires_type = WIRE_RECEIVE | WIRE_PULSE as num|null

	var/const/WIRE_RECEIVE = 1			//Allows Pulsed(0) to call Activate()
	var/const/WIRE_PULSE = 2				//Allows Pulse(0) to act on the holder
	var/const/WIRE_PULSE_SPECIAL = 4		//Allows Pulse(0) to act on the holders special assembly
	var/const/WIRE_RADIO_RECEIVE = 8		//Allows Pulsed(1) to call Activate()
	var/const/WIRE_RADIO_PULSE = 16		//Allows Pulse(1) to send a radio message

	///var used for attack_self chain
	var/special_handling = FALSE as num

	COOLDOWN_DECLARE(next_activate)
	var/activation_cooldown = 3 SECONDS as num

/// Secured (ready to act); unsecured it can be attached to other assemblies.
/obj/item/assembly/var/secured = TRUE as num

/// The overlay states this part adds to itself and, as "<state>_l" / "<state>_r", to the holder it sits in.
/obj/item/assembly/proc/holder_layers() as /list /*returns: list(text)*/
	return null

/// The sprite state the holder shows for this part.
/obj/item/assembly/proc/holder_state() as text
	return initial(icon_state)

/obj/item/assembly/draw(datum/look/look)
	..()
	for(var/layer in holder_layers())
		look.overlay(layer)

/obj/item/assembly/proc/holder_movement() as num
	return

/obj/item/assembly/proc/pulsed(radio = 0 as num) as num
	if(holder() && (wires_type & WIRE_RECEIVE))
		activate()
	if(radio && (wires_type & WIRE_RADIO_RECEIVE))
		activate()
	return 1

/obj/item/assembly/proc/pulse(radio = 0 as num) as num
	if(holder() && (wires_type & WIRE_PULSE))
		holder().process_activation(src, 1, 0)
	if(holder() && (wires_type & WIRE_PULSE_SPECIAL))
		holder().process_activation(src, 0, 1)
	return 1

/obj/item/assembly/proc/activate() as num
	if(QDELETED(src) || !secured || !COOLDOWN_FINISHED(src, next_activate))
		return FALSE
	COOLDOWN_START(src, next_activate, activation_cooldown)
	return TRUE

/obj/item/assembly/proc/toggle_secure() as num
	set_secured(!secured)
	return secured

/obj/item/assembly/proc/attach_assembly(obj/item/assembly/A, mob/user) as num
	var/obj/item/assembly_holder/made = new(get_turf(src))
	rel_set(src, nameof(holder), made)
	if(made.attach(A,src,user))
		to_chat(user, span_notice("You attach \the [A] to \the [src]!"))
		return TRUE

/// An item that holds assemblies answers the pulse of one it holds (`D`): an assembly_holder passes it on, a transfer valve opens. Any other item
/// holds none, so nothing.
/obj/item/proc/process_activation(obj/item/assembly/D, normal = 1 as num) as num
	return 0

CAPABILITIES(/obj/item/assembly)
	configure(movable_motion(throw_range = 10, throw_speed = 3))
	ref_one(nameof(holder), /obj/item) // an assembly_holder, or a transfer_valve (it answers process_activation() the same way)
	configure(item_thrown(force = 2))
	configure(item_sounds(drop = SFX_ITEMS_DROP_COMPONENT, pickup = SFX_ITEMS_PICKUP_COMPONENT))
	op("attach", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("use", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), wait(0), then(PROC_REF(screwdriver_used)))

/// Old attackby: attach another unsecured assembly.
/obj/item/assembly/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(isassembly(W))
		var/obj/item/assembly/other = W
		if((!other.secured) && (!secured))
			attach_assembly(other, user)
			return OP_OK
	return OP_DECLINE

/obj/item/assembly/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(toggle_secure())
		to_chat(user, span_notice("\The [src] is ready!"))
	else
		to_chat(user, span_notice("\The [src] can now be attached!"))
	return OP_OK

/obj/item/assembly/examine(mob/user)
	. = ..()
	if((in_range(src, user) || loc == user))
		if(secured)
			. += "\The [src] is ready!"
		else
			. += "\The [src] can be attached!"

/// Old attack_self: the base opens the UI. A subtype with special_handling overrides this (without ..()) and
/// does its own thing; the op is virtual by proc name, so every override is reached through the one "use" op.
/obj/item/assembly/proc/interaction_self(datum/act/op/A) as num
	if(special_handling)
		return OP_DECLINE
	tgui_interact(A.actor)
	return OP_OK



/obj/item/assembly/tgui_host()
	if(istype(loc, /obj/item/assembly_holder))
		var/obj/item/assembly_holder/host = loc
		return host.tgui_host()
	return ..()

/// the holder this refers to (a relation view: null once it is deleted).
/obj/item/assembly/proc/holder() as /obj/item
	return holder

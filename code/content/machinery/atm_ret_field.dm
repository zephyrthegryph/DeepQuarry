/obj/machinery/atmospheric_field_generator
	name = "atmospheric retention field generator"
	desc = "A floor-mounted piece of equipment that generates an atmosphere-retaining energy field when powered and activated. Linked to environmental alarm systems and will automatically activate when hazardous conditions are detected.<br><br>Note: prolonged immersion in active atmospheric retention fields may have negative long-term health consequences."
	icon = 'icons/obj/atm_fieldgen.dmi'
	icon_state = "arfg_off"
	anchored = TRUE
	opacity = FALSE
	density = FALSE
	use_power = USE_POWER_IDLE
	var/ispowered = TRUE as num
	var/isactive = FALSE as num
	var/wasactive = FALSE as num		//controls automatic reboot after power-loss
	var/alwaysactive = FALSE as num	//for a special subtype


	var/hatch_open = FALSE as num
	var/wires_intact = TRUE as num
	var/field_type = /obj/structure/atmospheric_retention_field //: path

/obj/machinery/atmospheric_field_generator/impassable
	desc = "An older model of ARF-G that generates an impassable retention field. Works just as well as the modern variety, but is slightly more energy-efficient.<br><br>Note: prolonged immersion in active atmospheric retention fields may have negative long-term health consequences."
	field_type = /obj/structure/atmospheric_retention_field/impassable

CAPABILITIES(/obj/machinery/atmospheric_field_generator/impassable)
	configure(uses_power(active = 2000))

/obj/machinery/atmospheric_field_generator/perma
	name = "static atmospheric retention field generator"
	desc = "A floor-mounted piece of equipment that generates an atmosphere-retaining energy field when powered and activated. This model is designed to always be active, though the field will still drop from loss of power or electromagnetic interference.<br><br>Note: prolonged immersion in active atmospheric retention fields may have negative long-term health consequences."
	alwaysactive = TRUE

CAPABILITIES(/obj/machinery/atmospheric_field_generator/perma)
	setup(PROC_REF(generate_field))
	configure(uses_power(active = 2000))

/obj/machinery/atmospheric_field_generator/perma/impassable
	field_type = /obj/structure/atmospheric_retention_field/impassable

CAPABILITIES(/obj/machinery/atmospheric_field_generator/perma/impassable)
	configure(uses_power(active = 1500))

/obj/machinery/atmospheric_field_generator/proc/crowbar_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(isactive)
		to_chat(user, span_warning("You can't open the ARF-G whilst it's running!"))
		return OP_OK
	to_chat(user, span_notice("You [hatch_open ? "close" : "open"] \the [src]'s access hatch."))
	set_hatch_open(!hatch_open)
	if(alwaysactive && wires_intact)
		generate_field()
	return OP_OK

/obj/machinery/atmospheric_field_generator/proc/multitool_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!hatch_open)
		return OP_OK
	to_chat(user, span_notice("You toggle \the [src]'s activation behavior to [alwaysactive ? "emergency" : "always-on"]."))
	alwaysactive = !alwaysactive
	return OP_OK

/obj/machinery/atmospheric_field_generator/proc/wirecutter_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!hatch_open)
		return OP_OK
	to_chat(user, span_warning("You [wires_intact ? "cut" : "mend"] \the [src]'s wires!"))
	set_wires_intact(!wires_intact)
	return OP_OK

/// When the welder answers (it did nothing otherwise and the click went on).
/obj/machinery/atmospheric_field_generator/proc/welder_applies(datum/act/op/A) as num
	return !!read_once(hatch_open)

/obj/machinery/atmospheric_field_generator/proc/welder_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/obj/machinery/atmospheric_field_generator/proc/welder_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start to disassemble \the [src].", "[A.actor] starts to disassemble \the [src].")

/obj/machinery/atmospheric_field_generator/proc/welder_act_tool_done(datum/act/op/A) as null
	var/mob/user = A.actor
	to_chat(user, span_notice("You fully disassemble \the [src]. There were no salvageable parts."))
	destroyed(src, user, "deconstructed")

/obj/machinery/atmospheric_field_generator/proc/appearance_state() as text
	if(broken_now())
		return "broken"
	if(hatch_open)
		return wires_intact ? "open_wires" : "open_wirescut"
	return isactive ? "on" : "off"

/// The look (the draw sweep: from its template).
/obj/machinery/atmospheric_field_generator/draw(datum/look/look)
	..()
	look.state("arfg_[appearance_state()]")

/obj/machinery/atmospheric_field_generator/power_change()
	. = ..()
	if(operable())
		ispowered = TRUE
		if(alwaysactive || wasactive)	//reboot our field if we were on or are supposed to be always-on
			generate_field()
	if(. && isactive && (!operable()))
		ispowered = FALSE
		disable_field()

CAPABILITIES(/obj/machinery/atmospheric_field_generator)
	configure(atom_rules(integrity_failure = 0.5))
	on_notice(/datum/notice/machinery_broken, then(PROC_REF(field_broken)))
	keeps_if(PROC_REF(no_duplicate_generator))
	configure(uses_power(channel = ENVIRON, idle = 10, active = 2500))
	emp_disable(7.5 SECONDS)
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(emp_state_changed)))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(field_generator_blast))))
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(crowbar_used)))
	op("use_multitool", tool(TOOL_MULTITOOL), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(multitool_used)))
	op("use_wirecutter", tool(TOOL_WIRECUTTER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(wirecutter_used)))
	op("use_welder", lit_welder(fuel = 5), priority(OP_PRIORITY_DEFAULT), when_proc(PROC_REF(welder_applies)), starts(PROC_REF(welder_started)), begins(PROC_REF(welder_begins)), wait(1.5 SECONDS), then(PROC_REF(welder_act_tool_done)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/arf_generator)))

/// A pulse took it down (the field drops) or its outage ended (the field comes back if it was on, or is always on).
/obj/machinery/atmospheric_field_generator/proc/emp_state_changed(datum/act/A) as null
	if(emp_disabled(src))
		disable_field() //shutting dowwwwwwn
	else if(alwaysactive || wasactive) //reboot after a short delay if we were online before
		generate_field()

/// A light blast knocks the field generator out like a pulse.
/obj/machinery/atmospheric_field_generator/proc/field_generator_blast(datum/act/hit/explosion/A) as text
	var/datum/damage_packet/packet = A.packet
	if(packet.severity == 3)
		emp_act(3)
	return HOOK_DECLINE

/obj/machinery/atmospheric_field_generator/proc/field_broken(datum/act/A) as null
	visible_message("The ARF-G cracks and shatters!", "You hear an uncomfortable metallic crunch.")
	disable_field()

/obj/machinery/atmospheric_field_generator/proc/generate_field() as null
	if(!ispowered || hatch_open || !wires_intact || isactive) //if it's not powered, the hatch is open, the wires are busted, or it's already on, don't do anything
		return
	else
		set_isactive(TRUE)
		set_icon_state("arfg_on")
		new field_type (src.loc)
		src.visible_message(span_warning("The ARF-G crackles to life!"),span_warning("You hear an ARF-G coming online!"))
		set_use_power(USE_POWER_ACTIVE)
	return

/obj/machinery/atmospheric_field_generator/proc/disable_field() as null
	if(isactive)
		if(alwaysactive == TRUE && operable()) //If we're not damaged, don't turn off if we're always on.
			return
		else
			set_icon_state("arfg_off")
			for(var/obj/structure/atmospheric_retention_field/F in contents_of(loc))
				spent(F)
			src.visible_message("The ARF-G shuts down with a low hum.","You hear an ARF-G powering down.")
			set_use_power(USE_POWER_IDLE)
			set_isactive(FALSE)
	return

/// Extra field generators mapped onto one tile are discarded (keeps_if()).
/obj/machinery/atmospheric_field_generator/proc/no_duplicate_generator() as num
	for(var/obj/machinery/atmospheric_field_generator/F in contents_of(loc))
		if(F != src)
			log_mapping("Duplicate ARFGS at [x],[y],[z]")
			return FALSE
	return TRUE


/obj/structure/atmospheric_retention_field
	resistance_flags = BOMB_PROOF
	name = "atmospheric retention field"
	desc = "A shimmering forcefield that keeps the good air inside and the bad air outside. This field has been modulated so that it doesn't impede movement or projectiles.<br><br>Note: prolonged immersion in active atmospheric retention fields may have negative long-term health consequences."
	icon = 'icons/obj/atm_fieldgen.dmi'
	icon_state = "arfg_field"
	anchored = TRUE
	density = FALSE
	opacity = 0
	plane = MOB_PLANE
	layer = ABOVE_MOB_LAYER
	can_atmos_pass = ATMOS_PASS_NO
	var/basestate = "arfg_field" as text

	rad_insulation = RAD_LIGHT_INSULATION

/obj/structure/atmospheric_retention_field/draw(datum/look/look)
	..()
	var/list/dirs /*: list(num) */ = list()
	for(var/obj/structure/atmospheric_retention_field/F in exterior_orange(src,1))
		dirs += exterior_get_dir(src, F)

	var/list/connections /*: list(num|text) */ = dirs_to_corner_states(dirs)

	look.state("")
	for(var/i = 1 to 4)
		var/image/I = image(icon, "[basestate][connections[i]]", dir = 1<<(i-1))
		look.overlay(I)


DESTROY_EFFECTS(/obj/structure/atmospheric_retention_field, new /datum/destroy_effects_data(neighbor_type = /obj/structure/atmospheric_retention_field))

CAPABILITIES(/obj/structure/atmospheric_retention_field)
	setup(PROC_REF(refresh_initial_atmos))
	configure(light_glow(range = 3, power = 1, color = "#FFFFFF"))
	smoothing()
	op("hand", hand(), ungated(), label("Use"), then(PROC_REF(interaction_hand)))

/// Old attack_hand.
/obj/structure/atmospheric_retention_field/proc/interaction_hand(datum/act/op/A) as num
	if(density)
		visible_message("You touch the retention field, and it crackles faintly. Tingly!")
	else
		visible_message("You try to touch the retention field, but pass through it like it isn't even there.")
	return TRUE

/obj/structure/atmospheric_retention_field/impassable
	desc = "A shimmering forcefield that keeps the good air inside and the bad air outside. It seems fairly solid, almost like it's made out of some kind of hardened light.<br><br>Note: prolonged immersion in active atmospheric retention fields may have negative long-term health consequences."
	icon = 'icons/obj/atm_fieldgen.dmi'
	icon_state = "arfg_field"
	density = TRUE

/obj/machinery/atmospheric_field_generator/perma/underdoors
	field_type = /obj/structure/atmospheric_retention_field/underdoors

/obj/structure/atmospheric_retention_field/underdoors
	plane = OBJ_PLANE
	layer = UNDER_JUNK_LAYER


/obj/structure/atmospheric_retention_field/proc/refresh_initial_atmos() as null
	update_nearby_tiles()

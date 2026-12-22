/obj/machinery/computer/looking_glass
	name = "looking glass control"
	desc = "Controls the looking glass displays in this room. Provided courtesy of NT's Advanced Spatial Imaging Division."

	icon_keyboard = "tech_key"
	icon_screen = "holocontrol"

	var/list/supported_programs //: list(text = /image|null)
	var/list/secret_programs //: list(text = /image)

	use_power = USE_POWER_IDLE

	var/current_program = "Off" as text
	var/tmp/area/looking_glass/my_area
	/// Two-tier gravity toggle throttle: ignore inside the short window, warn inside the long one.
	COOLDOWN_DECLARE(gravity_short_cooldown)
	COOLDOWN_DECLARE(gravity_long_cooldown)
	COOLDOWN_DECLARE(ready)
	var/immersion = FALSE as num

	var/lg_id = "change_me" as text

/obj/machinery/computer/looking_glass/proc/link_viewing_area() as null
	for(var/area/looking_glass/lga in world)
		if(lga.lg_id == lg_id)
			set_my_area(lga)
			break
	if(!istype(my_area(), /area/looking_glass))
		log_mapping("Looking glass console [x],[y],[x] not in a looking glass area.")

/// The programs every looking glass shows (per_type()): name -> skybox image.
/obj/machinery/computer/looking_glass/proc/build_supported_programs() as /list /*returns: list(text = /image|null)*/
	. = list()
	.["Off"] = null
	.["Diagnostics"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "diagnostic")
	.["Space 1"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "space1")
	.["Space 2"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "space2")
	.["Space 3"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "space3")
	.["Space 4"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "space4")
	.["Space 5"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "space5")
	.["Space 6"] = image(icon = 'icons/skybox/skybox.dmi', icon_state = "space6")

/// The programs an emagged looking glass adds (per_type()).
/obj/machinery/computer/looking_glass/proc/build_secret_programs() as /list /*returns: list(text = /image)*/
	. = list()
	.["Maw"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "maw")
	.["Flesh"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "flesh")
	.["Synth Int"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "synthinsides")
	.["Synth Int 2"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "synthinsides_active")
	.["Two Teshari"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "doubletesh")
	.["Teshari 1"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "sca")
	.["Teshari 2"] = image(icon = 'icons/skybox/skybox_vr.dmi', icon_state = "eis")

CAPABILITIES(/obj/machinery/computer/looking_glass)
	setup(PROC_REF(link_viewing_area))
	per_type(nameof(supported_programs), PROC_REF(build_supported_programs))
	per_type(nameof(secret_programs), PROC_REF(build_secret_programs))
	configure(uses_power(active = 8000))
	interface("LookingGlass")
	ui_shape(currentProgram = schema_text(), immersion = bool(), supportedPrograms = list_of(schema_text()), gravity = bool())
	op("program", ui_act("program", arg("program", schema_text(4096))), then(PROC_REF(ui_act_program)))
	op("gravity", ui_act("gravity"), then(PROC_REF(ui_act_gravity)))
	op("immersion", ui_act("immersion"), then(PROC_REF(ui_act_immersion)))
	on_notice(/datum/notice/hit/explosion, then(PROC_REF(looking_glass_blast_unload)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)

/obj/machinery/computer/looking_glass/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["currentProgram"] = current_program
	data["immersion"] = immersion
	var/list/merged_1 = ui_data_obj_machinery_computer_looking_glass(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/computer/looking_glass's window data.
/obj/machinery/computer/looking_glass/proc/ui_data_obj_machinery_computer_looking_glass(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(text)|num)*/
	var/list/data = list()

	var/list/program_list /*: list(text) */ = list()
	for(var/P in supported_programs)
		program_list.Add(P)

	if(emagged())
		for(var/P in secret_programs)
			program_list.Add(P)

	data["supportedPrograms"] = program_list
	if(my_area()?.get_gravity())
		data["gravity"] = 1
	else
		data["gravity"] = 0

	return data

/obj/machinery/computer/looking_glass/proc/ui_act_program(datum/act/op/A, program as text) as num
	if(COOLDOWN_FINISHED(src, ready))
		var/prog = program
		if(prog == "Off")
			set_current_program("Off")
			unload_program()
		else if((prog in supported_programs) || (emagged() && (prog in secret_programs)))
			set_current_program(prog)
			load_program(prog)
	else
		visible_message(span_warning("ERROR. Recalibrating displays."))
	return TRUE

/obj/machinery/computer/looking_glass/proc/ui_act_gravity(datum/act/op/A) as num
	toggle_gravity(my_area())
	return TRUE

/obj/machinery/computer/looking_glass/proc/ui_act_immersion(datum/act/op/A) as num
	set_immersion(!immersion)
	my_area()?.toggle_optional(immersion)
	return TRUE

/obj/machinery/computer/looking_glass/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	play_sfx(src, SFX_EFFECTS_SPARKS4)
	set_emagged(1)
	to_chat(user, span_notice("You unlock several programs that were hidden somewhere in memory."))
	log_game("[key_name(user)] emagged the [name]")
	return OP_OK

/obj/machinery/computer/looking_glass/proc/load_program(prog_name as text) as null
	COOLDOWN_START(src, ready, 10 SECONDS)

	if(prog_name in supported_programs)
		my_area()?.begin_program(supported_programs[prog_name])
	else if(prog_name in secret_programs)
		my_area()?.begin_program(secret_programs[prog_name])

/obj/machinery/computer/looking_glass/proc/unload_program() as null
	COOLDOWN_START(src, ready, 10 SECONDS)

	my_area()?.end_program()

/obj/machinery/computer/looking_glass/proc/toggle_gravity(area/A) as null
	if(COOLDOWN_TIMELEFT(src, gravity_long_cooldown))
		if(COOLDOWN_TIMELEFT(src, gravity_short_cooldown))
			return
		visible_message(span_warning("ERROR. Recalibrating gravity field."))
		return

	COOLDOWN_START(src, gravity_short_cooldown, 1 SECOND)
	COOLDOWN_START(src, gravity_long_cooldown, 3 SECONDS)

	if(A.get_gravity())
		A.gravitychange(0)
	else
		A.gravitychange(1)

//This could all be done better, but it works for now.
// the looking glass unloads its program.
/obj/machinery/computer/looking_glass/on_destroy(force as num)
	unload_program()
	..()


/// A blast unloads the running program.
/obj/machinery/computer/looking_glass/proc/looking_glass_blast_unload(datum/act/A) as null
	unload_program()

/obj/machinery/computer/looking_glass/power_change()
	. = ..()
	if (. && (power_lost()))
		unload_program()

/// Accessor for the my_area var.
/obj/machinery/computer/looking_glass/proc/my_area() as /area/looking_glass
	return my_area

/**********************Mineral stacking unit console**************************/

/obj/machinery/mineral/stacking_unit_console
	name = "stacking machine console"
	desc = "Shows what the stacking machine holds, sets how big a stack it releases, and releases a partial stack on demand."
	icon = 'icons/obj/machines/mining_machines.dmi'
	icon_state = "console"
	layer = ABOVE_WINDOW_LAYER
	density = TRUE
	anchored = TRUE
	var/tmp/obj/machinery/mineral/stacking_machine/machine

/obj/machinery/mineral/stacking_unit_console/proc/bind_stacking_machine() as null
	rel_set(src, nameof(machine), locate_in_list(exterior_range(5,src), /obj/machinery/mineral/stacking_machine))
	if (machine())
		rel_set(machine(), nameof(/obj/machinery/mineral/stacking_machine::console), src)
	else
		//Silently failing and causing mappers to scratch their heads while runtiming isn't ideal.
		stack_trace(span_danger("Warning: Stacking machine console at [src.x], [src.y], [src.z] could not find its machine!"))
		spent(src)
		return

/obj/machinery/mineral/stacking_unit_console/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	tgui_interact(user)
	return TRUE

CAPABILITIES(/obj/machinery/mineral/stacking_unit_console)
	setup(PROC_REF(bind_stacking_machine))
	interface("MiningStackingConsole")
	ui_shape(stacktypes = list_of(row(type = schema_text(), amt = num())), stackingAmt = num())
	op("change_stack", ui_act("change_stack", arg("amt", num(1, 50))), then(PROC_REF(ui_act_change_stack)))
	op("release_stack", ui_act("release_stack", arg("stack", schema_text(4096))), then(PROC_REF(ui_act_release_stack)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Use"), then(PROC_REF(interaction_use)))

/// /obj/machinery/mineral/stacking_unit_console's window data.
/obj/machinery/mineral/stacking_unit_console/ui_data(datum/act/eval/A)
	var/list/data = list()

	var/list/stacktypes /*: list(list(text = num|text)) */ = list()
	for(var/stacktype in machine().stack_storage)
		if(LAZYACCESS(machine().stack_storage, stacktype) > 0)
			stacktypes.Add(list(list(
				"type" = stacktype,
				"amt" = LAZYACCESS(machine().stack_storage, stacktype),
			)))
	data["stacktypes"] = stacktypes
	data["stackingAmt"] = machine().stack_amt
	return data

/obj/machinery/mineral/stacking_unit_console/proc/ui_act_change_stack(datum/act/op/A, amt as num) as num
	var/mob/user = A.actor
	machine().stack_amt = amt
	machine().wake_mining()
	. = TRUE
	add_fingerprint(user)

/obj/machinery/mineral/stacking_unit_console/proc/ui_act_release_stack(datum/act/op/A, stack_arg as text) as num
	var/mob/user = A.actor
	var/stack = stack_arg
	if(LAZYACCESS(machine().stack_storage, stack) > 0)
		var/stacktype = LAZYACCESS(machine().stack_paths, stack)
		new stacktype(get_turf(machine().output_marker()), LAZYACCESS(machine().stack_storage, stack))
		var/obj/machinery/mineral/stacking_machine/stacker = machine()
		stacker.set_stack_storage_at(stack, 0)
	. = TRUE
	add_fingerprint(user)

/**********************Mineral stacking unit**************************/

/obj/machinery/mineral/stacking_machine
	name = "stacking machine"
	desc = "Collects loose sheets from its input side into full stacks and releases them out its output side."
	icon = 'icons/obj/machines/mining_machines.dmi'
	icon_state = "stacker"
	density = TRUE
	anchored = TRUE
	var/tmp/obj/machinery/mineral/stacking_unit_console/console
	var/tmp/obj/machinery/mineral/input
	var/tmp/obj/machinery/mineral/output
	var/list/stack_storage //: list(text = num)
	var/list/stack_paths //: list(text = path)
	var/stack_amt = 50; /* Amount to stack before releassing */ //: num|null

/obj/machinery/mineral/stacking_machine/proc/prepare_stacking_materials_and_markers() as null
	// stack_paths holds type paths (material id -> stack type), not instances.
	for(var/stack_path in (subtypesof(/obj/item/stack/material) - typesof(/obj/item/stack/material/cyborg)))
		var/obj/item/stack/material/S /*: path /obj/item/stack/material */ = stack_path
		var/s_matname = initial(S.default_type)
		set_stack_storage_at(s_matname, 0)
		LAZYSET(stack_paths, s_matname, stack_path)

	for (var/dir in GLOB.cardinal)
		rel_set(src, nameof(input), locate(/obj/machinery/mineral/input, get_step(src, dir)))
		if(src.input_marker()) break
	for (var/dir in GLOB.cardinal)
		rel_set(src, nameof(output), locate(/obj/machinery/mineral/output, get_step(src, dir)))
		if(src.output_marker()) break
	watch_input(input_marker())

/// Phase 2: drops the turf watch on its input marker.
/obj/machinery/mineral/stacking_machine/lifecycle_dematerialize()
	. = ..()
	unwatch_input(input_marker())

/obj/machinery/mineral/stacking_machine/proc/toggle_speed(forced as num) as null
	if(forced)
		set_speed_process(forced)
	else
		set_speed_process(!speed_process) // switching gears
	// /obj/machinery's speed_process declaration runs the step on the fast lane in high gear; the
	// machine pipeline's step stage idles meanwhile and picks its work back up in low gear.

// Its periodic work: work_step() while it is started (code/library/machine/started_work.dm).
CAPABILITIES(/obj/machinery/mineral/stacking_machine)
	links(/obj/machinery/mineral/stacking_machine::console, /obj/machinery/mineral/stacking_unit_console::machine) // the machine and its console name each other (D3)
	setup(PROC_REF(prepare_stacking_materials_and_markers))
	started_work(step = PROC_REF(work_step))
	ref_one(nameof(input))
	ref_one(nameof(output))

/obj/machinery/mineral/stacking_machine/proc/work_step(datum/act/timer/A) as num
	var/did_work = FALSE
	if (src.output_marker() && src.input_marker())
		var/turf/T = get_turf(input_marker())
		for(var/obj/item/O in turf_contents_of_type(T, /obj/item))
			if(!O)
				continue
			did_work = TRUE
			if(istype(O,/obj/item/stack/material))
				var/obj/item/stack/material/S = O
				var/matname = S.material.name
				if(!isnull(LAZYACCESS(stack_storage, matname)))
					var/stack_amount = S.get_amount()
					if(consume(S))
						LAZYADDASSOC(stack_storage, matname, stack_amount)
				else
					O.forceMove(output_marker().loc)
			else
				O.forceMove(output_marker().loc)

	//Output amounts that are past stack_amt.
	for(var/sheet in stack_storage)
		if(LAZYACCESS(stack_storage, sheet) >= stack_amt)
			did_work = TRUE
			var/stacktype = LAZYACCESS(stack_paths, sheet)
			new stacktype (get_turf(output_marker()), stack_amt)
			set_stack_storage_at(sheet, stack_storage[sheet] - (stack_amt))
	if(!did_work)
		return PROCESS_KILL

/// Accessor for the input var.
/obj/machinery/mineral/stacking_machine/proc/input_marker() as /obj/machinery/mineral
	return input

/// Accessor for the output var.
/obj/machinery/mineral/stacking_machine/proc/output_marker() as /obj/machinery/mineral
	return output

/// Accessor for the console var.
/obj/machinery/mineral/stacking_machine/proc/linked_console() as /obj/machinery/mineral/stacking_unit_console
	return console

/// Accessor for the machine var.
/obj/machinery/mineral/stacking_unit_console/proc/machine() as /obj/machinery/mineral/stacking_machine
	return machine

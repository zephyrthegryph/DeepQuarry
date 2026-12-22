
/obj/item/broken_gun
	desc = "The remains of an unfortunate firearm."

	var/my_guntype = null /* the gun type this repairs into */ //: path|null

	// Materials needed for repair. Associative list, path - number of items
	var/list/material_needs //: list(text = num)

	var/do_rotation = TRUE as num

/// A wreck that never learned what gun it was (spawned without a type) cleans itself up.
CAPABILITIES(/obj/item/broken_gun)
	after_init(30 SECONDS, then(PROC_REF(validate_gun_type)))
	param(nameof(gun_path), pos = 1, apply = PROC_REF(break_from))
	op("inspect", ai(), wait(5 SECONDS), then(PROC_REF(inspect_done)))
	op("repair", item(/obj/item), label("Use"), when_proc(PROC_REF(repairs_with)), starts(PROC_REF(repair_started)), wait(PROC_REF(repair_time)), then(PROC_REF(repair_with)))

MSG_DEF_SELF(broken_gun/short, "You do not have enough %I% to continue repairs.")

TYPE_TABLE_DECLARE_AS(/obj/item/broken_gun, broken_gun_forced_type, , null) /*returns: path*/

/// The gun this is the broken form of (its constructor param, or the type's forced one).
/obj/item/broken_gun/var/gun_path //: path|null

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/item/broken_gun/proc/break_from(path) as null
	var/forced_type = TYPE_TABLE_GET(src, broken_gun_forced_type)
	if(forced_type)
		path = forced_type
	if(path)
		if(!setup_gun(path))
			spent(src)
			return
		setup_repair_needs()


/obj/item/broken_gun/proc/validate_gun_type(datum/act/A) as null
	if(!my_guntype)
		consume(src)

/obj/item/broken_gun/examine(mob/user)
	. = ..()
	if(exterior_dist(get_turf(user),get_turf(src)) <= 1)
		to_chat(user, span_notice("You begin inspecting \the [src]."))
		perform_op(user, src, "inspect", null, ORIGIN_SYSTEM, AUTH_PHYSICAL)

/obj/item/broken_gun/proc/inspect_done(datum/act/op/A) as null
	var/mob/user = A.actor
	to_chat(user, span_notice("\The [src] can possibly be restored with:"))
	for(var/obj/item/res as anything in material_needs)
		if(material_needs[res] > 0)
			var/res_name = ""
			if(ispath(res,/obj/item/stack/material))
				var/obj/item/stack/material/mat_stack /*: path /obj/item/stack/material */ = res
				var/datum/material/mat = get_material_by_name("[initial(mat_stack.default_type)]")
				if(material_needs[res]>1)
					res_name = "[mat.use_name] [mat.sheet_plural_name]"
				else
					res_name = "[mat.use_name] [mat.sheet_singular_name]"
			else
				res_name = initial(res.name)
			to_chat(user, span_notice("- x [material_needs[res]] [res_name]"))

/obj/item/broken_gun/proc/setup_gun(path) as num // path: the gun's type path
	if(ispath(path))
		var/obj/item/gun/proto /*: path /obj/item/gun */ = path
		name = "[pick("busted", "broken", "shattered", "scrapped")] [initial(proto.name)]"
		set_icon(initial(proto.icon))
		set_icon_state(initial(proto.icon_state))

		my_guntype = path

		set_w_class(initial(proto.w_class))

		if(do_rotation)
			adjust_rotation(rand() * pick(-1,1) * rand(0, 45))

		return TRUE

	return FALSE

/obj/item/broken_gun/proc/setup_repair_needs() as null
	if(!LAZYLEN(material_needs))
		material_needs = list()

	if(prob(40))
		var/chosen_mat = pick(/obj/item/stack/material/plastic, /obj/item/stack/material/plasteel, /obj/item/stack/material/glass)
		material_needs[chosen_mat] = rand(1, 3)

	if(prob(30))
		var/component_needed = pick(/obj/item/stock_parts/gear,/obj/item/stock_parts/spring,/obj/item/stock_parts/manipulator)
		material_needs[component_needed] = rand(1,3)

	if(ispath(my_guntype, /obj/item/gun/energy) && prob(25))
		var/component_needed = pick(/obj/item/stack/cable_coil, /obj/item/stock_parts/scanning_module,/obj/item/stock_parts/capacitor)
		material_needs[component_needed] = rand(1,3)

	if(ispath(my_guntype, /obj/item/gun/launcher) && prob(50))
		var/component_needed = pick(/obj/item/tape_roll, /obj/item/stack/rods, /obj/item/handcuffs/cable)
		material_needs[component_needed] = 1

	if(ispath(my_guntype, /obj/item/gun/magnetic) && prob(70))
		var/component_needed = pick(/obj/item/smes_coil, /obj/item/assembly/prox_sensor, /obj/item/module/power_control)
		material_needs[component_needed] = 1

	material_needs[/obj/item/stack/material/steel] = rand(1,5)

/// The held item is one the wreck still needs.
/obj/item/broken_gun/proc/repairs_with(datum/act/op/A) as num
	var/obj/item/I = A.held
	var/list/needs = read_once(material_needs)
	for(var/path in needs)
		if(ispath(path) && istype(I, path) && needs[path] > 0)
			return TRUE
	return FALSE

/// A needed stack holds enough for the repair, else the op ends with the refusal before it waits.
/obj/item/broken_gun/proc/repair_started(datum/act/op/A) /*returns: path*/
	var/obj/item/I = A.held
	for(var/path in material_needs)
		if(!ispath(path) || !istype(I, path) || material_needs[path] <= 0)
			continue
		if(!istype(I, /obj/item/stack))
			return
		var/obj/item/stack/S = I
		if(S.can_use(material_needs[path]))
			return
	return MSG(broken_gun/short)

/obj/item/broken_gun/proc/repair_time(datum/act/op/A) as num
	return rand() * 10 SECONDS + 5 SECONDS

/obj/item/broken_gun/proc/repair_with(datum/act/op/A) as null
	var/obj/item/I = A.held
	var/mob/user = A.actor
	for(var/path in material_needs)
		if(!ispath(path) || !istype(I, path))
			continue
		if(material_needs[path] <= 0)
			continue
		if(istype(I, /obj/item/stack))
			var/obj/item/stack/S = I
			if(S.can_use(material_needs[path]))
				S.use(material_needs[path])
				material_needs[path] = 0
				to_chat(user, span_notice("You repair some damage on \the [src] with \the [S]."))
		else
			material_needs[path] = max(0, material_needs[path] - 1)
			user.drop_from_inventory(I)
			to_chat(user, span_notice("You repair some damage on \the [src] with \the [I]."))
			consume(I, user)

	check_complete_repair(user)

	return

/obj/item/broken_gun/proc/check_complete_repair(mob/user) as null
	var/fully_repaired = TRUE
	for(var/resource in material_needs)
		if(material_needs[resource] > 0)
			fully_repaired = FALSE
			break

	if(fully_repaired)
		var/obj/item/gun/repaired = new my_guntype(get_turf(src))
		repaired.name = "[pick("salvaged", "repaired", "old")] [initial(repaired.name)]"
		to_chat(user, span_notice("You finish your repairs on \the [repaired]."))
		consume(src, user)

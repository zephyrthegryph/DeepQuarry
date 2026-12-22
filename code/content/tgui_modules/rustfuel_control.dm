/datum/tgui_module/rustfuel_control
	name = "Fuel Injector Control"

	var/fuel_tag = "" as text

CAPABILITIES(/datum/tgui_module/rustfuel_control)
	interface("RustFuelControl")
	ui_shape(fuels = list_of(row(name = schema_text(), active = bool(), fuel_type = schema_text(), fuel_amt = schema_text(), deployed = bool(), x = int(), y = int(), z = int(), ref = num())))
	op("toggle_active", ui_act("toggle_active", arg("fuel", schema_text(32))), then(PROC_REF(ui_act_toggle_active)))
	op("set_tag", ui_act("set_tag"), asks(/datum/prompt/text, fields = list("title" = "Gyrotron Control", "question" = "Enter a new ident tag.", "default" = nameof(fuel_tag), "timeout" = 0)), then(PROC_REF(ui_act_set_tag)))

/// The injectors the window lists: those on this console's tag.
/datum/tgui_module/rustfuel_control/proc/listed_fuels() as /list /*returns: list(/obj/machinery/fusion_fuel_injector)*/
	var/list/listed /*: list(/obj/machinery/fusion_fuel_injector) */ = list()
	for(var/obj/machinery/fusion_fuel_injector/FI in registry_all(REGISTRY_FUEL_INJECTORS, fuel_tag))
		if(FI.id_tag == fuel_tag)
			listed += FI
	return listed

/datum/tgui_module/rustfuel_control/proc/ui_act_toggle_active(datum/act/op/A, fuel as text) as num
	var/obj/machinery/fusion_fuel_injector/FI = ui_member(fuel, listed_fuels(), /obj/machinery/fusion_fuel_injector)
	if(!FI)
		return FALSE

	if(FI.injecting)
		FI.StopInjecting()
	else
		FI.BeginInjecting()

	return TRUE

/datum/tgui_module/rustfuel_control/proc/ui_act_set_tag(datum/act/op/A) as num
	if(!A.answer)
		return OP_OK
	var/new_ident = sanitize_text(A.answer.value)
	if(new_ident)
		set_fuel_tag(new_ident)
	SStgui.update_uis(src)
	return OP_OK

/datum/tgui_module/rustfuel_control/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))) */ = list()
	var/list/fuels /*: list(list(text = null|num|text)) */ = list()

	for(var/obj/machinery/fusion_fuel_injector/FI in registry_all(REGISTRY_FUEL_INJECTORS, fuel_tag))
		if(FI.id_tag == fuel_tag)
			fuels.Add(list(list(
				"name" = FI.name,
				"active" = FI.injecting,
				"fuel_type" = (FI.cur_assembly ? FI.cur_assembly.fuel_type : "NONE"),
				"fuel_amt" = (FI.cur_assembly ? "[FI.cur_assembly.percent_depleted * 100]%" : "NONE"),
				"deployed" = FI.anchored,
				"x" = FI.x,
				"y" = FI.y,
				"z" = FI.z,
				"ref" = handle_of(FI)
			)))

	data["fuels"] = fuels
	return data

/datum/tgui_module/rustfuel_control/ntos
	ntos = TRUE

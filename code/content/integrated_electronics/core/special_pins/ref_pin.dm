// These pins only contain IC refs (ic_ref()) or null.
/datum/integrated_io/ref
	name = "ref pin"

/datum/integrated_io/ref/ask_for_pin_data(mob/user, obj/item/I)
	var/obj/item/multitool/multitool = I?.get_multitool()
	if(multitool)
		write_data_to_pin(multitool.ref_wiring)
	else if(istype(I, /obj/item/integrated_electronics/debugger))
		var/obj/item/integrated_electronics/debugger/tool = I
		write_data_to_pin(tool.data_to_write)
	else
		write_data_to_pin(null)

/datum/integrated_io/ref/write_data_to_pin(new_data /*: num|text */)
	if(isnull(new_data) || ic_is_ref(new_data))
		set_data(new_data)
		holder().on_data_written()

/datum/integrated_io/ref/display_pin_type()
	return IC_FORMAT_REF

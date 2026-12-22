/obj/machinery/power/debug_items/
	icon = 'icons/obj/power.dmi'
	icon_state = "tracker"
	anchored = TRUE
	density = TRUE
	var/show_extended_information = 1 as num	// Set to 0 to disable extra information on examining (for example, when used on admin events)

/obj/machinery/power/debug_items/examine(mob/user)
	. = ..()
	if(show_extended_information)
		. += show_info(user)

/obj/machinery/power/debug_items/proc/show_info(mob/user) /*returns: text|list(text)*/
	var/list/extra_info /*: list(text) */ = list()
	if(!power_region)
		extra_info += span_filter_notice("This device is not connected to a power network")
		return

	extra_info += span_filter_notice("Connected to power region: [power_region]")
	extra_info += span_filter_notice("Available power: [num2text(power_avail(power_region), 20)] W")
	extra_info += span_filter_notice("Load: [num2text(power_view_load(power_region), 20)] W")
	extra_info += span_filter_notice("Has alert: [power_problem(power_region) ? "YES" : "NO"]")
	extra_info += span_filter_notice("Cables: [power_region > 0 ? length(vg_power_region_members(power_region)) : 0]")
	extra_info += span_filter_notice("Nodes: [length(power_grid_nodes(power_region))]")

	return extra_info

// An infinite power generator. Adds energy to connected cable.
/obj/machinery/power/debug_items/infinite_generator
	name = "fractal energy reactor"
	desc = "An experimental power generator capable of generating massive amounts of energy from subspace vacuum."
	var/power_generation_rate = 1000000 as num

CAPABILITIES(/obj/machinery/power/debug_items/infinite_generator)
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(generate)))

/// Every machine service interval it supplies its rate for the next power step.
/obj/machinery/power/debug_items/infinite_generator/proc/generate(datum/act/timer/A) as null
	add_avail(power_generation_rate)

/obj/machinery/power/debug_items/infinite_generator/show_info(mob/user)
	. = ..()
	. += span_filter_notice("Generator is providing [num2text(power_generation_rate, 20)] W")


// A cable powersink, without the explosion/network alarms normal powersink causes.
/obj/machinery/power/debug_items/infinite_cable_powersink
	name = "null point core"
	desc = "An experimental device that disperses energy, used for grid stress-testing purposes."
	var/power_usage_rate = 0 as num
	var/last_used = 0 as num

CAPABILITIES(/obj/machinery/power/debug_items/infinite_cable_powersink)
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(sink)))

/// Every machine service interval it draws its rate.
/obj/machinery/power/debug_items/infinite_cable_powersink/proc/sink(datum/act/timer/A) as null
	last_used = draw_power(power_usage_rate)

/obj/machinery/power/debug_items/infinite_cable_powersink/show_info(mob/user)
	. = ..()
	. += span_filter_notice("Power sink is demanding [num2text(power_usage_rate, 20)] W")
	. += span_filter_notice("[num2text(last_used, 20)] W was actually used last tick")


/obj/machinery/power/debug_items/infinite_apc_powersink
	name = "APC dummy load"
	desc = "A dummy load that connects to an APC, used for load testing purposes."
	use_power = USE_POWER_ACTIVE

CAPABILITIES(/obj/machinery/power/debug_items/infinite_apc_powersink)
	configure(uses_power(active = 0))

/obj/machinery/power/debug_items/infinite_apc_powersink/show_info(mob/user)
	. = ..()
	. += span_filter_notice("Dummy load is using [num2text(power_of(src).active, 20)] W")
	. += span_filter_notice("Powered: [powered() ? "YES" : "NO"]")


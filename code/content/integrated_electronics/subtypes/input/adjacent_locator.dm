/obj/item/integrated_circuit/input/adjacent_locator
	name = "adjacent locator"
	desc = "This is needed for certain devices that demand a reference for a target to act upon.  This type only locates something \
	that is standing a meter away from the machine."
	extended_desc = "The first pin requires a ref to a kind of object that you want the locator to acquire.  This means that it will \
	give refs to nearby objects that are similar.  If more than one valid object is found nearby, it will choose one of them at \
	random."
	inputs = list("desired type ref")
	outputs = list("located ref")
	complexity = 4
	activators = list("locate" = IC_PINTYPE_PULSE_IN,"found" = IC_PINTYPE_PULSE_OUT,
		"not found" = IC_PINTYPE_PULSE_OUT)
	spawn_flags = IC_SPAWN_DEFAULT|IC_SPAWN_RESEARCH
	power_draw_per_use = 30

/obj/item/integrated_circuit/input/adjacent_locator/do_work()
	var/datum/integrated_io/I = inputs[1]
	var/datum/integrated_io/O = outputs[1]
	O.set_data(null)

	if(!ic_is_ref(I.data))
		return
	var/atom/A = ic_ref_resolve(I.data)
	if(!A)
		return
	var/desired_type = A.type

	var/list/nearby_things /*: list(/atom) */ = exterior_range(1, get_turf(src))
	var/list/valid_things /*: list(/atom) */ = list()
	for(var/atom/thing in nearby_things)
		if(thing.type != desired_type)
			continue
		if(thing.is_incorporeal())
			continue
		valid_things.Add(thing)
	if(valid_things.len)
		O.set_data(ic_ref(pick(valid_things)))
		activate_pin(2)
	else
		activate_pin(3)
	O.push_data()

#define waypoint_sector(waypoint) get_overmap_sector(get_z(waypoint))

/datum/shuttle/autodock/overmap
	warmup_time = 10

	var/range = 1 as num	// Short-jump craft can reach sectors one overmap tile away.
	var/fuel_consumption = 0 as num //Amount of moles of gas consumed per trip; If zero, then shuttle is magic and does not need fuel
	var/list/obj/structure/fuel_port/fuel_ports //the fuel ports of the shuttle (but usually just one); pairs with each port's parent_shuttle
	var/tmp/obj/effect/overmap/visitable/ship/landable/myship	//my overmap ship object

	category = /datum/shuttle/autodock/overmap

/datum/shuttle/autodock/overmap/New(_name as text, obj/effect/shuttle_landmark/start_waypoint)
	..(_name, start_waypoint)
	refresh_fuel_ports_list()

/datum/shuttle/autodock/overmap/proc/refresh_fuel_ports_list() as null //loop through all
	rel_clear(src, nameof(fuel_ports))
	for(var/area/A in shuttle_area)
		for(var/obj/structure/fuel_port/fuel_port_in_area in contents_of(A))
			rel_set(fuel_port_in_area, nameof(fuel_port_in_area.parent_shuttle), src) // lists it in fuel_ports (the pair)

/datum/shuttle/autodock/overmap/fuel_check()
	if(!src.try_consume_fuel()) //insufficient fuel
		for(var/area/A in shuttle_area)
			for(var/mob/living/M in contents_of(A))
				M.show_message(span_warning("You hear the shuttle engines sputter... perhaps it doesn't have enough fuel?"), 1,
				span_warning("The shuttle shakes but fails to take off."), 2)
		return 0 //failure!
	return 1 //sucess, continue with launch

/datum/shuttle/autodock/overmap/proc/can_go() as num
	if(!next_location())
		return FALSE
	if(moving_status == SHUTTLE_INTRANSIT)
		return FALSE //already going somewhere, current_location may be an intransit location instead of in a sector
	var/our_sector = waypoint_sector(current_location())
	if(myship()?.landmark && next_location() == myship().landmark)
		return TRUE //We're not on the overmap yet (admin spawned probably), and we're trying to hook up with our openspace sector
	if(!our_sector || !waypoint_sector(next_location()))
		return FALSE
	return get_dist(our_sector, waypoint_sector(next_location())) <= range

/datum/shuttle/autodock/overmap/can_launch()
	return ..() && can_go()

/datum/shuttle/autodock/overmap/can_force()
	return ..() && can_go()

/datum/shuttle/autodock/overmap/get_travel_time()
	var/obj/effect/overmap/visitable/current_sector = waypoint_sector(current_location())
	var/obj/effect/overmap/visitable/destination_sector = waypoint_sector(next_location())
	if(!current_sector || !destination_sector)
		return move_time
	var/distance_mod = get_dist(current_sector, destination_sector)
	return move_time * (1 + distance_mod)

/datum/shuttle/autodock/overmap/proc/set_destination(obj/effect/shuttle_landmark/A) as null
	if(A != current_location())
		rel_set(src, nameof(next_location), A)

/datum/shuttle/autodock/overmap/proc/get_possible_destinations() as /list /*returns: list(text = /obj/effect/shuttle_landmark|/obj/effect/shuttle_landmark/ship)*/
	var/list/res /*: list(text = /obj/effect/shuttle_landmark|/obj/effect/shuttle_landmark/ship) */ = list()
	var/our_sector = waypoint_sector(current_location())
	if(!our_sector && myship()?.landmark)
		res["Perform Test Jump"] = myship().landmark
		return res //We're not on the overmap, maybe an admin spawned us on a non-sector map. We're broken until we connect to our space z-level.
	if(!our_sector)
		return res
	for (var/obj/effect/overmap/visitable/S in exterior_range(get_turf(our_sector), range))
		var/list/waypoints = S.get_waypoints(name)
		for(var/obj/effect/shuttle_landmark/LZ in waypoints)
			if(LZ.is_valid(src))
				res["[waypoints[LZ]] - [LZ.name]"] = LZ
	return res

/datum/shuttle/autodock/overmap/get_location_name()
	if(moving_status == SHUTTLE_INTRANSIT)
		return "In transit"
	return "[waypoint_sector(current_location())] - [current_location()]"

/datum/shuttle/autodock/overmap/get_destination_name()
	if(!next_location())
		return "None"
	return "[waypoint_sector(next_location())] - [next_location()]"

/datum/shuttle/autodock/overmap/proc/try_consume_fuel() as num //returns 1 if sucessful, returns 0 if error (like insufficient fuel)
	if(!fuel_consumption)
		return 1 //shuttles with zero fuel consumption are magic and can always launch
	if(!length(fuel_ports))
		return 0 //Nowhere to get fuel from
	var/list/obj/item/tank/fuel_tanks = list()
	for(var/obj/structure/FP in fuel_ports) //loop through fuel ports and assemble list of all fuel tanks
		var/obj/item/tank/FT = locate_within(FP, /obj/item/tank)
		if(FT)
			fuel_tanks += FT
	if(!fuel_tanks.len)
		return 0 //can't launch if you have no fuel TANKS in the ports
	var/total_flammable_gas_moles = 0
	for(var/obj/item/tank/FT in fuel_tanks)
		total_flammable_gas_moles += FT.air_contents.get_by_flag(XGM_GAS_FUEL)
	if(total_flammable_gas_moles < fuel_consumption) //not enough fuel
		return 0
	// We are going to succeed if we got to here, so start consuming that fuel
	var/fuel_to_consume = fuel_consumption
	for(var/obj/item/tank/FT in fuel_tanks) //loop through tanks, consume their fuel one by one
		var/fuel_available = FT.air_contents.get_by_flag(XGM_GAS_FUEL)
		if(!fuel_available) // Didn't even have fuel.
			continue
		if(fuel_available >= fuel_to_consume)
			FT.remove_air_by_flag(XGM_GAS_FUEL, fuel_to_consume)
			return 1 //ALL REQUIRED FUEL HAS BEEN CONSUMED, GO FOR LAUNCH!
		else //this tank doesn't have enough to launch shuttle by itself, so remove all its fuel, then continue loop
			fuel_to_consume -= fuel_available
			FT.remove_air_by_flag(XGM_GAS_FUEL, fuel_available)

/obj/structure/fuel_port
	name = "fuel port"
	desc = "The fuel input port of the shuttle. Holds one fuel tank. Use a crowbar to open and close it."
	icon = 'icons/turf/shuttle_parts.dmi'
	icon_state = "fuel_port"
	density = FALSE
	anchored = TRUE
	var/icon_closed = "fuel_port" as text
	var/icon_empty = "fuel_port_empty" as text
	var/icon_full = "fuel_port_full" as text
	var/opened = 0 as num
	var/datum/shuttle/autodock/overmap/parent_shuttle
	var/base_tank = /obj/item/tank/phoron //: path|null
	/// Whether a tank sits in the port, kept for the look.
	var/loaded = FALSE as num


/obj/structure/fuel_port/proc/fill_starting_tank() as null
	if(base_tank)
		new base_tank(src)
	set_loaded(contents_count(src) > 0)

/obj/structure/fuel_port/heavy
	base_tank = /obj/item/tank/phoron/pressurized

/obj/structure/fuel_port/empty
	base_tank = null	//oops, no gas!
	opened = 1	//shows open so you can diagnose 'oops, no gas' easily
	icon_state = "fuel_port_empty"	//set the default state just to be safe

/// Old attack_hand.
/obj/structure/fuel_port/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(contents_count(src) > 0)
		user.put_in_hands(contents[1])
		set_loaded(contents_count(src) > 0)
	return TRUE

/obj/structure/fuel_port/draw(datum/look/look)
	if(opened)
		if(loaded)
			look.state(icon_full)
		else
			look.state(icon_empty)
	else
		look.state(icon_closed)
	..()

/// Old attackby.
/obj/structure/fuel_port/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(contents_count(src) == 0)
		user.unEquip(W, src)
		W.forceMove(src)
		set_loaded(contents_count(src) > 0)
	return OP_PASS

/obj/structure/fuel_port/proc/crowbar_used(datum/act/op/A) as num
	var/mob/user = A.actor
	set_opened(!opened)
	to_chat(user, span_notice("You [opened ? "open up" : "tightly shut"] \the [src] door."))
	play_sfx(src, opened ? SFX_EFFECTS_LOCKER_OPEN : SFX_EFFECTS_LOCKER_CLOSE)
	return OP_OK

MSG_DEF_SELF(fuel_port/secured, "The door is secured tightly. You'll need a crowbar to open it.")
MSG_DEF_SELF(fuel_port/closed, "The fuel port door is still closed!")

/// my overmap ship object
/datum/shuttle/autodock/overmap/proc/myship() as /obj/effect/overmap/visitable/ship/landable
	return myship

/// A fuel port sits in its shuttle's fuel_ports; deleting it leaves the list.
CAPABILITIES(/obj/structure/fuel_port)
	setup(PROC_REF(fill_starting_tank))
	links(/obj/structure/fuel_port::parent_shuttle, /datum/shuttle/autodock/overmap::fuel_ports, b_many = TRUE)
	op("hand", hand(), ungated(), label("Use"), needs(req_is(nameof(opened), TRUE, because = MSG(fuel_port/secured))), then(PROC_REF(interaction_hand)))
	op("item", item(/obj/item/tank), label("Use"), needs(req_is(nameof(opened), TRUE, because = MSG(fuel_port/closed))), then(PROC_REF(interaction_item)))
	op("use_crowbar", tool(TOOL_CROWBAR), wait(0), then(PROC_REF(crowbar_used)))

CAPABILITIES(/datum/shuttle/autodock/overmap)
	ref_one(nameof(myship))

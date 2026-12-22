/datum/event2/meta/brand_intelligence
	name = "vending machine malware"
	departments = list(DEPARTMENT_ENGINEERING, DEPARTMENT_EVERYONE)
	chaos = 10
	chaotic_threshold = EVENT_CHAOS_THRESHOLD_LOW_IMPACT
	event_type = /datum/event2/event/brand_intelligence

/datum/event2/meta/brand_intelligence/get_weight()
	return 10 + (GLOB.metric.count_people_in_department(DEPARTMENT_ENGINEERING) * 20)



/datum/event2/event/brand_intelligence
	var/malware_spread_cooldown = 30 SECONDS as num

	var/list/vending_machines /* List of venders that can potentially be infected. */ //: list(/obj/machinery/vending)
	var/list/infected_vending_machines /* List of venders that have been infected. */ //: list(/obj/machinery/vending)
	var/tmp/obj/machinery/vending/vender_zero	// The first vending machine infected. If that one gets fixed, all other infected machines will be cured.
	COOLDOWN_DECLARE(malware_spread_cooldown_until)

/datum/event2/event/brand_intelligence/set_up()
	for(var/obj/machinery/vending/V in registry_levels(REGISTRY_VENDING, using_map.station_levels))
		if(!(V.z in using_map.station_levels))
			continue
		rel_add(src, nameof(vending_machines), V)

	if(!length(vending_machines))
		log_game("Brand intelligence event: Could not find any vending machines on station Z levels. Aborting.")
		abort()
		return

	rel_set(src, nameof(vender_zero), DEFAULTPICK(vending_machines, null))

/datum/event2/event/brand_intelligence/announce()
	if(prob(90))
		GLOB.command_announcement.Announce("An ongoing mass upload of malware for vendors has been detected onboard \the [location_name()], \
		which appears to transmit to nearby vendors. The original infected machine is believed to be \a [vender_zero()].", "Vendor Service Alert", ANNOUNCER_MSG_VENDORVIRUS)

/datum/event2/event/brand_intelligence/start()
	infect_vender(vender_zero())

/datum/event2/event/brand_intelligence/event_tick()
	if(!COOLDOWN_FINISHED(src, malware_spread_cooldown_until))
		return // Still on cooldown.
	COOLDOWN_START(src, malware_spread_cooldown_until, malware_spread_cooldown)

	if(length(vending_machines))
		var/next_victim = DEFAULTPICK(vending_machines, null)
		infect_vender(next_victim)

		// Every time Vender Zero infects, it says something.
		vender_zero().speak(pick("Try our aggressive new marketing strategies!", \
									"You should buy products to feed your lifestyle obsession!", \
									"Consume!", \
									"Your money can buy happiness!", \
									"Engage direct marketing!", \
									"Advertising is legalized lying! But don't let that put you off our great deals!", \
									"You don't want to buy anything? Yeah, well I didn't want to buy your mom either."))


/datum/event2/event/brand_intelligence/should_end()
	if(!length(vending_machines))
		return TRUE
	if(!can_propagate(vender_zero()))
		return TRUE
	return FALSE

/datum/event2/event/brand_intelligence/end()
	if(can_propagate(vender_zero())) // The crew failed and all the machines are infected!
		return
	// Otherwise Vender Zero was taken out in some form.
	if(vender_zero())
		vender_zero().visible_message(span_notice("\The [vender_zero()]'s network activity light flickers wildly \
		for a few seconds as a small screen reads: 'Rolling out firmware reset to networked machines'."))
	for(var/obj/machinery/vending/vender in infected_vending_machines)
		cure_vender(vender)

/datum/event2/event/brand_intelligence/proc/infect_vender(obj/machinery/vending/V) as null
	rel_remove(src, nameof(vending_machines), V)
	rel_add(src, nameof(infected_vending_machines), V)
	V.set_shut_up(FALSE)
	V.set_shoot_inventory(TRUE)

/datum/event2/event/brand_intelligence/proc/cure_vender(obj/machinery/vending/V) as null
	rel_remove(src, nameof(infected_vending_machines), V)
	V.set_shut_up(TRUE)
	V.set_shoot_inventory(FALSE)

/datum/event2/event/brand_intelligence/proc/can_propagate(obj/machinery/vending/V) as num
	return V && V.shut_up == FALSE

/// The first vending machine infected. If that one gets fixed, all other infected machines will be cured.
/datum/event2/event/brand_intelligence/proc/vender_zero() as /obj/machinery/vending
	return vender_zero

CAPABILITIES(/datum/event2/event/brand_intelligence)
	ref_many(nameof(vending_machines))
	ref_many(nameof(infected_vending_machines))
	ref_one(nameof(vender_zero))

/datum/event/brand_intelligence
	announceWhen	= 21
	endWhen			= 1000	//Ends when all vending machines are subverted anyway.

	/// Relation lists: the station vendors not yet infected, and those infected.
	var/list/obj/machinery/vending/vendingMachines
	var/list/obj/machinery/vending/infectedVendingMachines
	var/tmp/obj/machinery/vending/originMachine

	var/static/list/rampant_speeches = list("try our aggressive new marketing strategies!", //: list(text)
										"you should buy products to feed your lifestyle obession!", \
										"consume!", \
										"your money can buy happiness!", \
										"engage direct marketing!", \
										"advertising is legalized lying! But don't let that put you off our great deals!", \
										"you don't want to buy anything? Yeah, well I didn't want to buy your mom either.")

/datum/event/brand_intelligence/announce()
	GLOB.command_announcement.Announce("An ongoing mass upload of malware for vendors has been detected onboard  [station_name()], which appears to transmit \
	to other nearby vendors.  The original infected machine is believed to be \a [originMachine().name].", "Vendor Service Alert", ANNOUNCER_MSG_VENDORVIRUS)


/datum/event/brand_intelligence/start()
	for(var/obj/machinery/vending/V in registry_levels(REGISTRY_VENDING, using_map.station_levels))
		if(isNotStationLevel(V.z))	continue
		rel_add(src, nameof(vendingMachines), V)

	if(!length(vendingMachines))
		kill()
		return

	rel_set(src, nameof(originMachine), DEFAULTPICK(vendingMachines, null))
	rel_remove(src, nameof(vendingMachines), originMachine)
	originMachine().set_shut_up(FALSE)
	originMachine().set_shoot_inventory(1)


/datum/event/brand_intelligence/tick()
	if(!length(vendingMachines) || !originMachine() || originMachine().shut_up) //if every machine is infected, or if the original vending machine is missing or has it's voice switch flipped
		// Effects when 'source' machine is destroyed/silenced
		for(var/obj/machinery/vending/saved in infectedVendingMachines)
			saved.set_shoot_inventory(0)
		if(originMachine())
			originMachine().speak("I am... vanquished. My people will remem...ber...meeee.")
			originMachine().visible_message("[originMachine()] beeps and seems lifeless.")
		end()
		kill()
		return

	if(ISMULTIPLE(activeFor, 5))
		if(prob(15))
			var/obj/machinery/vending/infectedMachine = DEFAULTPICK(vendingMachines, null)
			if(infectedMachine)
				rel_remove(src, nameof(vendingMachines), infectedMachine)
				rel_add(src, nameof(infectedVendingMachines), infectedMachine)
				infectedMachine.set_shut_up(FALSE)
				infectedMachine.set_shoot_inventory(1)

			if(ISMULTIPLE(activeFor, 12))
				originMachine().balloon_alert_visible(pick(rampant_speeches))

/datum/event/brand_intelligence/end()
	for(var/obj/machinery/vending/infectedMachine in infectedVendingMachines)
		infectedMachine.set_shut_up(TRUE)
		infectedMachine.set_shoot_inventory(0)

/// The original infected vendor (a relation view: null once it is destroyed).
/datum/event/brand_intelligence/proc/originMachine() as /obj/machinery/vending
	return originMachine

CAPABILITIES(/datum/event/brand_intelligence)
	ref_many(nameof(vendingMachines))
	ref_many(nameof(infectedVendingMachines))
	ref_one(nameof(originMachine), /obj/machinery/vending)

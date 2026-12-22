/// converted unit test, maybe should be fully refactored
/// MIGHT REQUIRE BIGGER REWORK

#define RESULT_REACTION_FAILED 1
#define RESULT_REACTION_SUCCESS 0

/// Test that makes sure that reagent ids and names are unique
/datum/unit_test/reagent_shall_have_unique_name_and_id

/datum/unit_test/reagent_shall_have_unique_name_and_id/Run()
	var/collection_name = list()
	var/collection_id = list()
	var/regex/name_legal = regex(@"[_\t\r\n]")
	var/regex/id_legal = regex(@"[\s\t\r\n]")

	for(var/Rpath in subtypesof(/datum/reagent))
		var/datum/reagent/R = new Rpath()

		if(R.name == REAGENT_DEVELOPER_WARNING) // Ignore these types as they are meant to be overridden
			continue

		TEST_ASSERT(R.name != "", "[Rpath]: Reagents - reagent name blank.")
		TEST_ASSERT_NOTEQUAL(R.id, REAGENT_ID_DEVELOPER_WARNING, "[Rpath]: Reagents - reagent ID not set.")
		TEST_ASSERT_NOTEQUAL(R.description, REAGENT_DESC_DEVELOPER_WARNING, "[Rpath]: Reagents - reagent description unset.")

		TEST_ASSERT(!name_legal.Find(R.name), "[Rpath]: Reagents - reagent name contains illegal characters: [R.name].")
		TEST_ASSERT(!id_legal.Find(R.id), "[Rpath]: Reagents - reagent id contains illegal characters or spaces: [R.id].")

		TEST_ASSERT(R.id != "", "[Rpath]: Reagents - reagent ID blank.")
		TEST_ASSERT_EQUAL(R.id, lowertext(R.id), "[Rpath]: Reagents - Reagent ID must be all lowercase.")

		if(!(R.wiki_flag & WIKI_SPOILER)) // If wiki hidden then don't conflict test it against name, used for intentionally copied names like beer2's
			TEST_ASSERT(!collection_name[R.name], "[Rpath]: Reagents - reagent name \"[R.name]\" is not unique, used first in [collection_name[R.name]].")
			collection_name[R.name] = R.type

		TEST_ASSERT(!collection_id[R.id], "[Rpath]: Reagents - reagent ID \"[R.id]\" is not unique, used first in [collection_id[R.id]].")
		collection_id[R.id] = R.type

		TEST_ASSERT(R.supply_conversion_value, "[Rpath]: Reagents - reagent ID \"[R.id]\" does not have supply_conversion_value set.")
		TEST_ASSERT(R.industrial_use && R.industrial_use != "", "[Rpath]: Reagents - reagent ID \"[R.id]\" does not have industrial_use set.")
		TEST_ASSERT_NOTEQUAL(R.description, REAGENT_DESC_DEVELOPER_WARNING, "[Rpath]: Reagents - reagent description unset.")

		qdel(R)

/// Test that makes sure that chemical reactions use and produce valid reagents
/datum/unit_test/chemical_reactions_shall_use_and_produce_valid_reagents

/datum/unit_test/chemical_reactions_shall_use_and_produce_valid_reagents/Run()
	var/list/collection_id = list()

	for(var/datum/xform/CR as anything in chem_rules())
		if(!CR.name) // A rule that inherits no name is pinned by xform_outcome_pin, not named here
			continue

		TEST_ASSERT_NOTNULL(CR.name, "[CR.rule_type]: Reagents - chemical reaction had null name.")
		TEST_ASSERT(CR.name != "", "[CR.rule_type]: Reagents - chemical reaction had blank name.")
		TEST_ASSERT(CR.id, "[CR.rule_type]: Reagents - chemical reaction had invalid ID.")
		TEST_ASSERT_EQUAL(CR.id, lowertext(CR.id), "[CR.rule_type]: Reagents - chemical reaction ID must be all lowercase.")
		TEST_ASSERT(!(CR.id in collection_id), "[CR.rule_type]: Reagents - chemical reaction ID \"[CR.name]\" is not unique, used first in [collection_id[CR.id]].")


		if(!(CR.id in collection_id))
			collection_id[CR.id] = CR.type

		TEST_ASSERT(CR.result_amount >= 0, "[CR.rule_type]: Reagents - chemical reaction ID \"[CR.name]\" had less than 0 as as result_amount?")

		if(CR.reagent_takes && length(CR.reagent_takes))
			for(var/RR in CR.reagent_takes)
				TEST_ASSERT(SSchemistry.ready().chemical_reagents[RR], "[CR.rule_type]: Reagents - chemical reaction had invalid required reagent ID \"[RR]\".")
				TEST_ASSERT(LAZYACCESS(CR.reagent_takes, RR) > 0, "[CR.rule_type]: Reagents - chemical reaction had invalid required reagent amount or in invalid format \"[LAZYACCESS(CR.reagent_takes, RR)]\".")

		if(CR.reagent_catalysts && length(CR.reagent_catalysts))
			for(var/RR in CR.reagent_catalysts)
				TEST_ASSERT(SSchemistry.ready().chemical_reagents[RR], "[CR.rule_type]: Reagents - chemical reaction had invalid required reagent ID \"[RR]\".")
				TEST_ASSERT(LAZYACCESS(CR.reagent_catalysts, RR) > 0, "[CR.rule_type]: Reagents - chemical reaction had invalid catalysts amount or in invalid format \"[LAZYACCESS(CR.reagent_catalysts, RR)]\".")

		if(CR.reagent_blocked && length(CR.reagent_blocked))
			for(var/RR in CR.reagent_blocked)
				TEST_ASSERT(SSchemistry.ready().chemical_reagents[RR], "[CR.rule_type]: Reagents - chemical reaction had invalid required reagent ID \"[RR]\".")
				TEST_ASSERT(LAZYACCESS(CR.reagent_blocked, RR) > 0, "[CR.rule_type]: Reagents - chemical reaction had invalid inhibitors amount or in invalid format \"[LAZYACCESS(CR.reagent_blocked, RR)]\".")

		if(CR.result)
			TEST_ASSERT(SSchemistry.ready().chemical_reagents[CR.result], "[CR.rule_type]: Reagents - chemical reaction had invalid result reagent ID \"[CR.result]\".")

/// Test that makes sure that prefilled reagent containers have valid reagents
/datum/unit_test/prefilled_reagent_containers_shall_have_valid_reagents

/datum/unit_test/prefilled_reagent_containers_shall_have_valid_reagents/Run()
	var/obj/container = new /obj
	for(var/RC in subtypesof(/obj/item/reagent_containers/glass))
		var/obj/item/reagent_containers/glass/R = new RC(container)

		if(R.prefill && R.prefill.len)
			for(var/ID in R.prefill)
				TEST_ASSERT(SSchemistry.ready().chemical_reagents[ID], "[RC]: Reagents - reagent prefill had invalid reagent ID \"[ID]\".")

		qdel(R)

	var/list/cartridge_types = list(/obj/item/reagent_containers/chem_disp_cartridge) + subtypesof(/obj/item/reagent_containers/chem_disp_cartridge)
	for(var/row in GLOB.variants_chem_cartridges)
		cartridge_types += variant_ref(/obj/item/reagent_containers/chem_disp_cartridge, row)
	for(var/DC in cartridge_types)
		var/obj/item/reagent_containers/chem_disp_cartridge/D = variant_new(DC, container)

		if(D.spawn_reagent)
			TEST_ASSERT(SSchemistry.ready().chemical_reagents[D.spawn_reagent], "[DC]: Reagents - chemical dispenser cartridge had invalid reagent ID \"[D.spawn_reagent]\".")

		qdel(D)

	qdel(container)

/// Test that makes sure that chemical reactions do not conflict
/datum/unit_test/chemical_reactions_shall_not_conflict
	var/obj/fake_beaker = null
	var/obj/instant_beaker = null // For distilling only
	var/list/result_reactions

CAPABILITIES(/datum/unit_test/chemical_reactions_shall_not_conflict)
	owns_one(nameof(fake_beaker))
	owns_one(nameof(instant_beaker))

/datum/unit_test/chemical_reactions_shall_not_conflict/Run()
	var/failed = FALSE

	// need to test for instant reactions blocking distillation!
	rel_set(src, nameof(instant_beaker), new /obj/item/reagent_containers/glass/beaker/recipe_bath())
	instant_beaker.reagents.set_maximum_volume(5000)
	observe(instant_beaker.reagents, /datum/notice/reagents_holder_reacted, src, then(PROC_REF(get_signal_data)))

	//actual test
	for(var/datum/xform/CR as anything in chem_rules())

		if(!CR.name || CR.name == "" || !CR.id || CR.id == "")
			continue
		if(CR.result_amount <= 0) //Makes nothing anyway, or maybe an effect/explosion!
			continue
		if(!CR.result) // Cannot check for this
			continue

		if(ispath(CR.rule_type, /transformation/chem/instant/slime))
		// slime time
			if(!CR.subject_type)
				continue
			var/obj/item/slime_extract/E = new CR.subject_type()
			QDEL_SWAP(fake_beaker, E)
			fake_beaker.reagents.set_maximum_volume(5000)
		else if(CR.regime == REGIME_DISTILLING)
			// distilling
			var/obj/distilling_tester/D = new()
			QDEL_SWAP(fake_beaker, D)
		else
			// regular beaker
			QDEL_SWAP(fake_beaker, new /obj/item/reagent_containers/glass/beaker/recipe_bath())
			fake_beaker.reagents.set_maximum_volume(5000)

		// Perform test! If it fails once, it will perform a deeper check trying to use the inhibitors of anything in the beaker
		observe(fake_beaker.reagents, /datum/notice/reagents_holder_reacted, src, then(PROC_REF(get_signal_data)))

		// Check if we failed the test with inhibitors in use, if so we absolutely couldn't make it...
		// Uncomment the UNIT_TEST section in code\modules\reagents\reactions\_reactions.dm if you require more info
		if(perform_reaction(CR) == RESULT_REACTION_FAILED)
			TEST_NOTICE(src, "[CR.rule_type]: Reagents - !!!!chemical reaction did not produce \"[CR.result]\"!!!! CONTAINS: \"[fake_beaker.reagents.get_reagents()]\"")
			failed = TRUE
		unobserve(fake_beaker.reagents, /datum/notice/reagents_holder_reacted, src)

	// Cleanup
	unobserve(instant_beaker.reagents, /datum/notice/reagents_holder_reacted, src)
	own_clear(src, nameof(fake_beaker), OWN_DELETE)
	own_clear(src, nameof(instant_beaker), OWN_DELETE)

	if(failed)
		TEST_FAIL("One or more chemical transformations conflict with another reaction.")

/datum/unit_test/chemical_reactions_shall_not_conflict/proc/perform_reaction(datum/xform/CR, list/inhib = list()) as num
	var/scale = 10
	if(CR.result_amount < 1)
		scale = 1 / CR.result_amount // Create at least 1 unit

	// Weird loop here, but this is used to test both instant and distilling reactions
	// Instants will meet the while() condition on the first loop and go to the next stuff
	// but distilling will repeat over and over until the temperature test is finished!
	var/temp_test = 0
	do
		// clear for inhibitor searches
		fake_beaker.reagents.clear_reagents()
		LAZYCLEARLIST(result_reactions)

		if(inhib.len) // taken from argument and not reaction! Put in FIRST!
			for(var/RR in inhib)
				fake_beaker.reagents.add_reagent(RR, inhib[RR], safety = 1) // Does not need to scale
		if(CR.reagent_catalysts) // Required for reaction
			for(var/RR in CR.reagent_catalysts)
				fake_beaker.reagents.add_reagent(RR, LAZYACCESS(CR.reagent_catalysts, RR), safety = 1) // Does not need to scale
		var/obj/item/reagent_containers/glass/beaker/recipe_bath/bath = fake_beaker
		if(istype(bath)) // a recipe has a temperature band: the takes go in at a temperature it works at, as in the lab
			bath.set_bath_temperature(recipe_temperature(CR, bath.reagents))
		if(CR.reagent_takes)
			for(var/RR in CR.reagent_takes)
				fake_beaker.reagents.add_reagent(RR, LAZYACCESS(CR.reagent_takes, RR) * scale, safety = 1) // everything goes in before anything is let to react: the recipe is judged on the whole mixture, not on the first reagent a catalyst or a route finds alone

		if(CR.regime != REGIME_DISTILLING)
			fake_beaker.reagents.handle_reactions()
			break // Skip the next section if we're not distilling

		// Check distillation at 10 points along its temperature range!
		// This is so multiple reactions with the same requirements, but different temps, can be tested.
		temp_test += 0.1
		var/obj/distilling_tester/DD = fake_beaker
		var/list/still_window = CR.bands[1]
		DD.current_temp = LERP(still_window[1], still_window[2], temp_test) // the still is at this step's temperature before anything is poured out of it (it starts at 0 K), and the instant recipes are tried at it
		var/obj/item/reagent_containers/glass/beaker/recipe_bath/instant_bath = instant_beaker
		instant_bath.set_bath_temperature(DD.current_temp)
		check_instants()
		DD.test_distilling(CR,temp_test)
		check_instants()
		if(fake_beaker.reagents.has_reagent(CR.result))
			return RESULT_REACTION_SUCCESS // Distilling success

	while(temp_test > 1)

	// Check beaker to see if we reached our goal!
	if(fake_beaker.reagents.has_reagent(CR.result))
		return RESULT_REACTION_SUCCESS // INSTANT SUCCESS!

	if(inhib.len)
		// We've checked with inhibitors, so we're already in inhibitor checking phase.
		// So we've absolutely failed this time. There is no way to make this...
		return RESULT_REACTION_FAILED

	if(!length(result_reactions))
		// Nothing to check for inhibitors...
		for(var/datum/xform/test_react as anything in result_reactions)
		return RESULT_REACTION_FAILED

	// Otherwise we check the resulting reagents and use their inhibitor this time!
	for(var/datum/xform/test_react as anything in result_reactions)
		if(!test_react)
			continue
		if(!length(test_react.reagent_blocked))
			continue
		// Test one by one
		for(var/each in test_react.reagent_blocked)
			if(!perform_reaction(CR, list("[each]" = test_react.reagent_blocked["[each]"])))
				return RESULT_REACTION_SUCCESS // SUCCESS using an inhibitor!
		// Test all at once
		if(!perform_reaction(CR, test_react.reagent_blocked))
			return RESULT_REACTION_SUCCESS // SUCCESS using all inhibitors!

	// No inhibiting reagent worked...
	for(var/datum/xform/test_react as anything in result_reactions)
		TEST_NOTICE(src, "[CR.rule_type]: Reagents - Used inhibitor for: [test_react]")
	return RESULT_REACTION_FAILED

/// A beaker held at a set temperature (a recipe is built at the temperature its band asks for, not at whatever the room is).
/obj/item/reagent_containers/glass/beaker/recipe_bath
	var/bath_temperature = T20C as num

/obj/item/reagent_containers/glass/beaker/recipe_bath/get_temperature()
	return bath_temperature

/// The temperature to build `CR` at: room temperature when its ideal band holds it, else the nearest edge of the ideal band; a recipe that takes ice is built at
/// freezing (or the nearest band edge) so the ice stays ice; a temperature_in() window of the recipe's own bounds it further.
/datum/unit_test/chemical_reactions_shall_not_conflict/proc/recipe_temperature(datum/xform/CR, datum/reagents/holder)
	var/list/band
	if(CR.route_id)
		band = chem_route_of(CR)?.band_in(holder)
	else if(ispath(CR.rule_type, /transformation/chem))
		band = reaction_temperature_profile(CR.rule_type)
	var/temperature = T20C
	if(CR.reagent_takes?[REAGENT_ID_ICE])
		temperature = T0C
	if(band)
		temperature = clamp(temperature, band[2], band[3])
	for(var/list/window as anything in CR.bands)
		if(!isnull(window[1]))
			temperature = max(temperature, window[1])
		if(!isnull(window[2]))
			temperature = min(temperature, window[2])
	return temperature

/datum/unit_test/chemical_reactions_shall_not_conflict/proc/get_signal_data(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/reagents_holder_reacted/event = N
	LAZYADD(result_reactions, event.rules) // Append the reactions that happened, then use that to check their inhibitors

/datum/unit_test/chemical_reactions_shall_not_conflict/proc/check_instants() as null
	instant_beaker.reagents.clear_reagents()
	fake_beaker.reagents.trans_to_holder(instant_beaker.reagents, fake_beaker.reagents.total_volume)
	instant_beaker.reagents.trans_to_holder(fake_beaker.reagents, instant_beaker.reagents.total_volume)

/// Test that makes sure that chemical grinding has valid results
/datum/unit_test/chemical_grinding_must_produce_valid_results/Run()
	for(var/datum/xform/rule as anything in xform_rules_in(MEDIUM_CONTENTS, REGIME_GRINDING))
		var/grind = rule.takes[1][2]
		var/list/results = rule.grind_ids()

		TEST_ASSERT(results.len, "[grind]: Reagents - Grinding result had empty.")
		if(!results.len)
			continue

		for(var/reg_id in results)
			TEST_ASSERT(SSchemistry.ready().chemical_reagents[reg_id], "[grind]: Reagents - Grinding result had invalid reagent id \"[reg_id]\".")

#undef RESULT_REACTION_FAILED
#undef RESULT_REACTION_SUCCESS

/// Every treatment_tags entry names a valid TREAT_* mechanism with a positive numeric potency,
/// and sits on a real reagent type (a reopen of a nonexistent path would create an id-less phantom).
/datum/unit_test/reagent_treatment_tags_shall_be_valid

/datum/unit_test/reagent_treatment_tags_shall_be_valid/Run()
	var/checked = 0
	for(var/Rpath in subtypesof(/datum/reagent))
		var/datum/reagent/R = new Rpath()
		if(!length(R.treatment_tags))
			continue
		if(R.name == REAGENT_DEVELOPER_WARNING)
			var/datum/reagent/parent_reagent = new R.parent_type()
			if(parent_reagent.treatment_tags ~= R.treatment_tags)
				continue // an abstract base that only inherits its parent's tags: its subtypes are the reagents
		checked++
		TEST_ASSERT(R.id != REAGENT_ID_DEVELOPER_WARNING && R.name != REAGENT_DEVELOPER_WARNING, "[Rpath]: treatment_tags sit on a type that is not a real reagent (no id/name); check for a misspelled path.")
		for(var/tag in R.treatment_tags)
			TEST_ASSERT(GLOB.treatment_tag_names[tag], "[Rpath]: treatment_tags key \"[tag]\" is not a valid TREAT_* tag.")
			var/potency = R.treatment_tags[tag]
			TEST_ASSERT(isnum(potency) && potency > 0, "[Rpath]: treatment_tags entry [tag] must be a positive number, got [potency].")
	TEST_ASSERT(checked > 0, "no reagent declares treatment_tags; the check found nothing to validate")

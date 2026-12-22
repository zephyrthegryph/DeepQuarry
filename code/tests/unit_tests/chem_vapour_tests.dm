// Airborne chemistry runs on ordinary atmos mixtures.
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/datum/unit_test/chem_vapour_appears_when_unmapped_boils

/datum/unit_test/chem_vapour_appears_when_unmapped_boils/Run()
	var/turf/open/T = cg_floor()
	var/datum/gas_mixture/air = T.turf_air()
	var/units = vent_vapour_at(T, list(REAGENT_ID_ETHANOL = list(150, null, T0C + 100)), "test")
	TEST_ASSERT_EQUAL(units, 150, "discharge exceeds the former tile cap")
	var/key = airborne_species(REAGENT_ID_ETHANOL)
	TEST_ASSERT_EQUAL(air.get_moles(key), 150 * CHEM_GAS_MOLES_PER_UNIT, "all material entered atmos")
	TEST_ASSERT(!(key in gas_discoveries()), "automatic species are not player discoveries")
	var/datum/gas_mixture/sample = new
	sample.set_moles(key, 1)
	heat_set(sample, T20C)
	sample.react(null)
	var/mist = airborne_key(REAGENT_ID_ETHANOL, TRUE)
	TEST_ASSERT_EQUAL(sample.get_moles(mist), 1, "sealed condensate retains mass")
	TEST_ASSERT_EQUAL(sample.return_pressure(), 0, "droplets do not pressurize the tank")
	heat_set(sample, T0C + 100)
	sample.react(null)
	TEST_ASSERT_EQUAL(sample.get_moles(key), 1, "reheating recovers vapour")
	heat_set(sample, T20C)
	sample.react(null)
	sample.react(T)
	TEST_ASSERT_EQUAL(sample.get_moles(mist), 1 - CHEM_SETTLE_SHARE, "open air deposits a share")
	qdel(sample)

/datum/unit_test/chem_vapour_condenser_first

/datum/unit_test/chem_vapour_condenser_first/Run()
	var/turf/open/T = cg_floor()
	var/obj/machinery/chem_hot_plate/P = cg_plate(T, REAGENT_ID_ETHANOL, 30)
	var/obj/machinery/chem_condenser/C = allocate(/obj/machinery/chem_condenser, T)
	C.set_anchored(TRUE)
	C.set_powered(TRUE)
	var/obj/item/reagent_containers/glass/beaker/collector = allocate(/obj/item/reagent_containers/glass/beaker/large, T)
	move_into(C, nameof(C.held_container), collector)
	P.set_dial(T0C + 150)
	P.switch_element(null, TRUE)
	test_time(30 SECONDS)
	TEST_ASSERT(collector.reagents.get_reagent_amount(REAGENT_ID_ETHANOL) > 1, "the condenser collected the vapour")
	TEST_ASSERT_EQUAL(T.turf_air().get_moles(airborne_species(REAGENT_ID_ETHANOL)), 0, "none reached the atmosphere")


/datum/unit_test/chem_vapour_is_inhaled

/datum/unit_test/chem_vapour_is_inhaled/Run()
	var/turf/open/T = cg_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/datum/gas_mixture/breath = new
	var/key = airborne_species(REAGENT_ID_ETHANOL)
	TEST_ASSERT(!H.life_breathing_inhale_vapour(breath), "a clean parcel is safe")
	breath.set_moles(key, 1)
	TEST_ASSERT(H.life_breathing_inhale_vapour(breath), "contaminated parcel")
	var/units = H.bloodstr.get_reagent_amount(REAGENT_ID_ETHANOL)
	TEST_ASSERT(units > 0, "absorbed ethanol")
	TEST_ASSERT(abs(1 - breath.get_moles(key) - units * CHEM_GAS_MOLES_PER_UNIT) < 0.001, "dose was removed once")
	qdel(breath)

/datum/unit_test/chem_vapour_ignites

/datum/unit_test/chem_vapour_ignites/Run()
	var/turf/open/T = cg_floor()
	var/datum/gas_mixture/air = T.turf_air()
	vent_vapour_at(T, list(REAGENT_ID_SUGAR = list(10, null, T0C + 30), REAGENT_ID_ETHANOL = list(10, null, T0C + 30)), "test")
	TEST_ASSERT(!chem_vapour_ignite_at(T, T0C + 200), "a warm spot does not light it")
	var/kelvin = air.return_temperature()
	T.hotspot_expose(1000, 100)
	TEST_ASSERT_EQUAL(air.get_moles(airborne_species(REAGENT_ID_ETHANOL)), 0, "ethanol consumed")
	TEST_ASSERT_EQUAL(air.get_moles(airborne_species(REAGENT_ID_SUGAR)), 1, "sugar remains")
	TEST_ASSERT(air.return_temperature() > kelvin, "the fire warmed the air")

/datum/unit_test/chem_vapour_filter_and_overflow

/datum/unit_test/chem_vapour_filter_and_overflow/Run()
	var/turf/open/T = cg_floor()
	var/datum/reagents/collector = new /datum/reagents(4)
	var/list/charge = list(REAGENT_ID_ETHANOL = list(10, null, T0C + 100))
	TEST_ASSERT_EQUAL(collector.condense(charge), 4, "only four units fit")
	TEST_ASSERT_EQUAL(vent_vapour_at(T, charge, "overflow"), 6, "the balance reaches atmos")
	qdel(collector)
	var/key = airborne_species(REAGENT_ID_ETHANOL)
	var/mist = airborne_key(REAGENT_ID_ETHANOL, TRUE)
	var/datum/gas_mixture/sample = new
	sample.set_moles(key, 1)
	sample.set_moles(mist, 2)
	sample.set_moles(/datum/gas/oxygen, 4)
	heat_set(sample, T20C)
	var/datum/gas_sample/reading = gas_sample(sample)
	TEST_ASSERT_EQUAL(reading.partial_pressure(mist), 0, "no droplet pressure on analyzer")
	TEST_ASSERT(abs(reading.custom_contaminant_pressure() - reading.partial_pressure(key)) < 0.001, "only vapour contributes pressure")
	var/obj/item/clothing/mask/gas/M = allocate(/obj/item/clothing/mask/gas, T)
	var/datum/gas_mixture/rejected = M.filter_air(sample)
	TEST_ASSERT_EQUAL(sample.total_moles(), 4, "oxygen passes")
	TEST_ASSERT_EQUAL(rejected.total_moles(), 3, "filter returns the contaminants")
	TEST_ASSERT_EQUAL(rejected.get_moles(mist), 2, "droplets are preserved")
	qdel(sample)
	qdel(rejected)

#endif

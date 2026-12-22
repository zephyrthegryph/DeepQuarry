// default_parts() (code/library/machine/parts.dm): a machine refreshes its default parts as it initializes.

/obj/machinery/fixture_default_parts_probe
	name = "default parts probe"
	/// RefreshParts() calls, and whether the type's own init code saw them done.
	var/refreshes = 0
	var/refreshed_before_own_init = FALSE

CAPABILITIES(/obj/machinery/fixture_default_parts_probe)
	default_parts()
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/protean_reconstitutor)))

/obj/machinery/fixture_default_parts_probe/Initialize(mapload as num)
	. = ..()
	refreshed_before_own_init = refreshes > 0

/obj/machinery/fixture_default_parts_probe/RefreshParts()
	refreshes++

/// Without the entry nothing refreshes at init.
CAPABILITIES(/obj/machinery/fixture_default_parts_probe_plain)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/protean_reconstitutor)))

/obj/machinery/fixture_default_parts_probe_plain
	name = "plain parts probe"
	var/refreshes = 0

/obj/machinery/fixture_default_parts_probe_plain/RefreshParts()
	refreshes++

/datum/unit_test/default_parts

/datum/unit_test/default_parts/Run()
	var/turf/T = containment_floor()
	var/obj/machinery/fixture_default_parts_probe/P = allocate(/obj/machinery/fixture_default_parts_probe, T)
	TEST_ASSERT_EQUAL(P.refreshes, 1, "default_parts() refreshes the parts once as the machine initializes")
	TEST_ASSERT(P.refreshed_before_own_init, "before the type's own code after ..() (on_holder_init)")
	var/obj/machinery/fixture_default_parts_probe_plain/Q = allocate(/obj/machinery/fixture_default_parts_probe_plain, T)
	TEST_ASSERT_EQUAL(Q.refreshes, 0, "a machine without the entry does not")

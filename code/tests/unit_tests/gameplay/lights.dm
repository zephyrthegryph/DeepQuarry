// Lights: a powered fixture placed in a room lights the floor around it. The light has to reach the floor (its reach in the corner layer and the gameplay
// light level), not just show a lit sprite (perf/light-glow shipped fixtures that looked lit and cast nothing: their light source was never made).

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/// A tube fixture placed in the powered test room is on, has a light source, and brightens the floor next to it.
/datum/unit_test/dq_gameplay/light_fixture_lights_the_room

/datum/unit_test/dq_gameplay/light_fixture_lights_the_room/play()
	var/turf/under = tile(2, 2)
	var/turf/near = tile(2, 1)
	TEST_ASSERT(near.has_dynamic_lighting(), "the test room has dynamic lighting ([near] is not dynamic)")
	SSlighting.light_step(0, TRUE)
	var/before = near.get_lumcount()
	var/obj/machinery/light/L = allocate(/obj/machinery/light, under)
	pass_time(1)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(L.on, "the fixture is on in the powered room")
	TEST_ASSERT(L.light, "the lit fixture has a light source (light_on=[L.light_on], glow range [glow_of(L).range], power [glow_of(L).power])")
	var/after = near.get_lumcount()
	TEST_ASSERT(after > before, "the fixture's light reaches the floor next to it: light level [before] before, [after] after")
	var/list/drawn = client_flat_light_rgb(near)
	TEST_ASSERT(max(drawn[1], drawn[2], drawn[3]) > 0, "and the floor is drawn lit ([json_encode(drawn)])")

#endif

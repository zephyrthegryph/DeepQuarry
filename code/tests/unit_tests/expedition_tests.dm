// FluffStation expedition generator tests.
// Exercises allocation, materialization, paired transfers and mission publication.

// Directly exercises the verdigris cave-gen FFI the expedition carver depends on.
// Cheap (one small grid, no z-allocation) so it runs even under slow emulation.
// If verdigris isn't loaded/working, vg_generate_automata() returns null
// or a degenerate uniform grid.
/datum/unit_test/verdigris_cavegen_ffi

/datum/unit_test/verdigris_cavegen_ffi/Run()
	var/list/grid = vg_generate_automata(48, 48, 4, 45)
	TEST_ASSERT_NOTNULL(grid, "vg_generate_automata() returned null — cave-gen FFI not loaded/working")
	TEST_ASSERT_EQUAL(length(grid), 48 * 48, "automata grid has [length(grid)] cells, expected [48 * 48]")
	// A real carve yields a MIX of cell states; a uniform grid means the FFI
	// produced nothing meaningful. Cell values are numbers, so key the set by
	// their string form — list[number] would be positional indexing, not a set.
	var/list/distinct = list()
	for(var/cell in grid)
		distinct["[cell]"] = TRUE
	TEST_ASSERT(length(distinct) >= 2, "automata grid is uniform (states: [json_encode(distinct)]) — no cave structure carved")
	log_test("verdigris cave-gen FFI OK: [length(grid)] cells across [length(distinct)] distinct states")


/datum/unit_test/expedition_generates_site

/datum/unit_test/expedition_generates_site/Run()
	// Ambient station alarms can elect during this multi-tick integration test.
	set_global("air_election_runs", GLOB.air_election_runs)
	set_global("apc_contract_ms_max", GLOB.apc_contract_ms_max)
	TEST_ASSERT_NOTNULL(SSexpedition, "SSexpedition is null — subsystem failed to initialize")

	var/pre_maxz = world.maxz
	var/list/available = SSexpedition.free_z.Copy()
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/fuel(EXP_DIFF_HIGH)
	var/datum/expedition_site/site = SSexpedition.generate_site(mission, EXP_DIFF_HIGH)

	release_site_at_teardown(site, "expedition integration unit test")
	TEST_ASSERT_NOTNULL(site, "generate_site() returned null — z-alloc, verdigris carve, or content scatter failed")
	// A previous site can leave a contiguous reusable stack. Verify every
	// claimed deck against the original free pool or newly allocated range.
	for(var/level in site.deck_levels)
		TEST_ASSERT((level in available) || (level > pre_maxz && level <= world.maxz), "Station claimed a busy or missing level [level]")
		TEST_ASSERT(!(level in SSexpedition.free_z) && SSexpedition.site_on_level(level), "Claimed deck [level] was not reserved")
	TEST_ASSERT(!HasAbove(pre_maxz), "independent expedition z-level activated a vertical connection above the previous world boundary")
	TEST_ASSERT_EQUAL(length(site.deck_levels), 3, "High expedition needs three linked decks")
	var/datum/expedition_site/upper = SSexpedition.site_on_level(site.deck_levels[2])
	TEST_ASSERT(upper && upper.deck_number == 2 && !upper.landing_waypoint, "Incorrect second deck publication")
	TEST_ASSERT(site.contains_level(upper.z_level), "Second deck is outside mission scope")
	var/mob/living/simple_mob/humanoid/port_clerk/dealer = locate_in_list(site.port_pad("register"), /mob/living/simple_mob/humanoid/port_clerk)
	TEST_ASSERT(dealer && dealer.service == "fuel" && !dealer.offline, "Missing staffed fuel counter")
	TEST_ASSERT_EQUAL(length(dealer.cases), 4, "Incorrect number of physical sales displays")
	TEST_ASSERT(istype(dealer.find_stock("helmboard"), /obj/item/circuitboard/shuttle_console/explore) && dealer.find_stock("longhaul")?.type == /obj/item/weldingtool/largetank/longhaul, "Depot specialist equipment unavailable")
	var/mob/living/simple_mob/humanoid/port_clerk/cook = locate_in_list(upper.port_pad("register"), /mob/living/simple_mob/humanoid/port_clerk)
	TEST_ASSERT(cook && cook.find_stock("steak") && cook.find_stock("rolling_pin") && cook.quote("rolling_pin", 1, TRUE), "Galley is missing meals or kitchenware demand")
	for(var/leaf in list("inner", "outer"))
		var/obj/machinery/door/airlock/expedition_collar/door = locate_in_list(site.port_pad(leaf), /obj/machinery/door/airlock/expedition_collar)
		TEST_ASSERT(door && door.density, "Missing sealed [leaf] boarding collar")
	TEST_ASSERT(site.in_terminal(site.port_pad("lounge")) && !site.in_terminal(site.port_pad("inspection")), "Public lounge or private checkpoint classified incorrectly")
	TEST_ASSERT(site.station_defense.merchant == dealer, "No operating freight connection")
	var/obj/structure/port_display/fuel_case = dealer.cases[1]
	var/obj/item/tank/product = dealer.find_stock("propellant")
	TEST_ASSERT(istype(product, /obj/item/tank/phoron/pressurized) && product.loc == fuel_case, "Dealer has no physical fuel tank")
	TEST_ASSERT(site.station_defense?.squads_by_department?["docking-1"], "No terminal guard detail")
	var/mob/living/carbon/human/buyer = new(site.port_pad("customer"))
	TEST_ASSERT(site.in_terminal(buyer) && site.in_terminal(site.port_pad("ladder")) && !site.in_terminal(site.port_pad("objective")), "Incorrect public checkpoint boundary")
	var/datum/money_account/account = new
	account.set_account_number(9876102)
	account.set_owner_name("Fuel customer")
	account.set_money(100)
	registry_join(REGISTRY_MONEY_ACCOUNTS, account)
	var/obj/item/card/id/card = new(buyer)
	card.set_associated_account_number(account.account_number)
	test_wear_id(buyer, card)
	var/datum/act/op/sale = new
	sale.actor = buyer
	var/datum/act/eval/viewer = present_eval_context(dealer, buyer)
	var/list/snapshot = dealer.ui_data(viewer)
	viewer.release()
	TEST_ASSERT_EQUAL(length(snapshot["products"]), length(dealer.prices), "Exchange window omitted products")
	var/list/first_row = snapshot["products"][1]
	TEST_ASSERT(first_row["name"] && first_row["price"] == 85 && first_row["count"] == 2, "Displayed stock or price differs from counter")
	TEST_ASSERT(length(dealer.prices) >= 15 && dealer.stockroom(), "Incomplete merchant stock")
	TEST_ASSERT(dealer.purchase(sale, "propellant", 85, "") && product.loc == buyer && !(product in fuel_case.goods), "Sale failed to hand over displayed stock")
	TEST_ASSERT(account.money == 15 && dealer.till.money == 735, "Payment did not reach merchant")
	TEST_ASSERT(SSexpedition.freight_factor("propellant") > 1, "Purchase failed to affect regional demand")
	account.set_money(500)
	TEST_ASSERT(!dealer.purchase(sale, "propellant", 85, "") && account.money == 500, "Stale quote charged twice")
	buyer.drop_from_inventory(product, get_turf(buyer))
	var/obj/item/tool/wrench/tool = new(get_turf(buyer))
	buyer.put_in_hands(tool)
	var/offer = dealer.offer_for(tool, dealer.stock_counts())
	var/token = handle_text(handle_of(tool))
	TEST_ASSERT(offer > 0 && dealer.buyback(sale, token, offer), "Dealer refused an intact wanted tool")
	TEST_ASSERT(account.money == 500 + offer && tool.loc == dealer.stockroom() && dealer.till.money == 735 - offer, "Buyback did not transfer cash and goods")
	TEST_ASSERT(!dealer.buyback(sale, token, offer), "Stale sale paid twice")
	TEST_ASSERT(SSexpedition.freight_factor("wrench") < 1, "Buyback did not increase regional supply")
	TEST_ASSERT(dealer.purchase(sale, "propellant", dealer.quote("propellant", 1), ""), "Could not sell reserve tank")
	TEST_ASSERT(!dealer.find_stock("propellant"), "Sold-out tank still for sale")
	dealer.deliver()
	TEST_ASSERT(dealer.find_stock("propellant") && dealer.deliveries == 2, "Paid inbound delivery failed")
	var/datum/generated_station_knowledge_report/report = site.station_defense.notify_sensor_contact("docking-1", buyer, "test breach", 100)
	var/datum/generated_station_squad/watch = site.station_director.squads[site.station_defense.squads_by_department["docking-1"]]
	TEST_ASSERT(report && watch?.active_order_id, "Port detail did not respond to confirmed contact")
	var/datum/expedition_site/top = SSexpedition.site_on_level(site.deck_levels[3])
	var/mob/living/simple_mob/humanoid/port_clerk/technician = locate_in_list(top.port_pad("register"), /mob/living/simple_mob/humanoid/port_clerk)
	TEST_ASSERT(technician && technician.service == "power", "No power exchange on top deck")
	buyer.drop_from_inventory(buyer.get_active_hand(), get_turf(buyer))
	buyer.forceMove(top.port_pad("customer"))
	var/obj/item/cell/high/battery = new(get_turf(buyer))
	battery.use(100)
	buyer.put_in_hands(battery)
	var/before_charge = account.money
	var/battery_token = handle_text(handle_of(battery))
	TEST_ASSERT(technician.purchase(sale, "Charge held cell", 18, battery_token) && battery.charge == battery.maxcharge, "Failed to recharge held cell")
	TEST_ASSERT(!technician.purchase(sale, "Charge held cell", 18, battery_token) && account.money == before_charge - 18, "Charged twice for a full cell")
	var/obj/structure/port_display/cabinet = technician.stockroom()
	var/obj/item/exported = dealer.find_stock("wrench")
	var/balance = dealer.till.money + technician.till.money
	TEST_ASSERT(SSexpedition.source_freight(technician, "wrench", cabinet), "No redistribution of tool surplus")
	TEST_ASSERT(exported.loc == cabinet, "Freight did not reach buyer")
	TEST_ASSERT(exported in cabinet.goods, "Freight missing from buyer inventory")
	TEST_ASSERT(dealer.find_stock("wrench"), "Freight drained supplier")
	TEST_ASSERT_EQUAL(dealer.till.money + technician.till.money, balance, "Interstation sale changed total cash")
	var/flanks = 0
	for(var/datum/generated_station_defender_agent/member in site.station_defense.agents)
		if(member.squad_id == watch.id && member.flanker && member.last_seen)
			flanks++
	TEST_ASSERT_EQUAL(flanks, 1, "Guard pair did not split on intercept")
	var/list/candidates = list()
	var/list/moves = list()
	site.station_defense.prepare_search(candidates, moves)
	TEST_ASSERT(length(moves) >= 2, "No search candidates for guard pair")
	var/dispatched = expedition_apply_search(candidates, moves)
	if(world.params["rustydream-stations"] == "1")
		TEST_ASSERT_EQUAL(dispatched, length(candidates), "Worker declined tactical DM")
	COOLDOWN_RESET(site.station_defense, next_shift)
	var/list/rows = list()
	var/list/roster = list()
	site.station_defense.prepare_shift(rows, roster)
	expedition_apply_shifts(rows, roster)
	TEST_ASSERT(site.station_defense.shift, "No crew shift started")
	var/obj/item/spilled = cabinet.goods[1]
	var/turf/shelf = get_turf(cabinet)
	cabinet.atom_destruction(0)
	TEST_ASSERT(spilled.loc == shelf && !technician.stockroom(), "Broken stockroom retained merchandise")
	SSexpedition.record_trade("wrench", 1)
	SSexpedition.record_trade("propellant", -2)
	spent(sale)
	spent(buyer)
	spent(account)
	for(var/shaft in list("ladder", "freight"))
		var/list/pad = site.station_spec.workplace_anchors[shaft]
		var/turf/T = site.station_materialization.world_turf(pad[1], pad[2])
		var/obj/structure/ladder/expedition/lower = locate_in_list(T, /obj/structure/ladder/expedition)
		TEST_ASSERT(lower && lower.target_up && lower.target_up.z == upper.z_level && lower.target_up.target_down == lower, "Missing paired [shaft]")
		var/obj/structure/ladder/middle = lower.target_up
		TEST_ASSERT(middle.target_up && middle.target_up.z == site.deck_levels[3] && middle.target_up.target_down == middle, "Missing third deck [shaft]")
		TEST_ASSERT(GetAbove(T) == get_turf(middle) && GetAbove(middle) == get_turf(middle.target_up), "Misaligned physical [shaft] column")
		var/mob/living/carbon/human/rider = new(T)
		var/datum/act/op/A = new
		A.actor = rider
		A.args = list("target_ladder" = lower.target_up)
		var/obj/item/tool/wrench/load
		if(shaft == "freight")
			load = new(T)
			rider.start_pulling(load)
			TEST_ASSERT(rider.pulling_target() == load, "Could not start cargo pull")
		lower.climb_done(A)
		TEST_ASSERT(rider.z == upper.z_level, "Rider failed to ascend [shaft]")
		if(load)
			TEST_ASSERT(load.z == rider.z, "Hoist left the cargo behind")
			spent(load)
		A.args = list("target_ladder" = middle.target_up)
		middle.climb_done(A)
		TEST_ASSERT(rider.z == site.deck_levels[3], "Could not reach third deck")
		A.args = list("target_ladder" = middle)
		middle.target_up.climb_done(A)
		TEST_ASSERT(rider.z == upper.z_level, "Could not return to middle deck")
		A.args = list("target_ladder" = lower)
		middle.climb_done(A)
		TEST_ASSERT(rider.loc == T, "Rider failed to descend [shaft]")
		spent(A)
		spent(rider)

	// A walkable landing turf only exists if the carver actually opened floors.
	TEST_ASSERT_NOTNULL(site.landing(), "site has no landing turf — carve produced no walkable floor (verdigris likely not loaded)")
	TEST_ASSERT(!site.landing().density, "landing turf is dense — not actually walkable")
	TEST_ASSERT_EQUAL(site.landing().z, site.z_level, "landing turf z [site.landing().z] != site z [site.z_level]")
	TEST_ASSERT_NULL(site.overmap_sector(), "planet-bound site created a legacy space-sector marker")
	TEST_ASSERT(site.generation_seed > 0, "generated station did not retain a reproducible planner seed")
	TEST_ASSERT_NOTNULL(site.station_spec, "site did not retain its generated station specification")
	TEST_ASSERT_NOTNULL(site.station_materialization, "site did not retain its station materialization")
	TEST_ASSERT_EQUAL(site.landing(), get_turf(site.station_materialization.entry()), "landing does not use the generated docking entry")
	var/mining_spawners = 0
	for(var/turf/scan_turf in block(locate(1, 1, site.z_level), locate(world.maxx, world.maxy, site.z_level)))
		if(locate_within(scan_turf, /obj/structure/mob_spawner/scanner/mining_animals))
			mining_spawners++
	TEST_ASSERT_EQUAL(mining_spawners, 0, "generated station inherited legacy cave mining-fauna spawners")
	TEST_ASSERT_NOTNULL(site.landing_waypoint, "generated site has no physical shuttle landing waypoint")
	TEST_ASSERT(site.mission.has_viable_objectives(), "generated site mission has no viable spawned objective content")

	// The site must be registered for later lookup.
	TEST_ASSERT(SSexpedition.sites["[site.z_level]"] == site, "site was not registered in SSexpedition.sites")

	// Count carved floors as a sanity signal on the cave gen.
	var/floor_count = 0
	for(var/turf/floor_turf in block(locate(1, 1, site.z_level), locate(world.maxx, world.maxy, site.z_level)))
		if(expedition_is_walkable(floor_turf))
			floor_count++
	TEST_ASSERT(floor_count > 50, "only [floor_count] walkable floors on the generated site — cave gen produced almost no open space")
	log_test("Expedition site generated on z[site.z_level] with [floor_count] walkable floor turfs.")


/datum/unit_test/expedition_live_exchange

/datum/unit_test/expedition_live_exchange/Run()
	// Ambient station alarms can elect during this multi-tick integration test.
	set_global("air_election_runs", GLOB.air_election_runs)
	set_global("apc_contract_ms_max", GLOB.apc_contract_ms_max)
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/armory(EXP_DIFF_LOW)
	var/datum/expedition_site/descriptor = SSexpedition.create_site_descriptor(mission, EXP_DIFF_LOW)
	var/datum/flight_destination/destination = SSflight.destination_by_id(descriptor.flight_destination_id)
	TEST_ASSERT_NOTNULL(destination, "Missing flight destination")
	var/datum/flight_plan/plan = new(null, null, destination)
	var/loads = GLOB.place_turfs_load_count
	var/passes = 0
	test_driver_begin()
	SSexpedition.materialize_site(descriptor, plan)
	for(var/i in 1 to 6000)
		if(plan.generation_state >= FLIGHT_GENERATION_READY)
			break
		test_time(1)
		passes++
	test_driver_end()
	var/datum/expedition_site/site = destination.expedition()
	if(site?.z_level)
		release_site_at_teardown(site, "live port test")
	log_test("Scheduled expedition took [passes] kernel steps, finished at [plan.generation_stage].")
	TEST_ASSERT(plan.generation_state == FLIGHT_GENERATION_READY && passes > 1 && site?.landing_waypoint, "Scheduled station did not complete in slices")
	TEST_ASSERT(istype(get_turf(site.landing_waypoint), /turf/space), "Berth must sit outside the terminal")
	var/list/intents = site.station_materialization.tile_plan.tiles
	for(var/key in intents)
		var/datum/generated_station_tile_intent/intent = intents[key]
		if(intent.structure_kind == GENERATED_STATION_TILE_HULL)
			TEST_ASSERT(istype(site.station_materialization.world_turf(intent.local_x, intent.local_y), /turf/simulated/wall), "Berth destroyed hull at [key]")
	TEST_ASSERT(GLOB.place_turfs_load_count > loads, "Skipped batched turf placement")
	var/mob/living/simple_mob/humanoid/port_clerk/clerk = locate_in_list(site.port_pad("register"), /mob/living/simple_mob/humanoid/port_clerk)
	TEST_ASSERT(clerk && clerk.find_stock("taser") && clerk.find_stock("vest") && clerk.find_stock("ion"), "Frontier stock absent")
	spent(plan)

/datum/unit_test/expedition_clinic_exchange

/datum/unit_test/expedition_clinic_exchange/Run()
	// Ambient station alarms can elect during this multi-tick integration test.
	set_global("air_election_runs", GLOB.air_election_runs)
	set_global("apc_contract_ms_max", GLOB.apc_contract_ms_max)
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/clinic(EXP_DIFF_LOW)
	var/datum/expedition_site/site = SSexpedition.generate_site(mission, EXP_DIFF_LOW)
	release_site_at_teardown(site, "clinic exchange test")
	TEST_ASSERT_NOTNULL(site, "Clinic generation failed")
	var/mob/living/simple_mob/humanoid/port_clerk/medic = locate_in_list(site.port_pad("register"), /mob/living/simple_mob/humanoid/port_clerk)
	TEST_ASSERT(medic && medic.find_stock("defib") && medic.find_stock("rescue"), "Missing clinic stock")
	var/mob/living/carbon/human/patient = new(site.port_pad("customer"))
	var/datum/money_account/account = new
	account.set_account_number(9876103)
	account.set_owner_name("Clinic patient")
	account.set_money(100)
	registry_join(REGISTRY_MONEY_ACCOUNTS, account)
	var/obj/item/card/id/card = new(patient)
	card.set_associated_account_number(account.account_number)
	test_wear_id(patient, card)
	var/datum/act/op/order = new
	order.actor = patient
	TEST_ASSERT(!medic.purchase(order, "Treat cuts and burns", 35, handle_text(handle_of(patient))) && account.money == 100, "Clinic charged healthy patient")
	patient.injure(INJURY_BLUNT, 30, BP_TORSO, flags = INJURE_SILENT | INJURE_IGNORE_RESISTANCE)
	var/before = patient.injury_load(INJURY_CATEGORY_PHYSICAL)
	TEST_ASSERT(medic.purchase(order, "Treat cuts and burns", 35, handle_text(handle_of(patient))) && account.money == 65 && patient.injury_load(INJURY_CATEGORY_PHYSICAL) < before, "Clinic did not treat injury and charge exactly once")
	TEST_ASSERT(medic.find_stock("peridaxon") && medic.find_stock("rezadone"), "Missing specialized medicine")
	account.set_money(800)
	var/mob/living/carbon/human/casualty = new(site.port_pad("customer"))
	casualty.death()
	patient.start_pulling(casualty)
	TEST_ASSERT(!medic.purchase(order, "Resuscitate", 420, handle_text(handle_of(patient))) && account.money == 800, "Stale clinic order charged for another patient")
	TEST_ASSERT(medic.purchase(order, "Resuscitate", 420, handle_text(handle_of(casualty))) && casualty.stat != DEAD && account.money == 380, "Resuscitation failed")
	spent(casualty)
	spent(order)
	spent(patient)
	spent(account)

/datum/unit_test/debug_station_initializes_complete_runtime
	// A one-deck build (about 60 s) and its wipe, which the harness waits for (restore_atmos()): 2-4 min in the test world.
	timeout = 480

/datum/unit_test/debug_station_initializes_complete_runtime/Run()
	var/list/diagnostics = list()
	var/datum/generated_station_prng/seed_stream = new(20260721)
	var/seed = ((seed_stream.next() + world.time + REALTIMEOFDAY) % 15999999) + 1
	var/datum/expedition_site/site = SSexpedition.generate_debug_station(seed, diagnostics)
	release_site_at_teardown(site, "debug station unit test")
	qdel(seed_stream)
	TEST_ASSERT_NOTNULL(site, "Pseudo-random debug station seed [seed] failed: [jointext(diagnostics, "; ")]")
	TEST_ASSERT_NOTNULL(site.station_spec, "Debug station discarded its authoritative specification")
	TEST_ASSERT_EQUAL(site.station_spec.grid_width, 160, "Debug station did not use the doubled interactive generation footprint")
	TEST_ASSERT_EQUAL(site.station_spec.grid_height, 160, "Debug station did not use the doubled interactive generation footprint")
	var/list/modules_by_node = list()
	for(var/datum/generated_station_module/module in site.station_materialization.modules)
		modules_by_node[module.department_node_id] = (modules_by_node[module.department_node_id] || 0) + 1
		var/datum/generated_station_layout_node/module_node
		for(var/datum/generated_station_layout_node/candidate_node in site.station_spec.layout_nodes)
			if(candidate_node.id == module.department_node_id)
				module_node = candidate_node
				break
		var/datum/generated_station_department_instance/module_department
		for(var/datum/generated_station_department_instance/candidate_department in site.station_spec.departments)
			if(candidate_department.layout_node_id == module_node?.id)
				module_department = candidate_department
				break
		var/department_id = module_department?.definition()?.id
		var/datum/generated_room_definition/module_definition
		if(module.definition_id == "[department_id]-micro-[module.role]")
			module_definition = generated_micro_room_definition_for(department_id, module.role)
		else if(module.definition_id == "[department_id]-compact-[module.role]")
			module_definition = generated_compact_room_definition_for(department_id, module.role)
		else
			module_definition = generated_room_definition_for(department_id, module.role)
		TEST_ASSERT(module.satisfies(module_definition), "Expanded debug module [module.id] violates its [module_definition?.id] room contract at [module.width()]x[module.height()]")
		qdel(module_definition)
	for(var/datum/generated_station_layout_node/node in site.station_spec.layout_nodes)
		TEST_ASSERT(modules_by_node[node.id] >= 4, "Expanded debug department [node.id] generated fewer than four content-sized rooms")
	TEST_ASSERT_NOTNULL(site.station_simulation, "Debug station did not initialize dependency simulation")
	TEST_ASSERT_NOTNULL(site.station_director, "Debug station did not initialize its director")
	TEST_ASSERT_NOTNULL(site.station_defense, "Debug station did not initialize defenders")
	TEST_ASSERT_EQUAL(length(site.station_controls), length(site.station_spec.departments), "Debug station did not create exactly one control for every department")
	TEST_ASSERT_NOTNULL(site.landing(), "Debug station has no teleport destination")
	var/datum/gas_mixture/landing_air = site.landing().return_air()
	TEST_ASSERT(landing_air?.return_pressure() > 80, "Debug station landing is not pressurized")
	var/mineral_exterior_count = 0
	for(var/turf/simulated/mineral/mineral_turf in block(locate(1, 1, site.z_level), locate(world.maxx, world.maxy, site.z_level)))
		mineral_exterior_count++
	TEST_ASSERT_EQUAL(mineral_exterior_count, 0, "Debug station z-level retained [mineral_exterior_count] mineral turfs around its hull")
	TEST_ASSERT(istype(locate(1, 1, site.z_level), /turf/space), "Debug station northwest map boundary is not vacuum")
	TEST_ASSERT(istype(locate(world.maxx, world.maxy, site.z_level), /turf/space), "Debug station southeast map boundary is not vacuum")
	var/datum/generated_station_validation_result/architecture = site.station_materialization.validate_architecture(site.station_spec)
	for(var/datum/generated_station_validation_issue/issue in architecture.issues)
		if(issue.severity == GENERATED_STATION_ISSUE_ERROR)
			TEST_FAIL("Post-runtime station architecture failed: [issue.code] at [issue.subject_id]: [issue.message]")
	TEST_ASSERT(architecture.is_valid(), "Debug station became architecturally invalid after runtime controls and defenders initialized")
	rustg_file_write(site.station_materialization.diagnostic_minimap_html(architecture), "[GLOB.log_directory]/generated-station-large-[seed].html")
	qdel(architecture)

/datum/unit_test/emergency_station_fallback_is_playable

/datum/unit_test/emergency_station_fallback_is_playable/Run()
	var/z = SSexpedition.acquire_z()
	TEST_ASSERT(isnum(z) && z > 0, "Emergency-station test could not reserve a z-level")
	var/datum/generated_station_spec/spec = generated_station_emergency_spec(8675309)
	var/datum/generated_station_materialization/materialization = generated_station_emergency_materialization(spec, z)
	TEST_ASSERT_NOTNULL(materialization, "Emergency station fallback returned no materialization")
	TEST_ASSERT_NOTNULL(materialization.entry(), "Emergency station fallback has no arrival landmark")
	var/turf/arrival = get_turf(materialization.entry())
	TEST_ASSERT(istype(arrival, /turf/simulated/floor), "Emergency station arrival is not walkable flooring")
	TEST_ASSERT(arrival.return_air()?.return_pressure() > 80, "Emergency station fallback is not pressurized")
	TEST_ASSERT(istype(materialization.world_turf(1, 1), /turf/simulated/wall), "Emergency station fallback has no sealed corner hull")
	qdel(materialization)
	qdel(spec)
	SSexpedition.wipe_z(z)
	SSexpedition.free_z |= z


/// Models exterior vacuum against live turf and atom density. The result remains
/// inspectable so the negative fixture can prove that opening a hull door fails.
/datum/unit_test/generated_station_physical_regressions/proc/vacuum_findings(datum/expedition_site/site) as /list
	var/list/findings = list("reached_floor" = null, "enclosed_space" = null)
	var/list/exterior = list()
	var/list/frontier = list()
	for(var/x in 1 to world.maxx)
		frontier |= locate(x, 1, site.z_level)
		frontier |= locate(x, world.maxy, site.z_level)
	for(var/y in 1 to world.maxy)
		frontier |= locate(1, y, site.z_level)
		frontier |= locate(world.maxx, y, site.z_level)
	while(length(frontier))
		var/turf/current = frontier[length(frontier)]
		frontier.len--
		if(exterior[current] || current.density)
			continue
		var/blocked = FALSE
		for(var/atom/movable/blocker in turf_contents_of_type(current, /atom/movable))
			if(blocker.density)
				blocked = TRUE
				break
		if(blocked)
			continue
		exterior[current] = TRUE
		if(istype(get_area(current), /area/generated_station) && istype(current, /turf/simulated/floor))
			findings["reached_floor"] = current
			return findings
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(current, direction)
			if(neighbor && !exterior[neighbor])
				frontier += neighbor
	for(var/turf/space/space_turf in block(locate(1, 1, site.z_level), locate(world.maxx, world.maxy, site.z_level)))
		if(!exterior[space_turf])
			findings["enclosed_space"] = space_turf
			return findings
	return findings

/datum/unit_test/generated_station_physical_regressions/proc/assert_vacuum_seal(datum/expedition_site/site, seed as num) as null
	var/list/findings = vacuum_findings(site)
	var/turf/reached_floor = findings["reached_floor"]
	var/turf/enclosed_space = findings["enclosed_space"]
	TEST_ASSERT_NULL(reached_floor, "Seed [seed] hull admits exterior vacuum to generated floor [reached_floor ? generated_station_coordinate(reached_floor) : "none"]")
	TEST_ASSERT_NULL(enclosed_space, "Seed [seed] contains enclosed, unclassified space at [enclosed_space ? generated_station_coordinate(enclosed_space) : "none"]")

/datum/unit_test/generated_station_physical_regressions/proc/assert_structure(datum/expedition_site/site, seed as num) as null
	var/list/owned_modules = list()
	for(var/datum/generated_station_module/module in site.station_materialization.modules)
		for(var/x in module.x1 to module.x2)
			for(var/y in module.y1 to module.y2)
				if(!module.contains_tile(x, y))
					continue
				var/key = "[x],[y]"
				TEST_ASSERT(!owned_modules[key], "Seed [seed] has overlapping room ownership at [key]")
				owned_modules[key] = "[module.department_node_id]/[module.id]"
	var/list/structural_areas = list(site.station_materialization.transit_area())
	for(var/node_id in site.station_materialization.department_areas)
		structural_areas += site.station_materialization.department_areas[node_id]
	for(var/area/generated_station/station_area in structural_areas)
		for(var/turf/simulated/wall/wall in station_area)
			var/adjacent_floor = FALSE
			var/cardinal_walls = 0
			var/surrounding_walls = 0
			for(var/direction in GLOB.cardinal)
				var/turf/neighbor = get_step(wall, direction)
				if(istype(neighbor, /turf/simulated/floor))
					adjacent_floor = TRUE
				else if(istype(neighbor, /turf/simulated/wall))
					cardinal_walls++
			for(var/turf/simulated/wall/nearby_wall in orange(1, wall))
				surrounding_walls++
			TEST_ASSERT(surrounding_walls < 8, "Seed [seed] has a buried 3x3 wall center at [generated_station_coordinate(wall)]")
			TEST_ASSERT(adjacent_floor || cardinal_walls, "Seed [seed] has an orphan wall at [generated_station_coordinate(wall)]")
	for(var/obj/machinery/door/door in site.station_materialization.doors)
		var/turf/door_turf = get_turf(door)
		TEST_ASSERT(istype(door_turf, /turf/simulated/floor), "Seed [seed] door occupies non-floor [generated_station_coordinate(door)]")
		for(var/atom/movable/occupant in turf_contents_of_type(door_turf, /atom/movable))
			if(occupant != door)
				TEST_ASSERT(!occupant.density && !istype(occupant, /obj/machinery/power/apc) && !istype(occupant, /obj/machinery/alarm), "Seed [seed] door shares its tile with [occupant.type] at [generated_station_coordinate(door)]")

/datum/unit_test/generated_station_physical_regressions/proc/assert_utilities(datum/expedition_site/site, seed as num) as null
	var/datum/generated_station_utility_topology/topology = site.station_utilities
	TEST_ASSERT_NOTNULL(topology, "Seed [seed] has no physical utility topology")
	TEST_ASSERT(topology.power_network_is_global(), "Seed [seed] APCs do not share the station power grid")
	TEST_ASSERT(topology.atmosphere_networks_are_global(), "Seed [seed] atmos devices do not share station mains: [topology.atmosphere_network_break_summary()]")
	for(var/module_id in site.station_materialization.module_areas)
		var/area/generated_station/station_area = site.station_materialization.module_areas[module_id]
		var/apcs = 0
		var/vents = 0
		var/scrubbers = 0
		var/alarms = 0
		var/lights = 0
		var/floors = 0
		for(var/turf/simulated/floor/floor in area_contents_of_type(station_area, /turf/simulated/floor))
			floors++
			for(var/obj/machinery/power/apc/APC in floor)
				apcs++
				TEST_ASSERT(APC.terminal?.power_region, "Seed [seed] [module_id] APC lacks a live terminal powernet")
			for(var/obj/machinery/atmospherics/unary/vent_pump/vent in floor)
				vents++
				TEST_ASSERT_NOTNULL(vent.network, "Seed [seed] [module_id] vent lacks a pipenet")
			for(var/obj/machinery/atmospherics/unary/vent_scrubber/scrubber in floor)
				scrubbers++
				TEST_ASSERT_NOTNULL(scrubber.network, "Seed [seed] [module_id] scrubber lacks a pipenet")
			for(var/obj/machinery/alarm/alarm in floor)
				alarms++
			for(var/obj/machinery/light/light in floor)
				lights++
		station_area.power_change()
		TEST_ASSERT_EQUAL(apcs, 1, "Seed [seed] [module_id] has [apcs] APCs instead of one")
		TEST_ASSERT(vents >= 1, "Seed [seed] [module_id] has no supply vent")
		TEST_ASSERT(scrubbers >= 1, "Seed [seed] [module_id] has no scrubber")
		TEST_ASSERT(alarms >= 1, "Seed [seed] [module_id] has no air alarm")
		TEST_ASSERT(lights >= max(1, round(floors / 80)), "Seed [seed] [module_id] has only [lights] lights for [floors] floors")
		TEST_ASSERT(station_area.powered(LIGHT), "Seed [seed] [module_id] lighting circuit is unpowered")

/datum/unit_test/generated_station_physical_regressions/proc/pressure_context(turf/simulated/floor) as text
	var/list/parts = list("area=[get_area(floor)?.type]")
	for(var/atom/movable/occupant in turf_contents_of_type(floor, /atom/movable))
		parts += "occupant=[occupant.type]/dense=[occupant.density]"
	for(var/direction in GLOB.cardinal)
		var/turf/neighbor = get_step(floor, direction)
		parts += "dir=[direction]:[neighbor?.type]/dense=[neighbor?.density]/pressure=[neighbor?.return_air()?.return_pressure()]"
	return jointext(parts, ", ")

/datum/unit_test/generated_station_physical_regressions

/datum/unit_test/generated_station_physical_regressions/Run()
	var/datum/generated_station_prng/seed_stream = new(20260722)
	for(var/sample in 1 to 8)
		var/seed = ((seed_stream.next() + sample) % 2147483646) + 1
		var/list/diagnostics = list()
		var/datum/expedition_site/site = SSexpedition.generate_debug_station(seed, diagnostics)
		// Released below once the sample passes (so samples reuse the z); teardown releases a failed one.
		release_site_at_teardown(site, "generated station physical regression unit test")
		TEST_ASSERT_NOTNULL(site, "Pseudo-random runtime sample [sample] seed [seed] failed: [jointext(diagnostics, "; ")]")
		TEST_ASSERT_EQUAL(length(site.station_materialization.degradation_events), 0, "Seed [seed] required materialization degradation: [jointext(site.station_materialization.degradation_events, "; ")]")
		for(var/datum/generated_room_solution/solution in site.station_materialization.room_solutions)
			TEST_ASSERT(!findtext(solution.definition_id, "-minimum-"), "Seed [seed] room [solution.module_id] fell back to [solution.definition_id]")
			var/authored_fixture_count = length(solution.placements)
			var/minimum_authored_fixtures = findtext(solution.definition_id, "-micro-") ? 1 : 2
			TEST_ASSERT(authored_fixture_count >= minimum_authored_fixtures, "Seed [seed] room [solution.module_id] has fewer than [minimum_authored_fixtures] authored fixtures")
			TEST_ASSERT(solution.occupied_tiles >= max(2, FLOOR(solution.floor_tiles * 0.12, 1)), "Seed [seed] room [solution.module_id] leaves nearly all [solution.floor_tiles] floor tiles empty")
		assert_structure(site, seed)
		assert_vacuum_seal(site, seed)
		assert_utilities(site, seed)
		var/list/initial_pressures = list()
		for(var/node_id in site.station_materialization.department_areas)
			var/area/generated_station/station_area = site.station_materialization.department_areas[node_id]
			for(var/turf/simulated/floor/floor in area_contents_of_type(station_area, /turf/simulated/floor))
				var/initial_pressure = floor.return_air()?.return_pressure()
				TEST_ASSERT(isnum(initial_pressure) && initial_pressure > 80, "Seed [seed] floor [generated_station_coordinate(floor)] starts unpressurized")
				initial_pressures[floor] = initial_pressure
		stoplag(20)
		for(var/turf/simulated/floor/floor as anything in initial_pressures)
			var/initial_pressure = initial_pressures[floor]
			var/final_pressure = floor.return_air()?.return_pressure()
			TEST_ASSERT(isnum(final_pressure) && final_pressure > 80, "Seed [seed] floor [generated_station_coordinate(floor)] became unpressurized: [pressure_context(floor)]")
			TEST_ASSERT(abs(final_pressure - initial_pressure) < 5, "Seed [seed] floor [generated_station_coordinate(floor)] changed pressure by [abs(final_pressure - initial_pressure)] kPa at rest")
		var/obj/machinery/door/airlock/generated_station_exterior/test_door = locate_in_list(site.station_materialization.doors, /obj/machinery/door/airlock/generated_station_exterior)
		TEST_ASSERT_NOTNULL(test_door, "Seed [seed] lacks an exterior airlock for seal falsifiability")
		var/original_density = test_door.density
		test_door.set_density(FALSE)
		var/list/open_door_findings = vacuum_findings(site)
		TEST_ASSERT_NOTNULL(open_door_findings["reached_floor"], "Seed [seed] vacuum audit accepted a deliberately opened exterior airlock")
		test_door.set_density(original_density)
		SSexpedition.release_site(site, "generated station physical regression unit test")
	qdel(seed_stream)


/datum/unit_test/expedition_threat_band_values

/datum/unit_test/expedition_threat_band_values/Run()
	var/list/threat_bands = GLOB.expedition_threat_bands
	for(var/label in threat_bands)
		var/difficulty = threat_bands[label]
		TEST_ASSERT(isnum(difficulty), "Threat band '[label]' resolved to non-numeric value '[difficulty]'")
		var/datum/expedition_mission/mission = new /datum/expedition_mission(difficulty)
		TEST_ASSERT_EQUAL(mission.difficulty, difficulty, "Threat band '[label]' was not passed numerically to the mission")
		qdel(mission)


/datum/unit_test/expedition_assignment_prevents_ready_expiry

/datum/unit_test/expedition_assignment_prevents_ready_expiry/Run()
	var/datum/expedition_site/site = own(new /datum/expedition_site(world.maxz + 1, EXP_DIFF_LOW))
	var/obj/machinery/computer/shuttle_control/explore/console = own(new /obj/machinery/computer/shuttle_control/explore(null))
	rel_set(site, nameof(site.origin_console), console)
	TEST_ASSERT(site.has_active_assignment(), "A site owned by its origin console was not recognized as actively assigned")
	site.status = EXP_STATUS_ACTIVE
	site.deployed_at = world.time - EXP_DEPLOY_GRACE - 1
	site.last_occupied = world.time - EXP_AUTO_RELEASE_GRACE - 1
	rel_add(SSexpedition, nameof(/datum/system/expedition::sites), site, "assignment-lifecycle-test")
	defer_cleanup(null, GLOBAL_PROC_REF(test_take_expedition_site), "assignment-lifecycle-test")
	SSexpedition.poll_sites(0)
	TEST_ASSERT(SSexpedition.sites["assignment-lifecycle-test"] == site, "An empty active site was released while its incomplete assignment was still held by the shuttle console")
	test_take_expedition_site("assignment-lifecycle-test")

	rel_clear(console, nameof(console.active_expedition))
	TEST_ASSERT(!site.has_active_assignment(), "A site remained actively assigned after its console released it")
	qdel(console)
	qdel(site)

/// Releases `site` when the test is torn down, unless the test already released it (so a
/// failed assert can't leave a generated z-level allocated). A null site does nothing.
/datum/unit_test/proc/release_site_at_teardown(datum/expedition_site/site, reason as text) as null
	if(site)
		defer_cleanup(src, PROC_REF(release_site_if_live), site, reason)

/datum/unit_test/proc/release_site_if_live(datum/expedition_site/site, reason as text) as null
	if(site.status != EXP_STATUS_EXPIRED)
		SSexpedition.release_site(site, reason)

/// Takes the test site a test put in the expedition registry under `key` back out, if it's still there.
/proc/test_take_expedition_site(key as text) as null
	if(key in SSexpedition.sites)
		own_take_member(SSexpedition, nameof(/datum/system/expedition::sites), key)

// Opt-in because this commissions three physical ports and advances real AI.
/datum/unit_test/expedition_parallel_gameplay/Run()
	if(world.params["rustydream-stations"] != "1")
		return
	set_global("air_election_runs", GLOB.air_election_runs)
	set_global("apc_contract_ms_max", GLOB.apc_contract_ms_max)
	var/list/ports = list()
	// Measure the initial test scheduler flush separately. It includes map
	// startup work even when no expedition has been requested.
	test_driver_begin()
	rustg_time_reset("port-baseline")
	test_time(1)
	log_test("PORT BENCH pre-generation advance_us=[rustg_time_microseconds("port-baseline")]")
	var/list/destinations = list(/datum/expedition_mission/port/fuel, /datum/expedition_mission/port/clinic, /datum/expedition_mission/port/power)
	if(world.params["station-trade-test"] == "1")
		destinations = list(/datum/expedition_mission/port/inn, /datum/expedition_mission/port/workshop, /datum/expedition_mission/port/foundry)
	for(var/kind in destinations)
		var/datum/expedition_mission/mission = new kind(EXP_DIFF_LOW)
		var/datum/expedition_site/descriptor = SSexpedition.create_site_descriptor(mission, EXP_DIFF_LOW)
		var/datum/flight_destination/destination = SSflight.destination_by_id(descriptor.flight_destination_id)
		var/datum/flight_plan/plan = new(null, null, destination)
		SSexpedition.materialize_site(descriptor, plan)
		var/slowest = 0
		var/over_budget = 0
		var/advances = 0
		var/work_us = 0
		for(var/pass in 1 to 6000)
			if(plan.generation_state >= FLIGHT_GENERATION_READY)
				break
			rustg_time_reset("station-advance")
			test_time(1)
			var/cost = rustg_time_microseconds("station-advance")
			advances++
			work_us += cost
			slowest = max(slowest, cost)
			if(cost > world.tick_lag * 100000)
				over_budget++
				if(world.params["station-profile"])
					log_test("PORT SLOW advance=[advances] us=[cost] stage=[plan.generation_stage] progress=[plan.generation_progress]")
		log_test("PORT BENCH generation [kind] advances=[advances] work_us=[work_us] peak_advance_us=[slowest] over_tick=[over_budget]")
		var/datum/expedition_site/port = destination.expedition()
		if(port?.z_level)
			release_site_at_teardown(port, "station parallel benchmark")
		TEST_ASSERT(plan.generation_state == FLIGHT_GENERATION_READY && port?.station_defense && length(port.station_defense.agents), "No working station crew")
		var/mob/living/simple_mob/humanoid/port_clerk/vendor = port.station_defense.merchant
		TEST_ASSERT(port.station_utilities?.atmosphere_networks_are_global(), "Disconnected supply or return on [port.name]")
		TEST_ASSERT(vendor && vendor.service == mission.port_service, "Wrong merchant at [port.name]")
		for(var/sku in vendor.prices)
			TEST_ASSERT(vendor.find_stock(sku), "Missing [sku] at [port.name]")
		switch(vendor.service)
			if("inn")
				var/beds = 0
				for(var/obj/structure/bed/padded/bunk in port.station_materialization.furnishings)
					if(port.in_terminal(bunk))
						beds++
				TEST_ASSERT_EQUAL(beds, 2, "Expected two public guest beds")
				TEST_ASSERT(vendor.find_stock("waffles") && vendor.find_stock("slippers"), "Missing guest supplies")
			if("workshop")
				TEST_ASSERT(vendor.find_stock("bluespace_tool") && vendor.service_menu()["Repair held equipment"], "Missing technician stock or repairs")
			if("foundry")
				TEST_ASSERT(vendor.find_stock("durasteel") && vendor.quote("copper", 1, TRUE), "Missing material or trade bid")
		log_test("PORT STOCK [vendor.service] verified [length(vendor.prices)] product lines")
		spent(plan)
		ports += port
	var/handle = RUNTIME_API("station_batch")
	var/list/positions = list()
	for(var/datum/expedition_site/port in ports)
		for(var/phase in 0 to 3)
			for(var/side in 0 to 1)
				for(var/option in 1 to 4)
					positions += list(list(port.z_level, phase % 2, side, phase, phase / 3, option, option + phase, side, option % 2))
	var/list/ranks = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_guard_rank), positions)
	TEST_ASSERT_EQUAL(length(ranks), length(positions), "Worker declined tactical decisions")
	for(var/i in 1 to length(ranks))
		TEST_ASSERT_EQUAL(ranks[i], expedition_guard_rank(arglist(positions[i])), "Guard rank mismatch")
	for(var/count in 1 to length(ports))
		var/total = 0
		var/dispatch = 0
		var/serial = 0
		var/snapshot = 0
		var/applied = 0
		var/peak = 0
		for(var/pass in 1 to 32)
			var/list/rows = list()
			var/list/roster = list()
			rustg_time_reset("station-frame")
			for(var/i in 1 to count)
				var/datum/expedition_site/port = ports[i]
				COOLDOWN_RESET(port.station_defense, next_shift)
				var/before = length(rows)
				port.station_defense.prepare_shift(rows, roster)
				TEST_ASSERT(length(rows) > before && rows[before+1][1] == port.z_level, "Missing station batch")
			snapshot += rustg_time_microseconds("station-frame")
			total += length(rows)
			var/list/previous = list()
			for(var/datum/generated_station_defender_agent/member in roster)
				previous += list(list(member.hunger, member.fatigue, member.trust, member.evacuating, member.announce_break, member.announce_evac))
			rustg_time_reset("station-frame")
			var/list/reference = new /list(length(rows))
			for(var/i in 1 to length(rows))
				reference[i] = expedition_crew_tick(arglist(rows[i]))
			serial += rustg_time_microseconds("station-frame")
			var/list/expected = list()
			for(var/i in 1 to length(rows))
				var/datum/generated_station_defender_agent/member = roster[i]
				expected += list(list(member.hunger, member.fatigue, member.trust, member.evacuating, member.announce_break, member.announce_evac))
				member.hunger = previous[i][1]
				member.fatigue = previous[i][2]
				member.trust = previous[i][3]
				member.evacuating = previous[i][4]
				member.announce_break = previous[i][5]
				member.announce_evac = previous[i][6]
			rustg_time_reset("station-frame")
			var/ticket = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), rows, TRUE)
			var/list/parallel = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket)
			var/elapsed = rustg_time_microseconds("station-frame")
			dispatch += elapsed
			peak = max(peak, elapsed)
			TEST_ASSERT_EQUAL(length(parallel), length(rows), "Native worker declined station DM")
			for(var/i in 1 to length(rows))
				var/datum/generated_station_defender_agent/member = roster[i]
				TEST_ASSERT(member.hunger == expected[i][1] && member.fatigue == expected[i][2] && member.trust == expected[i][3] && member.evacuating == expected[i][4] && member.announce_break == expected[i][5] && member.announce_evac == expected[i][6], "Worker committed different crew state")
				TEST_ASSERT_EQUAL(parallel[i], reference[i], "Divergent crew decision")
			rustg_time_reset("station-frame")
			for(var/i in 1 to length(rows))
				var/datum/generated_station_defender_agent/crew = roster[i]
				crew.apply_shift(parallel[i])
			applied += rustg_time_microseconds("station-frame")
			test_time(1)
		log_test("PORT BENCH stations=[count] frames=32 decisions=[total] mean_us snapshot=[snapshot/32] serial=[serial/32] parallel=[dispatch/32] apply=[applied/32] peak_dispatch_us=[peak]")
	// Keep all three crews busy in the same poll as the machinery.
	var/list/radios = list()
	for(var/datum/expedition_site/port in ports)
		for(var/obj/machinery/generated_station_data_relay/R in port.station_materialization.infrastructure)
			radios += list(list(port.z_level, R, FALSE))
	TEST_ASSERT(length(radios), "Missing physical relay workload")
	for(var/pulse in 1 to 4)
		var/list/state = RUSTG_CALL(handle)(/obj/machinery/generated_station_data_relay, TYPE_PROC_REF(/obj/machinery/generated_station_data_relay, expedition_relay_tick), radios)
		TEST_ASSERT_EQUAL(length(state), length(radios), "Station worker rejected relay update")
		if(pulse == 4)
			for(var/list/row in radios)
				var/obj/machinery/generated_station_data_relay/R = row[2]
				TEST_ASSERT(!R.uplink_ready && R.reserve_pulses == 0, "Relay reserve not exhausted")
	log_test("PORT BENCH [length(radios)] physical relays on three stations")
	var/list/costs = list()
	var/worst = 0
	var/total_us = 0
	for(var/frame in 1 to 64)
		for(var/datum/expedition_site/port in ports)
			COOLDOWN_RESET(port.station_defense, next_shift)
		rustg_time_reset("station-poll")
		SSexpedition.poll_sites(2 SECONDS)
		var/us = rustg_time_microseconds("station-poll")
		total_us += us
		worst = max(us, worst)
		var/at = 1
		while(at <= length(costs) && costs[at] < us)
			at++
		costs.Insert(at, us)
		test_time(1)
	log_test("PORT BENCH busy full polls stations=3 frames=64 mean_us=[total_us/64] p95_us=[costs[61]] max_us=[worst]")
	var/datum/expedition_site/source = ports[1]
	var/datum/expedition_site/target = ports[2]
	var/turf/home = locate(4, 4, source.z_level)
	home = home.ChangeTurf(/turf/simulated/floor/plating)
	var/turf/jet = get_step(home, NORTH)
	jet = jet.ChangeTurf(/turf/simulated/floor/plating)
	var/obj/structure/shuttle/engine/propulsion/vector/E = new(jet)
	var/datum/shuttle/constructed/S = new("Trial cutter")
	TEST_ASSERT(S.commission(home), "Failed to commission detached cutter in [get_area(home).type]")
	TEST_ASSERT(S.burn(0, 1, 0), "Pilot rejected thrust")
	// RustyDream flight integrates on the real world clock.
	sleep(2)
	var/list/pose = flight_state(ship = S)
	TEST_ASSERT(pose[8] > 0, "Aft-facing nozzle failed to propel cutter forward [json_encode(pose)] dir [E.dir] linked [length(S.drives)]")
	flight_brake(ship = S)
	TEST_ASSERT(S.plot(target.flight_destination_id), "Could not plot a port")
	// The generic route docks it at the port (timers on the test clock, flight on the real one).
	for(var/i in 1 to 600)
		if(S.dock_state == CUTTER_DOCKED || (S.dock_state == CUTTER_FREE && !S.transit))
			break
		test_time(1)
		sleep(1)
	TEST_ASSERT(S.dock_state == CUTTER_DOCKED && S.berth?.destination()?.expedition() == target, "Arrival failed: [S.report]")
	TEST_ASSERT(S.plot("cutter-home"), "Return failed: [S.report]")
	for(var/i in 1 to 600)
		if(S.dock_state != CUTTER_UNDOCKING)
			break
		test_time(1)
		sleep(1)
	TEST_ASSERT_EQUAL(S.dock_state, CUTTER_FREE, "Return home failed: [S.report]")
	TEST_ASSERT(E.loc == jet, "Drive left backing grid")
	log_test("PORT BENCH cutter round trip passed")
	qdel(S, TRUE)
	test_driver_end()

/// A non-workplace engineering wing can route pipe under a door approach,
/// but the adjacent tile must never carry a solid generator, SMES or tank.
/datum/unit_test/generated_station_utility_door_clearance

/datum/unit_test/generated_station_utility_door_clearance/Run()
	var/datum/generated_station_materializer/builder = own(new /datum/generated_station_materializer)
	var/datum/generated_station_spec/spec = own(new /datum/generated_station_spec)
	rel_set(builder, nameof(builder.spec), spec)
	var/datum/generated_station_tile_plan/plan = own(new /datum/generated_station_tile_plan(3, 1, builder))
	for(var/x in 1 to 3)
		TEST_ASSERT(plan.claim(x, 1, "engineering", "plant", GENERATED_STATION_TILE_FLOOR, /turf/simulated/floor, null), "Failed to claim the test floor")
	TEST_ASSERT(plan.claim_door(1, 1, "engineering", /obj/machinery/door/airlock/maintenance/generated_station, EAST, null), "Failed to install the maintenance door")
	plan.index_utility_floors()
	var/list/pair = builder.planned_utility_pair(plan, "engineering", list(), exclusive = TRUE)
	TEST_ASSERT_NOTNULL(pair, "The source still has a legal socket")
	TEST_ASSERT_EQUAL(pair["device"], plan.tile(3, 1), "A floor-standing source blocked the door")
	TEST_ASSERT_EQUAL(pair["connector"], plan.tile(2, 1), "An underfloor connection should still fit")

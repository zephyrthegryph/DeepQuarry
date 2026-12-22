// The expedition system's API (code/content/expedition/expedition_controller.dm declares the system).
//
//   SSexpedition.plot_for_vessel(user, vessel, payout_source, contract, threat_band) / abandon_assignment(user, vessel)   a vessel's assignment
//   SSexpedition.create_site_descriptor(mission, difficulty, ...)    survey a site that is not generated yet
//   SSexpedition.generate_site(mission, ...) / materialize_site(site, plan) / release_site(site, reason[, force, save_as]) / restore_station(save)
//   SSexpedition.generate_debug_station(seed, ...)                   admin: a generated station on an expedition z-level
//   SSexpedition.site_on_level(z)                                    the site generated on a level, or null

/// The expedition site generated on level `z`, or null: what a thing made on that level is a lot of (trace_lot_at(), code/domains/world_model/reagents/trace_sources.dm).
/datum/system/expedition/proc/site_on_level(z as num) as /datum/expedition_site
	return sites?["[z]"]

/// Why a vessel cannot be given an expedition assignment (a message for its pilot), or null when it can.
/datum/system/expedition/proc/plot_refusal(datum/flight_vessel/vessel) as text
	if(!vessel?.shuttle() || !vessel.has_capabilities(FLIGHT_CAP_EXPEDITION | FLIGHT_CAP_LAND))
		return span_warning("This vessel cannot perform surface expeditions.")
	if(vessel.active_expedition() && !QDELETED(vessel.active_expedition()) && vessel.active_expedition().status != EXP_STATUS_EXPIRED)
		return span_warning("This vessel already has an active expedition assignment.")
	return null

/// The contracts a pilot may pick from: contract name -> mission type.
/datum/system/expedition/proc/contract_choices(mob/user) as /list /*returns: list(text = path)*/
	var/list/choices /*: list(text = path) */ = list()
	for(var/mission_type in GLOB.expedition_mission_types)
		var/datum/expedition_mission/preview = new mission_type()
		choices[preview.name] = mission_type
		spent(preview, user)
	return choices

/// `choice` is the contract picked (a name of contract_choices()), `threat_band` the band picked (a name of GLOB.expedition_threat_bands).
/datum/system/expedition/proc/plot_for_vessel(mob/user, datum/flight_vessel/vessel, atom/payout_source, choice, threat_band, datum/shuttle/constructed/craft = null) as /datum/expedition_site
	if(craft && (craft.assignment || craft.transit || craft.berth))
		return null
	var/refusal = craft ? null : plot_refusal(vessel)
	if(refusal)
		to_chat(user, refusal)
		return null
	var/list/choices /*: list(text = path) */ = contract_choices(user)
	if(!choice || !choices[choice] || !CanInteract(user, GLOB.tgui_default_state))
		return null
	var/list/threat_bands /*: list(text = num) */ = GLOB.expedition_threat_bands
	if(!threat_band || !CanInteract(user, GLOB.tgui_default_state))
		return null
	var/difficulty = threat_bands[threat_band]
	if(!isnum(difficulty))
		to_chat(user, span_warning("Flight Operations rejected an invalid threat band."))
		return null
	var/mission_type = choices[choice]
	var/datum/expedition_mission/mission = new mission_type(difficulty)
	mission.faction_type = expedition_pick_faction(difficulty)
	var/datum/expedition_site/site = create_site_descriptor(mission, difficulty, vessel?.shuttle())
	if(!site)
		spent(mission, user)
		to_chat(user, span_warning("Flight Operations could not survey a viable destination."))
		return null
	rel_set(site, nameof(site.assigned_flight_vessel), vessel)
	rel_set(site, nameof(site.payout_turf), get_turf(payout_source))
	if(craft)
		rel_set(site, nameof(site.contract_ship), craft)
		rel_set(craft, nameof(craft.assignment), site)
	else
		rel_set(vessel, nameof(vessel.active_expedition), site)
	if(isliving(user))
		rel_add(site, nameof(site.participants), user)
	to_chat(user, span_notice("[site.name] has been surveyed. Select it in Flight Operations to begin the jump and generate its landing zone."))
	return site

/datum/system/expedition/proc/abandon_assignment(mob/user, datum/flight_vessel/vessel, datum/shuttle/constructed/craft = null) as num
	if(craft && (craft.transit || craft.berth))
		return FALSE
	var/datum/expedition_site/site = craft ? craft.assignment : vessel?.active_expedition()
	if(!site || QDELETED(site))
		return FALSE
	var/datum/flight_destination/destination = SSflight?.destinations[site.flight_destination_id]
	if(LAZYLEN(destination?.active_plans))
		to_chat(user, span_warning("The assignment cannot be abandoned while a flight plan is using it."))
		return FALSE
	if(site.z_level > 0 && players_at_site(site))
		to_chat(user, span_warning("The assignment cannot be abandoned while crew remain at the site."))
		return FALSE
	if(site.z_level > 0 && sites?["[site.z_level]"] == site)
		// close_site clears both links only after evacuation and berth checks pass.
		if(!release_site(site, "assignment closed"))
			to_chat(user, span_warning("The site is still in use. Clear its berth and evacuate before closing."))
			return FALSE
	else
		if(craft)
			rel_clear(craft, nameof(craft.assignment))
		else
			rel_clear(vessel, nameof(vessel.active_expedition))
		if(site.flight_destination_id)
			SSflight?.unregister_destination(site.flight_destination_id)
		spent(site, user)
	to_chat(user, span_notice("The expedition assignment has been closed."))
	return TRUE

/datum/system/expedition/proc/create_site_descriptor(datum/expedition_mission/mission, difficulty = EXP_DIFF_LOW as num, datum/shuttle/autodock/overmap/assigned_shuttle = null, obj/machinery/computer/shuttle_control/explore/origin_console = null, parent_destination_id = null as text) as /datum/expedition_site
	if(mission)
		difficulty = mission.difficulty
	var/datum/expedition_site/site = new(0, difficulty)
	site.name = mission?.port_service ? mission.name : "Site [pick("Theta", "Sigma", "Kappa", "Vega", "Orion", "Lyra", "Cygnus", "Draco")]-[rand(1, 99)]"
	site.faction = mission?.faction_type || expedition_pick_faction(difficulty)
	if(!mission?.port_service)
		site.name += " — [expedition_faction_name(site.faction)]"
	rel_set(site, nameof(site.mission), mission)
	rel_set(site, nameof(site.assigned_shuttle), assigned_shuttle)
	rel_set(site, nameof(site.origin_console), origin_console)
	site.parent_destination_id = parent_destination_id
	rel_set(site, nameof(site.payout_turf), get_turf(origin_console))
	var/datum/flight_vessel/assigned_vessel = SSflight?.vessel_for_ship(assigned_shuttle?.myship())
	rel_set(site, nameof(site.assigned_flight_vessel), assigned_vessel)
	if(assigned_vessel)
		rel_set(assigned_vessel, nameof(assigned_vessel.active_expedition), site)
	site.status = EXP_STATUS_GENERATING
	rel_add(src, nameof(descriptors), site)
	SSflight?.register_expedition(site)
	return site

// Generate a site, optionally bound to a mission. Returns the site (or null).
/datum/system/expedition/proc/generate_site(datum/expedition_mission/mission = null, difficulty = EXP_DIFF_LOW as num, datum/shuttle/autodock/overmap/assigned_shuttle = null, obj/machinery/computer/shuttle_control/explore/origin_console = null, datum/flight_plan/flight_plan = null) as /datum/expedition_site
	if(mission)
		difficulty = mission.difficulty

	// Admin and integration callers use the same staged pipeline, without yielding.
	var/list/blocking_result = list()
	generate_site_async(mission, difficulty, assigned_shuttle, origin_console, flight_plan, null, blocking_result)
	return blocking_result["site"]

/datum/system/expedition/proc/materialize_site(datum/expedition_site/site, datum/flight_plan/plan) as num
	if(!site || QDELETED(site) || !plan)
		return FALSE
	if(site.z_level > 0 && site.landing_waypoint)
		plan.generation_state = FLIGHT_GENERATION_READY
		plan.generation_progress = 100
		plan.generation_stage = "Destination ready"
		return TRUE
	plan.generation_progress = 5
	plan.generation_stage = "Allocating planetary survey area"
	materialize_site_async(site, plan)
	return TRUE

/// Retires the whole station `site` is a deck of, in this order: occupants, closure, detachment,
/// reclamation. Returns FALSE, with the station left open, when it is refused: a protected mob
/// could not be placed anywhere safe, a flight is inbound and `force` is unset, or a ship is docked (a
/// docked ship is an occupant: `force` sends it home first, and the release waits until it has left).
///
///   closure      admission ends: the destination is unregistered, assignments and the landing waypoint go
///   detachment   every deck leaves the level lookup, the links and the relation views, at one point
///   reclamation  the teardown jobs clear each level; reclaim_station() pools the group after the last
/datum/system/expedition/proc/release_site(datum/expedition_site/site, reason = "unspecified" as text, force = FALSE as num, save_as = null as text|null) as num
	if(!istype(site))
		return FALSE
	if(site_on_level(site.z_level) != site)
		return FALSE
	var/datum/expedition_station/station = station_of_level(site.z_level)
	if(station && station.state != EXP_STATION_ACTIVE)
		return FALSE
	var/list/levels = station?.levels || site.deck_levels || list(site.z_level)
	var/datum/expedition_site/root = site_on_level(levels[1]) || site
	if(!force && root.has_travel_lease())
		log_world("Expedition: [root.name] not released ([reason]): a flight plan still names it.")
		return FALSE
	// A docked ship is never retired with the station. A forced release undocks it and is refused until it has gone.
	var/list/docked /*: list(/datum/shuttle/constructed) */ = grid_ships_docked_on(levels)
	if(length(docked))
		for(var/datum/shuttle/constructed/ship as anything in docked)
			var/refusal = force ? ship.leave_station("station release: [reason]") : "release not forced"
			log_world("Expedition: [root.name] not released ([reason]): [ship.name] is [ship.dock_state] at its berth ([refusal || "undocking first"]).")
		return FALSE
	// Occupants first. Nothing below runs while a protected mob is still aboard.
	if(length(evacuate_levels(levels, root.payout_turf())))
		STAMP(root, last_occupied, CLOCK_WORLD)
		log_world("Expedition: [root.name] not released ([reason]): a protected mob aboard has nowhere safe to go.")
		return FALSE
	station?.enter(EXP_STATION_CLOSING, reason)
	// A station's lifecycle owner closes its levels' workers as it enters closing; a deck of no station closes here.
	if(!station)
		for(var/level in levels)
			set_level_workers(level, FALSE)
	var/list/members = list()
	for(var/level in levels)
		var/datum/expedition_site/member = site_on_level(level)
		if(member)
			close_site(member, station && save_as)
			members += member
	if(!station || station.linked)
		unlink_station_decks(levels, "[root.name] released ([reason])")
		if(station)
			station.linked = FALSE
	// Persistence (generated_station_regions.md phase 7): with `save_as`, the station's region is saved once admission has ended and
	// its protected occupants are off (a player's body is never part of a station's save), before any deck is detached or cleared. The
	// save runs in the runtime between slices; until it answers, each deck's bulk retirement is held back (the runtime refuses to save a
	// region whose retirement is queued) and its teardown waits (expedition_teardown_job/await_station_save()). A save that cannot be
	// taken is refused, logged and recorded in `station.save_result`; the release goes ahead either way.
	var/saving = station && save_as ? save_station(station, save_as) : FALSE
	for(var/datum/expedition_site/member as anything in members)
		if(station && save_as && !saving)
			own_clear(member, nameof(member.landing_waypoint), OWN_DELETE)
		detach_site(member, saving)
	station?.enter(EXP_STATION_DETACHED)
	for(var/datum/expedition_site/member as anything in members)
		// The teardown job owns the site (own_move in its New()) until the wipe finishes.
		var/datum/expedition_teardown_job/job = new(member, reason)
		if(saving)
			job.await_save = save_as
		job.execute()
	return TRUE

/// Closure of one deck: no new arrival can be routed to it and nothing outside is assigned to it.
/datum/system/expedition/proc/close_site(datum/expedition_site/site, saving = FALSE as num) as null
	site.status = EXP_STATUS_EXPIRED
	// A forced release revokes every travel lease first: a plan still bound here fails now, instead of
	// arriving later at a destination that no longer exists (or at the level's next occupant).
	var/datum/flight_destination/destination = SSflight?.destinations?[site.flight_destination_id]
	for(var/datum/flight_plan/inbound as anything in destination?.active_plans?.Copy())
		log_world("Expedition: [site.name] closed with flight plan [inbound.id] still bound for it; the flight is failed.")
		inbound.fail("[site.name] was released while the flight was bound for it.")
	if(site.flight_destination_id)
		SSflight?.unregister_destination(site.flight_destination_id)
	if(site.origin_console() && site.origin_console().active_expedition() == site)
		rel_clear(site.origin_console(), nameof(/obj/machinery/computer/shuttle_control/explore::active_expedition))
	if(site.contract_ship?.assignment == site)
		rel_clear(site.contract_ship, nameof(/datum/shuttle/constructed::assignment))
	if(site.assigned_flight_vessel()?.active_expedition() == site)
		rel_clear(site.assigned_flight_vessel(), nameof(/datum/flight_vessel::active_expedition))
	// The berth belongs to the deck snapshot. Admission is already closed,
	// so keep the landmark until the runtime has actually read the deck.
	if(!saving)
		own_clear(site, nameof(site.landing_waypoint), OWN_DELETE)
	own_clear(site, nameof(site.overmap_sector), OWN_DELETE)

/// Detachment of one deck: it leaves the level lookup, and no view or worker ticket names its level. `hold_bulk`: a save of the
/// station is queued, so the deck's bulk retirement waits for its answer (queue_bulk_retirement(), from the teardown job).
/datum/system/expedition/proc/detach_site(datum/expedition_site/site, hold_bulk = FALSE as num) as null
	var/z = site.z_level
	// The wipe deletes everything left on this deck. Relinquish the original
	// furnishings so loot taken home is not destroyed along with the site.
	if(site.station_materialization)
		rel_take_all(site.station_materialization, nameof(site.station_materialization.owned_furnishing_atoms))
	own_take_member(src, nameof(sites), "[z]")
	// Every relation view naming a turf on this z (payout turfs, landing turfs, rich edges) is
	// cleared now, and again when the wiped z goes back into the pool (the job's finish()).
	var/dropped = relation_drop_z(z)
	log_world("Expedition: relation_drop_z(z[z]) cleared [dropped] relation view(s) before teardown.")
	teardown_z["[z]"] = TRUE
	retire_level_workers(z, hold_bulk)

/// TRUE when worker tickets for level `z` may run on the runtime's workers: the level is a published deck and its station
/// (if it has one) is active. From closing until the level is back in the pool its workers are closed.
/datum/system/expedition/proc/level_accepts_workers(z as num) as num
	var/datum/expedition_site/site = site_on_level(z)
	if(!site || site.status >= EXP_STATUS_EXPIRED)
		return FALSE
	var/datum/expedition_station/station = station_of_level(z)
	return !station || station.state == EXP_STATION_ACTIVE

/// Level `z`'s worker tickets are refused from now on (`open` FALSE: its station entered closing; the runtime moves the
/// level's epoch, so nothing in flight publishes, and refuses new work naming it, counted as `closed`), or accepted again
/// (`open` TRUE: the level is back in the pool). Off outside the runtime.
/datum/system/expedition/proc/set_level_workers(z as num, open as num) as null
	if(z < 1 || (world.params["rustydream-session"] != "1" && world.params["rustydream-stations"] != "1"))
		return
	var/handle = RUNTIME_API("station_epoch")
	var/reply /*: num */ = RUSTG_CALL(handle)(z, open ? "open" : "close")
	log_world("Expedition: workers of z[z] [open ? "opened" : "closed"] (reply [reply]).")

/// A level is being retired: worker tickets issued against it must never publish into its next occupant. Its bulk retirement is
/// queued too, unless `hold_bulk` (a save of its station waits to run first: queue_bulk_retirement() follows the save's answer).
/datum/system/expedition/proc/retire_level_workers(z as num, hold_bulk = FALSE as num) as null
	if(z < 1 || (world.params["rustydream-session"] != "1" && world.params["rustydream-stations"] != "1"))
		return
	// The runtime moves the level's epoch: every ticket in flight that touched it is dropped,
	// and a later join returns null, which the callers already treat as the serial path.
	var/handle = RUNTIME_API("station_epoch")
	var/moved /*: num */ = RUSTG_CALL(handle)(z)
	log_world("Expedition: worker epoch of z[z] moved (reply [moved]).")
	if(hold_bulk)
		log_world("Expedition: bulk retirement of z[z] held until its station's region save answers.")
		return
	queue_bulk_retirement(z)

/// Queues level `z`'s bulk retirement in the runtime (region_retire.rs), when it is on (world param rustydream-region-retire=1).
/datum/system/expedition/proc/queue_bulk_retirement(z as num) as null
	if(z < 1 || world.params["rustydream-region-retire"] != "1")
		return
	// Bulk retirement (runtime/crates/bworld/src/region_retire.rs, BWORLD_REGION_RETIRE=1): the runtime detaches the
	// deck between slices and reclaims it in steps without running DM. The deck's teardown job waits for it
	// (region_retire_status()) instead of wiping, and wipes the ordinary way when the runtime refuses.
	var/retire = RUNTIME_API("region_retire")
	// Registries lose the deck's members in one pass, the rest keeping their order (as dematerializing does).
	// The member lists are made lazily, so they are declared here each time rather than once.
	var/declared = 0
	for(var/id in GLOB.registry_members)
		var/list/members = GLOB.registry_members[id]
		if(islist(members) && RUSTG_CALL(retire)("registry", members))
			declared++
	// External effects run in DM first: the merchants' accounts close the ordinary way. Player bodies were
	// evacuated by release_site(); each is protected, so one still labelled with this deck refuses the retirement.
	var/closed = 0
	var/protected = 0
	for(var/mob/M as anything in REGISTRY_COPY(REGISTRY_MOBS))
		if(mob_is_protected(M))
			protected += RUSTG_CALL(retire)("protect", M)
		else if(M.z == z && istype(M, /mob/living/simple_mob/humanoid/port_clerk))
			var/mob/living/simple_mob/humanoid/port_clerk/clerk = M
			if(clerk.till)
				own_clear(clerk, nameof(clerk.till), OWN_DELETE)
				closed++
	// The handle slot table (code/engine/refs/slots.dm) is declared, not emptied: the retirement writes the deck's entries
	// null and keeps their slots, which region_retire_accepted() frees once the runtime can no longer refuse. Nothing is
	// released before the answer, so a refusal leaves the deck whole for the ordinary wipe.
	// With the slot table, the variable that keys a datum's rows in the engine's other tables (the capability runtime records), and
	// the native handles a destroy releases (retired_native_release()): the entity, the heat body, a cable's power node, a pipe
	// machine's ports, and the reaction state a retired datum owns outside the level (`rx`: an object value is handed out when it is not
	// retired itself). The runtime hands their values out once, at acceptance, in the order declared here.
	var/slot_table = handle_data ? RUSTG_CALL(retire)("slots", handle_data, nameof(/datum::shared_cache_uid), nameof(/datum::vg_entity), \
		nameof(/atom::heat_body), nameof(/obj/structure/cable::power_entity), nameof(/obj/machinery/atmospherics::rust_pipe_port_ids), \
		nameof(/obj/machinery/atmospherics::rust_device_id), nameof(/obj/machinery/atmospherics::rust_device_ids), \
		nameof(/obj/machinery/atmospherics::rust_flow_entities), nameof(/datum::rx)) : 0
	var/datum/expedition_station/station = station_of_level(z)
	if(station)
		RUSTG_CALL(retire)("protect", station)
	var/queued /*: num */ = RUSTG_CALL(retire)("retire", z)
	log_world("Expedition: bulk retirement of z[z] queued (reply [queued]; [declared] registries declared, [protected] protected mobs, [closed] accounts closed, slot table declared [slot_table]).")

/// The runtime accepted the bulk retirement of level `z` (its status left "queued"): the handle slots it wrote null are freed
/// (with the per-slot rows the engine keeps, engine_forget_slot()), the rows keyed by the retired datums' shared_cache_uid are dropped
/// (engine_forget_keys()), and the reverse-index rows those slots left on objects
/// outside the deck are dropped. Returns the slots freed. Runs once per retirement: the runtime hands each list out once.
/datum/system/expedition/proc/region_retire_accepted(z as num, datum/expedition_teardown_job/job) as num
	if(world.params["rustydream-region-retire"] != "1")
		return 0
	var/retire = RUNTIME_API("region_retire")
	var/list/targets /*: list(/datum) */ = RUSTG_CALL(retire)("retired_targets", z, nameof(/datum::own_holder_ref))
	// list(slot positions, shared_cache_uids, entities, heat bodies, power nodes, pipe ports, device edges, N-edge device edges,
	// flow rows, reaction states), once (retire_level_workers() declares them)
	var/list/handed /*: list(list) */ = RUSTG_CALL(retire)("retired_slots", z, "keys")
	var/list/slots /*: list(num) */ = length(handed) >= 2 ? handed[1] : null
	var/list/uids /*: list(text) */ = length(handed) >= 2 ? handed[2] : null
	var/rows = 0
	var/adopted = 0
	var/states = 0
	var/live_activations = 0
	if(length(slots) && length(targets))
		var/alist/gone = alist()
		for(var/id in slots)
			gone[id] = TRUE
		for(var/datum/target as anything in targets)
			rows += rel_drop_source_rows(target, gone)
			if(!target?.own_holder_ref || !gone[target.own_holder_ref] || QDELETED(target))
				continue
			// The original owner cannot run its destructor. Move its remaining
			// children before slot reuse, keeping evacuated world atoms in place.
			own_unstamp(target)
			if(!isatom(target) || istype(target, /area/generated_station))
				rel_add(job, nameof(job.retired_children), target)
				adopted++
	// The retired members of the adjacency index (tables, windows, catwalks): their handles name the slots about to be freed, so they leave
	// the index before the slots are reused (a held recompute would otherwise read the slot's next datum).
	var/alist/retired_slots = alist()
	for(var/id in slots)
		retired_slots[id] = TRUE
	var/adjacency_dropped = adjacency_forget_slots(retired_slots)
	var/freed = 0
	for(var/id in slots)
		if(engine_forget_slot(id))
			freed++
	// The deck's pending draws go in one step (their entries name retired atoms, which read null now).
	var/draws_dropped = draw_forget_level(z)
	// The proximity grid's rows of the deck's tracked things (on_destroy()'s member_leave() never ran) and its emptied cells, in one step.
	var/cells_dropped = SSproximity.forget_level(z)
	var/records_before = length(GLOB.capability_runtime_records)
	for(var/uid in uids)
		engine_forget_keys(0, uid)
	var/records = records_before - length(GLOB.capability_runtime_records)
	// A reaction state only its owner names (`rx`) and kept outside the level: its owner retired, so it ends as rx_teardown() ends it.
	if(length(handed) >= 10)
		for(var/datum/rx_state/S in handed[10])
			live_activations += rx_forget_retired(S)
			states++
	var/native = length(handed) >= 9 ? retired_native_release(handed[3], handed[4], handed[5], handed[6], handed[7] + handed[8], handed[9]) : "no native handles handed out"
	// Heat edges declared by retired activations: the record is indexed outside the level, so it outlived them (heat_entries.dm).
	var/heat_edges = heat_entries_forget_retired()
	log_world("Expedition: bulk retirement of z[z] accepted: [freed] of [length(slots)] handle slots freed, [draws_dropped] pending draws of the deck dropped, [cells_dropped] proximity cells of the deck dropped, [adjacency_dropped] adjacency members of the deck dropped, [records] capability records of [length(uids)] retired keys ended, [rows] reverse-index rows dropped on [length(targets)] outside objects, [adopted] children moved to teardown; [native]; [heat_edges] heat edges of retired activations ended; [states] reaction states of retired datums ended ([live_activations] live activations dropped with them).")
	return freed

/// The native side of a retirement: what the retired objects' destroys would have released at the end of their batch (batch_flush(),
/// the one path), by handle, since the objects themselves are gone: their pipe ports (gas discarded with the level) and the port
/// datums, their pipe machines' device edges and flow rows, their cables' power nodes, their heat bodies and their entities. A device
/// edge bound to its machine's own entity (rust_device_binds_self()) is one of `entities`: its handle is freed with them, once.
/// Returns a summary for the log.
/datum/system/expedition/proc/retired_native_release(list/entities /*: list(num) */, list/heat_bodies /*: list(num) */, list/power_nodes /*: list(num) */, list/pipe_ports /*: list(num) */, list/devices /*: list(num) */ = null, list/flows /*: list(num) */ = null) as text
	var/datum/destroy_batch/batch = new
	var/alist/own_entities = alist()
	for(var/entity in entities)
		own_entities[entity] = TRUE
	for(var/device in devices)
		LAZYADD(batch.remove_pipe_devices, device)
		if(!own_entities[device])
			batch.unbind_entities += device
	for(var/flow in flows)
		batch.unbind_entities += flow
	for(var/port in pipe_ports)
		batch.remove_pipe_ports += port
		batch.remove_pipe_ports += 0
		batch.free_pipe_ports += port
	for(var/node in power_nodes)
		batch.unbind_power_nodes += node
		batch.unbind_entities += node
	for(var/handle in heat_bodies)
		batch.drop_heat_bodies += handle
	for(var/entity in entities)
		batch.unbind_entities += entity
	batch_flush(batch)
	return "native release: [length(entities)] entities, [length(heat_bodies)] heat bodies, [length(power_nodes)] power nodes, [length(pipe_ports)] pipe ports, [length(devices)] device edges, [length(flows)] flow rows"

/// The runtime's bulk retirement state of level `z`: "off" or "none" when none was asked, else "queued",
/// "reclaiming ...", "refused: <reasons>" or "reusable: ..." (region_retire.rs).
/datum/system/expedition/proc/region_retire_status(z as num) as text
	if(world.params["rustydream-region-retire"] != "1")
		return "off"
	var/handle = RUNTIME_API("region_retire")
	var/status /*: text */ = RUSTG_CALL(handle)("status", z)
	return status

// ---- Saving and restoring a station's region (generated_station_regions.md phase 7; runtime/crates/bworld/src/region_persist.rs) ----
//
// The runtime saves one region (a level's turfs, everything on them and what only they hold, its suspended work) to
// $BWORLD_REGION_SAVES/<name>.rdr and restores it onto fresh levels, re-binding references to the world by identity or locator. Off by
// default: the world param rustydream-region-persist=1 with BWORLD_REGION_PERSIST=1 and BWORLD_REGION_SAVES in the runtime's
// environment. Under BYOND (DreamDaemon) none of it exists: every call below refuses, logged, and nothing is written.

/// Why region persistence cannot run in this world, or null when it can.
/datum/system/expedition/proc/region_persist_refusal() as text|null
	if(world.params["rustydream-session"] != "1" && world.params["rustydream-stations"] != "1")
		return "region persistence needs the RustyDream runtime (not available under BYOND)"
	if(world.params["rustydream-region-persist"] != "1")
		return "region persistence is off (world param rustydream-region-persist=1)"
	return null

/// TRUE when `name` can name a save file: 1-50 letters, digits, "-" and "_" (the runtime's rule, region_persist.rs save_path()).
/datum/system/expedition/proc/region_save_name_ok(name) as num
	if(!istext(name) || !length(name) || length(name) > 50)
		return FALSE
	for(var/i in 1 to length(name))
		var/c = text2ascii(name, i)
		if(!((c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c == 45 || c == 95))
			return FALSE
	return TRUE

/// Queues a save of the region of `levels` (a station's decks, saved as one region) under `name`; 1 when queued. The runtime groups the
/// levels for the save only and writes the file under data/expedition_stations/ (BWORLD_REGION_SAVES overrides it), keeping the newest 8.
/datum/system/expedition/proc/region_save(list/levels, name as text) as num
	if(region_persist_refusal() || !region_save_name_ok(name) || !length(levels))
		return 0
	var/handle = RUNTIME_API("region_retire")
	var/queued /*: num */ = RUSTG_CALL(handle)("save", levels[1], name, levels.Copy())
	return queued

/// Queues a restore of save `name` onto the fresh `levels` (one per saved deck, in deck order; grouped for the restore); 1 when queued.
/// A save is taken as its station is released (release_site(save_as =)), so the restore is the runtime's "released" one: the references the
/// world held to the station (registry rows, an area's lists, queues) ended with the release and are not put back, and what the station
/// named that the world has freed since reads null. The runtime counts both in its answer ("N externals unbound, N obligations not
/// re-bound") and traces each kind.
/datum/system/expedition/proc/region_restore(name as text, list/levels) as num
	if(region_persist_refusal() || !region_save_name_ok(name) || !length(levels))
		return 0
	var/handle = RUNTIME_API("region_retire")
	var/queued /*: num */ = RUSTG_CALL(handle)("restore", name, levels[1], levels.Copy(), "released")
	return queued

/// The runtime's last answer for save `name`: "off", "none", "queued", "saved: ...", "restored: ...", "refused: <reasons>" or "failed: ...".
/datum/system/expedition/proc/region_persist_status(name as text) as text
	if(region_persist_refusal() || !region_save_name_ok(name))
		return "off"
	var/handle = RUNTIME_API("region_retire")
	var/status /*: text */ = RUSTG_CALL(handle)("persist_status", name)
	return status

/// Asks for `station`'s region to be saved under `name` as it is released (release_site(save_as =)). TRUE when the runtime queued it.
/// Only a closing station is saved (admission ended, inbound flights failed, protected occupants evacuated); every deck is in the one
/// save (the runtime groups the decks into one region for it). Refused, logged and recorded in `station.save_result` otherwise; nothing
/// of the station is changed by a refusal.
/datum/system/expedition/proc/save_station(datum/expedition_station/station, name as text) as num
	station.save_as = name
	var/why /*: text|null */ = region_persist_refusal()
	if(!why && !region_save_name_ok(name))
		why = "bad save name [name] (1-50 letters, digits, - and _)"
	if(!why && station.state != EXP_STATION_CLOSING)
		why = "the station is [station.state_name(station.state)] (a save is taken once it is closing)"
	if(!why && !length(station.levels))
		why = "the station holds no level"
	if(!why && length(protected_mobs_on(station.levels)))
		why = "a protected mob is still aboard"
	if(!why && !region_save(station.levels, name))
		why = "the runtime did not queue the save"
	if(why)
		station.save_result = "refused: [why]"
		log_world("Expedition: station #[station.serial] levels [json_encode(station.levels || list())] region save '[name]' refused: [why].")
		return FALSE
	station.save_result = "queued"
	log_world("Expedition: station #[station.serial] region save '[name]' of levels [json_encode(station.levels)] queued; its teardown waits for the answer.")
	return TRUE

/// Restores save `name` (a station of `decks` decks saved by release_site(save_as =)) onto fresh levels reserved for a new station,
/// which stays BUILDING with `restored_from` set. Returns that station, or null (refused, logged, nothing reserved). The runtime answers
/// between slices (restore_answer()): on a refusal or failure nothing was made and the reservation returns to the pool. A deck count that
/// does not match the save is refused by the runtime.
///
/// What a restore does not rebind (a design not yet made, so the station is never published): the deck's site and flight destination,
/// the engine's per-slot and per-key tables of the restored datums (their handle slots and shared_cache_uid name the old station's),
/// their native handles (entities, heat bodies, power nodes, pipe ports: released with the old station) and numeric level fields.
/datum/system/expedition/proc/restore_station(name as text, decks = 1 as num) as /datum/expedition_station
	var/why /*: text|null */ = region_persist_refusal()
	if(!why && !region_save_name_ok(name))
		why = "bad save name [name]"
	if(!why && region_retire_status(1) == "off")
		why = "restoring an inspection deck requires native retirement"
	if(!why && decks < 1)
		why = "a station of [decks] decks"
	var/datum/expedition_station/station = why ? null : reserve_station(decks, FALSE)
	if(!why && !station)
		why = "no level could be reserved"
	var/list/levels = list()
	while(!why && length(levels) < decks)
		var/z = station_level_now(station)
		if(!z)
			why = "a reserved level could not be had"
			break
		levels += z
	if(station)
		station.growing = FALSE
		for(var/z in levels)
			LAZYADD(station.levels, z)
	if(!why)
		station.restored_from = name
		station.enter(EXP_STATION_BUILDING, "restoring region save '[name]'")
		if(!region_restore(name, levels))
			why = "the runtime did not queue the restore onto [json_encode(levels)]"
	if(why)
		log_world("Expedition: restore of region save '[name]' refused: [why].")
		if(station)
			station.restore_result = "refused: [why]"
			end_restored_station(station, why)
		return null
	station.restore_result = "queued"
	log_world("Expedition: station #[station.serial] restoring region save '[name]' onto [json_encode(levels)] ([expedition_levels_contiguous(station.levels) ? "" : "levels not contiguous; "]pool [json_encode(free_z)]).")
	after(src, 1 DECISECONDS, PROC_REF(restore_answer), with = list(station))
	return station

/// The runtime's answer to a restore: polled each decisecond while queued. A refusal or failure retires the station (nothing was made).
/datum/system/expedition/proc/restore_answer(datum/expedition_station/station) as null
	if(QDELETED(station) || station.state != EXP_STATION_BUILDING)
		return
	var/status /*: text */ = region_persist_status(station.restored_from)
	if(status == "queued")
		after(src, 1 DECISECONDS, PROC_REF(restore_answer), with = list(station))
		return
	station.restore_result = status
	if(copytext(status, 1, 10) == "restored:")
		log_world("Expedition: station #[station.serial] levels [json_encode(station.levels)] restored from '[station.restored_from]': [status]. Not published: its deck site, flight destination, engine slots and native handles are not rebound.")
		return
	log_world("Expedition: station #[station.serial] restore of '[station.restored_from]' not done: [status].")
	end_restored_station(station, "restore [status]")

/// An unpublished inspection copy never acquired the original station's native resources.
/// Do not run destructors on borrowed ids, even when bulk retirement refuses. Keep the
/// reservation until the runtime has discarded every deck and the substrate is clean.
/datum/system/expedition/proc/end_restored_station(datum/expedition_station/station, why as text, made = FALSE as num) as num
	if(station.state == EXP_STATION_CLOSING)
		return FALSE
	station.enter(EXP_STATION_CLOSING, why)
	if(!made)
		station.enter(EXP_STATION_DETACHED)
		return reclaim_station(station)
	if(!station.restored_from || length(protected_mobs_on(station.levels)))
		log_world("Expedition: refusing inspection retirement for #[station.serial] ([why]).")
		return FALSE
	var/retire = RUNTIME_API("region_retire")
	RUSTG_CALL(retire)("protect", station)
	for(var/level in station.levels)
		relation_drop_z(level)
		if(!RUSTG_CALL(retire)("retire", level))
			log_world("Expedition: could not queue inspection retirement z[level].")
			return FALSE
	after(src, 1 DECISECONDS, PROC_REF(inspection_retired), with = list(station))
	return TRUE

/datum/system/expedition/proc/inspection_retired(datum/expedition_station/station) as null
	if(!station || station.state != EXP_STATION_CLOSING)
		return
	for(var/level in station.levels)
		var/status = region_retire_status(level)
		if(status == "queued" || copytext(status, 1, 11) == "reclaiming")
			after(src, 1 DECISECONDS, PROC_REF(inspection_retired), with = list(station))
			return
		if(copytext(status, 1, 9) != "reusable")
			log_world("Expedition: inspection deck z[level] quarantined: [status].")
			return
	var/retire = RUNTIME_API("region_retire")
	for(var/level in station.levels)
		// Only actual slot table entries are ours to release. Saved scalar ids
		// (power, heat, pipes, shared keys) belong to the pre-save incarnation.
		var/list/slots = RUSTG_CALL(retire)("retired_slots", level)
		for(var/id in slots)
			engine_forget_slot(id)
		draw_forget_level(level)
		SSproximity.forget_level(level)
	reset_inspection_deck(station, 1)

/datum/system/expedition/proc/reset_inspection_deck(datum/expedition_station/station, deck as num) as null
	if(deck <= length(station.levels))
		var/level = station.levels[deck]
		if(!wipe_z_async(level, PROC_REF(reset_inspection_deck), list(station, deck + 1)))
			log_world("Expedition: inspection deck z[level] could not be reset.")
		return
	station.enter(EXP_STATION_DETACHED)
	reclaim_station(station)

/datum/system/expedition/proc/record_trade(sku as text, quantity as num) as null
	if(!freight_balance)
		freight_balance = list()
	freight_balance[sku] = clamp((freight_balance[sku] || 0) + quantity, -10, 10)

/datum/system/expedition/proc/freight_factor(sku as text) as num
	return 1 + (freight_balance?[sku] || 0) * 0.03

/// A level's port can take part in a sale: its deck is published and its station is not being retired.
/datum/system/expedition/proc/port_open(z as num) as num
	var/datum/expedition_site/port = site_on_level(z)
	if(!port || port.status >= EXP_STATUS_EXPIRED)
		return FALSE
	var/datum/expedition_station/station = station_of_level(z)
	return !station || station.state == EXP_STATION_ACTIVE

/// Prefer paid redistribution of an existing surplus to outside fabrication.
///
/// One sale, both halves or neither: the product and its destination are picked and checked,
/// both ports must be open, the funds move through the account boundary, and custody moves
/// last. A step that fails after the funds moved reverses them, so the buyer is never charged
/// for a product that stayed behind and the seller never loses one unpaid. The window, the
/// price memory and the log are published only after the commit.
/datum/system/expedition/proc/source_freight(mob/living/simple_mob/humanoid/port_clerk/buyer, sku as text, obj/structure/port_display/destination) as num
	if(!buyer || QDELETED(destination) || !port_open(get_z(destination)))
		return FALSE
	for(var/key in sites)
		var/datum/expedition_site/port = sites[key]
		var/mob/living/simple_mob/humanoid/port_clerk/seller = port.station_defense?.merchant
		if(!seller || seller == buyer || seller.stat || seller.offline || !seller.prices[sku] || !seller.stockroom())
			continue
		if(!port_open(port.z_level))
			continue
		var/list/counts = seller.stock_counts()
		if(counts[workplace_supply_type(sku)] < 2)
			continue
		var/obj/item/product = seller.find_stock(sku)
		if(!product || !istype(product.loc, /obj/structure/port_display))
			continue
		var/obj/structure/port_display/source = product.loc
		if(source == destination)
			continue
		var/cost = max(1, round(seller.prices[sku] * freight_factor(sku) * 0.65))
		if(cost >= buyer.prices[sku] || !transfer_account_funds(buyer.till, seller.till, cost, "Interstation freight", sku))
			continue
		// The payment's notices have run: the product, both shelves and both ports are checked again.
		var/failure
		if(QDELETED(product) || product.loc != source)
			failure = "the product left its shelf"
		else if(QDELETED(destination) || !port_open(get_z(destination)))
			failure = "the destination closed"
		else if(!port_open(port.z_level))
			failure = "the seller's port closed"
		if(!failure)
			own_take_member(source, nameof(source.goods), product)
			product.forceMove(destination)
			if(QDELETED(product) || product.loc != destination)
				failure = "the product could not be delivered"
				if(!QDELETED(product) && !QDELETED(source))
					product.forceMove(source)
					rel_add(source, nameof(source.goods), product)
		if(failure)
			var/reversed = transfer_account_funds(seller.till, buyer.till, cost, "Reversal: Interstation freight", sku)
			log_world("Expedition freight: [sku] from z[port.z_level] not delivered ([failure]); [cost] credits [reversed ? "returned to the buyer" : "COULD NOT BE RETURNED to the buyer"].")
			continue
		rel_add(destination, nameof(destination.goods), product)
		SStgui.update_uis(seller)
		log_world("Expedition freight: [sku] from [seller.z] to [buyer.z] for [cost] credits.")
		return TRUE
	return FALSE

/// Contracts have immutable published terms. Never instantiate mission datums per UI frame.
/datum/system/expedition/proc/contract_board() as /list /*returns: list(list(text = text|num))*/
	var/static/list/board
	if(!board)
		board = list()
		for(var/mission_type in GLOB.expedition_mission_types)
			var/datum/expedition_mission/M = new mission_type()
			board += list(list("title" = M.name, "briefing" = M.desc, "base" = M.reward_cash, "medium" = M.quote_reward(EXP_DIFF_MED), "high" = M.quote_reward(EXP_DIFF_HIGH)))
			qdel(M)
	return board

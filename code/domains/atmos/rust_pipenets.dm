/// Rust budget group numbers: the devices of one filter or mixer share a group.
SERIAL_DEF(rust_budget_group, 1, FALSE)

/datum/system/air
	/// Pipe region gas handle -> its /datum/pipe_network wrapper (numeric keys).
	var/alist/rust_pipe_region_networks = alist() //: alist(num = /datum/pipe_network)
	/// Pipes' temporary mixtures that a commit's binds replaced: destroyed as one batch when the commit ends (about 11,000 at boot).
	var/list/rust_pipe_replaced_air //: list(/datum/gas_mixture)
	/// Topology changed since the last vg_pipe_commit().
	var/rust_pipe_topology_dirty = FALSE as num
	/// Registered device edges (M2, simulation.md §5), for the step's early out.
	var/rust_pipe_device_count = 0 as num
	/// Port handles a dock holds paired now (vg_pipe_dock_ends()): such an end is joined across the seam, not open.
	var/alist/rust_dock_ports = alist() //: alist(num = num)

/// One physical gas port of a pipe machine: a World entity (its handle is
/// the port's identity in Rust), found again through SSvg's entity table.
/datum/pipe_port
	var/obj/machinery/atmospherics/machine
	/// The machine's port index (rust_pipe_port_ids).
	var/index //: num|null
	var/handle = 0 as num

CAPABILITIES(/datum/pipe_port)
	ref_one(nameof(machine))

/datum/pipe_port/New(obj/machinery/atmospherics/machine, index as num)
	..()
	rel_set(src, nameof(machine), machine)
	src.index = index
	handle = SSvg.bind_datum(src)

/datum/pipe_port/lifecycle_unbind()
	. = ..()
	if(handle)
		SSvg.unbind_datum(src, handle)
		handle = 0

/// The live port behind `handle`, or null.
/proc/rust_pipe_port_of(handle as num) as /datum/pipe_port
	var/datum/pipe_port/port = SSvg.entity_lookup(handle)
	return (istype(port) && port.handle == handle) ? port : null

/// A new port for `machine`'s `index`; returns its handle.
/proc/rust_new_pipe_port(obj/machinery/atmospherics/machine, index as num) as num
	var/datum/pipe_port/port = new(machine, index)
	return port.handle

/// Frees the port behind `handle` (after Rust has removed it).
/proc/rust_free_pipe_port(handle as num) as null
	spent(rust_pipe_port_of(handle))

/// An entity handle's World slot index (a component's entity-index field).
/proc/vg_entity_index(handle as num) as num
	return (handle - 1) & VG_ENTITY_INDEX_MASK

/obj/machinery/atmospherics
	/// This machine's physical gas ports, by index: /datum/pipe_port entity handles. Rust owns connectivity.
	var/list/rust_pipe_port_ids //: list(null|num)
	/// Only components without a pre-existing gas slot (valves/connectors) use this: port
	/// index (text) -> the private mixture this machine owns until Rust binds the port.
	var/list/datum/gas_mixture/rust_unbound_port_air

	/// M2: this machine's (one) device edge, an entity handle bound to this
	/// machine (SSvg.bind_datum()), or 0 if it has none
	/// registered. Single-edge devices (pump, volume pump, passive gate,
	/// vent pump, vent scrubber) use this; a multi-port device (filter,
	/// mixer) uses `rust_device_ids`/the `_n` procs below instead.
	var/rust_device_id = 0 as num
	/// The budget group this machine's filter / mixer legs share (rust_set_budget_leg()); 0 until it has one.
	var/rust_budget_group = 0 as num //: num
	/// A multi-port device's (filter, mixer) device edges, one per named
	/// slot (an arbitrary string key the caller picks, e.g. "filtered"/
	/// "clean", or "a"/"b") -- the N-edges-per-machine extension of
	/// `rust_device_id` (`rust_set_device_n()` and friends, below).
	var/list/rust_device_ids //: list(num)
	/// Per slot, that edge's `DeviceFlow` row entity (a budget leg).
	var/list/rust_flow_entities //: list(text = null|num)

CAPABILITIES(/obj/machinery/atmospherics)
	configure(movable_motion(unacidable = TRUE))
	setup(PROC_REF(settle_pipe_color), early = TRUE) // before the chain: the root then sees no mapper colour to apply and take off again
	configure(uses_power(idle = 0, active = 0, channel = ENVIRON))
	blast_contents() // a ventcrawler in the pipes takes the full blast
	ref_one(nameof(node1))
	ref_one(nameof(node2))
	owns_many(nameof(rust_unbound_port_air), /datum/gas_mixture)
	op("fit_material", stack(/obj/item/stack/material, 1), label("Fit engineered material"), wait(0), when_proc(PROC_REF(material_fittable)),
		needs(req(PROC_REF(no_shell))), then(PROC_REF(material_fitted)))
	// a pipe painter used on anything it cannot paint does nothing (its own op paints a pipe, a tier above)
	op("painter", item(/obj/item/pipe_painter), wait(0), then(PROC_REF(painter_swallowed)))
	param(nameof(dir), pos = 1, overrides = TRUE)

/obj/machinery/atmospherics/proc/rust_pipe_port_count() as num
	return 0

/obj/machinery/atmospherics/proc/rust_pipe_port_node(index as num) as /obj/machinery/atmospherics
	return null

/obj/machinery/atmospherics/proc/rust_pipe_port_neighbors(index as num) as /list /*returns: list(/obj/machinery/atmospherics)*/
	var/obj/machinery/atmospherics/node = rust_pipe_port_node(index)
	return node ? list(node) : null

/obj/machinery/atmospherics/proc/rust_pipe_port_air(index as num) as /datum/gas_mixture
	var/datum/gas_mixture/air = rust_unbound_port_air?["[index]"]
	if(!air)
		air = new(max(rust_pipe_port_volume(index), 1))
		rel_add(src, nameof(rust_unbound_port_air), air, "[index]")
	return air

/// Whether port `index` joins the boot upsert (setup_rust_pipenets()): a port with air.
/obj/machinery/atmospherics/proc/rust_pipe_port_present(index) as num
	return !!rust_pipe_port_air(index)

/// The gas port `index` brings to its region at the boot upsert: its air, or null for none (Rust then starts the port empty, at TCMB, as an empty
/// mixture would).
/obj/machinery/atmospherics/proc/rust_pipe_port_seed_air(index as num) as /datum/gas_mixture
	return rust_pipe_port_air(index)

/obj/machinery/atmospherics/proc/rust_pipe_port_volume(index as num) as num
	return 0

/// The directions port `index` opens to (NORTH/SOUTH/EAST/WEST bits), or 0 when it opens to no neighbouring turf (a device's own
/// side, a tank's connector): only a port that opens to a face can meet a pipe across a dock seam.
/// Port placement (local_grids.md "Dock transaction and services", Pipes): the port's turf and this socket are registered with the port
/// itself (vg_pipe_upsert), so Rust keeps them on the port's node and the dock transaction finds and pairs the pipe ends on a docked face
/// from that one record.
/obj/machinery/atmospherics/proc/rust_pipe_port_dirs(index as num) as num
	return 0

/// Port `index`'s socket as the pipe network keeps it (verdigris/domains/gas/src/dock.rs, Socket::pack): the directions it opens to (an UP
/// or DOWN end on its own bit: it pairs across a vertical seam link, a page over its page one deck down), its piping layer and its family
/// (connect_types). 0 for a port that opens nowhere.
/obj/machinery/atmospherics/proc/rust_pipe_port_socket(index as num) as num
	var/all_dirs = rust_pipe_port_dirs(index)
	var/dirs = all_dirs & (NORTH|SOUTH|EAST|WEST)
	var/vertical = ((all_dirs & UP) ? VG_PIPE_SOCKET_UP : 0) | ((all_dirs & DOWN) ? VG_PIPE_SOCKET_DOWN : 0)
	if(!dirs && !vertical)
		return 0
	return VG_PIPE_SOCKET_PLACED | dirs | vertical | ((piping_layer & 7) << VG_PIPE_SOCKET_LAYER_SHIFT) | ((connect_types & 63) << VG_PIPE_SOCKET_FAMILY_SHIFT)

/obj/machinery/atmospherics/proc/rust_pipe_port_network(index /*: num */) as /datum/pipe_network
	return null

/obj/machinery/atmospherics/proc/rust_pipe_port_index_for_neighbor(obj/machinery/atmospherics/neighbor) as num
	for(var/index = 1 to rust_pipe_port_count())
		if(rust_pipe_port_node(index) == neighbor)
			return index
	return 0

/obj/machinery/atmospherics/proc/rust_pipe_internal_edges() as /list /*returns: list(num)*/
	return null

/obj/machinery/atmospherics/proc/rust_bind_pipe_port(index as num, datum/pipe_network/network, datum/gas_mixture/network_air) as num
	var/datum/gas_mixture/old_air = rust_unbound_port_air?["[index]"]
	if(old_air && old_air != network_air)
		rel_add(src, nameof(rust_unbound_port_air), null, "[index]")
	return FALSE

/obj/machinery/atmospherics/proc/rust_allocate_pipe_ports() as null
	var/port_count = rust_pipe_port_count()
	if(port_count <= 0)
		return
	if(!rust_pipe_port_ids)
		rust_pipe_port_ids = list()
	if(length(rust_pipe_port_ids) < port_count)
		rust_pipe_port_ids.len = port_count
	for(var/index = 1 to port_count)
		if(index <= length(rust_pipe_port_ids) && rust_pipe_port_ids[index])
			continue
		var/port_id = rust_new_pipe_port(src, index) // a numeric Rust port id, not an entity
		rust_pipe_port_ids[index] = port_id

/obj/machinery/atmospherics/proc/rust_register_pipe_topology(commit = TRUE as num) as null
	rust_allocate_pipe_ports()
	rust_register_pipe_port_data()
	rust_register_pipe_edges()
	if(GLOB.heat_edge_records_of[src])
		heat_entries_complete(src) // its heat entries that name a port (HEAT_PORT(i)) can be made now
	if(commit && !SSexplosions.is_bulk_resolving())
		SSair.rust_commit_pending_pipenets()

/// Queue authoritative port records without publishing any edges. Bulk graph
/// construction must publish every endpoint before it queues connectivity.
/obj/machinery/atmospherics/proc/rust_register_pipe_port_data() as null
	var/turf/site = get_turf(src)
	for(var/index = 1 to rust_pipe_port_count())
		var/datum/gas_mixture/port_air = rust_pipe_port_air(index)
		if(port_air)
			SSair.rust_queue_pipe_operation(RUST_PIPE_OP_UPSERT, rust_pipe_port_ids[index], port_air, rust_pipe_port_volume(index), site, rust_pipe_port_socket(index))

/// Queue physical and internal connectivity after all referenced ports exist.
/obj/machinery/atmospherics/proc/rust_register_pipe_edges() as null
	for(var/index = 1 to rust_pipe_port_count())
		for(var/obj/machinery/atmospherics/neighbor as anything in rust_pipe_port_neighbors(index))
			if(!neighbor)
				continue
			var/neighbor_index = neighbor.rust_pipe_port_index_for_neighbor(src)
			if(neighbor_index && neighbor.rust_pipe_port_ids && neighbor_index <= length(neighbor.rust_pipe_port_ids))
				SSair.rust_queue_pipe_operation(RUST_PIPE_OP_CONNECT, rust_pipe_port_ids[index], neighbor.rust_pipe_port_ids[neighbor_index])
	var/list/internal_edges /*: list(num) */ = rust_pipe_internal_edges()
	for(var/edge_index = 1, edge_index < length(internal_edges), edge_index += 2)
		SSair.rust_queue_pipe_operation(RUST_PIPE_OP_CONNECT, rust_pipe_port_ids[internal_edges[edge_index]], rust_pipe_port_ids[internal_edges[edge_index + 1]])

/obj/machinery/atmospherics/proc/rust_set_physical_edges(enabled, commit = TRUE as num) as null
	if(!length(rust_pipe_port_ids))
		return
	for(var/index = 1 to rust_pipe_port_count())
		for(var/obj/machinery/atmospherics/neighbor as anything in rust_pipe_port_neighbors(index))
			if(!neighbor)
				continue
			var/neighbor_index = neighbor.rust_pipe_port_index_for_neighbor(src)
			if(!neighbor_index || !length(neighbor.rust_pipe_port_ids))
				continue
			SSair.rust_queue_pipe_operation(enabled ? RUST_PIPE_OP_CONNECT : RUST_PIPE_OP_DISCONNECT, rust_pipe_port_ids[index], neighbor.rust_pipe_port_ids[neighbor_index])
	if(commit)
		SSair.rust_commit_pending_pipenets()

/obj/machinery/atmospherics/proc/rust_rewire_internal_ports(list/old_edges /*: list(num) */, list/new_edges /*: list(num) */) as null
	// Map-loaded valves establish state during Initialize(), before SSair assigns
	// stable ports. setup_rust_pipenets() publishes that final state later.
	if(!length(rust_pipe_port_ids))
		return
	for(var/edge_index = 1, edge_index < length(old_edges), edge_index += 2)
		SSair.rust_queue_pipe_operation(RUST_PIPE_OP_DISCONNECT, rust_pipe_port_ids[old_edges[edge_index]], rust_pipe_port_ids[old_edges[edge_index + 1]])
	for(var/edge_index = 1, edge_index < length(new_edges), edge_index += 2)
		SSair.rust_queue_pipe_operation(RUST_PIPE_OP_CONNECT, rust_pipe_port_ids[new_edges[edge_index]], rust_pipe_port_ids[new_edges[edge_index + 1]])
	if(!SSexplosions.is_bulk_resolving())
		SSair.rust_commit_pending_pipenets()

/obj/machinery/atmospherics/proc/rust_unregister_pipe_topology() as null
	rust_unregister_device()
	rust_unregister_all_devices_n()
	for(var/index = 1 to length(rust_pipe_port_ids))
		var/port_id = rust_pipe_port_ids[index]
		var/port_volume = rust_pipe_port_volume(index)
		var/turf/open/release_turf = get_turf(src)
		var/release_to = port_volume > 0 && release_turf?.turf_air() ? release_turf.turf_air() : 0
		// Batched destroy: one removal call for the whole doomed set (init_and_turfs.md §4.4).
		if(pipe_port_remove(src, port_id, release_to))
			continue
		if(release_to)
			SSair?.rust_queue_pipe_operation(RUST_PIPE_OP_REMOVE_TO_MIXTURE, port_id, release_to, release_turf.turf_air().return_volume())
		else
			SSair?.rust_queue_pipe_operation(RUST_PIPE_OP_REMOVE, port_id)
		rust_free_pipe_port(port_id)
	rust_pipe_port_ids = null
	if(SSair && !SSexplosions.is_bulk_resolving())
		SSair.rust_commit_pending_pipenets()

/// Drop this compatibility membership without attempting to destroy a
/// Rust-owned region wrapper. The topology commit is the sole wrapper owner.
/obj/machinery/atmospherics/proc/rust_release_network_wrapper(datum/pipe_network/network) as null
	if(!network || QDELETED(network))
		return
	if(network.rust_authoritative)
		rel_remove(network, nameof(network.normal_members), src)
		return
	spent(network)

/// One topology edit (RUST_PIPE_OP_*), applied to the Rust network now;
/// rust_commit_pending_pipenets() commits the batch and rebuilds wrappers.
/// `first`/`second` are port handles (REMOVE_TO_MIXTURE: port, mixture handle). UPSERT also takes the port's turf `site` and its `socket`
/// (rust_pipe_port_socket()): the port's placement, registered with it.
/datum/system/air/proc/rust_queue_pipe_operation(opcode as num, first as num, second = 0 as num, volume = 0 as num, turf/site = null, socket = 0 as num) as null
	rust_pipe_topology_dirty = TRUE
	switch(opcode)
		if(RUST_PIPE_OP_UPSERT)
			vg_pipe_upsert(first, second, volume, site?.x || 0, site?.y || 0, site?.z || 0, socket)
		if(RUST_PIPE_OP_REMOVE)
			vg_pipe_remove(first, 0)
		if(RUST_PIPE_OP_CONNECT)
			vg_pipe_connect(first, second)
		if(RUST_PIPE_OP_DISCONNECT)
			vg_pipe_disconnect(first, second)
		if(RUST_PIPE_OP_CLEAR)
			vg_pipe_clear()
		if(RUST_PIPE_OP_REMOVE_TO_MIXTURE)
			vg_pipe_remove(first, second)

/datum/system/air/proc/rust_commit_pending_pipenets() as null
	if(!rust_pipe_topology_dirty)
		return
	// Inside a batched destroy the topology commits once, after the batch's
	// one port removal call (batch_flush()).
	if(batch_defer_pipe_commit() || SSexplosions?.defers_pipe_publication())
		return
	rust_pipe_topology_dirty = FALSE
	rust_apply_pipe_commit()

// ---- Docked pipe ends (local_grids.md "Dock transaction and services", Pipes) ----

/// A dock transaction paired or split pipe ends, or held or restored an edge across a docked face, outside a DM commit
/// (NATIVE_NOTICE_PIPE_DOCK): Rust has already moved the regions at its barrier; the wrappers follow now, then the ends' leak state.
/datum/system/air/proc/rust_pipe_dock_changed() as null
	rust_pipe_topology_dirty = TRUE
	rust_commit_pending_pipenets()
	var/list/joined /*: list(num) */ = vg_pipe_dock_ends()
	log_world("PIPE_DOCK notice at [world.time]: [length(joined)] joined ends")
	rust_apply_dock_ends(joined)

/// Takes the dock-paired port handles `ports` as the joined set: each machine whose port joined or left it re-reads whether that end
/// is open (rust_dock_end_changed()). Logs every end that changed.
/datum/system/air/proc/rust_apply_dock_ends(list/ports /*: list(num) */) as null
	var/alist/now /*: alist(num = num) */ = alist()
	for(var/port in ports)
		now[port] = TRUE
	var/alist/before = rust_dock_ports || alist()
	rust_dock_ports = now
	var/list/changed /*: list(num) */ = list()
	for(var/port in before)
		if(!now[port])
			changed += port
	for(var/port in now)
		if(!before[port])
			changed += port
	for(var/port in changed)
		var/datum/pipe_port/dock_port = rust_pipe_port_of(port)
		var/obj/machinery/atmospherics/machine = dock_port?.machine
		log_world("PIPE_DOCK: port [port] [now[port] ? "paired" : "split"] ([machine ? "[machine.type] at [machine.x],[machine.y],[machine.z] port [dock_port.index]" : "no machine"])")
		if(machine && !QDELETED(machine))
			machine.rust_dock_end_changed(dock_port.index)

/// Whether port `index` is joined to a pipe end across a dock seam now.
/obj/machinery/atmospherics/proc/rust_dock_joined(index = 1 as num) as num
	var/port /*: num|null */ = index <= length(rust_pipe_port_ids) ? rust_pipe_port_ids[index] : 0
	return port && SSair?.rust_dock_ports?[port] ? TRUE : FALSE

/// Port `index` was paired across a dock seam, or split from it.
/obj/machinery/atmospherics/proc/rust_dock_end_changed(index as num) as null
	return

/// A pipe's open end is the leak: one joined across a dock seam is not open.
/obj/machinery/atmospherics/pipe/rust_dock_end_changed(index as num)
	handle_leaking()

// ---- M2: device edges (simulation.md §5) ------------------------------

/// One device edge edit (RUST_DEVICE_OP_*), applied to the Rust network now.
/// `id` is the device's entity handle; SET uses `f1`/`f2` as the two port
/// handles, SET_TURF `f1` the port and `f2` the turf's /datum/gas_mixture (its handle is checked against its generation). A device's
/// flow(s) and valve are rows set through the generated component accessors.
/datum/system/air/proc/rust_queue_device_operation(opcode as num, id as num, f1 = 0 as num, f2 = 0 as num) as null
	switch(opcode)
		if(RUST_DEVICE_OP_SET)
			vg_pipe_device_set(id, f1, f2)
		if(RUST_DEVICE_OP_SET_TURF)
			vg_pipe_device_set_turf(id, f1, f2)
		if(RUST_DEVICE_OP_REMOVE)
			vg_pipe_device_remove(id)

/// Kept for callers that batch device edits: they apply as queued.
/datum/system/air/proc/rust_commit_pending_devices() as null
	return

/// A new device edge handle bound to `machine`.
/proc/rust_new_pipe_device(obj/machinery/atmospherics/machine) as num
	SSair.rust_pipe_device_count++
	return SSvg.bind_datum(machine)

/// Removes the device edges `devices` (handles) from the Rust network in one go: a destroy batch's flush (batch_flush(),
/// pipe_device_remove()). Each is queued as rust_free_pipe_device()'s caller queues it, and the count drops by as many.
/datum/system/air/proc/rust_remove_devices(list/devices /*: list(num) */) as null
	for(var/device in devices)
		rust_queue_device_operation(RUST_DEVICE_OP_REMOVE, device)
	rust_pipe_device_count = max(rust_pipe_device_count - length(devices), 0)

/// Frees a device edge handle (after Rust has removed the edge).
/proc/rust_free_pipe_device(obj/machinery/atmospherics/machine, id as num) as null
	SSair.rust_pipe_device_count = max(SSair.rust_pipe_device_count - 1, 0)
	SSvg.unbind_datum(machine, id)

/// Whether `id` is one of this machine's device edges.
/obj/machinery/atmospherics/proc/rust_owns_device(id /*: num */) as num
	if(id == rust_device_id)
		return TRUE
	for(var/slot in rust_device_ids)
		if(rust_device_ids[slot] == id)
			return TRUE
	return FALSE

/// Allocates `src`'s stable device id on first use.
/obj/machinery/atmospherics/proc/rust_ensure_device_id() as num
	if(!rust_device_id)
		if(rust_device_binds_self())
			rust_device_id = vg_entity
			SSair.rust_pipe_device_count++ // counted like any device edge: the step hook and the profile read the count
		else
			rust_device_id = rust_new_pipe_device(src)
	return rust_device_id

/// Whether this machine's device edge is its own entity (vg_entity): true for a device whose flow law is a Rust component on
/// that entity (the pump's Pump row), which the staging reads directly, so it needs no edge handle of its own.
/obj/machinery/atmospherics/proc/rust_device_binds_self() as num
	return FALSE

/// Registers (or replaces) `machine`'s device edge between its two ports
/// `port_index_a`/`port_index_b` (1-based, `rust_pipe_port_ids` indices).
/// Carries no flow law of its own: a single-edge device's law is its own Rust component on its entity (rust_device_binds_self()).
/obj/machinery/atmospherics/proc/rust_set_device(port_index_a as num, port_index_b as num) as num
	if(!rust_pipe_port_ids || port_index_a > length(rust_pipe_port_ids) || port_index_b > length(rust_pipe_port_ids))
		return FALSE
	if(!rust_ensure_device_id())
		return FALSE
	SSair.rust_queue_device_operation(RUST_DEVICE_OP_SET, rust_device_id, rust_pipe_port_ids[port_index_a], rust_pipe_port_ids[port_index_b])
	SSair.rust_commit_pending_devices()
	return TRUE

/// Registers (or replaces) `machine`'s device edge between its port
/// `port_index` (1-based, a `rust_pipe_port_ids` index) and the turf gas
/// mixture `turf_air` faces (a vent pump or scrubber). Allocates a stable
/// device id on first use. `device::VentPump`/`Scrubber`'s `a` side is the
/// turf, so pass flow fields with that convention.
/obj/machinery/atmospherics/proc/rust_set_turf_device(port_index as num, datum/gas_mixture/turf_air) as num
	if(!rust_pipe_port_ids || port_index > length(rust_pipe_port_ids) || !turf_air)
		return FALSE
	// Space, walls and fixed-fabric turfs hand back a shared immutable vacuum
	// whose handle lives in the main arena; Rust turf devices can only address
	// turf-arena cells. A device on (or moved onto) such a tile has no turf edge.
	var/turf_arena_id = turf_air.arena_id()
	if(isnull(turf_arena_id) || turf_arena_id < GAS_HANDLE_TURF_BASE)
		rust_unregister_device()
		return FALSE
	rust_ensure_device_id()
	SSair.rust_queue_device_operation(RUST_DEVICE_OP_SET_TURF, rust_device_id, rust_pipe_port_ids[port_index], turf_air)

	SSair.rust_commit_pending_devices()
	return TRUE

/// Binds many DeviceFlow rows in one FFI call (round-start registration; runtime edits stay
/// single via rust_set_device_flow_n()). `rows` is flat, nine values per row: row entity (0: a new
/// one), device entity index, gases, rate_kind (RUST_FLOW_*), rate, direction, stop_side,
/// stop_cmp, stop_kpa. Returns the row entity handles in row order.
/proc/rust_bind_device_flow_list(list/rows /*: list(num) */) as /list /*returns: list(num)*/
	return vg_component_bind_list(VG_KIND_DEVICEFLOW, list(VG_DEVICEFLOW_FIELD_DEVICE, VG_DEVICEFLOW_FIELD_GASES, VG_DEVICEFLOW_FIELD_RATE_KIND, VG_DEVICEFLOW_FIELD_RATE, VG_DEVICEFLOW_FIELD_DIRECTION, VG_DEVICEFLOW_FIELD_STOP_SIDE, VG_DEVICEFLOW_FIELD_STOP_CMP, VG_DEVICEFLOW_FIELD_STOP_KPA), rows)

/// Removes the machine's device edge; while it is being destroyed in a batch, with the batch's one pass (pipe_device_remove(), batch.dm),
/// the path a bulk retirement's release also takes (retired_native_release()).
/obj/machinery/atmospherics/proc/rust_unregister_device() as null
	if(!rust_device_id)
		return
	var/binds_self = rust_device_binds_self()
	if(!pipe_device_remove(src, rust_device_id, !binds_self))
		SSair.rust_queue_device_operation(RUST_DEVICE_OP_REMOVE, rust_device_id)
		if(binds_self)
			SSair.rust_pipe_device_count = max(SSair.rust_pipe_device_count - 1, 0)
		else
			rust_free_pipe_device(src, rust_device_id)
	rust_device_id = 0
	SSair.rust_commit_pending_devices()

// ---- N device edges per machine (filter, mixer: rust_architecture.md §8.5
// step 6's filter/mixer slice) -- the same shape as rust_device_id/
// rust_set_device()/rust_unregister_device() above,
// keyed by an arbitrary per-machine slot string instead of being the one
// implicit edge, so one machine can register several (a filter's source-
// >filtered and source->clean edges; a mixer's two input->output edges).

/// Allocates `src`'s `slot` device id on first use.
/obj/machinery/atmospherics/proc/rust_ensure_device_id_n(slot) as num
	LAZYINITLIST(rust_device_ids)
	if(!rust_device_ids[slot])
		var/device_id = rust_new_pipe_device(src) // a numeric Rust device id, not an entity
		rust_device_ids[slot] = device_id
	return rust_device_ids[slot]

/// `rust_set_device()`'s N-edge counterpart: registers (or replaces)
/// `slot`'s device edge between ports `port_index_a`/`port_index_b`.
/obj/machinery/atmospherics/proc/rust_set_device_n(slot, port_index_a as num, port_index_b as num) as num
	if(!rust_pipe_port_ids || port_index_a > length(rust_pipe_port_ids) || port_index_b > length(rust_pipe_port_ids))
		return FALSE
	var/id = rust_ensure_device_id_n(slot)
	SSair.rust_queue_device_operation(RUST_DEVICE_OP_SET, id, rust_pipe_port_ids[port_index_a], rust_pipe_port_ids[port_index_b])
	SSair.rust_commit_pending_devices()
	return TRUE

/// A budget leg's flow: sets (creating on first
/// use) `slot`'s one flow law.
/obj/machinery/atmospherics/proc/rust_set_device_flow_n(slot as text, gases as num, rate_kind as num, rate as num, direction as num, stop_side = RUST_SIDE_A as num, stop_cmp = RUST_STOP_NONE as num, stop_kpa = 0 as num, limit_side = RUST_SIDE_A as num, limit_cmp = RUST_STOP_NONE as num, limit_kpa = 0 as num, group = 0 as num, role = 0 as num, ratio = 0 as num, power_w = 0 as num, efficiency = 1 as num) as num
	LAZYINITLIST(rust_device_ids)
	var/id = rust_device_ids[slot]
	if(!id)
		return FALSE
	var/device_index = vg_entity_index(id)
	LAZYINITLIST(rust_flow_entities)
	rust_flow_entities[slot] = vg_bind_device_flow(rust_flow_entities[slot] || 0, device_index, gases, rate_kind, rate, direction, stop_side, stop_cmp, stop_kpa, limit_side, limit_cmp, limit_kpa, group, role, ratio, power_w, efficiency)
	return rust_flow_entities[slot] != 0

/// One leg of a filter's or mixer's budget group: the device edge between two ports and a RUST_FLOW_FILTER / RUST_FLOW_MIX
/// flow on it. The group's legs are stepped together in Rust (requested moles from the hub's live gas, the entropy/power
/// budget, the split across the legs): `rate` is the requested volume flow (L/s), `power_w` the available power and
/// `efficiency` the pumping efficiency; a filter leg takes the gases in `gases` (role RUST_ROLE_OUTPUT) or the rest
/// (RUST_ROLE_CLEAN), a mixer leg is an input with share `ratio`. A filter's hub is port a, a mixer's port b.
/obj/machinery/atmospherics/proc/rust_set_budget_leg(slot as text, port_index_a as num, port_index_b as num, rate_kind as num, gases as num, role as num, ratio as num, rate as num, power_w as num, efficiency as num) as num
	if(!rust_set_device_n(slot, port_index_a, port_index_b))
		return FALSE
	if(!rust_budget_group)
		rust_budget_group = next_serial(rust_budget_group)
	return rust_set_device_flow_n(slot, gases, rate_kind, rate, RUST_DIR_FORCED, RUST_SIDE_A, RUST_STOP_NONE, 0, RUST_SIDE_A, RUST_STOP_NONE, 0, rust_budget_group, role, ratio, power_w, efficiency)

/// `rust_unregister_device()`'s N-edge counterpart: removes just `slot`.
/obj/machinery/atmospherics/proc/rust_unregister_device_n(slot as text) as null
	if(rust_flow_entities?[slot])
		entity_unbind(src, rust_flow_entities[slot])
		rust_flow_entities?.Remove(slot)
	var/id = rust_device_ids?[slot]
	if(!id)
		return
	if(rust_device_ids)
		rust_device_ids -= slot
	if(pipe_device_remove(src, id, TRUE))
		return
	SSair.rust_queue_device_operation(RUST_DEVICE_OP_REMOVE, id)
	rust_free_pipe_device(src, id)

/// Removes every slot this machine registered (`rust_unregister_pipe_topology()`).
/obj/machinery/atmospherics/proc/rust_unregister_all_devices_n() as null
	if(!length(rust_device_ids))
		return
	for(var/slot in rust_device_ids.Copy())
		rust_unregister_device_n(slot)

/// Called once per gas tick with this tick's flow-law result (M2). The base
/// implementation does nothing; devices with a UI/events override it.
/obj/machinery/atmospherics/proc/rust_device_stepped(moles as num, power_w as num, target_reached as num) as null
	return

/// Publish the complete map topology once, then materialize all compatibility
/// `/datum/pipe_network` wrappers from Rust's atomic connected-region result.
/datum/system/air/proc/setup_rust_pipenets() as null
	rel_clear(src, nameof(rust_pipe_region_networks))
	rust_queue_pipe_operation(RUST_PIPE_OP_CLEAR, 0, 0)
	// The whole map's ports and edges go to Rust in one call each
	// (init_and_turfs.md §3.3 step 4), not one call per port and edge.
	var/list/upserts /*: list(/datum/gas_mixture|null|num) */ = list()
	var/list/edges /*: list(num) */ = list()
	var/phase_started = REALTIMEOFDAY
	var/list/phase_s /*: list(text = num) */ = list()

	for(var/obj/machinery/atmospherics/machine in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		machine.rust_allocate_pipe_ports()
		var/turf/site = get_turf(machine)
		for(var/index = 1 to machine.rust_pipe_port_count())
			if(!machine.rust_pipe_port_present(index))
				continue
			// One VG_PIPE_UPSERT_ROW per port: the port, its seed air and volume, and its placement (turf and socket).
			upserts += machine.rust_pipe_port_ids[index]
			upserts += machine.rust_pipe_port_seed_air(index)
			upserts += machine.rust_pipe_port_volume(index)
			upserts += site?.x || 0
			upserts += site?.y || 0
			upserts += site?.z || 0
			upserts += machine.rust_pipe_port_socket(index)

	phase_s["ports and port air"] = (REALTIMEOFDAY - phase_started) / 10
	phase_started = REALTIMEOFDAY
	if(length(upserts))
		vg_pipe_upsert_list(upserts)
	phase_s["upsert"] = (REALTIMEOFDAY - phase_started) / 10
	phase_started = REALTIMEOFDAY

	for(var/obj/machinery/atmospherics/machine in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		for(var/index = 1 to machine.rust_pipe_port_count())
			var/first = machine.rust_pipe_port_ids[index]
			for(var/obj/machinery/atmospherics/neighbor as anything in machine.rust_pipe_port_neighbors(index))
				if(!neighbor)
					continue
				var/neighbor_index = neighbor.rust_pipe_port_index_for_neighbor(machine)
				if(!neighbor_index || neighbor_index > length(neighbor.rust_pipe_port_ids))
					continue
				var/second = neighbor.rust_pipe_port_ids[neighbor_index]
				// Each physical edge once: from its lower port handle.
				if(first < second)
					edges += first
					edges += second
		var/list/internal_edges /*: list(num) */ = machine.rust_pipe_internal_edges()
		for(var/edge_index = 1, edge_index < length(internal_edges), edge_index += 2)
			var/first_index = internal_edges[edge_index]
			var/second_index = internal_edges[edge_index + 1]
			edges += machine.rust_pipe_port_ids[first_index]
			edges += machine.rust_pipe_port_ids[second_index]

	phase_s["edges"] = (REALTIMEOFDAY - phase_started) / 10
	phase_started = REALTIMEOFDAY
	if(length(edges))
		vg_pipe_connect_list(edges)
	phase_s["connect"] = (REALTIMEOFDAY - phase_started) / 10
	phase_started = REALTIMEOFDAY
	rust_pipe_topology_dirty = TRUE
	rust_commit_pending_pipenets()
	phase_s["commit"] = (REALTIMEOFDAY - phase_started) / 10
	var/list/parts /*: list(text) */ = list()
	for(var/name in phase_s)
		parts += "[name] [phase_s[name]]s"
	log_world("AIR_INIT: rust pipenets for [length(upserts) / VG_PIPE_UPSERT_ROW] port(s), [length(edges) / 2] edge(s): [jointext(parts, ", ")]")

/// Reads the region list vg_pipe_commit() returned: list(transitions, retired regions, explicitly retired regions, fault). Each transition is a list with the
/// "region" handle, its "ports" and its "volume". A truncated tail is dropped, not crashed on: `fault` is then what was wrong with it (else null).
/datum/system/air/proc/rust_read_pipe_commit(list/result /*: list(num) */) as /list /*returns: tuple(list(record(region = num, ports = list(num), volume = num)), alist(num = num), alist(num = num), text|null)*/
	var/list/transitions /*: list(record(region = num, ports = list(num), volume = num)) */ = list()
	var/alist/retired_regions /*: alist(num = num) */ = alist()
	var/alist/explicit_retired /*: alist(num = num) */ = alist()
	var/fault = null
	var/cursor = 1
	while(cursor <= length(result))
		// Rust drained its transitions to produce this list, so a bad tail can't be asked for again: the regions read so far are still applied (a crash here
		// would leave every wrapper of the batch unbuilt).
		if(length(result) - cursor + 1 < 4)
			fault = "a truncated region header ([length(result) - cursor + 1] of 4 values left); the regions after it were not applied"
			break
		var/region = result[cursor++]
		var/port_count = result[cursor++]
		var/prior_count = result[cursor++]
		var/volume = result[cursor++]
		if(cursor + port_count + prior_count > length(result) + 1)
			fault = "a truncated region [region] (needs [port_count] port(s) and [prior_count] prior region(s), [length(result) - cursor + 1] values left); it and the regions after it were not applied"
			break
		var/list/ports /*: list(num) */ = result.Copy(cursor, cursor + port_count)
		cursor += port_count
		var/list/prior_regions /*: list(num) */ = result.Copy(cursor, cursor + prior_count)
		cursor += prior_count
		for(var/prior_region in prior_regions)
			retired_regions[prior_region] = TRUE
		if(volume < 0)
			retired_regions[region] = TRUE
			explicit_retired[region] = TRUE
			continue
		var/list/transition /*: record(region = num, ports = list(num), volume = num) */ = list("region" = region, "ports" = ports, "volume" = volume)
		transitions += list(transition)
	return list(transitions, retired_regions, explicit_retired, fault)

/// Commits this batch of topology edits to the Rust pipe network (R7) and
/// rebuilds the compatibility wrappers of every region whose membership
/// changed. Gas never passes through DM: the network pools, splits and
/// releases it, and each region's air datum is bound to the region's gas handle.
/datum/system/air/proc/rust_apply_pipe_commit() as null
	var/commit_start = TICK_USAGE
	var/list/result = vg_pipe_commit()
	var/native_ms = TICK_USAGE_TO_MS(commit_start)
	if(!islist(result))
		rust_pipe_topology_dirty = TRUE // nothing came back to apply: the batch is still pending, and the next commit asks again
		CRASH("Rust pipenet topology did not return a region list")
	var/list/parsed /*: tuple(list(record(region = num, ports = list(num), volume = num)), alist(num = num), alist(num = num), text|null) */ = rust_read_pipe_commit(result)
	var/list/transitions /*: list(record(region = num, ports = list(num), volume = num)) */ = parsed[1]
	var/alist/retired_regions /*: alist(num = num) */ = parsed[2]
	var/alist/explicit_retired /*: alist(num = num) */ = parsed[3]
	if(parsed[4])
		stack_trace("Rust pipenet topology returned [parsed[4]]") // reported, and the rest of the batch goes on

	// A region Rust kept under its own handle (the larger half of a split, the region a merge pooled into) keeps its wrapper, its mixture and its pipeline:
	// only the ports that left or joined it are touched (rust_update_pipe_region()), so a valve closing in a pipenet of thousands of ports no longer
	// rebuilds every port of it.
	var/alist/in_place = alist()
	for(var/list/transition /*: record(region = num, ports = list(num), volume = num) */ as anything in transitions)
		var/kept_slot = transition["region"]
		if(explicit_retired[kept_slot])
			continue
		var/datum/pipe_network/existing = rust_pipe_region_networks[kept_slot]
		if(existing && !QDELETED(existing) && existing.rust_authoritative && islist(existing.rust_ports))
			in_place[kept_slot] = existing

	var/retire_start = TICK_USAGE
	var/parse_ms = TICK_USAGE_TO_MS(commit_start) - native_ms
	for(var/prior_region in retired_regions)
		if(in_place[prior_region])
			continue
		var/datum/pipe_network/old_network = rust_pipe_region_networks[prior_region]
		rel_add(src, nameof(rust_pipe_region_networks), null, prior_region)
		rust_retire_pipe_network(old_network)
	// A region Rust kept (membership changed, or the surviving half of a split) comes back
	// under its own handle with no prior: its old wrapper is replaced here, or it would be
	// dropped from the table still owning its mixture and hard-delete with the gas stamped.
	var/kept_count = 0
	var/kept_ports = 0
	for(var/list/transition /*: record(region = num, ports = list(num), volume = num) */ as anything in transitions)
		var/kept_region = transition["region"]
		if(in_place[kept_region])
			continue
		var/datum/pipe_network/kept_network = rust_pipe_region_networks[kept_region]
		if(kept_network)
			kept_count++
			kept_ports += length(transition["ports"])
			rel_add(src, nameof(rust_pipe_region_networks), null, kept_region)
			rust_retire_pipe_network(kept_network)
	var/retire_ms = TICK_USAGE_TO_MS(retire_start)
	var/materialize_start = TICK_USAGE
	var/ports_total = 0
	var/updated_in_place = 0
	var/updated_ports = 0
	var/update_ms = 0
	var/create_ms = 0
	// During a split the same port leaves one roster and joins another.
	// Reuse the resolved port within this atomic commit, never across commits.
	var/alist/ports_seen = length(in_place) && length(transitions) > 1 ? alist() : null
	for(var/list/transition /*: record(region = num, ports = list(num), volume = num) */ as anything in transitions)
		var/region_start = TICK_USAGE
		if(in_place[transition["region"]])
			updated_ports += rust_update_pipe_region(transition, in_place[transition["region"]], ports_seen)
			update_ms += TICK_USAGE_TO_MS(region_start)
			updated_in_place++
			continue
		var/datum/gas_mixture/region_air = new(max(transition["volume"], 1))
		vg_bind_handle(region_air, transition["region"])
		ports_total += length(transition["ports"])
		rust_materialize_pipe_region(transition, region_air, ports_seen)
		create_ms += TICK_USAGE_TO_MS(region_start)
	if(length(rust_pipe_replaced_air))
		var/list/replaced /*: list(/datum/gas_mixture) */ = rust_pipe_replaced_air
		rust_pipe_replaced_air = null
		qdel_batch(replaced)
	var/total_ms = TICK_USAGE_TO_MS(commit_start)
	if(total_ms >= 25)
		log_world("PIPE_COMMIT: [round(total_ms, 0.1)] ms: Rust commit [round(native_ms, 0.1)] ms, parse [round(parse_ms, 0.1)] ms, retire [length(retired_regions)] region(s) [round(retire_ms, 0.1)] ms, materialize [length(transitions) - updated_in_place] region(s) with [ports_total] port(s) ([kept_count] of them replaced a wrapper under the same handle, [kept_ports] port(s)); [updated_in_place] region(s) updated in place for [updated_ports] port(s) that left or joined [round(TICK_USAGE_TO_MS(materialize_start), 0.1)] ms (create [round(create_ms, 0.1)], update [round(update_ms, 0.1)])")

/// A region that kept its handle across a commit (a split's remainder, a merge's target), updated where it stands: the machines of the ports that left it
/// are taken off its rosters (the region they went to binds them again), the machines of the ports that joined are bound to it as a fresh region would
/// bind them, and its shutoff valves look for leaks again (its leaks may have gone with the split half). Returns how many ports left or joined.
/datum/system/air/proc/rust_update_pipe_region(list/transition /*: record(region = num, ports = list(num), volume = num) */, datum/pipe_network/network, alist/ports_seen /*: alist(num = /datum/pipe_port)|null */) as num
	var/list/new_ports = transition["ports"]
	var/list/old_ports /*: list(list(num)|num) */ = network.rust_ports
	// A port belongs to a region once. Mark retained members during the
	// removal pass so a second index of the old region isn't needed.
	var/alist/new_set = alist()
	var/to_join = length(new_ports)
	for(var/port_handle in new_ports)
		new_set[port_handle] = TRUE
	var/datum/gas_mixture/region_air = network.air
	var/datum/pipeline/pipeline = network.line_members?[1]
	var/changed = 0
	for(var/port_handle in old_ports)
		if(new_set[port_handle])
			new_set[port_handle] = -1 // retained, still present for sibling-port checks
			to_join--
			continue
		changed++
		var/datum/pipe_port/left_port = ports_seen?[port_handle]
		if(!left_port)
			left_port = rust_pipe_port_of(port_handle)
			if(ports_seen)
				ports_seen[port_handle] = left_port
		var/obj/machinery/atmospherics/left = left_port?.machine
		if(!left)
			continue
		// Fixed pipes have a single port. Their parent transfers in bulk.
		if(istype(left, /obj/machinery/atmospherics/pipe))
			// Most transferred pipes have no leak row on either side.
			if(left in network.leaks)
				rel_remove(network, nameof(network.leaks), left)
			if(pipeline && (left in pipeline.leaks))
				rel_remove(pipeline, nameof(pipeline.leaks), left)
		else
			// A multi-port machine may still be here via another port.
			var/stays = FALSE
			if(length(left.rust_pipe_port_ids) > 1)
				for(var/other in left.rust_pipe_port_ids)
					if(new_set[other])
						stays = TRUE
						break
			if(!stays)
				rel_remove(network, nameof(network.normal_members), left)
	var/list/joined_pipes /*: list(/obj/machinery/atmospherics/pipe) */ = list()
	for(var/port_handle in new_ports)
		if(!to_join)
			break
		if(new_set[port_handle] == -1)
			continue
		changed++
		to_join--
		var/datum/pipe_port/joined_port = ports_seen?[port_handle]
		if(!joined_port)
			joined_port = rust_pipe_port_of(port_handle)
			if(ports_seen)
				ports_seen[port_handle] = joined_port
		var/obj/machinery/atmospherics/joined = joined_port?.machine
		if(!joined)
			continue
		if(istype(joined, /obj/machinery/atmospherics/pipe))
			joined_pipes += joined
		else
			network.add_normal_member(joined)
		joined.rust_bind_pipe_port(joined_port.index, network, region_air)
		material_service_of(joined)?.environment_changed()
	if(length(joined_pipes))
		if(!pipeline)
			pipeline = new
			atmos_air_set(pipeline, "air", region_air)
			rel_clear(pipeline, nameof(pipeline.leaks))
			rel_set(pipeline, nameof(pipeline.network), network)
			network.add_line_member(pipeline)
		// One write for the lot (rel_set_many(): the pipeline's members list is read and appended once); the per-pipe rel_set() cost 0.11 ms a pipe.
		rel_set_many(joined_pipes, nameof(/obj/machinery/atmospherics/pipe::parent), pipeline)
		for(var/obj/machinery/atmospherics/pipe/pipe as anything in joined_pipes)
			if(pipe.leaking)
				rel_add(pipeline, nameof(pipeline.leaks), pipe)
				rel_add(network, nameof(network.leaks), pipe)
	network.rust_ports = new_ports
	if(changed)
		wake_automatic_shutoff_valves(network)
	return changed

/datum/system/air/proc/rust_retire_pipe_network(datum/pipe_network/network) as null
	if(!network)
		return
	STOP_PROCESSING_PIPENET(network)
	var/list/datum/pipeline/old_lines = network.line_members?.Copy()
	var/list/obj/machinery/atmospherics/old_members = network.normal_members?.Copy()
	network.rust_authoritative = FALSE
	// Empty the rosters first: a retired Rust wrapper must not run the legacy gas split
	// (pipe_network/lifecycle_unbind()) across members that Rust is rebinding.
	rel_clear(network, nameof(network.line_members))
	rel_clear(network, nameof(network.normal_members))
	rel_clear(network, nameof(network.leaks))
	// The region's gas lives in the Rust network; the datum is only a handle.
	for(var/obj/machinery/atmospherics/member as anything in old_members)
		material_service_of(member)?.environment_changed()
	for(var/datum/pipeline/line as anything in old_lines)
		for(var/obj/machinery/atmospherics/pipe/pipe as anything in line.members)
			material_service_of(pipe)?.environment_changed()
		// Likewise the line: no network to destroy, no gas to store back into its pipes.
		rel_clear(line, nameof(line.network))
		atmos_air_set(line, nameof(line.air), null)
		rel_clear(line, nameof(line.leaks))
		spent(line)
	// The network owns the retired region mixture: destroyed with it.
	spent(network)

/datum/system/air/proc/rust_materialize_pipe_region(list/transition /*: record(region = num, ports = list(num), volume = num) */, datum/gas_mixture/region_air, alist/ports_seen /*: alist(num = /datum/pipe_port)|null */) as null
	var/region = transition["region"]
	var/list/ports = transition["ports"]
	var/datum/pipe_network/network = new
	network.rust_authoritative = TRUE
	network.rust_ports = ports
	rel_set(network, nameof(network.air), region_air)
	network.update = FALSE
	rel_add(src, nameof(rust_pipe_region_networks), network, region)

	var/list/obj/machinery/atmospherics/pipe/region_pipes = list()
	for(var/port_handle in ports)
		var/datum/pipe_port/port = ports_seen?[port_handle]
		if(!port)
			port = rust_pipe_port_of(port_handle)
			if(ports_seen)
				ports_seen[port_handle] = port
		var/obj/machinery/atmospherics/machine = port?.machine
		var/index = port?.index
		if(!machine)
			continue
		if(istype(machine, /obj/machinery/atmospherics/pipe))
			// A fixed pipe has one port. The native region lists each port
			// once, so no membership scan is needed even for long lines.
			region_pipes += machine
		else
			network.add_normal_member(machine)
		machine.rust_bind_pipe_port(index, network, region_air)
		// A region replacement can preserve pressure/composition, so gas-dirty
		// publication alone cannot tell sleepers to subscribe to the new handle.
		material_service_of(machine)?.environment_changed()

	if(length(region_pipes))
		var/datum/pipeline/pipeline = new
		atmos_air_set(pipeline, "air", region_air)
		rel_clear(pipeline, nameof(pipeline.leaks))
		rel_set(pipeline, nameof(pipeline.network), network)
		rel_set_many(region_pipes, nameof(/obj/machinery/atmospherics/pipe::parent), pipeline) // two-sided: adds the pipes to pipeline.members, in one write
		for(var/obj/machinery/atmospherics/pipe/pipe as anything in region_pipes)
			if(pipe.leaking)
				rel_add(pipeline, nameof(pipeline.leaks), pipe)
				rel_add(network, nameof(network.leaks), pipe)
		network.add_line_member(pipeline)

// Fixed pipes are one conductive Rust port regardless of sprite geometry.
/obj/machinery/atmospherics/pipe/rust_pipe_port_count()
	return 1

/obj/machinery/atmospherics/pipe/rust_pipe_port_node(index as num)
	return null

/obj/machinery/atmospherics/pipe/rust_pipe_port_neighbors(index as num)
	return pipeline_expansion()

/obj/machinery/atmospherics/pipe/rust_pipe_port_index_for_neighbor(obj/machinery/atmospherics/neighbor)
	return 1

/obj/machinery/atmospherics/pipe/rust_pipe_port_air(index as num)
	if(parent?.air)
		return parent.air
	if(!air_temporary)
		rel_set(src, nameof(air_temporary), new /datum/gas_mixture(max(volume, 1)))
	return air_temporary

/// A fixed pipe is always a port; it seeds its region with gas only when it has some (a mapped tank, a pipeline's share): an empty pipe gets no
/// throwaway mixture (10 k of them were made and destroyed at boot).
/obj/machinery/atmospherics/pipe/rust_pipe_port_present(index)
	return TRUE

/obj/machinery/atmospherics/pipe/rust_pipe_port_seed_air(index as num)
	return parent?.air || air_temporary

/obj/machinery/atmospherics/pipe/rust_pipe_port_volume(index as num)
	return volume

/// A fixed pipe's one port opens wherever the pipe does: every direction it connects to (get_init_dirs(), so a heat-exchange pipe's
/// initialize_directions_he and a junction's two sides count; a manifold, cap, tank or vent opens where its init_dir() set).
/obj/machinery/atmospherics/pipe/rust_pipe_port_dirs(index as num)
	return get_init_dirs()

/obj/machinery/atmospherics/pipe/rust_pipe_port_network(index /*: num */)
	return parent?.network

/obj/machinery/atmospherics/pipe/rust_bind_pipe_port(index as num, datum/pipe_network/network, datum/gas_mixture/network_air)
	if(air_temporary == network_air)
		rel_take(src, nameof(air_temporary))
	else if(air_temporary)
		var/datum/gas_mixture/replaced_air = rel_take(src, nameof(air_temporary))
		LAZYADD(SSair.rust_pipe_replaced_air, replaced_air)
	return TRUE

/obj/machinery/atmospherics/unary/rust_pipe_port_count()
	return 1

/obj/machinery/atmospherics/unary/rust_pipe_port_node(index as num)
	return node

/obj/machinery/atmospherics/unary/rust_pipe_port_air(index as num)
	return air_contents

/obj/machinery/atmospherics/unary/rust_pipe_port_volume(index as num)
	return 200

/obj/machinery/atmospherics/unary/rust_pipe_port_dirs(index as num)
	return dir

/obj/machinery/atmospherics/unary/rust_pipe_port_network(index /*: num */)
	return network

/obj/machinery/atmospherics/unary/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	atmos_air_set(src, nameof(air_contents), network_air)
	rel_set(src, nameof(network), new_network)
	return TRUE

/obj/machinery/atmospherics/binary/rust_pipe_port_count()
	return 2

/obj/machinery/atmospherics/binary/rust_pipe_port_node(index as num)
	return index == 1 ? node1 : node2

/obj/machinery/atmospherics/binary/rust_pipe_port_air(index as num)
	return index == 1 ? air1 : air2

/obj/machinery/atmospherics/binary/rust_pipe_port_volume(index as num)
	return 200

/// Node 1 is behind the machine, node 2 ahead (binary atmos_init()).
/obj/machinery/atmospherics/binary/rust_pipe_port_dirs(index as num)
	return index == 1 ? turn(dir, 180) : dir

/obj/machinery/atmospherics/binary/rust_pipe_port_network(index /*: num */)
	return index == 1 ? network1 : network2

/obj/machinery/atmospherics/binary/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	if(index == 1)
		atmos_air_set(src, nameof(air1), network_air)
		rel_set(src, nameof(network1), new_network)
	else
		atmos_air_set(src, nameof(air2), network_air)
		rel_set(src, nameof(network2), new_network)
	return TRUE

/obj/machinery/atmospherics/trinary/rust_pipe_port_count()
	return 3

/obj/machinery/atmospherics/trinary/rust_pipe_port_node(index as num)
	return index == 1 ? node1 : (index == 2 ? node2 : node3)

/obj/machinery/atmospherics/trinary/rust_pipe_port_air(index as num)
	return index == 1 ? air1 : (index == 2 ? air2 : air3)

/obj/machinery/atmospherics/trinary/rust_pipe_port_volume(index as num)
	return 200

/// Port `index` opens where node `index` is looked for (trinary atmos_init(): get_node_connect_dirs()).
/obj/machinery/atmospherics/trinary/rust_pipe_port_dirs(index as num)
	var/list/node_connects /*: list(num) */ = get_node_connect_dirs()
	return (index >= 1 && index <= length(node_connects)) ? node_connects[index] : 0

/obj/machinery/atmospherics/trinary/rust_pipe_port_network(index /*: num */)
	return index == 1 ? network1 : (index == 2 ? network2 : network3)

/obj/machinery/atmospherics/trinary/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	if(index == 1)
		atmos_air_set(src, nameof(air1), network_air)
		rel_set(src, nameof(network1), new_network)
	else if(index == 2)
		atmos_air_set(src, nameof(air2), network_air)
		rel_set(src, nameof(network2), new_network)
	else
		atmos_air_set(src, nameof(air3), network_air)
		rel_set(src, nameof(network3), new_network)
	return TRUE

/obj/machinery/atmospherics/portables_connector/rust_pipe_port_count()
	return 1

/obj/machinery/atmospherics/portables_connector/rust_pipe_port_node(index as num)
	return node

/obj/machinery/atmospherics/portables_connector/rust_pipe_port_dirs(index as num)
	return index == 1 ? dir : 0

/obj/machinery/atmospherics/portables_connector/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	if(index == 2)
		connected_device?.set_port_network_air(network_air)
		return TRUE
	. = ..()
	rel_set(src, nameof(network), new_network)
	return TRUE

/obj/machinery/atmospherics/valve/rust_pipe_port_count()
	return 2

/obj/machinery/atmospherics/valve/rust_pipe_port_node(index as num)
	return index == 1 ? node1 : node2

/obj/machinery/atmospherics/valve/rust_pipe_internal_edges()
	return open ? list(1, 2) : null

/// Node 1 opens to the first cardinal of initialize_directions, node 2 to the second (valve atmos_init()).
/obj/machinery/atmospherics/valve/rust_pipe_port_dirs(index as num)
	var/seen = 0
	for(var/direction in GLOB.cardinal)
		if(direction & initialize_directions)
			seen++
			if(seen == index)
				return direction
	return 0

/obj/machinery/atmospherics/valve/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	. = ..()
	if(index == 1)
		rel_set(src, nameof(network_node1), new_network)
	else
		rel_set(src, nameof(network_node2), new_network)
	return TRUE

/obj/machinery/atmospherics/tvalve/rust_pipe_port_count()
	return 3

/obj/machinery/atmospherics/tvalve/rust_pipe_port_node(index as num)
	return index == 1 ? node1 : (index == 2 ? node2 : node3)

/// Port `index` opens where node `index` is looked for (tvalve atmos_init(): get_node_connect_dirs()).
/obj/machinery/atmospherics/tvalve/rust_pipe_port_dirs(index as num)
	var/list/node_connects /*: list(num) */ = get_node_connect_dirs()
	return (index >= 1 && index <= length(node_connects)) ? node_connects[index] : 0

/obj/machinery/atmospherics/tvalve/rust_pipe_internal_edges()
	return state ? list(1, 2) : list(1, 3)

/obj/machinery/atmospherics/tvalve/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	. = ..()
	if(index == 1)
		rel_set(src, nameof(network_node1), new_network)
	else if(index == 2)
		rel_set(src, nameof(network_node2), new_network)
	else
		rel_set(src, nameof(network_node3), new_network)
	return TRUE

/obj/machinery/atmospherics/omni/rust_pipe_port_count()
	return length(ports)

/obj/machinery/atmospherics/omni/rust_pipe_port_node(index as num)
	var/datum/omni_port/port = ports[index]
	return port?.node

/obj/machinery/atmospherics/omni/rust_pipe_port_air(index as num)
	var/datum/omni_port/port = ports[index]
	return port?.air

/// Port `index` opens towards its own direction while it has a mode; an unused port (mode 0) looks for no node and opens nowhere
/// (omni atmos_init()).
/obj/machinery/atmospherics/omni/rust_pipe_port_dirs(index as num)
	if(index < 1 || index > length(ports))
		return 0
	var/datum/omni_port/port = ports[index]
	return (port && port.mode > 0) ? port.dir : 0

/obj/machinery/atmospherics/omni/rust_pipe_port_volume(index as num)
	return 200

/obj/machinery/atmospherics/omni/rust_pipe_port_network(index /*: num */)
	var/datum/omni_port/port = ports[index]
	return port?.network

/obj/machinery/atmospherics/omni/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	var/datum/omni_port/port = ports[index]
	if(!port)
		return FALSE
	atmos_air_set(port, nameof(port.air), network_air)
	rel_set(port, nameof(port.network), new_network)
	return TRUE

/obj/machinery/atmospherics/pipeturbine/rust_pipe_port_count()
	return 2

/obj/machinery/atmospherics/pipeturbine/rust_pipe_port_node(index as num)
	return index == 1 ? node1 : node2

/obj/machinery/atmospherics/pipeturbine/rust_pipe_port_air(index as num)
	return index == 1 ? air_in : air_out

/// Node 1 is to its left (turn(dir, 90)), node 2 to its right (turn(dir, -90)) (pipeturbine atmos_init()).
/obj/machinery/atmospherics/pipeturbine/rust_pipe_port_dirs(index as num)
	return index == 1 ? turn(dir, 90) : (index == 2 ? turn(dir, -90) : 0)

/obj/machinery/atmospherics/pipeturbine/rust_pipe_port_volume(index as num)
	return index == 1 ? 200 : 800

/obj/machinery/atmospherics/pipeturbine/rust_pipe_port_network(index /*: num */)
	return index == 1 ? network1 : network2

/obj/machinery/atmospherics/pipeturbine/rust_bind_pipe_port(index as num, datum/pipe_network/new_network, datum/gas_mixture/network_air)
	if(index == 1)
		atmos_air_set(src, nameof(air_in), network_air)
		rel_set(src, nameof(network1), new_network)
	else
		atmos_air_set(src, nameof(air_out), network_air)
		rel_set(src, nameof(network2), new_network)
	return TRUE


/datum/pipeline
	/// PROTO gas port: the pipe network's authoritative mixture (shared, the network owns it),
	/// or a private detached share this line owns. Written only by atmos_air_set().
	var/datum/gas_mixture/air
	/// Pipes in this line (two-sided with each pipe's `parent`).
	var/list/obj/machinery/atmospherics/pipe/members
	/// Pipes at this line's edges (two-sided with each pipe's `edge_pipelines`). Used for building networks.
	var/list/obj/machinery/atmospherics/pipe/edges

	// Nodes that are leaking. Used for A.S. Valves.
	var/list/leaks = list() /* ALLOW(instance_list): the pipeline's leaking nodes: filled and cleared in place while the pipeline runs */ //: list(/obj/machinery/atmospherics)


	var/datum/pipe_network/network
	/// Every network whose line_members lists this line (two-sided).
	var/list/datum/pipe_network/network_memberships
	var/alert_pressure = 0 as num

CAPABILITIES(/datum/pipeline)
	owns_one(nameof(air), on_destroy = ON_DESTROY_PRIVATE_COPY)
	ref_one(nameof(network))
	links(/datum/pipeline::members, /obj/machinery/atmospherics/pipe::parent, a_many = TRUE)
	links(/datum/pipeline::edges, /obj/machinery/atmospherics/pipe::edge_pipelines, a_many = TRUE, b_many = TRUE)
	ref_many(nameof(leaks))

/datum/pipeline/proc/add_edge(obj/machinery/atmospherics/pipe/edge) as num
	if(!edge || QDELETED(edge))
		return FALSE
	rel_add(src, nameof(edges), edge)
	return TRUE

/// Unlinks an edge pipe (both sides: `edges` is two-sided with the pipe's edge_pipelines).
/datum/pipeline/proc/remove_edge(obj/machinery/atmospherics/pipe/edge) as null
	rel_remove(src, nameof(edges), edge)

// Rust-owned wrappers refuse deletion.
/datum/pipeline/lifecycle_keep(force as num)
	return network?.rust_authoritative

// A legacy line stores its gas back into its pipes and releases its network. The rosters,
// `network`, and the pipes' `parent`/`edge_pipelines` are relations (cleared in phase 4);
// `air` is PROTO (a private share is deleted at teardown, the network's is left to it).
/datum/pipeline/lifecycle_unbind()
	..()
	// Leave the network's roster before destroying it, so its unbind doesn't hand this
	// line a share of the gas it is about to store back into its pipes.
	for(var/datum/pipe_network/membership as anything in network_memberships?.Copy())
		rel_remove(src, nameof(network_memberships), membership)
	spent(network)

	if(air && air.return_volume())
		temporarily_store_air()
	rel_clear(src, nameof(leaks))

/// Engineered pipes are evaluated whenever their authoritative network gas is
/// mutated. Ordinary mapped pipes retain the old cheap path.
/datum/pipeline/proc/process_engineered_materials() as null
	if(!air || !length(members))
		return
	var/pressure = air.return_pressure()
	var/needs_followup = FALSE
	for(var/obj/machinery/atmospherics/pipe/member in members)
		if(member.process_engineered_material_exposure(air))
			needs_followup = TRUE
		if(!member.check_pressure(pressure))
			break
	if(needs_followup && !after_left(src, "engineered_exposure_timer"))
		after(src, 5 SECONDS, PROC_REF(wake_engineered_exposure), key = "engineered_exposure_timer")

/// The engineered pipes still had work: the network runs its engineered-material pass again.
/datum/pipeline/proc/wake_engineered_exposure() as null
	network?.mark_topology_dirty()

/datum/pipeline/proc/temporarily_store_air() as null
	//Update individual gas_mixtures by volume ratio

	for(var/obj/machinery/atmospherics/pipe/member in members)
		var/datum/gas_mixture/share = new
		share.copy_from(air)
		share.set_volume(member.volume)
		share.multiply(member.volume / air.return_volume())
		if(QDELETED(member))
			// A pipe being destroyed (its unbind destroys this line) can't adopt a new
			// mixture: its share goes straight back to the room.
			member.loc?.assume_air(share)
			spent(share)
			continue
		rel_set(member, nameof(member.air_temporary), share)

/datum/pipeline/proc/bind_network_air(datum/pipe_network/reference, datum/gas_mixture/network_air) as null
	if(network == reference)
		atmos_air_set(src, nameof(air), network_air)

/// Physical volume this line's pipes contribute: derived from the members, never stored.
/datum/pipeline/proc/physical_volume() as num
	var/total = 0
	for(var/obj/machinery/atmospherics/pipe/member as anything in members)
		total += member.volume
	return total

/datum/pipeline/proc/detach_network_air(datum/pipe_network/reference, datum/gas_mixture/network_air, network_volume as num) as null
	if(network == reference && air == network_air)
		atmos_air_set(src, "air", detached_pipenet_air(network_air, physical_volume(), network_volume))

/datum/pipeline/proc/return_network(obj/machinery/atmospherics/reference) as /datum/pipe_network
	// Rust materializes this read-only compatibility wrapper.
	return network

/// A leaking pipe's face: the pipeline's air mingles with the turf's through one Rust batch mingle
/// (pipe -> turf sample, then the pipe's share reclaimed by volume ratio: verdigris/ffi/src/gas/binds.rs
/// auxmos_batch_mingle). Returns TRUE while the two still differ, so the leak needs to keep running.
/datum/pipeline/proc/leak_into(turf/target, share_volume) as num
	var/datum/gas_mixture/turf_air = target.return_air()
	if(!turf_air || !air)
		return FALSE
	var/list/residual /*: list(num) */ = vg_batch_mingle_hook(list(air, turf_air, share_volume))
	// Mark the turf so SSair re-equalises it with its neighbours next tick.
	if(SSair?.initialized)
		SSair.add_to_active(target)
	gas_touched(air)
	return length(residual) && residual[1]

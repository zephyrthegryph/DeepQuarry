//////////////////////////////
// POWER MACHINERY BASE CLASS
//////////////////////////////

/////////////////////////////
// Definitions
/////////////////////////////

/obj/machinery/power
	name = null
	icon = 'icons/obj/power.dmi'
	anchored = TRUE
	/// The Rust power region this machine's node is on (polled, not pushed;
	/// power_grid.dm), or 0.
	var/power_region = 0 as num
	/// "entity@x,y,z" of the node last sent to Rust (power_send_node()), or null when it has none: a node already
	/// there is not sent again.
	var/tmp/power_node_at as text|null
	use_power = USE_POWER_OFF
	/// Persistent supply registered with set_power_supply() (W). Every
	/// `/obj/machinery/power` is a `Producer` (verdigris/domains/power);
	/// most never set a nonzero supply, which costs nothing.
	var/power_supply_rate = 0 as num

REGISTRY_MEMBERSHIP(/obj/machinery/power, REGISTRY_POWER_MACHINES)

/// `on_materialize()` (not `Initialize()`): joining the knot cables on this
/// machine's turf is a world registration (a network join, exactly the
/// class `atom_materialize.dm` documents), and needs `vg_entity` bound --
/// `vg_bind()` runs earlier in the same `on_materialize()` chain
/// (`/atom/movable/on_materialize()`, `code/content/atom/atoms_movable.dm`),
/// `Initialize()` runs strictly before either. Calling this from
/// `Initialize()` sent every anchored power machine's node with
/// `vg_entity` still `0` -- `vg_power_bind_machine` correctly refused it
/// (`entity handle 0 is not bound`), so the node was silently never placed.
/obj/machinery/power/on_materialize()
	. = ..()
	power_autoconnect()

/// An anchored power machine joins the knot cables on its turf.
/obj/machinery/power/proc/power_autoconnect() as null
	if(anchored && power_turf())
		connect_to_network(FALSE)

/// The turf this machine's node sits on.
/obj/machinery/power/proc/power_turf() as /atom
	return isturf(loc) ? loc : null

/// Phase 1 (unbind): the machine's power node leaves its network.
/obj/machinery/power/lifecycle_unbind()
	. = ..()
	disconnect_from_network()

///////////////////////////////
// General procedures
//////////////////////////////

// common helper procs for all power machines
/obj/machinery/power/drain_power(drain_check as num, surge as num, amount = 0 as num)
	if(drain_check)
		return 1

	if(power_region && power_avail(power_region))
		power_warn(power_region)
		return power_draw(power_region, amount, src)

/obj/machinery/power/proc/surplus() as num
	return power_netexcess(power_region)

/obj/machinery/power/proc/avail() as num
	return power_avail(power_region)

/obj/machinery/power/proc/viewload() as num
	return power_view_load(power_region)

/obj/machinery/power/proc/disconnect_terminal(obj/machinery/power/terminal/term) as null // machines without a terminal will just return, no harm no fowl.
	return

/// Registers the machine as a node on its turf; it joins every knot cable
/// there. Returns TRUE when that put it on a network. Without `bind_now` the
/// next power step binds it (map load).
/obj/machinery/power/proc/connect_to_network(bind_now = TRUE as num) as num
	if(power_region && vg_entity)
		return TRUE
	if(!bind_now)
		// A map-load batch binds its machines' nodes in one call when it ends (SSatoms.flush_machine_binds()).
		var/list/deferred = SSatoms?.deferred_machine_binds
		if(deferred && vg_entity && istype(power_turf(), /turf))
			deferred[src] = TRUE
			return FALSE
	else
		SSatoms?.deferred_machine_binds?.Remove(src)
	if(!power_send_node())
		return FALSE
	if(bind_now)
		power_bind_now()
	return !!power_region

/// Sends this machine's node (its turf) to Rust; it joins the knots there.
/// A no-op (not an error) before `vg_entity` exists: several subtypes call
/// `connect_to_network()` straight from their own `Initialize()`, which
/// runs before `on_materialize()`'s `vg_bind()` mints it (`rust_
/// architecture.md`'s Initialize/on_materialize split, this proc's own
/// base-class docs). The base class's `on_materialize()` calls
/// `power_autoconnect()` after `vg_bind()` regardless, so every anchored
/// machine still gets its node sent once `vg_entity` is real -- an early
/// call here just has nothing to do yet.
/// `force` sends it even when this very node is already there (the admin re-register); otherwise a node already
/// sent from this turf is not sent again: a machine with no cable under it retries connect_to_network() on every
/// step, and each resend was a topology edit that made the power step re-read every machine's region.
/obj/machinery/power/proc/power_send_node(force = FALSE as num) as num
	var/atom/connected_atom = power_turf()
	if(!istype(connected_atom, /turf))
		return FALSE
	var/turf/T = connected_atom
	if(!vg_entity)
		return FALSE
	var/at = "[vg_entity]@[T.x],[T.y],[T.z]"
	if(at == power_node_at && !force)
		return TRUE
	power_net_bind_machine(vg_entity, T.x, T.y, T.z)
	power_node_at = at
	power_topology_edited(src)
	power_node_sent()
	return TRUE

/// Binds `machines` (a list, or machine -> TRUE) in one Rust call: a map-load batch's anchored
/// power machines (doc/rewrite/init_and_turfs.md sec 4.6). Deleted, unbound, unanchored and
/// unplaced machines are skipped. Each bound machine then does what power_send_node() does
/// after its bind (supply, power_registered()), so a queued machine ends in the same state.
/proc/power_bind_machines(list/machines /*: list(/obj/machinery/power) */) as num
	var/list/bound /*: list(/obj/machinery/power) */ = list()
	var/list/entities /*: list(num) */ = list()
	var/list/coords /*: list(num) */ = list()
	for(var/obj/machinery/power/M as anything in machines)
		if(QDELETED(M) || !M.vg_entity || !M.anchored)
			continue
		var/atom/connected_atom = M.power_turf()
		if(!istype(connected_atom, /turf))
			continue
		var/turf/T = connected_atom
		bound += M
		entities += M.vg_entity
		coords += list(T.x, T.y, T.z)
		M.power_node_at = "[M.vg_entity]@[T.x],[T.y],[T.z]"
	if(!length(bound))
		return 0
	power_net_bind_machine_list(entities, coords)
	power_topology_edited(/obj/machinery/power)
	for(var/obj/machinery/power/M as anything in bound)
		M.power_node_sent()
	return length(bound)

/// After this machine's node went to Rust (alone or in a batch): its supply and resend hook.
/obj/machinery/power/proc/power_node_sent() as null
	if(power_supply_rate)
		native_write(src, NATIVE_PRODUCER_SUPPLY, power_supply_rate)
	power_registered()

/// Hook: the node was (re)sent to Rust; storage machines resend their state.
/obj/machinery/power/proc/power_registered() as null
	return

/// Binds to the current region at once (the step would do it anyway).
/obj/machinery/power/proc/power_bind_now() as null
	power_net_commit()
	power_refresh_network()

/// Re-reads which region (if any) this machine's node is on right now and
/// updates `power_region` if it changed. A machine alone on its own singleton
/// region (no cable reached it) reads as unconnected, as before.
/obj/machinery/power/proc/power_refresh_network() as null
	// A detached test grid (power_test_join(), negative ids) has no Rust region: process_power()'s
	// per-step poll would otherwise rebind the machine to its lone Rust node (region 0) and pull it
	// off the grid mid-test, so a later power_warn()/brownout on that grid wakes nothing.
	if(power_region < 0)
		return
	var/id = vg_entity ? power_net_region_of(vg_entity) : 0
	// A count, not the member list: this runs for every power machine each machine step.
	var/connected = id && power_net_region_size(id) > 1
	power_bind(connected ? id : 0)

/// Leaves the network and removes the node.
/obj/machinery/power/proc/disconnect_from_network() as num
	SSatoms?.deferred_machine_binds?.Remove(src)
	if(!vg_entity)
		return FALSE
	power_net_unbind_node(vg_entity)
	power_node_at = null
	power_topology_edited(src)
	var/was = !!power_region
	power_bind(0)
	return was

/// The machine's node is (or isn't) on region `region_id` now.
/obj/machinery/power/proc/power_bind(region_id as num) as null
	if(region_id == power_region)
		// Still re-join a grid list reset under us (admin re-register).
		if(region_id && !(src in power_grid_nodes(region_id)))
			power_grid_move_node(src, 0, region_id)
		return
	var/old = power_region
	set_power_region(region_id)
	power_grid_move_node(src, old, region_id)
	power_network_changed(old, region_id)

/// Hook: the machine moved to another network (or off one).
/obj/machinery/power/proc/power_network_changed(old_region as num, new_region as num) as null
	return

// attach a wire to a power machine - leads from the turf you are standing on
//almost never called, overwritten by all power machines but terminal and generator
CAPABILITIES(/obj/machinery/power)
	configure(uses_power(idle = 0, active = 0))
	op("cable_place", item(/obj/item/stack/cable_coil), priority(OP_PRIORITY_DEFAULT - 1), label("Lay cable"), then(PROC_REF(interaction_cable_place)))
	extend("machine_anchor", then(PROC_REF(rewired)))
	extend("machine_unanchor", then(PROC_REF(rewired)))

/obj/machinery/power/proc/interaction_cable_place(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/stack/cable_coil/coil = A.held
	var/turf/T = user.loc

	if(!T.is_plating() || !istype(T, /turf/simulated/floor))
		return TRUE

	if(exterior_dist(src, user) > 1)
		return TRUE

	coil.turf_place(T, user)
	return TRUE

// Power machinery should also connect/disconnect from the network.

// Used for power spikes by the engine, has specific effects on different machines.
/obj/machinery/power/proc/overload(obj/machinery/power/source) as null
	return

// Used by the grid checker upon receiving a power spike.
/obj/machinery/power/proc/do_grid_check() as null
	return

/obj/machinery/power/proc/power_spike() as null
	return

//Determines how strong could be shock, deals damage to mob, uses power.
//M is a mob who touched wire/whatever
//power_source is a source of electricity, can be powercell, area, apc, cable, a power machine, a power region id or null
//source is an object caused electrocuting (airlock, grille, etc)
//No animations will be performed by this proc.
/proc/electrocute_mob(mob/living/M as mob, power_source, obj/source, siemens_coeff = 1.0 as num) as num
	if(istype(M.loc,/obj/mecha))	return 0	//feckin mechs are dumb
	return M.receive_power_shock(power_source, source, siemens_coeff)

/// A shuttle with always-on service has an onboard feed even without an
/// area APC. Give it the 10 kW point of the grid curve. A real APC, including
/// a depleted one, always owns its area's supply.
/area/proc/onboard_shock_supply() as num
	return 0

/area/shuttle/onboard_shock_supply()
	return (!requires_power && !always_unpowered && !get_apc()) ? 10000 : 0

/// The power domain hands the complete shock transaction to the receiving body's implementation.
/mob/living/proc/receive_power_shock(power_source, obj/source, siemens_coeff = 1.0 as num) as num
	var/mob/living/M = src
	var/area/source_area
	var/onboard = 0
	if(istype(power_source,/area))
		source_area = power_source
		power_source = source_area.get_apc()
		if(!power_source)
			onboard = source_area.onboard_shock_supply()
	var/region = 0
	var/obj/item/cell/cell
	var/obj/machinery/power/apc/source_apc
	if(istype(power_source,/obj/structure/cable))
		var/obj/structure/cable/Cable = power_source
		region = Cable.get_power_region()
	else if(istype(power_source,/obj/machinery/power))
		var/obj/machinery/power/P = power_source
		if(istype(P, /obj/machinery/power/apc))
			var/obj/machinery/power/apc/apc = P
			source_apc = apc
			cell = apc.cell
			region = apc.terminal?.power_region
		else
			region = P.power_region
	else if(istype(power_source,/obj/item/cell))
		cell = power_source
	else if(isnum(power_source))
		region = power_source
	else if (!power_source)
		if(!onboard)
			return 0
	else
		log_admin("ERROR: /proc/electrocute_mob([M], [power_source], [source]): wrong power_source")
		return 0
	//Triggers a grid warning, but only for 5 ticks (if applicable)
	//If following checks determine user is protected we won't alarm for long.
	if(region)
		power_warn(region, 5)
	if(ishuman(M))
		var/mob/living/carbon/human/H = M
		if(H.species.siemens_coefficient <= 0)
			return
		if(H.get_equipped_item(SLOT_ID_GLOVES))
			var/obj/item/clothing/gloves/G = H.get_equipped_item(SLOT_ID_GLOVES)
			if(protection_of(G).siemens == 0)	return 0		//to avoid spamming with insulated glvoes on
	//Checks again. If we are still here subject will be shocked, trigger standard 20 tick warning
	//Since this one is longer it will override the original one.
	if(region)
		power_warn(region)

	if (!cell && !region && !onboard)
		return 0
	var/PN_damage = region ? power_electrocute_damage(region) : power_discharge_damage(onboard)
	var/cell_damage = cell ? cell.get_electrocute_damage() : 0
	var/shock_damage = 0
	var/from_grid = FALSE
	if (PN_damage>=cell_damage)
		from_grid = TRUE
		shock_damage = PN_damage
	else
		shock_damage = cell_damage
	var/drained_hp = M.electrocute_act(shock_damage, source, siemens_coeff) //zzzzzzap!
	var/drained_energy = drained_hp*20

	if (source_area)
		source_area.use_power_oneoff(drained_energy/CELLRATE, EQUIP)
	else if (from_grid && region)
		power_draw(region, drained_energy/CELLRATE)
	else if (source_apc)
		source_apc.set_cell_charge(cell.charge - drained_energy) // the cell and the power domain's charge together
	else if (cell)
		cell.use(drained_energy)
	return drained_energy

/// After the base wrench: a secured power machine joins the cable under it, an unsecured one leaves it.
/obj/machinery/power/proc/rewired(datum/act/op/A) as null
	if(anchored)
		connect_to_network()
	else
		disconnect_from_network()

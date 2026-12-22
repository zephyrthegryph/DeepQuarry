// The power domain's calls into the native power network, for content: machines bind into its grid by their entity and tile, the grid is
// committed once their binds are in, and a region's size and state are read back through these. Content does not call the vg_ binds.

/// Binds the machine entity `entity` at (x, y, z) into the native grid.
/proc/power_net_bind_machine(entity as num, x as num, y as num, z as num) as num
	return vg_power_bind_machine(entity, x, y, z)

/// `power_net_bind_machine()` for many: `entities` and the flat `coords` list (x, y, z per entity).
/proc/power_net_bind_machine_list(list/entities /*: list(num) */, list/coords /*: list(num) */) as num
	return vg_power_bind_machine_list(entities, coords)

/// Removes the node `entity` from the native grid.
/proc/power_net_unbind_node(entity as num) as null
	return vg_power_unbind_node(entity)

/// Commits the grid's pending binds.
/proc/power_net_commit() as null
	return vg_power_commit()

/// The region `entity` is in (its id plus one; 0 is none).
/proc/power_net_region_of(entity as num) as num
	return vg_power_region_of(entity)

/// How many nodes region `region` holds.
/proc/power_net_region_size(region as num) as num
	return vg_power_region_size(region)

/// Hydrate a newly watched mirror even if the native topology hasn't changed.
/proc/power_net_reconcile_members(id as num) as null
	if(id <= 0 || power_net_region_size(id) <= 1)
		return
	for(var/entity in vg_power_region_members(id))
		power_net_assign(entity, id)

/// A stale entity cannot bind a replacement machine that reused its slot.
/proc/power_net_assign(entity as num, id as num) as null
	var/datum/target = SSvg.entity_lookup(entity)
	if(!istype(target, /obj/machinery/power) || QDELETED(target))
		return
	var/obj/machinery/power/machine = target
	if(machine.vg_entity == entity && machine.power_region >= 0)
		machine.power_bind(id)

/// Acknowledge the last fully applied batch. Zero requests a replacement.
/proc/power_net_updates(ack as num) as /list /*returns: list(num)*/
	return vg_power_region_updates(ack)

/// Only changed ledger rows and retired region ids, compared at native precision.
/proc/power_net_changes(list/samples /*: list(num) */) as /list /*returns: list(num)*/
	return vg_power_region_changes(samples)

/// Region `region`'s state as the native network last stepped it.
/proc/power_net_region_read(region as num) as /list /*returns: list(num)*/
	return vg_power_region_read(region)

// Declared world interfaces; physical implementations stay downstream.
/atom/movable/proc/containment_move(atom/destination) as num
	return FALSE
/atom/proc/containment_drop_location() as /atom
	return get_turf(src)
/atom/proc/containment_armor_share(key, penetration) as num
	return 0
/atom/proc/containment_bay_share(datum/relation_definition/slot/def, effect) as num
	return 1
/atom/movable/proc/containment_living() as num
	return FALSE
/atom/proc/containment_slot_changed(slot_id as text, atom/movable/thing, inserted as num) as null
	return
/// The thing a VARIANT() reference names, made at `where` (code/content/variants/variant_alias.dm).
/atom/proc/variant_make_at(path /*: path */, atom/where) as /atom
	return null
/// Makes a spawn list (`path` = count, or `path` = list(count, variant)) inside this atom.
/atom/proc/create_spawn_contents(list/spawn_list) as null
	for(var/path in spawn_list)
		create_spawn_line(path, spawn_list[path])
/// Makes one spawn-list line (`path` = count, or list(count, variant)) inside this atom.
/atom/proc/create_spawn_line(path /*: path */, value) as null
	var/list/spec = resolve_spawn_value(value)
	for(var/i in 1 to max(1, spec["count"]))
		new path(src)

/atom/proc/receive_containment_damage(datum/damage_packet/packet) as num
	return 0

/atom/movable/proc/containment_fire(temperature as num, volume as num) as num
	return

/atom/movable/proc/containment_move_flags() as num
	return rx?.containment_move_hooks || 0
/atom/movable/proc/set_containment_move_flags(value as num) as null
	if(!value && !rx)
		return
	var/datum/rx_state/S = rx_of(src)
	S.containment_move_hooks = value

/atom/movable/proc/containment_successor() as /atom/movable
	return rx?.containment_successor
/atom/movable/proc/set_containment_successor(atom/movable/value) as null
	if(!value && !rx)
		return
	var/datum/rx_state/S = rx_of(src)
	S.containment_successor = value


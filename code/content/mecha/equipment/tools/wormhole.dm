/obj/item/mecha_parts/mecha_equipment/wormhole_generator
	name = "wormhole generator"
	desc = "An exosuit module that allows generating of small quasi-stable wormholes."
	icon_state = "mecha_wholegen"
	equip_cooldown = 50
	energy_drain = 300
	range = RANGED

	equip_type = EQUIP_SPECIAL

/obj/item/mecha_parts/mecha_equipment/wormhole_generator/action(atom/target)
	if(!action_checks(target) || src.loc.z == 2) return
	var/list/theareas /*: list(/area) */ = list()
	for(var/area/AR in exterior_orange(100, chassis))
		if(AR in theareas) continue
		theareas += AR
	if(!theareas.len)
		return
	var/area/thearea = pick(theareas)
	var/list/L /*: list(/turf) */ = list()
	var/turf/pos = get_turf(src)
	for(var/turf/T in get_area_turfs(thearea.type))
		if(!T.density && pos.z == T.z)
			var/clear = 1
			for(var/obj/O in turf_contents_of_type(T, /obj))
				if(O.density)
					clear = 0
					break
			if(clear)
				L+=T
	if(!L.len)
		return
	var/turf/target_turf = pick(L)
	if(!target_turf)
		return
	chassis.use_power(energy_drain)
	set_ready_state(FALSE)
	var/obj/effect/portal/P = new /obj/effect/portal(get_turf(target))
	rel_set(P, nameof(P.target), target_turf)
	P.set_icon('icons/obj/objects.dmi')
	P.failchance = 0
	P.set_icon_state("anom")
	P.name = "wormhole"
	do_after_cooldown()
	src = null
	P.expire(rand(15 SECONDS, 30 SECONDS))
	return

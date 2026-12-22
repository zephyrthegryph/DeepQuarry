REGISTRY_MEMBERSHIP(/obj/effect/portal, REGISTRY_PORTALS)

/obj/effect/portal
	name = "portal"
	desc = "Looks unstable. Best to test it with the clown."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "portal"
	density = TRUE
	var/failchance = 5 as num
	/// Where it leads: a turf, a landmark, a beacon or a belly, not only an item.
	var/atom/target
	/// The hand teleporter that opened it (a portal opened any other way has none).
	var/obj/item/hand_tele/creator = null
	anchored = TRUE
	var/event = FALSE as num

CAPABILITIES(/obj/effect/portal)
	configure(movable_motion(lifecycle_lifetime = 30 SECONDS, unacidable = TRUE))
	ref_one(nameof(target))
	ref_one(nameof(creator), /obj/item/hand_tele)
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))
	op("enter_portal", hand(), label("Enter"), priority(OP_PRIORITY_DEFAULT - 1), then(PROC_REF(interaction_enter_portal)))
	op("ghost_follow", observer(), label("Go through"), priority(OP_PRIORITY_DEFAULT - 2), then(PROC_REF(portal_ghost_follow)))

/// Something walked into it (the bump action's notice).
/obj/effect/portal/proc/bumped_into(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	var/mob/M = N.bumper
	if(ismob(M) && !(isliving(M)))
		return	//do not send ghosts, zshadows, ai eyes, etc
	teleport(M)
	return

/obj/effect/portal/Crossed(atom/movable/AM as mob|obj)
	if(AM.is_incorporeal())
		if(!event)
			return
		if(isliving(AM))
			var/mob/living/L = AM
			var/datum/shadekin/SK = L.get_shadekin_state()
			if(SK)
				SK.attack_dephase(null, src)
	if(ismob(AM) && !(isliving(AM)))
		return	//do not send ghosts, zshadows, ai eyes, etc
	teleport(AM)
	return

/// Old attack_hand: step through the portal.
/obj/effect/portal/proc/interaction_enter_portal(datum/act/op/A) as num
	var/mob/user = A.actor
	if(istype(user) && !(isliving(user)))
		return OP_OK	//do not send ghosts, zshadows, ai eyes, etc
	teleport(user)
	return OP_OK

/obj/effect/portal/proc/teleport(atom/movable/M as mob|obj) as null
	if(istype(M, /obj/effect)) //sparks don't teleport
		return
	if (M.anchored&&istype(M, /obj/mecha))
		return
	if (icon_state == "portal1")
		return
	if (!( target_ref() ))
		consume(src)
		return
	if (istype(M, /atom/movable))
		// Prevent taurriding abuse.
		if(isliving(M))
			var/mob/living/L = M
			if(LAZYLEN(L?.buckled_mob_list()))
				var/datum/riding/R = L.riding_datum
				for(var/rider in L?.buckled_mob_list())
					R.force_dismount(rider)

		if(isbelly(target_ref()))
			if(target_ref() == M)
				return
			if(istype(M, /mob/living))
				var/mob/living/L = M
				if(pref_allowed(L, src, PREF_SPONT_PREY, PREF_ROLE_PREY) && pref_allowed(L, src, PREF_DEVOUR, PREF_ROLE_PREY))
					do_teleport(M, target_ref())
					return
		if(prob(failchance)) //oh dear a problem, put em in deep space
			set_icon_state("portal1")
			do_teleport(M, locate(rand(5, world.maxx - 5), rand(5, world.maxy -5), 3), 0)
		else
			do_teleport(M, target_ref(), 1) ///You will appear adjacent to the beacon

/// Relation view: target (reads null once it is gone).
/obj/effect/portal/proc/target_ref() as /atom
	return target

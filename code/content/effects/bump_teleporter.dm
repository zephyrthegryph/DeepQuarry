
/obj/effect/bump_teleporter
	name = "bump-teleporter"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x2"
	var/id = null			/* id of this bump_teleporter. */ //: num|text|null
	var/id_target = null	/* id of bump_teleporter which this moves you to. */ //: text|null
	invisibility = INVISIBILITY_ABSTRACT 		//nope, can't see this
	anchored = TRUE
	density = TRUE
	opacity = 0

REGISTRY_MEMBERSHIP(/obj/effect/bump_teleporter, REGISTRY_BUMP_TELEPORTERS)

CAPABILITIES(/obj/effect/bump_teleporter)
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))

/// Something walked into it (the bump action's notice).
/obj/effect/bump_teleporter/proc/bumped_into(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	var/atom/user = N.bumper
	if(!ismob(user))
		//user.loc = src.loc	//Stop at teleporter location
		return
	var/mob/M = user
	if(!id_target)
		//user.loc = src.loc	//Stop at teleporter location, there is nowhere to teleport to.
		return

	for(var/obj/effect/bump_teleporter/BT in REGISTRY_MEMBERS(REGISTRY_BUMP_TELEPORTERS))
		if(BT.id == src.id_target)
			M.forceMove(BT.loc) // Teleport to location with correct id. //
			return


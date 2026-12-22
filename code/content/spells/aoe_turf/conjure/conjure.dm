/*
Conjure spells spawn things (mobs, objs, turfs) in their summon_type
How they spawn stuff is decided by behaviour vars, which are explained below
*/

/datum/spell/aoe_turf/conjure
	name = "Conjure"
	desc = "This spell conjures objs of the specified types in range."

	school = "conjuration" //funny, that

	var/list/summon_type /* determines what exactly will be summoned */ //: list(path)
	//should be text, like list("/obj/machinery/bot/ed209")

	range = 0		//default values: only spawn on the player tile
	selection_type = "view"

	duration = 0 // 0=permanent, any other time in deciseconds - how long the summoned objects last for
	var/summon_amt = 1 as num //amount of objects summoned
	var/summon_exclusive = 0 as num //spawn one of everything, instead of random things

	var/list/newVars /* vars of the summoned objects will be replaced with those where they meet */ //: list(text = num|text)
	//should have format of list("emagged" = 1,"name" = "Wizard's Justicebot"), for example

	cast_sound = SFX_ITEMS_WELDER

/datum/spell/aoe_turf/conjure/cast(list/targets /*: list(/atom) */, mob/user)
	playsound(user, cast_sound, 50, 1)

	for(var/i=1,i <= summon_amt,i++)
		if(!targets.len)
			break
		var/summoned_object_type
		if(summon_exclusive)
			if(!length(summon_type))
				break
			summoned_object_type = LAZYACCESS(summon_type, 1)
			LAZYREMOVE(summon_type, summoned_object_type)
		else
			summoned_object_type = DEFAULTPICK(summon_type, null)
		var/turf/spawn_place = pick(targets)
		if(spell_flags & IGNOREPREV)
			targets -= spawn_place

		var/atom/summoned_object
		if(ispath(summoned_object_type,/turf))
			if(istype(get_turf(user),/turf/simulated/shuttle) || istype(spawn_place, /turf/simulated/shuttle))
				to_chat(user, span_warning("You can't build things on shuttles!"))
				continue
			spawn_place.ChangeTurf(summoned_object_type)
			summoned_object = spawn_place
		else
			summoned_object = new summoned_object_type(spawn_place)
		var/atom/movable/overlay/animation = new /atom/movable/overlay(spawn_place)
		animation.name = "conjure"
		animation.set_density(FALSE)
		animation.set_anchored(TRUE)
		animation.set_icon('icons/effects/effects.dmi')
		animation.set_plane(OBJ_PLANE)
		animation.set_layer(ABOVE_JUNK_LAYER)
		rel_set(animation, nameof(animation.master), summoned_object)

		for(var/varName in newVars)
			if(varName in summoned_object.vars)
				summoned_object.set_var_by_name(varName, LAZYACCESS(newVars, varName))

		if(duration)
			if(!istype(summoned_object, /turf))
				summoned_object.expire(duration)
		conjure_animation(animation, spawn_place)
	return

/datum/spell/aoe_turf/conjure/proc/conjure_animation(atom/movable/overlay/animation, turf/target) as null
	spent(animation)

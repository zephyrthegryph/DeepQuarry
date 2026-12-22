/*
Projectile spells make special projectiles (obj/item/spell_projectile) and fire them at targets
Dumbfire projectile spells fire directly ahead of the user
spell_projectiles call their spell's (carried) prox_cast when they get in range of a target
If the spell_projectile is seeking, it will update its target every process and follow them
*/

/datum/spell/targeted/projectile
	name = "projectile spell"

	range = 7

	var/proj_type = /obj/item/projectile/spell_projectile /* use these. They are very nice */ //: path|null

	var/proj_step_delay = 1 as num //lower = faster
	var/cast_prox_range = 1 as num

/datum/spell/targeted/projectile/cast(list/targets /*: list(/atom) */, mob/user, target_zone as text)

	if(istext(proj_type))
		proj_type = text2type(proj_type) // sanity filters

	for(var/atom/target in targets)
		var/obj/item/projectile/projectile = new proj_type(user.loc, user.dir)

		if(!projectile)
			return


		projectile.shot_from = user.name //fired from the user (the text the hit line prints)
		projectile.hitscan = !proj_step_delay
		projectile.speed = proj_step_delay
		if(istype(projectile, /obj/item/projectile/spell_projectile))
			var/obj/item/projectile/spell_projectile/SP = projectile
			rel_set(SP, nameof(SP.carried), src) //casting is magical
		projectile.def_zone = check_zone(BP_TORSO)
		projectile.old_style_target(target)
		projectile.fire()

/datum/spell/targeted/projectile/proc/choose_prox_targets(mob/user, atom/movable/spell_holder) as /list /*returns: list(/mob/living)*/
	var/list/targets /*: list(/mob/living) */ = list()
	for(var/mob/living/M in exterior_range(spell_holder, cast_prox_range))
		if(M == user && !(spell_flags & INCLUDEUSER))
			continue
		targets += M
	return targets

/datum/spell/targeted/projectile/proc/prox_cast(list/targets, atom/movable/spell_holder) as /list /*returns: list(/atom)*/
	return targets

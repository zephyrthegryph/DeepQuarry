/datum/spell/targeted/ethereal_jaunt
	name = "Ethereal Jaunt"
	desc = "This spell creates your ethereal form, temporarily making you invisible and able to pass through walls."

	school = "transmutation"
	charge_max = 300
	spell_flags = Z2NOCAST | NEEDSCLOTHES | INCLUDEUSER
	invocation = "none"
	invocation_type = SpI_NONE
	range = -1
	max_targets = 1
	cooldown_min = 100 //50 deciseconds reduction per rank
	duration = 50 //in deciseconds

	hud_state = "wiz_jaunt"

/datum/spell/targeted/ethereal_jaunt/cast(list/targets /*: list(/atom) */) //magnets, so mostly hardcoded
	for(var/mob/living/target in targets)
		target.set_transforming(1) //protects the mob from being transformed (replaced) midjaunt and getting stuck in bluespace
		if(target?.buckled_to())
			var/atom/movable/_tmp_buck_41 = target?.buckled_to()
			_tmp_buck_41.unbuckle_mob( target, TRUE)
		var/mobloc = get_turf(target.loc)
		var/obj/effect/dummy/spell_jaunt/holder = new /obj/effect/dummy/spell_jaunt( mobloc )
		var/atom/movable/overlay/animation = new /atom/movable/overlay( mobloc )
		animation.name = "water"
		animation.set_density(FALSE)
		animation.set_anchored(TRUE)
		animation.set_icon('icons/mob/mob.dmi')
		animation.set_plane(MOB_PLANE)
		animation.set_layer(ABOVE_MOB_LAYER)
		rel_set(animation, nameof(animation.master), holder)
		target.extinguish_mob()
		if(target?.buckled_to())
			var/atom/movable/_tmp_buck_42 = target?.buckled_to()
			_tmp_buck_42.unbuckle_mob( target, TRUE)
		jaunt_disappear(animation, target)
		target.forceMove(holder)
		target.set_transforming(0) //mob is safely inside holder now, no need for protection.
		jaunt_steam(mobloc)
		after(src, duration, PROC_REF(jaunt_resurface), with = list(target, holder, animation), keeps_dead = TRUE)

/// The jaunt ends: steam where the jaunter will come out.
/datum/spell/targeted/ethereal_jaunt/proc/jaunt_resurface(mob/living/target, obj/effect/dummy/spell_jaunt/holder, atom/movable/overlay/animation) as null
	if(!target || !holder || !animation)
		jaunt_finish(target, holder, animation)
		return
	var/mobloc = holder.last_valid_turf()
	animation.forceMove(mobloc)
	jaunt_steam(mobloc)
	target.set_canmove(0)
	holder.reappearing = 1
	after(src, 2 SECONDS, PROC_REF(jaunt_reform), with = list(target, holder, animation), keeps_dead = TRUE)

/datum/spell/targeted/ethereal_jaunt/proc/jaunt_reform(mob/living/target, obj/effect/dummy/spell_jaunt/holder, atom/movable/overlay/animation) as null
	if(!target || !holder || !animation)
		jaunt_finish(target, holder, animation)
		return
	jaunt_reappear(animation, target)
	after(src, 0.5 SECONDS, PROC_REF(jaunt_finish), with = list(target, holder, animation), keeps_dead = TRUE)

/datum/spell/targeted/ethereal_jaunt/proc/jaunt_finish(mob/living/target, obj/effect/dummy/spell_jaunt/holder, atom/movable/overlay/animation) as null
	var/mobloc = holder?.last_valid_turf() || get_turf(target)
	if(target)
		if(mobloc && !target.forceMove(mobloc))
			for(var/direction in list(1,2,4,8,5,6,9,10))
				var/turf/T = get_step(mobloc, direction)
				if(T)
					if(target.forceMove(T))
						break
		target.set_canmove(1)
		target.reset_perspective() // Fixes a blackscreen
	spent(animation)
	spent(holder)

/datum/spell/targeted/ethereal_jaunt/proc/jaunt_disappear(atom/movable/overlay/animation, mob/living/target) as null
	animation.set_icon_state("liquify")
	flick("liquify",animation)

/datum/spell/targeted/ethereal_jaunt/proc/jaunt_reappear(atom/movable/overlay/animation, mob/living/target) as null
	flick("reappear",animation)

/datum/spell/targeted/ethereal_jaunt/proc/jaunt_steam(mobloc /*: /turf */) as null
	var/datum/effect/effect/system/steam_spread/steam = new /datum/effect/effect/system/steam_spread()
	steam.set_up(10, 0, mobloc)
	steam.start()

/obj/effect/dummy/spell_jaunt
	name = "water"
	resistance_flags = BOMB_PROOF
	icon = 'icons/effects/effects.dmi'
	icon_state = "nothing"
	var/canmove = 1 as num
	var/reappearing = 0 as num
	density = FALSE
	anchored = TRUE
	var/tmp/turf/last_valid_turf

/obj/effect/dummy/spell_jaunt/proc/remember_turf() as null
	rel_set(src, nameof(last_valid_turf), get_turf(loc))

CAPABILITIES(/obj/effect/dummy/spell_jaunt)
	setup(PROC_REF(remember_turf))
	owns_many(nameof(contents), on_destroy = ON_DESTROY_SPILL)
	extend(/datum/act/hit/projectile, instead(then(GLOBAL_PROC_REF(act_absorbed))))
	ref_one(nameof(last_valid_turf))

/obj/effect/dummy/spell_jaunt/relaymove(mob/user, direction as num)
	if (!src.canmove || reappearing) return
	// Through a route's page seams onto the canonical neighbour's live turf, as a step (exterior_next_cell(): get_step() off a route); a page
	// that is not resident is requested and the jaunt waits for it, as a walker's step does.
	var/next = exterior_next_cell(src, direction, user)
	if(next == EXTERIOR_STEP_REFUSED)
		src.canmove = 0
		after(src, 0.2 SECONDS, PROC_REF(allow_move))
		return
	var/turf/newLoc = isturf(next) ? next : null
	if(newLoc && !(newLoc.flags & NOJAUNT))
		loc = newLoc // ALLOW(containment): jaunt holder abstract move: must not trigger Entered/Crossed
		var/turf/T = get_turf(loc)
		if(!T.contains_dense_objects())
			rel_set(src, nameof(last_valid_turf), T)
	else
		to_chat(user, span_warning("Some strange aura is blocking the way!"))
	src.canmove = 0
	after(src, 0.2 SECONDS, PROC_REF(allow_move))


/obj/effect/dummy/spell_jaunt/proc/allow_move() as null
	canmove = 1

/// the last_valid_turf this refers to (a relation view: null once it is deleted).
/obj/effect/dummy/spell_jaunt/proc/last_valid_turf() as /turf
	return last_valid_turf

/obj/item/extinguisher
	name = "fire extinguisher"
	desc = "A traditional red fire extinguisher."
	icon = 'icons/obj/items.dmi'
	icon_state = "fire_extinguisher0"
	item_state = "fire_extinguisher"
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(MAT_STEEL, 90)

	var/spray_particles = 3 as num
	var/spray_amount = 10 as num	//units of liquid per particle
	var/max_water = 300 as num
	COOLDOWN_DECLARE(use_cooldown)
	var/safety = 1 as num
	var/sprite_name = "fire_extinguisher" as text
	var/rand_overlays = 6 as num

/obj/item/extinguisher/mini
	name = "fire extinguisher"
	desc = "A light and compact fibreglass-framed model fire extinguisher."
	icon_state = "miniFE0"
	item_state = "miniFE"
	w_class = ITEMSIZE_SMALL
	max_water = 150
	spray_particles = 3
	sprite_name = "miniFE"
	rand_overlays = 0

/obj/item/extinguisher/atmo
	name = "atmospheric fire extinguisher"
	desc = "A heavy duty fire extinguisher meant to fight large fires."
	icon_state = "atmos_extinguisher0"
	item_state = "atmos_extinguisher"
	w_class = ITEMSIZE_LARGE
	max_water = 600
	spray_particles = 3
	sprite_name = "atmos_extinguisher"
	rand_overlays = 0

CAPABILITIES(/obj/item/extinguisher/mini)
	configure(item_thrown(force = 2))
	configure(item_combat(force = 3.0))
	configure(item_sounds(hit = TRAIT_NONE))
	configure(reagents(starts = list(REAGENT_ID_FIREFOAM = 150)))
CAPABILITIES(/obj/item/extinguisher/atmo)
	configure(item_thrown(force = 12))
	configure(item_combat(force = 12))
	configure(reagents(add = list(REAGENT_ID_FIREFOAM = 300))) // 600 total

/// Which of the random decal overlays this extinguisher wears (0: none), rolled when it spawns.
/obj/item/extinguisher/var/overlay_choice = 0 as num

/// Rolled before init (rolls()): which decal overlay this extinguisher wears (0: none).
/obj/item/extinguisher/proc/roll_overlay_choice(datum/roller/R) as num
	if(!rand_overlays)
		return 0
	return R.number(1, rand_overlays)

/obj/item/extinguisher/draw(datum/look/look)
	..()
	look.overlay("[item_state]O[overlay_choice]", when = overlay_choice > 0)

/obj/item/extinguisher/examine(mob/user)
	. = ..()
	if(exterior_dist(user, src) == 0)
		. += "[src] has [src.reagents.total_volume] units of foam left!"

CAPABILITIES(/obj/item/extinguisher)
	configure(movable_motion(throw_range = 10, throw_speed = 2))
	rolls(nameof(overlay_choice), PROC_REF(roll_overlay_choice))
	configure(item_thrown(force = 10))
	configure(item_combat(force = 10, attack_verbs = list("slammed", "whacked", "bashed", "thunked", "battered", "bludgeoned", "thrashed")))
	configure(item_sounds(hit = SFX_WEAPONS_SMASH, drop = SFX_ITEMS_DROP_GASCAN, pickup = SFX_ITEMS_PICKUP_GASCAN))
	reagents(nameof(max_water), starts = list(REAGENT_ID_FIREFOAM = 300))
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/extinguisher/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	safety = !safety
	set_icon_state("[sprite_name][!safety]")
	desc = "The safety is [safety ? "on" : "off"]."
	to_chat(user, "The safety is [safety ? "on" : "off"].")
	return TRUE

/obj/item/extinguisher/proc/propel_object(obj/O, mob/user, movementdirection as num) as null
	if(O.anchored) return

	// Six pushes slowing down (each sets a chair's propelled countdown), then three more.
	var/static/list/move_speed /*: list(num) */ = list(1, 1, 1, 2, 2, 3, 3, 3, 3)
	var/delay = 0
	for(var/i in 1 to 9)
		after(O, delay, TYPE_PROC_REF(/obj, extinguisher_propel_step), with = list(user, movementdirection, i <= 6 ? 6 - i : null), keeps_dead = TRUE)
		delay += move_speed[i]

/// One push of an extinguisher's recoil on the thing its user sits on.
/obj/proc/extinguisher_propel_step(mob/user, movementdirection as num, propelled as num) as null
	if(istype(src, /obj/structure/bed/chair))
		var/obj/structure/bed/chair/C = src
		if(!isnull(propelled))
			C.propelled = propelled
	if(!user)
		return
	Move(get_step(user, movementdirection), movementdirection)

/obj/item/extinguisher/afterattack(atom/target, mob/user, flag as num)
	//TODO; Add support for reagents in water.

	if( istype(target, /obj/structure/reagent_dispensers) && flag)
		var/obj/o = target
		var/amount = o.reagents.trans_to_obj(src, 50)
		to_chat(user, span_notice("You fill [src] with [amount] units of the contents of [target]."))
		play_sfx(src, SFX_EFFECTS_REFILL)
		return

	if (!safety)
		if (src.reagents.total_volume < 1)
			to_chat(user, span_notice("\The [src] is empty."))
			return

		if (!COOLDOWN_FINISHED(src, use_cooldown))
			return

		COOLDOWN_START(src, use_cooldown, 2 SECONDS)

		play_sfx(src, SFX_EFFECTS_EXTINGUISH)

		var/direction = get_dir(src,target)

		if(user?.buckled_to() && isobj(user?.buckled_to()))
			propel_object(user?.buckled_to(), user, turn(direction,180))

		var/turf/T = get_turf(target)
		var/turf/T1 = get_step(T,turn(direction, 90))
		var/turf/T2 = get_step(T,turn(direction, -90))

		var/list/the_targets /*: list(/turf) */ = list(T,T1,T2)

		for(var/a = 1 to spray_particles)
			spray_particle(a, the_targets, user)

		if((istype(user.loc, /turf/space)) || (user.lastarea.get_gravity() == 0))
			STATE_SET(user, mob_misc, inertia_dir, get_dir(target, user))
			step(user, STATE_GET(user, mob_misc, inertia_dir))
	else
		return ..()
	return

/obj/item/extinguisher/proc/spray_particle(a as num, list/the_targets /*: list(/turf) */, mob/user = null) as null
	if(!src || !reagents.total_volume) return

	var/obj/effect/effect/water/W = new /obj/effect/effect/water(get_turf(src))
	var/turf/my_target
	if(a <= the_targets.len)
		my_target = the_targets[a]
	else
		my_target = pick(the_targets)
	W.create_reagents(spray_amount)
	reagents.trans_to_obj(W, spray_amount, user = user)
	W.tint_from_reagents()
	W.set_up(my_target, user = user)

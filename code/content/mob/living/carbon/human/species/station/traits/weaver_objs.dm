// Structures

/obj/effect/weaversilk
	name = "weaversilk web"
	desc = "A thin layer of fiberous webs. It looks like it can be torn down with one strong hit."
	icon = 'icons/vore/weaver_icons_vr.dmi'
	anchored = TRUE
	density = FALSE

CAPABILITIES(/obj/effect/weaversilk)
	extend(/datum/act/hit/generic, instead(then(PROC_REF(smashed_by))))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(blasted_away))))
	op("hit_weaversilk", item(/obj/item), label("Hit"), then(PROC_REF(interaction_hit_weaversilk)))
	op("tear_weaversilk", hand(), stance(I_HURT), label("Tear down"), then(PROC_REF(interaction_tear_weaversilk)))

/// Any blast destroys the silk outright.
/obj/effect/weaversilk/proc/blasted_away(datum/act/A) as num
	spent(src)
	return TRUE

/// Old attackby: any real hit tears the silk (afterattack still follows, as before).
/obj/effect/weaversilk/proc/interaction_hit_weaversilk(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	var/obj/item/W = held
	user.setClickCooldown(user.get_attack_speed(W))

	if(combat_of(W).force)
		act_message(user, src, others = span_warning("%T% has been [LAZYLEN(combat_of(W).attack_verbs) ? pick(combat_of(W).attack_verbs) : "attacked"] with %I% by %U%."), item = W)
		consume(src, user)
	return OP_PASS

/obj/effect/weaversilk/bullet_act(obj/item/projectile/Proj)
	..()
	if(Proj.get_structure_damage())
		consume(src)

/// Heat behaviour rule: silk burns away and feeds the fire.
/obj/effect/weaversilk/proc/rule_burn_away(datum/rule/rule) as null
	var/turf/T = get_turf(src)
	T?.feed_lingering_fire(0.1)
	destroyed(src, null, BURN)

/obj/effect/weaversilk/proc/smashed_by(datum/act/hit/generic/A) as num
	var/mob/user = A.attacker
	var/damage = A.damage
	if(damage)
		consume(src, user)
	return OP_OK

/// Old attack_hand on harm intent: tear the silk down by hand.
/obj/effect/weaversilk/proc/interaction_tear_weaversilk(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user,span_warning("You easily tear down [name]."))
	consume(src, user)
	return TRUE

/obj/effect/weaversilk/floor
	var/possible_icon_states = list("floorweb1", "floorweb2", "floorweb3", "floorweb4", "floorweb5", "floorweb6", "floorweb7", "floorweb8") //: list(text)
	plane = DIRTY_PLANE
	layer = DIRTY_LAYER

CAPABILITIES(/obj/effect/weaversilk/floor)
	rolls(nameof(icon_state), PROC_REF(roll_icon_state))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/effect/weaversilk/floor/proc/roll_icon_state(datum/roller/R) as text
	return R.choose(possible_icon_states)

/obj/effect/weaversilk/wall
	name = "weaversilk web wall"
	desc = "A thin layer of fiberous webs, but just thick enough to block your way. It looks like it can be torn down with one strong hit."
	icon_state = "wallweb1"
	var/possible_icon_states = list("wallweb1", "wallweb2", "wallweb3") //: list(text)
	density = TRUE

CAPABILITIES(/obj/effect/weaversilk/wall)
	rolls(nameof(icon_state), PROC_REF(roll_icon_state))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/effect/weaversilk/wall/proc/roll_icon_state(datum/roller/R) as text
	return R.choose(possible_icon_states)

/obj/effect/weaversilk/wall/CanPass(atom/movable/mover, turf/target)
	var/mob/living/L = mover
	if(istype(L) && L.get_weaver_state()) //only spooders can move on by
		return TRUE
	return FALSE

/obj/structure/bed/double/weaversilk_nest
	name = "weaversilk nest"
	desc = "A nest of some kind, made of fiberous material."
	icon = 'icons/vore/weaver_icons_vr.dmi'
	icon_state = "nest"
	base_icon = "nest"

/// Draws none of what the types above draw.
/obj/structure/bed/double/weaversilk_nest/look_parts(datum/look/look)
	return

CAPABILITIES(/obj/structure/bed/double/weaversilk_nest)
	op("tear_down", hand(), stance(I_HURT), label("Tear down"), priority(OP_PRIORITY_NORMAL + 1), then(PROC_REF(interaction_tear_down)))
	op("weaversilk_nest_interaction_item", item(/obj/item), label("Use"), then(PROC_REF(weaversilk_nest_interaction_item)))

/// Old attackby.
/obj/structure/bed/double/weaversilk_nest/proc/weaversilk_nest_interaction_item(datum/act/op/A) as num
	var/obj/item/W = A.held
	if(W.has_tool_quality(TOOL_WRENCH) || istype(W,/obj/item/stack) || W.has_tool_quality(TOOL_WIRECUTTER))
		return OP_PASS
	return OP_DECLINE

/// Old attack_hand's harm branch: tear the empty nest down (combat mode only).
/obj/structure/bed/double/weaversilk_nest/proc/interaction_tear_down(datum/act/op/A) as num
	var/mob/user = A.actor
	if(has_buckled_mobs())
		return OP_DECLINE
	to_chat(user,span_warning("You easily tear down [name]."))
	consume(src, user)
	return TRUE

/obj/effect/weaversilk/trap
	name = "weaversilk trap"
	desc = "A silky, yet firm trap. Be careful not to step into it! Or don't..."
	icon_state = "trap"
	var/trap_active = TRUE as num
	can_buckle = TRUE

/obj/effect/weaversilk/trap/Crossed(atom/movable/AM as mob|obj)
	if(AM.is_incorporeal())
		return
	var/mob/living/L = AM
	if(istype(L) && L.get_weaver_state())
		return
	if(isliving(AM) && trap_active)
		if(L.m_intent == I_RUN)
			act_message(L, src, MSG_SELF(span_danger("You step on %T%!")), \
				MSG_OTHERS(span_danger("%U% steps on %T%.")), \
				MSG_BLIND(span_infoplain(span_bold("You hear a squishy noise!"))), chat_type = MESSAGE_TYPE_WARNING)
			set_dir(L.dir)
			buckle_mob(L)
			L.status_at_least(STAT_STUNNED, 1)
			to_chat(L, span_danger("The sticky fibers of \the [src] ensnare, trapping you in place!"), type = MESSAGE_TYPE_WARNING)
			trap_active = FALSE
			desc += " Actually, it looks like it's been all spent."
	..()

CAPABILITIES(/obj/effect/weaversilk/trap)
	op("swallow", item(/atom/movable), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT - 1), label("Swallow"), then(TYPE_PROC_REF(/atom, op_swallow)))

// Items

// TODO: Spidersilk clothing and actual bindings, once sprites are ready.

/obj/item/clothing/suit/weaversilk_bindings
	icon = 'icons/vore/custom_clothes_vr.dmi'
	icon_override = 'icons/vore/custom_clothes_vr.dmi'
	name = "weaversilk bindings"
	desc = "A webbed cocoon that completely restrains the wearer."
	icon_state = "web_bindings"
	// Teshari sprite, this was originally aof the old web bindings
	sprite_sheets = list(
		SPECIES_TESHARI = 'icons/vore/custom_onmob_yw.dmi'
		)
	// end

CAPABILITIES(/obj/item/clothing/suit/weaversilk_bindings)
	configure(item_worn(covers = CHEST|LEGS|FEET|ARMS|HANDS, hides = HIDEGLOVES|HIDESHOES|HIDEJUMPSUIT|HIDETAIL))

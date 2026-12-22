/*
 * /datum/projectile_effects — unified effect payload for /obj/item/projectile.
 *
 * Consolidates the per-projectile var scatter (stun/weaken/paralyze/agony/
 * incendiary/flammability/modifier) behind a single datum that can be:
 *   - Declared once in a type definition and shared across all instances (static).
 *   - Composed from multiple sources at fire-time.
 *   - Extended by subtype projectiles without duplicating apply logic.
 *
 * Usage pattern (type definition):
 *   /obj/item/projectile/my_custom
 *       var/static/datum/projectile_effects/effects = new(
 *           stun = 3, weaken = 2, agony = 20
 *       )
 *
 * Usage pattern (apply in on_hit override):
 *   /obj/item/projectile/my_custom/on_hit(atom/target, blocked, def_zone)
 *       if(effects)
 *           effects.apply_to_mob(target, def_zone, blocked)
 *       return ..()
 *
 * The datum does NOT replace the base projectile vars — those remain for
 * backwards compatibility with the many call sites that set them directly.
 * The datum is an *additive* mechanism for complex projectile subtypes.
 */

/datum/projectile_effects
	/// Stun duration (deciseconds).
	var/stun = 0 as num
	/// Weaken duration (deciseconds).
	var/weaken = 0 as num
	/// Paralyze duration (deciseconds).
	var/paralyze = 0 as num
	/// Irradiate amount.
	var/irradiate = 0 as num
	/// Stutter duration (deciseconds).
	var/stutter = 0 as num
	/// Eye-blur duration (deciseconds).
	var/eyeblur = 0 as num
	/// Drowsy duration (deciseconds).
	var/drowsy = 0 as num
	/// Agony (pain injury) amount.
	var/agony = 0 as num
	/// Incendiary level: 0 = none, 1 = ignite, 2 = trail of fire, 3 = intense fire.
	var/incendiary = 0 as num
	/// Fire-stack amount for the above incendiary level.
	var/flammability = 0 as num
	/// If set, apply this modifier type to struck living mobs.
	var/modifier_type_to_apply = null //: path|null
	/// Duration for modifier_type_to_apply (null = permanent).
	var/modifier_duration = null //: num|null

/datum/projectile_effects/New(
	stun = 0 as num, weaken = 0 as num, paralyze = 0 as num, irradiate = 0 as num,
	stutter = 0 as num, eyeblur = 0 as num, drowsy = 0 as num, agony = 0 as num,
	incendiary = 0 as num, flammability = 0 as num,
	modifier_type_to_apply /*: path */ = null, modifier_duration /*: num */ = null
)
	..()
	src.stun                  = stun
	src.weaken                = weaken
	src.paralyze              = paralyze
	src.irradiate             = irradiate
	src.stutter               = stutter
	src.eyeblur               = eyeblur
	src.drowsy                = drowsy
	src.agony                 = agony
	src.incendiary            = incendiary
	src.flammability          = flammability
	src.modifier_type_to_apply = modifier_type_to_apply
	src.modifier_duration     = modifier_duration


/// Apply mob-targeted effects.  Returns TRUE if any effect was applied.
/// blocked: armor absorption percentage; >= 100 suppresses all effects.
/datum/projectile_effects/proc/apply_to_mob(mob/living/target, def_zone as text, blocked = 0 as num) as num
	if(!isliving(target))
		return FALSE
	if(blocked >= 100)
		return FALSE
	var/mob/living/L = target
	L.apply_effects(stun, weaken, paralyze, irradiate, stutter, eyeblur, drowsy, agony, blocked, incendiary, flammability)
	if(modifier_type_to_apply)
		L.apply_body_effect(modifier_type_to_apply, modifier_duration)
	return TRUE

/// Apply turf-targeted effects (incendiary hotspot, etc.).
/// This is separate from the mob path so arc/mortar projectiles can affect
/// the landing tile without requiring a living target.
/datum/projectile_effects/proc/apply_to_turf(turf/T, obj/item/projectile/source) as null
	if(!isturf(T))
		return
	if(incendiary && source && source.obj_damage_type() == BURN)
		T.hotspot_expose(700, 5)

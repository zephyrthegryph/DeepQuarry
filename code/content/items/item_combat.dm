// ---- how an item fights: the item_combat() type trait (doc/rewrite/proposals/base_vars.md) ----
//
// An item's melee numbers are per-type data in its CAPABILITIES block, not vars on /obj/item:
//
//	CAPABILITIES(/obj/item/material/knife)
//		configure(item_combat(force = 10, sharp = TRUE, edge = TRUE))
//
// force (damage), sharp (cuts), edge (dismembers), armor_penetration, windup / recovery (deciseconds; 0: the w_class default), sweep
// (TRUE: a 3-tile arc, FALSE: one tile, null: the size default), can_cleave, attack_speed (click delay), reach (tiles) and attack_verbs (the
// attack verb list, shared: never mutate it, write a new list). Read with combat_of(I).force (combat_of_type(path) for a type's
// declaration). A value that changes at run time (a lit energy sword) is written with set_<old var>(), which gives the item its own copy
// and publishes ITEM_COMBAT_KEY.

STATIC_ENTRY(item_combat)

/proc/item_combat(force = null as num, sharp = null as num, edge = null as num, armor_penetration = null as num, windup = null as num, recovery = null as num, sweep = null, can_cleave = null as num, attack_speed = null as num, reach = null as num, attack_verbs /*: list(text)|text */ = null, embed_chance = null as num, injury_kind = null as num, injury_kinds /*: alist(num = num)|text */ = null) as /datum/entry
	return entry_make(ENTRY_ITEM_COMBAT, null, list("force" = force, "sharp" = sharp, "edge" = edge, "armor_penetration" = armor_penetration, "windup" = windup, "recovery" = recovery, "sweep" = sweep, "can_cleave" = can_cleave, "attack_speed" = attack_speed, "reach" = reach, "attack_verbs" = attack_verbs, "embed_chance" = embed_chance, "injury_kind" = injury_kind, "injury_kinds" = injury_kinds))

/datum/type_trait/item_combat
	var/force = 0 as num
	var/sharp = FALSE as num
	var/edge = FALSE as num
	var/armor_penetration = 0 as num
	var/windup = 0 as num
	var/recovery = 0 as num
	var/sweep = null //: num|null
	var/can_cleave = FALSE as num
	var/attack_speed = DEFAULT_ATTACK_COOLDOWN as num
	var/reach = 1 as num
	var/list/attack_verbs //: list(text)
	/// Chance (0-100) to embed in a body it hits; 0 never, -1 the size default (embed_chance_now()).
	var/embed_chance = -1 as num
	/// INJURY_* this item inflicts as a weapon (or projectile, or thrown); its object damage is derived from it (injury_kind_obj_damage_type()).
	var/injury_kind = INJURY_BLUNT as num
	/// Mixed hits: INJURY_* -> share of the damage, e.g. alist(INJURY_BURN = 1/3, INJURY_CUT = 2/3); null = all injury_kind. Shared: never mutate it.
	var/alist/injury_kinds //: alist(text = num)

/datum/type_trait/item_combat/copy_values(datum/type_trait/item_combat/into)
	into.force = force
	into.sharp = sharp
	into.edge = edge
	into.armor_penetration = armor_penetration
	into.windup = windup
	into.recovery = recovery
	into.sweep = sweep
	into.can_cleave = can_cleave
	into.attack_speed = attack_speed
	into.reach = reach
	into.attack_verbs = attack_verbs
	into.embed_chance = embed_chance
	into.injury_kind = injury_kind
	into.injury_kinds = injury_kinds

/datum/entry_engine/type_trait/item_combat
	kind = ENTRY_ITEM_COMBAT
	trait_type = /datum/type_trait/item_combat
	publish_key = ITEM_COMBAT_KEY
	base_type = /obj/item
	var_names = list("force" = "force", "sharp" = "sharp", "edge" = "edge", "armor_penetration" = "armor_penetration", "melee_windup" = "windup", "melee_recovery" = "recovery", "melee_sweep" = "sweep", "can_cleave" = "can_cleave", "attackspeed" = "attack_speed", "reach" = "reach", "attack_verb" = "attack_verbs", "embed_chance" = "embed_chance", "injury_kind" = "injury_kind", "injury_kinds" = "injury_kinds")

/// How `I` fights (its own values once one was set at run time). Read only.
READS_AS(/proc/combat_of, ITEM_COMBAT_KEY)
/proc/combat_of(obj/item/I) as /datum/type_trait/item_combat
	READS_FROM(I)
	return type_trait_of(I, ENTRY_ITEM_COMBAT)

/// How an item type declares it fights (no instance): the old initial(force).
/proc/combat_of_type(type /*: path */) as /datum/type_trait/item_combat
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_ITEM_COMBAT)

/obj/item/proc/set_force(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "force", value)

/obj/item/proc/set_sharp(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "sharp", value)

/obj/item/proc/set_edge(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "edge", value)

/obj/item/proc/set_armor_penetration(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "armor_penetration", value)

/obj/item/proc/set_melee_windup(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "windup", value)

/obj/item/proc/set_melee_recovery(value /*: num */) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "recovery", value)

/obj/item/proc/set_melee_sweep(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "sweep", value)

/obj/item/proc/set_can_cleave(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "can_cleave", value)

/obj/item/proc/set_attackspeed(value /*: num */) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "attack_speed", value)

/obj/item/proc/set_reach(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "reach", value)

/obj/item/proc/set_attack_verb(value /*: list(text)|text */) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "attack_verbs", value)

/obj/item/proc/set_embed_chance(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "embed_chance", value)

/obj/item/proc/set_injury_kind(value as num) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "injury_kind", value)

/obj/item/proc/set_injury_kinds(value /*: alist(num = num)|text */) as num
	return set_trait(src, ENTRY_ITEM_COMBAT, "injury_kinds", value)

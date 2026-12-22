// How an item works as a tool: the item_tooling() type trait (doc/rewrite/proposals/base_vars.md). speed, pry and climbing are per-type
// data in CAPABILITIES (configure(item_tooling(speed = 0.5))), read with tooling_of(I).speed; set_toolspeed() writes the item's own copy.

STATIC_ENTRY(item_tooling)

/proc/item_tooling(speed = null as num, pry = null as num, climbing = null as num) as /datum/entry
	return entry_make(ENTRY_ITEM_TOOLING, null, list("speed" = speed, "pry" = pry, "climbing" = climbing))

/datum/type_trait/item_tooling
	var/speed = 1 as num	// multiplier on tool work time: 0.5 works twice as fast
	var/pry = 0 as num	// can pry doors open
	var/climbing = FALSE as num	// lets its holder climb cliffs and walls

/datum/type_trait/item_tooling/copy_values(datum/type_trait/item_tooling/into)
	into.speed = speed
	into.pry = pry
	into.climbing = climbing

/datum/entry_engine/type_trait/item_tooling
	kind = ENTRY_ITEM_TOOLING
	trait_type = /datum/type_trait/item_tooling
	publish_key = ITEM_TOOLING_KEY
	base_type = /obj/item
	var_names = list("toolspeed" = "speed", "pry" = "pry", "rock_climbing" = "climbing")

/// The holder's item_tooling values (its own once one was set at run time). Read only.
READS_AS(/proc/tooling_of, ITEM_TOOLING_KEY)
/proc/tooling_of(obj/item/holder) as /datum/type_trait/item_tooling
	READS_FROM(holder)
	return type_trait_of(holder, ENTRY_ITEM_TOOLING)

/// What a type declares (no instance): the old initial().
/proc/tooling_of_type(type) as /datum/type_trait/item_tooling
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_ITEM_TOOLING)

/obj/item/proc/set_toolspeed(value as num) as num
	return set_trait(src, ENTRY_ITEM_TOOLING, "speed", value)

/obj/item/proc/set_pry(value as num) as num
	return set_trait(src, ENTRY_ITEM_TOOLING, "pry", value)

/obj/item/proc/set_rock_climbing(value /*: num */) as num
	return set_trait(src, ENTRY_ITEM_TOOLING, "climbing", value)

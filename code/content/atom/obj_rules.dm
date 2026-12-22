// Per-type rules of an object: the obj_rules() type trait (doc/rewrite/proposals/base_vars.md). Declared in CAPABILITIES
// (configure(obj_rules(tk_reach = FALSE))), read with rules_of(O).tk_reach, written at run time with set_<old var>().
//
//   tk_reach   telekinesis can grab it
//   redgate_allowed   it can be taken through the redgate, in either direction
//   micro_target   micros may be targeted through it
//   surgery_cleanliness   a table or other surface surgery can be done on: how clean it keeps the work
//   show_messages   shown in place of its hit messages
//   sellable_type   the sale kind the sellable capability files it under
//   broken_icon   the icon state it takes when broken
//   show_examine   it shows on a mob that is examined (worn accessories, held items)
//   explosion_resistance   how much blast power it soaks up from an explosion passing its tile
//   debris_entry   the debris it leaves when destroyed (not disassembled): path = count, a shared list, never mutate it
//   can_speak   it speaks for something inside it (an MMI's brain)

STATIC_ENTRY(obj_rules)

/proc/obj_rules(tk_reach = null as num, redgate_allowed = null as num, micro_target = null as num, surgery_cleanliness = null as num, show_messages = null as num, sellable_type /*: path */ = null, broken_icon = null as text, show_examine = null as num, explosion_resistance = null as num, debris_entry = null, can_speak = null as num, insulation = null as num) as /datum/entry
	return entry_make(ENTRY_OBJ_RULES, null, list("tk_reach" = tk_reach, "redgate_allowed" = redgate_allowed, "micro_target" = micro_target, "surgery_cleanliness" = surgery_cleanliness, "show_messages" = show_messages, "sellable_type" = sellable_type, "broken_icon" = broken_icon, "show_examine" = show_examine, "explosion_resistance" = explosion_resistance, "debris_entry" = debris_entry, "can_speak" = can_speak, "insulation" = insulation))

/datum/type_trait/obj_rules
	var/insulation = 0 as num
	var/tk_reach = TRUE as num
	var/redgate_allowed = TRUE as num
	var/micro_target = FALSE as num
	var/surgery_cleanliness = 0 as num
	var/show_messages = null //: num|null
	var/sellable_type = null //: path|null
	var/broken_icon = null //: text|null
	var/show_examine = TRUE as num
	var/explosion_resistance = 0 as num
	var/list/debris_entry = null //: list(path = num)
	var/can_speak = FALSE as num

/datum/type_trait/obj_rules/copy_values(datum/type_trait/obj_rules/into)
	into.insulation = insulation
	into.tk_reach = tk_reach
	into.redgate_allowed = redgate_allowed
	into.micro_target = micro_target
	into.surgery_cleanliness = surgery_cleanliness
	into.show_messages = show_messages
	into.sellable_type = sellable_type
	into.broken_icon = broken_icon
	into.show_examine = show_examine
	into.explosion_resistance = explosion_resistance
	into.debris_entry = debris_entry
	into.can_speak = can_speak

/datum/entry_engine/type_trait/obj_rules
	kind = ENTRY_OBJ_RULES
	trait_type = /datum/type_trait/obj_rules
	publish_key = OBJ_RULES_KEY
	base_type = /obj
	var_names = list("insulation" = "insulation", "tk_reach" = "tk_reach", "redgate_allowed" = "redgate_allowed", "micro_target" = "micro_target", "surgery_cleanliness" = "surgery_cleanliness", "show_messages" = "show_messages", "sellable_type" = "sellable_type", "broken_icon_state" = "broken_icon", "show_examine" = "show_examine", "explosion_resistance" = "explosion_resistance", "debris_type" = "debris_entry", "can_speak" = "can_speak")

/// The holder's obj_rules values (its own once one was set at run time). Read only.
READS_AS(/proc/rules_of, OBJ_RULES_KEY)
/proc/rules_of(obj/holder) as /datum/type_trait/obj_rules
	READS_FROM(holder)
	return type_trait_of(holder, ENTRY_OBJ_RULES)

/// What a type declares (no instance): the old initial().
/proc/rules_of_type(type /*: path */) as /datum/type_trait/obj_rules
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_OBJ_RULES)

/obj/proc/set_tk_reach(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "tk_reach", value)

/obj/proc/set_redgate_allowed(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "redgate_allowed", value)

/obj/proc/set_micro_target(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "micro_target", value)

/obj/proc/set_surgery_cleanliness(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "surgery_cleanliness", value)

/obj/proc/set_show_messages(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "show_messages", value)

/obj/proc/set_sellable_type(value /*: path */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "sellable_type", value)

/obj/proc/set_broken_icon_state(value /*: text */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "broken_icon", value)

/obj/proc/set_show_examine(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "show_examine", value)

/obj/proc/set_explosion_resistance(value as num) as num
	return set_trait(src, ENTRY_OBJ_RULES, "explosion_resistance", value)

/obj/proc/set_can_speak(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "can_speak", value)

/obj/proc/set_insulation(value /*: num */) as num
	return set_trait(src, ENTRY_OBJ_RULES, "insulation", value)

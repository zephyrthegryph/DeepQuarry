// Per-type rules of a living mob: the living_rules() type trait (doc/rewrite/proposals/base_vars.md). Declared in CAPABILITIES
// (configure(living_rules(use_modern_ai = ...))), read with living_rules_of(A).use_modern_ai, written at run time with set_<old var>().
//
//   use_modern_ai / has_huds   which brain and HUD set it has
//   max_nutrition / force_max_speed   its food cap and speed lock
//   fire_*   how it reacts to being set alight
//   adminbus_trash / parasitic / appendage_color / vore_shred_time   vore leanings
//   composition_reagent   what it is made of when eaten
//   low_sorting_priority   sorted last in lists

STATIC_ENTRY(living_rules)

/proc/living_rules(use_modern_ai = null as num, has_huds = null as num, max_nutrition = null as num, fire_reaction = null as num, fire_trigger_proc = null as text, fire_trigger_verb = null as text, fire_heats_body = null as num, force_max_speed = null as num, adminbus_trash = null as num, parasitic = null as num, appendage_color = null as text, vore_shred_time = null as num, composition_reagent = null as text, low_sorting_priority = null as num, delete_on_death = null as num, say_list_type /*: path */ = null, vore_capacity = null as num, vore_capacity_ex = null, climbing_delay = null as num, vore_icon_bellies = null, species_sounds = null as text, life_set = null as num) as /datum/entry
	return entry_make(ENTRY_LIVING_RULES, null, list("use_modern_ai" = use_modern_ai, "has_huds" = has_huds, "max_nutrition" = max_nutrition, "fire_reaction" = fire_reaction, "fire_trigger_proc" = fire_trigger_proc, "fire_trigger_verb" = fire_trigger_verb, "fire_heats_body" = fire_heats_body, "force_max_speed" = force_max_speed, "adminbus_trash" = adminbus_trash, "parasitic" = parasitic, "appendage_color" = appendage_color, "vore_shred_time" = vore_shred_time, "composition_reagent" = composition_reagent, "low_sorting_priority" = low_sorting_priority, "delete_on_death" = delete_on_death, "say_list_type" = say_list_type, "vore_capacity" = vore_capacity, "vore_capacity_ex" = vore_capacity_ex, "climbing_delay" = climbing_delay, "vore_icon_bellies" = vore_icon_bellies, "species_sounds" = species_sounds, "life_set" = life_set))

/datum/type_trait/living_rules
	var/life_set = LIFE_SET_LIVING as num
	var/use_modern_ai = FALSE as num
	var/has_huds = FALSE as num
	var/max_nutrition = MAX_NUTRITION as num
	var/fire_reaction = FIRE_REACTION_BURN as num
	var/fire_trigger_proc = null //: text|null
	var/fire_trigger_verb = "ignited" as text
	var/fire_heats_body = FALSE as num
	var/force_max_speed = 0 as num
	var/adminbus_trash = FALSE as num
	var/parasitic = FALSE as num
	var/appendage_color = "#e03997" as text
	var/vore_shred_time = 45 SECONDS as num
	var/composition_reagent = null //: text|null
	var/low_sorting_priority = FALSE as num
	var/delete_on_death = FALSE as num
	var/say_list_type = /datum/say_list //: path
	var/vore_capacity = 0 as num
	var/vore_capacity_ex = list("stomach" = 0) //: list(text=num)
	/// How long a climb takes by default: mobs climb at quarter speed; the lower the faster. A species and worn gear may beat it.
	var/climbing_delay = 1.5 as num
	/// The belly sprite classes the mob has icons for (a belly picks one as its sprite); declared per type (/mob/living declares "stomach"); shared, never mutate it: set_vore_icon_bellies() writes a new list.
	var/list/vore_icon_bellies //: list(text)
	/// The species-sound set it speaks and emotes with (get_species_sound()); "None" has nothing.
	var/species_sounds = "None" as text

/datum/type_trait/living_rules/copy_values(datum/type_trait/living_rules/into)
	into.life_set = life_set
	into.use_modern_ai = use_modern_ai
	into.has_huds = has_huds
	into.max_nutrition = max_nutrition
	into.fire_reaction = fire_reaction
	into.fire_trigger_proc = fire_trigger_proc
	into.fire_trigger_verb = fire_trigger_verb
	into.fire_heats_body = fire_heats_body
	into.force_max_speed = force_max_speed
	into.adminbus_trash = adminbus_trash
	into.parasitic = parasitic
	into.appendage_color = appendage_color
	into.vore_shred_time = vore_shred_time
	into.composition_reagent = composition_reagent
	into.low_sorting_priority = low_sorting_priority
	into.delete_on_death = delete_on_death
	into.say_list_type = say_list_type
	into.vore_capacity = vore_capacity
	into.vore_capacity_ex = vore_capacity_ex
	into.climbing_delay = climbing_delay
	into.vore_icon_bellies = vore_icon_bellies
	into.species_sounds = species_sounds

/datum/entry_engine/type_trait/living_rules
	kind = ENTRY_LIVING_RULES
	trait_type = /datum/type_trait/living_rules
	publish_key = LIVING_RULES_KEY
	base_type = /mob/living
	var_names = list("life_set" = "life_set", "use_modern_ai" = "use_modern_ai", "has_huds" = "has_huds", "max_nutrition" = "max_nutrition", "fire_reaction" = "fire_reaction", "fire_trigger_proc" = "fire_trigger_proc", "fire_trigger_verb" = "fire_trigger_verb", "fire_heats_body" = "fire_heats_body", "force_max_speed" = "force_max_speed", "adminbus_trash" = "adminbus_trash", "parasitic" = "parasitic", "appendage_color" = "appendage_color", "vore_shred_time" = "vore_shred_time", "composition_reagent" = "composition_reagent", "low_sorting_priority" = "low_sorting_priority", "delete_on_death" = "delete_on_death", "say_list_type" = "say_list_type", "vore_capacity" = "vore_capacity", "vore_capacity_ex" = "vore_capacity_ex", "climbing_delay" = "climbing_delay", "vore_icon_bellies" = "vore_icon_bellies", "species_sounds" = "species_sounds")

/// The holder's living_rules values (its own once one was set at run time). Read only.
READS_AS(/proc/living_rules_of, LIVING_RULES_KEY)
/proc/living_rules_of(mob/living/holder) as /datum/type_trait/living_rules
	READS_FROM(holder)
	return type_trait_of(holder, ENTRY_LIVING_RULES)

/// What a type declares (no instance): the old initial().
/proc/living_rules_of_type(type) as /datum/type_trait/living_rules
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_LIVING_RULES)

/mob/living/proc/set_use_modern_ai(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "use_modern_ai", value)

/mob/living/proc/set_has_huds(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "has_huds", value)

/mob/living/proc/set_max_nutrition(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "max_nutrition", value)

/mob/living/proc/set_fire_reaction(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "fire_reaction", value)

/mob/living/proc/set_fire_trigger_proc(value /*: text */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "fire_trigger_proc", value)

/mob/living/proc/set_fire_trigger_verb(value /*: text */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "fire_trigger_verb", value)

/mob/living/proc/set_fire_heats_body(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "fire_heats_body", value)

/mob/living/proc/set_force_max_speed(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "force_max_speed", value)

/mob/living/proc/set_adminbus_trash(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "adminbus_trash", value)

/mob/living/proc/set_parasitic(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "parasitic", value)

/mob/living/proc/set_appendage_color(value as text) as num
	return set_trait(src, ENTRY_LIVING_RULES, "appendage_color", value)

/mob/living/proc/set_species_sounds(value /*: text */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "species_sounds", value)

/mob/living/proc/set_vore_icon_bellies(value) as num
	return set_trait(src, ENTRY_LIVING_RULES, "vore_icon_bellies", value)

/mob/living/proc/set_climbing_delay(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "climbing_delay", value)

/mob/living/proc/set_vore_shred_time(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "vore_shred_time", value)

/mob/living/proc/set_composition_reagent(value as text) as num
	return set_trait(src, ENTRY_LIVING_RULES, "composition_reagent", value)

/mob/living/proc/set_low_sorting_priority(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "low_sorting_priority", value)

/mob/living/proc/set_delete_on_death(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "delete_on_death", value)

/mob/living/proc/set_say_list_type(value /*: path */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "say_list_type", value)

/mob/living/proc/set_vore_capacity(value as num) as num
	return set_trait(src, ENTRY_LIVING_RULES, "vore_capacity", value)

/mob/living/proc/set_vore_capacity_ex(value) as num
	return set_trait(src, ENTRY_LIVING_RULES, "vore_capacity_ex", value)

/mob/living/proc/set_life_set(value /*: num */) as num
	return set_trait(src, ENTRY_LIVING_RULES, "life_set", value)

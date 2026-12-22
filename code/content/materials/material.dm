// Material definition and procs follow.
/datum/material
	var/name as text|null	                          // Unique name for use in indexing the list.
	var/display_name as text|null                      // Prettier name for display.
	var/use_name as text|null
	var/flags = NONE as num                         // Various status modifiers.
	var/sheet_singular_name = "sheet" as text
	var/sheet_plural_name = "sheets" as text
	var/sheet_collective_name = "stack" as text
	var/is_fusion_fuel as num|null

	// Shards/tables/structures
	var/shard_type = SHARD_SHRAPNEL as text       // Path of debris object.
	var/shard_icon as text|null                        // Related to above.
	var/shard_can_repair = 1 as num              // Can shards be turned into sheets with a welder?
	var/destruction_desc = "breaks apart" as text // Fancy string for barricades/tables/objects exploding.

	// Icons
	var/icon_colour                                      /* Colour applied to products of this material. */ //: text|null
	var/icon_base = "metal" as text                              // Wall base icon tag. See header.
	var/door_icon_base = "metal" as text                         // Door base icon tag. See header.
	var/table_icon_base = "metal" as text						 // Table base icon tag. See header.
	var/icon_reinf = "reinf_metal" as text                       // Overlay used
	var/pass_stack_colors = FALSE as num                        // Will stacks made from this material pass their colors onto objects?

	// Attributes
	var/cut_delay = 0 as num            // Delay in ticks when cutting through this wall.
	var/ignition_point as num|null           // K, point at which the material catches on fire.
	var/opacity = 1 as num              // Is the material transparent? 0.5< makes transparent walls/doors.
	var/reflectivity = 0 as num         // How reflective to light is the material?  Currently used for laser reflection and defense.
	var/negation = 0 as num             // Objects that respect this will randomly absorb impacts with this var as the percent chance.
	var/spatial_instability = 0 as num  // Objects that have trouble staying in the same physical space by sheer laws of nature have this. Percent for respecting items to cause teleportation.
	var/list/composite_material /* If set, object matter var will be a list containing these values. */ //: list(text = num)
	var/radiation_resistance = 0 as num // Radiation resistance, which is added on top of a material's weight for blocking radiation. Needed to make lead special without superrobust weapons.
	var/supply_conversion_value as num|null  // Supply points per sheet that this material sells for.
	var/can_sharpen = TRUE as num // Is this material compatible with a sharpening kit?

	// The card (doc/material_engineering_implementation.md): six core stats on one scale. Every other number a
	// material shows (hit points, yield, melting point, resistivity, armour value, ...) is derived from these in
	// properties.dm, never stored; a processed alloy's card is computed from its batch and keeps the steps behind
	// each number in stat_notes.
	var/strength = 20 as num             // Denting, cutting and armour resistance.
	var/toughness = 20 as num            // How much punishment it takes before it fails; low against strength means brittle.
	var/heat_resistance = 38.75 as num   // Melting point is 250 K + 40 per point (steel, 1800 K).
	var/conductivity = 15 as num         // One axis for electricity and heat; below 8 it does not conduct at all.
	var/corrosion_resistance = 50 as num // 100 is inert; reactivity is its inverse.
	var/weight = 20 as num               // Mass per sheet: handling, armour slowdown, radiation shielding.
	/// Traits the material has: trait id (MT_*) -> strength 0-100. A material lacks a trait if it has no entry.
	var/list/traits //: list(text = num)
	/// Processed materials: card stat or trait id -> list of list(label, delta) the number was built from, starting with "base".
	var/list/stat_notes //: list(text = list(list(text|num)))

	// Placeholder vars for the time being, todo properly integrate windows/light tiles/rods.
	var/created_window //: path|null
	var/created_fulltile_window //: path|null
	var/rod_product //: path|null
	var/wire_product //: path|null
	var/list/window_options //: list(text = num)

	// Noise when someone is faceplanted onto a table made of this material.
	var/tableslam_noise = 'sound/weapons/tablehit1.ogg'
	// Noise made when a simple door made of this material opens or closes.
	var/dooropen_noise = SFX_EFFECTS_STONEDOOR_OPENCLOSE as text
	// Path to resulting stacktype.
	var/stack_type //: path /obj/item/stack|null
	// Wallrot crumble message.

	var/wiki_flag = 0 as num

// Placeholders for light tiles and rglass.
/datum/material/proc/build_rod_product(mob/user, obj/item/stack/used_stack, obj/item/stack/target_stack) as null
	if(!rod_product)
		to_chat(user, span_warning("You cannot make anything out of \the [target_stack]"))
		return
	if(used_stack.get_amount() < 1 || target_stack.get_amount() < 1)
		to_chat(user, span_warning("You need one rod and one sheet of [display_name] to make anything useful."))
		return
	used_stack.use(1)
	target_stack.use(1)
	var/obj/item/stack/S = new rod_product(get_turf(user))
	S.add_fingerprint(user)
	S.add_to_stacks(user)

/datum/material/proc/build_wired_product(mob/living/user, obj/item/stack/used_stack, obj/item/stack/target_stack) as null
	if(!wire_product)
		to_chat(user, span_warning("You cannot make anything out of \the [target_stack]"))
		return
	if(used_stack.get_amount() < 5 || target_stack.get_amount() < 1)
		to_chat(user, span_warning("You need five wires and one sheet of [display_name] to make anything useful."))
		return

	used_stack.use(5)
	target_stack.use(1)
	to_chat(user, span_notice("You attach wire to the [name]."))
	var/obj/item/product = new wire_product(get_turf(user))
	user.put_in_hands(product)

// Make sure we have a display name and shard icon even if they aren't explicitly set.
/datum/material/New()
	..()
	if(!display_name)
		display_name = name
	if(!use_name)
		use_name = display_name
	if(!shard_icon)
		shard_icon = shard_type

// This is a placeholder for proper integration of windows/windoors into the system.
/datum/material/proc/build_windows(mob/living/user, obj/item/stack/used_stack) as num
	return 0

// Return the matter comprising this material.
/datum/material/proc/get_matter() as /list /*returns: list(text = num)*/
	var/list/temp_matter /*: list(text = num) */ = list()
	if(islist(composite_material))
		for(var/material_string in composite_material)
			temp_matter[material_string] = composite_material[material_string]
	else
		temp_matter[name] = SHEET_MATERIAL_AMOUNT
	return temp_matter

// Snowflakey, only checked for alien doors at the moment.
/datum/material/proc/can_open_material_door(mob/living/user) as num
	return 1

// Structures made of a behaving material self-process to irradiate; items use the
// the material_emission behaviour instead (see material_behaviors.dm).
/datum/material/proc/products_need_process() as num
	return trait(MT_RADIOACTIVE) > 0 || trait(MT_TOXIC) > 0

// Used by walls when qdel()ing to avoid neighbor merging.
/datum/material/placeholder
	name = "placeholder"
	wiki_flag = WIKI_SPOILER
	supply_conversion_value = 0

// Places a girder object when a wall is dismantled, also applies reinforced material.
/datum/material/proc/place_dismantled_girder(turf/target, datum/material/reinf_material, datum/material/girder_material) as null
	var/obj/structure/girder/G = new(target)
	if(reinf_material)
		G.reinf_material = reinf_material
		G.reinforce_girder()
	if(girder_material)
		G.set_material(girder_material)


// General wall debris product placement.
// Not particularly necessary aside from snowflakey cult girders.
/datum/material/proc/place_dismantled_product(turf/target, amount = 1 as num) as null //Added an amount var to this. Lets multi-dropped walls to drop all of their sheets together. Woo!
	place_sheet(target, amount)

// Debris product. Used ALL THE TIME.
/datum/material/proc/place_sheet(turf/target, amount as num) as /obj/item/stack
	amount = round(amount)
	if(stack_type && amount > 0)
		return new stack_type(target, amount)

// As above.
/datum/material/proc/place_shard(turf/target) as /obj/item/material/shard
	if(shard_type)
		return new /obj/item/material/shard(target, src.name)

// Used by walls and weapons to determine if they break or not.
/datum/material/proc/is_brittle() as num
	return !!(flags & MATERIAL_BRITTLE)

/// effect_multiplier scales how hard the material degrades when it combusts; all callers
/// pass it (walls 0.7, doors 0.3, weapons 0.1) and the /phoron override reads it. The base
/// is inert for most materials, but the param must be declared so it isn't silently dropped.
/datum/material/proc/combustion_effect(turf/T, temperature as num, effect_multiplier as num) as null
	return

// Used by walls to do on-touch things, after checking for crumbling and open-ability.
/datum/material/proc/wall_touch_special(turf/simulated/wall/W, mob/living/L) as num
	return

/// The stack recipes usable with a sheet of this material (a list of /datum/xform recipes and /datum/xform_group sub-lists): the /transformation/stack rules
/// whose subject is this material's type or one above it. Built on first use and shared by every stack of the material; never write the returned list.
/datum/material/proc/get_recipes() as /list /*returns: list(/datum/xform|/datum/xform_group)*/
	return stack_material_recipes(src)

// The recipes every material may have (code/library/transformations/stack_recipes.dm): all of them, then the sturdy ones, the solid ones and the hard ones.
// If is_brittle() returns true, these are only good for a single strike.
/transformation/stack/base__baseball_bat
CAPABILITIES(/transformation/stack/base__baseball_bat)
	configure(transformation(takes = list(stack_term(STACK_SELF, 10)), makes = list(item_term(/obj/item/material/twohanded/baseballbat, 1)),
		chosen = chosen(title = "{display_name} baseball bat",
			subject = /datum/material,
			build_time = 20,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__staff
CAPABILITIES(/transformation/stack/base__staff)
	configure(transformation(takes = list(stack_term(STACK_SELF, 10)), makes = list(item_term(/obj/item/material/twohanded/staff, 1)),
		chosen = chosen(title = "{display_name} staff",
			subject = /datum/material,
			build_time = 20,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__ashtray
CAPABILITIES(/transformation/stack/base__ashtray)
	configure(transformation(takes = list(stack_term(STACK_SELF, 2)), makes = list(item_term(/obj/item/material/ashtray, 1)),
		chosen = chosen(title = "{display_name} ashtray",
			subject = /datum/material,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__spoon
CAPABILITIES(/transformation/stack/base__spoon)
	configure(transformation(takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/material/kitchen/utensil/spoon/plastic, 1)),
		chosen = chosen(title = "{display_name} spoon",
			subject = /datum/material,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__armor_plate
CAPABILITIES(/transformation/stack/base__armor_plate)
	configure(transformation(takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/material/armor_plating, 1)),
		chosen = chosen(title = "{display_name} armor plate",
			subject = /datum/material,
			build_time = 20,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__armor_plate_insert
CAPABILITIES(/transformation/stack/base__armor_plate_insert)
	configure(transformation(takes = list(stack_term(STACK_SELF, 2)), makes = list(item_term(/obj/item/material/armor_plating/insert, 1)),
		chosen = chosen(title = "{display_name} armor plate insert",
			subject = /datum/material,
			build_time = 40,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__grave_marker
CAPABILITIES(/transformation/stack/base__grave_marker)
	configure(transformation(takes = list(stack_term(STACK_SELF, 5)), makes = list(item_term(/obj/item/material/gravemarker, 1)),
		chosen = chosen(title = "{display_name} grave marker",
			subject = /datum/material,
			build_time = 50,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__ring
CAPABILITIES(/transformation/stack/base__ring)
	configure(transformation(takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/clothing/accessory/ring/material, 1)),
		chosen = chosen(title = "{display_name} ring",
			subject = /datum/material,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__bracelet
CAPABILITIES(/transformation/stack/base__bracelet)
	configure(transformation(takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/clothing/accessory/bracelet/material, 1)),
		chosen = chosen(title = "{display_name} bracelet",
			subject = /datum/material,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__door
CAPABILITIES(/transformation/stack/base__door)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 10)), makes = list(item_term(/obj/structure/simple_door, 1)),
		chosen = chosen(title = "{display_name} door",
			subject = /datum/material,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__barricade
CAPABILITIES(/transformation/stack/base__barricade)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 5)), makes = list(item_term(/obj/structure/barricade, 1)),
		chosen = chosen(title = "{display_name} barricade",
			subject = /datum/material,
			build_time = 50,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__stool
CAPABILITIES(/transformation/stack/base__stool)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/stool, 1)),
		chosen = chosen(title = "{display_name} stool",
			subject = /datum/material,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__chair
CAPABILITIES(/transformation/stack/base__chair)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/structure/bed/chair, 1)),
		chosen = chosen(title = "{display_name} chair",
			subject = /datum/material,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__bed
CAPABILITIES(/transformation/stack/base__bed)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 2)), makes = list(item_term(/obj/structure/bed, 1)),
		chosen = chosen(title = "{display_name} bed",
			subject = /datum/material,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__double_bed
CAPABILITIES(/transformation/stack/base__double_bed)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 4)), makes = list(item_term(/obj/structure/bed/double, 1)),
		chosen = chosen(title = "{display_name} double bed",
			subject = /datum/material,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__wall_girders_standard
CAPABILITIES(/transformation/stack/base__wall_girders_standard)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 2)), makes = list(item_term(/obj/structure/girder, 1)),
		chosen = chosen(title = "{display_name} wall girders (standard)",
			subject = /datum/material,
			build_time = 50,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__wall_girders_bay
CAPABILITIES(/transformation/stack/base__wall_girders_bay)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, sturdy),
		takes = list(stack_term(STACK_SELF, 2)), makes = list(item_term(/obj/structure/girder/bay, 1)),
		chosen = chosen(title = "{display_name} wall girders (bay)",
			subject = /datum/material,
			build_time = 50,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__wall_girders_eris
CAPABILITIES(/transformation/stack/base__wall_girders_eris)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, solid),
		takes = list(stack_term(STACK_SELF, 2)), makes = list(item_term(/obj/structure/girder/eris, 1)),
		chosen = chosen(title = "{display_name} wall girders (eris)",
			subject = /datum/material,
			build_time = 50,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__low_wall_bay_style
CAPABILITIES(/transformation/stack/base__low_wall_bay_style)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, solid),
		takes = list(stack_term(STACK_SELF, 3)), makes = list(item_term(/obj/structure/low_wall/bay, 1)),
		chosen = chosen(title = "low wall (bay style)",
			subject = /datum/material,
			build_time = 20,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			recycle = STACK_MATERIAL_SELF,
			group = "low walls")))

/transformation/stack/base__low_wall_eris_style
CAPABILITIES(/transformation/stack/base__low_wall_eris_style)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, solid),
		takes = list(stack_term(STACK_SELF, 3)), makes = list(item_term(/obj/structure/low_wall/eris, 1)),
		chosen = chosen(title = "low wall (eris style)",
			subject = /datum/material,
			build_time = 20,
			one_per_turf = 1,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			recycle = STACK_MATERIAL_SELF,
			group = "low walls")))

/transformation/stack/base__fork
CAPABILITIES(/transformation/stack/base__fork)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, hard),
		takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/material/kitchen/utensil/fork/plastic, 1)),
		chosen = chosen(title = "{display_name} fork",
			subject = /datum/material,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__knife
CAPABILITIES(/transformation/stack/base__knife)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, hard),
		takes = list(stack_term(STACK_SELF, 1)), makes = list(item_term(/obj/item/material/knife/plastic, 1)),
		chosen = chosen(title = "{display_name} knife",
			subject = /datum/material,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__blade
CAPABILITIES(/transformation/stack/base__blade)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, hard),
		takes = list(stack_term(STACK_SELF, 6)), makes = list(item_term(/obj/item/material/butterflyblade, 1)),
		chosen = chosen(title = "{display_name} blade",
			subject = /datum/material,
			build_time = 20,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/transformation/stack/base__defense_wire
CAPABILITIES(/transformation/stack/base__defense_wire)
	configure(transformation(holds = TYPE_PROC_REF(/transformation/stack, hard),
		takes = list(stack_term(STACK_SELF, 10)), makes = list(item_term(/obj/item/material/barbedwire, 1)),
		chosen = chosen(title = "{display_name} defense wire",
			subject = /datum/material,
			build_time = 1 MINUTE,
			on_floor = 1,
			material = STACK_MATERIAL_SELF,
			pass_color = TRUE)))

/datum/material/proc/get_wall_texture() as /image
	return


// === merged from _materials_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/item/stack/material/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(M.handle_eat_minerals(src, user))
		return ITEM_INTERACT_SUCCESS
	..()

/obj/item/stack/material/proc/smashed_by(datum/act/hit/generic/A) as num|text
	var/mob/living/user = A.attacker
	if(user.handle_eat_minerals(src))
		return OP_OK // Allow adminbussed mobs to eat ore if they click it while NOT on help intent.
	return HOOK_DECLINE


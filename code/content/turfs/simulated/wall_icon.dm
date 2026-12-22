#define WALL_FACT_INTEGRITY 1
#define WALL_FACT_EXPLOSION 2
#define WALL_FACT_CONDUCTIVITY 3
#define WALL_FACT_HEAT_CAPACITY 4
#define WALL_FACT_RAD 5
#define WALL_FACT_NAME 6
#define WALL_FACT_DESC 7

/turf/simulated/wall/proc/update_material() as null

	if(!material)
		return

	if(reinf_material)
		set_construction_stage(6)
	else
		set_construction_stage(null)
	// The material cap is the wall's integrity; the wall keeps the damage it already has.
	// A wall is geometry around a material, not a hard-coded thermal type.
	var/material_temperature = SSair?.initialized ? get_temperature() : initial_temperature
	var/list/facts = wall_material_facts(material_temperature)
	var/missing = max_integrity - get_integrity()
	set_max_integrity(num_or_null(facts[WALL_FACT_INTEGRITY]))
	update_integrity(max(1, max_integrity - missing))
	explosion_resistance = facts[WALL_FACT_EXPLOSION]
	thermal_conductivity = num_or_null(facts[WALL_FACT_CONDUCTIVITY])
	heat_capacity = num_or_null(facts[WALL_FACT_HEAT_CAPACITY])
	set_rad_insulation(facts[WALL_FACT_RAD])
	name = facts[WALL_FACT_NAME]
	desc = facts[WALL_FACT_DESC]

	if(material.opacity > 0.5 && !opacity)
		set_glow(src, GLOW(1, null, null))
	else if(material.opacity < 0.5 && opacity)
		set_glow(src, GLOW(0, null, null))

	sync_damage_step()
	if(SSair?.initialized)
		update_air_ref(0)


/// Material facts (doc/rewrite/init_and_turfs.md sec 3.1) for this wall's (material,
/// reinforcement) pair at `material_temperature`: worked out once per pair and temperature
/// and shared by every wall that has them (Southern Cross maps ~7 k walls of four materials).
/// Read-only: a caller must not change the returned list.
/turf/simulated/wall/proc/wall_material_facts(material_temperature /*: num */) as /list /*returns: tuple(num, num, num, num, num, text, text)*/
	var/temperature_key = num2text(material_temperature, 12)
	return CACHED_KEY(wall_material_facts, "[MATERIAL_CACHE_ID(material)]|[reinf_material ? MATERIAL_CACHE_ID(reinf_material) : "none"]|[temperature_key]", src, material_temperature)

/// Builds the shared facts for a wall's (material, reinforcement, temperature); cleared with the
/// material facts (material_facts_changed() clears it, SC_ON_NOTICE).
/proc/build_wall_material_facts(turf/simulated/wall/W, material_temperature as num) as /list /*returns: tuple(num, num, num, num, num, text, text)*/
	var/datum/material/material = W.material
	var/datum/material/reinf_material = W.reinf_material
	var/explosion = material.explosion_resistance()
	if(reinf_material && reinf_material.explosion_resistance() > explosion)
		explosion = reinf_material.explosion_resistance()
	var/conductance = material.thermal_conductance(2.5, 0.25, material_temperature)
	return list(
		W.material_integrity_cap(),
		explosion,
		clamp(conductance / WALL_CONDUCTANCE_PER_TRANSFER_COEFFICIENT, 0.001, WALL_MAX_HEAT_TRANSFER_COEFFICIENT),
		max(10000, material.weight * material.specific_heat() * 25),
		material.radiation_transmission(RAD_WALL_THICKNESS_MM),
		reinf_material ? "reinforced [material.display_name] wall" : "[material.display_name] wall",
		reinf_material ? "It seems to be a section of wall reinforced with [reinf_material.display_name] and plated with [material.display_name]." : "It seems to be a section of wall plated with [material.display_name].",
	)

DECLARE_SHARED_CACHE_EX(wall_material_facts, GLOBAL_PROC_REF(build_wall_material_facts), SC_ON_NOTICE(/datum/notice/material_facts_changed), 4096, 0) //: list(text = json)

/// Gives the wall these materials (the tracked material and reinforcement redraw it and make the walls around it join it again).
/turf/simulated/wall/proc/apply_materials(datum/material/newmaterial, datum/material/newrmaterial, datum/material/newgmaterial) as null
	rel_set(src, nameof(material), newmaterial)
	set_reinf_material(newrmaterial)
	if(!newgmaterial)
		girder_material = get_material_by_name(DEFAULT_WALL_MATERIAL)
	else
		girder_material = newgmaterial
	update_material()
	check_radioactive()


/// The step of the damage overlay the wall shows (0: none), tracked so a hit redraws it: synced when the integrity or the material cap changes.
/turf/simulated/wall/var/damage_step = 0 as num

/turf/simulated/wall/proc/sync_damage_step() as null
	var/damage_fraction = wall_damage_fraction()
	if(damage_fraction <= 0)
		set_damage_step(0)
		return
	set_damage_step(min(round(damage_fraction * length(damage_overlays)) + 1, length(damage_overlays)))

/// `construction_stage` is null or a step number that may be 0, and DM reads null == 0 as true: it has a setter of its own.
/turf/simulated/wall/proc/set_construction_stage(value as num) as num
	if(isnull(construction_stage) == isnull(value) && construction_stage == value)
		return FALSE
	construction_stage = value
	tracked_changed(src, nameof(construction_stage))
	return TRUE
SETTER(/turf/simulated/wall, construction_stage)

/// A wall's look: its material's mask by its connections, the reinforcement and the stage of its construction, the damage, and a coat of thermite.
/// The walls around it reach it through wall_connections only (the adjacency index recomputes them when a neighbour comes or goes).
/turf/simulated/wall/draw(datum/look/look)
	..()
	look.state("blank") // the wall is its overlays
	look_parts(look)

/// The layers of the wall's look; a kind of wall with its own sprites replaces them.
/turf/simulated/wall/proc/look_parts(datum/look/look) as null
	if(!material)
		return
	if(!density)
		look.overlay(open_wall_image())
		return
	look.shared_overlays(wall_overlay_images())
	if(thermite)
		look.overlay(wall_thermite_coat())

/// The sprite an opened wall (a false wall slid aside) shows: its material's, in its colour.
/turf/simulated/wall/proc/open_wall_image() as /image
	return look_overlay_image(wall_masks, "[material.icon_base]fwall_open", color = material.icon_colour)

/// The dark coating a thermite-treated wall shows (effects.dmi "thermite"): one image shared by every coated wall.
/proc/wall_thermite_coat() as /image
	var/static/image/coat = image('icons/effects/effects.dmi', icon_state = "thermite")
	return coat

/// The overlay images for this wall's state (doc/rewrite/init_and_turfs.md sec 3.5), built
/// once per (masks, material, reinforcement, connections, construction stage, damage step) and
/// shared by every wall in that state. Read-only: callers pass it to add_overlay(), which copies.
/turf/simulated/wall/proc/wall_overlay_images() as /list /*returns: list(/image)*/
	var/list/connections = get_wall_connections() // interned (string_list), so usable as a key
	return CACHED_KEY(wall_overlay_sets, "[wall_masks]|[MATERIAL_CACHE_ID(material)]|[reinf_material ? MATERIAL_CACHE_ID(reinf_material) : "none"]|[connections.Join(",")]|[construction_stage]-[damage_step]", wall_masks, material, reinf_material, connections, construction_stage, damage_step ? damage_overlay_of(damage_step) : null)

DECLARE_SHARED_CACHE_EX(wall_overlay_sets, GLOBAL_PROC_REF(build_wall_overlay_sets), SC_ON_NOTICE(/datum/notice/material_facts_changed), 4096, 0) //: list(text = list(/image))

/// Builder for wall_overlay_sets. `damage_image` is the damage overlay for the state, or null.
/proc/build_wall_overlay_sets(wall_masks, datum/material/material, datum/material/reinf_material, list/connections, construction_stage as num, image/damage_image) as /list /*returns: list(/image)*/
	var/list/images /*: list(/image) */ = list()
	var/image/I
	for(var/i = 1 to 4)
		I = image(wall_masks, "[material.icon_base][connections[i]]", dir = 1<<(i-1))
		I.color = material.icon_colour
		images += I

	if(reinf_material)
		if(construction_stage != null && construction_stage < 6)
			I = image(wall_masks, "reinf_construct-[construction_stage]")
			I.color = reinf_material.icon_colour
			images += I
		else
			if(icon_exists(wall_masks, "[reinf_material.icon_reinf]0"))
				// Directional icon
				for(var/i = 1 to 4)
					I = image(wall_masks, "[reinf_material.icon_reinf][connections[i]]", dir = 1<<(i-1))
					I.color = reinf_material.icon_colour
					images += I
			else if(icon_exists(wall_masks, "[reinf_material.icon_reinf]"))
				I = image(wall_masks, reinf_material.icon_reinf)
				I.color = reinf_material.icon_colour
				images += I
	var/image/texture = material.get_wall_texture()
	if(texture)
		images += texture
	if(damage_image)
		images += damage_image
	return key_look_images(images)

/// The damage overlay of a damage step (1 is the faintest): the sixteen are built once, on the first ask, and shared by every wall
/// (PROC_SUMMARY: a built overlay is never replaced, so a look that reads one has nothing to subscribe to).
PROC_SUMMARY(/turf/simulated/wall/proc/damage_overlay_of)
/turf/simulated/wall/proc/damage_overlay_of(step as num) as /image
	if(!damage_overlays[1])
		generate_overlays()
	return damage_overlays[step]

/// The damage overlays, fainter to stronger, built once (the first wall made).
/turf/simulated/wall/proc/generate_overlays() as null
	var/alpha_inc = 256 / damage_overlays.len

	for(var/i = 1; i <= damage_overlays.len; i++)
		var/image/img = image(icon = 'icons/turf/walls.dmi', icon_state = "overlay_damage")
		img.blend_mode = BLEND_MULTIPLY
		img.alpha = (i * alpha_inc) - 1
		damage_overlays[i] = img


/// The neighbours a wall joins (its adjacency() mask, code/engine/lifeforms/adjacency.dm): faces and corners.
/turf/simulated/wall/var/smooth_mask = 0 as num

/// adjacency() connects: a wall joins walls of a blending material and the low walls it takes.
/turf/simulated/wall/proc/smooth_joins(atom/other, bit) as num
	if(istype(other, /turf/simulated/wall))
		var/turf/simulated/wall/W = other
		return W.material && can_join_with_wall(W)
	if(istype(other, /obj/structure/low_wall))
		return can_join_with_low_wall(other)
	return FALSE

/// adjacency() changed: its neighbours changed; it works out its connections again, and its look follows the tracked result.
/turf/simulated/wall/proc/smooth_changed(mask as num) as null
	smooth_mask = mask
	if(isnull(smooth_key_sent))
		smooth_key_sent = smooth_key()
	update_connections()

/// What the walls around read of this one when they decide whether to join it (can_join_with_wall()): the type of its material and its icon base.
/turf/simulated/wall/proc/smooth_key() as text
	return "[material?.type]|[material?.icon_base]"

/// What this wall last told its neighbours (smooth_key()); null until the index first computed its connections.
/turf/simulated/wall/var/tmp/smooth_key_sent as text|null

/// Its material changed: when the walls around it can join it differently, they work out their connections again. A wall in a map load waits for
/// the batch, which computes every member once with the materials it ends up with.
/turf/simulated/wall/proc/smooth_inputs_changed(datum/act/A) as null
	var/key = smooth_key()
	if(key == smooth_key_sent)
		return
	smooth_key_sent = key
	if(materialization_host().batch_defer(BATCH_WORK_ADJACENCY, src))
		return
	adjacency_refresh(src, TRUE)

/turf/simulated/wall/proc/update_connections(propagate = 0 as num) as null
	if(!material)
		return
	if(propagate)
		adjacency_refresh(src, TRUE) // a material change the index cannot see: this wall and its neighbours look again
	var/list/dirs /*: list(num) */ = adjacency_mask_dirs(smooth_mask)
	special_wall_connections(dirs)
	set_wall_connections(string_list(dirs_to_corner_states(dirs)))

/// wall_connections, or the unconnected corner states before update_connections() has run.
/turf/simulated/wall/proc/get_wall_connections() /*returns: num|list(text)*/
	var/static/list/unconnected /*: list(text) */ = list("0", "0", "0", "0")
	return wall_connections || unconnected

/turf/simulated/wall/proc/special_wall_connections(list/dirs /*: list(num) */) as null
	if(material.icon_base == "hull") // Could be improved...
		var/additional_dirs = 0
		for(var/direction in GLOB.alldirs)
			var/turf/T = get_step(src,direction)
			if(T && (locate_on(T, /obj/structure/hull_corner)))
				dirs += direction
				additional_dirs |= direction
		if(additional_dirs)
			for(var/diag_dir in GLOB.cornerdirs)
				if ((additional_dirs & diag_dir) == diag_dir)
					dirs += diag_dir

/turf/simulated/wall/proc/can_join_with_wall(turf/simulated/wall/W) as num
	//No blending if no material
	if(!material || !W.material)
		return 0
	//We can blend if either is the same, or a subtype, of the other one
	if(istype(W.material, material.type) || istype(material, W.material.type))
		return 1
	//Also blend if they have the same iconbase
	if(material.icon_base == W.material.icon_base)
		return 1
	return 0

/turf/simulated/wall/proc/can_join_with_low_wall(obj/structure/low_wall/WF) as num
	return FALSE

#undef WALL_FACT_INTEGRITY
#undef WALL_FACT_EXPLOSION
#undef WALL_FACT_CONDUCTIVITY
#undef WALL_FACT_HEAT_CAPACITY
#undef WALL_FACT_RAD
#undef WALL_FACT_NAME
#undef WALL_FACT_DESC

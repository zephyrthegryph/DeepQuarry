// Expedition loot tiers, location sizing, and decoration.
//
// Three knobs drive the variety players see:
//   * TIER  — a five-band quality ladder (scrap -> exotic). Each band is a
//     weighted pool of item type paths. Higher site difficulty + size pull the
//     rolled tier up, with random spread and the occasional jackpot.
//   * SIZE  — small / medium / large. Scales how many POIs, loot drops, and how
//     big procedural buildings get.
//   * DECOR — biome-appropriate set-dressing (remains, wreckage, flora, grime).
//
// All pools are keyed by type path (numeric keys are illegal as associative
// list keys in this DM build), so pickweight() is happy.

// ---------------------------------------------------------------------------
// LOOT TIERS
// ---------------------------------------------------------------------------

// The weighted item pool per tier, indexed by EXP_LOOT_*.
GLOBAL_LIST_INIT(expedition_loot_pools, list( //: list(list(path = num))
	list( // EXP_LOOT_SCRAP
		/obj/item/flashlight/glowstick = 3,
		/obj/item/toy/snowglobe/snowvillage = 3,
		/obj/item/pen/fountain = 3,
		/obj/random/tool = 12,
		/obj/random/awayloot = 8,
		/obj/random/powercell = 5,
		/obj/item/salvage/ruin/brick = 5,
		/obj/item/salvage/ruin/carp = 4,
	),
	list( // EXP_LOOT_COMMON
		/obj/item/gps = 3,
		/obj/item/camera = 3,
		/obj/item/storage/toolbox/hydro = 3,
		/obj/random/awayloot = 12,
		/obj/random/medical = 6,
		/obj/random/tech_supply = 6,
		/obj/random/firstaid = 4,
		/obj/random/cash/big = 4,
		/obj/item/salvage/ruin/pirate = 5,
		/obj/item/aliencoin/basic = 5,
	),
	list( // EXP_LOOT_UNCOMMON
		/obj/item/clothing/glasses/meson = 3,
		/obj/item/storage/firstaid/resuscitation = 3,
		/obj/item/cell/high = 3,
		/obj/random/awayloot/looseloot = 10,
		/obj/item/aliencoin/silver = 8,
		VARIANT(/obj/fiftyspawner/silver) = 6,
		VARIANT(/obj/fiftyspawner/gold) = 4,
		/obj/random/contraband = 4,
		/obj/item/salvage/loot/syndicate = 5,
		/obj/item/capture_crystal = 4,
		/obj/item/stack/material/exotic_feedstock/random = 7,
	),
	list( // EXP_LOOT_RARE
		/obj/item/cell/super = 3,
		/obj/item/surgical/bioregen = 3,
		/obj/item/aliencoin/gold = 8,
		/obj/random/bluespace = 6,
		/obj/item/capture_crystal/great = 5,
		VARIANT(/obj/fiftyspawner/platinum) = 4,
		/obj/item/perfect_tele = 3,
		/obj/item/bluespace_harpoon = 3,
		/obj/item/denecrotizer = 4,
		VARIANT(/obj/fiftyspawner/diamond) = 2,
		/obj/item/stack/material/exotic_feedstock/random = 6,
		/obj/item/reagent_containers/glass/beaker/vial/relic_ichor = 3,
		/obj/item/reagent_containers/glass/beaker/vial/void_amber = 3,
	),
	list( // EXP_LOOT_EXOTIC
		/obj/item/cell/hyper = 3,
		/obj/item/pen/chameleon = 3,
		/obj/item/aliencoin/phoron = 6,
		VARIANT(/obj/fiftyspawner/phoron) = 5,
		/obj/item/capture_crystal/ultra = 4,
		/obj/item/cell/infinite = 3,
		/obj/item/cell/void = 3,
		/obj/item/melee/jellyfishwhip = 2,
		/obj/item/melee/energy/tyr_sabre = 2,
		/obj/item/personal_shield_generator/belt/magnetbelt = 2,
		/obj/item/nif = 2,
		/obj/item/paicard = 2,
	),
))

// The weighted item pool for a tier (shared, read-only). Unknown tiers read as common.
/proc/expedition_loot_pool(tier as num) as /list /*returns: list(path = num)*/
	if(!isnum(tier) || tier < EXP_LOOT_SCRAP || tier > EXP_LOOT_EXOTIC || tier != round(tier))
		tier = EXP_LOOT_COMMON
	return GLOB.expedition_loot_pools[tier]

// Spawn one tier-appropriate item at a turf (or inside a container).
/proc/expedition_spawn_loot(turf/where, tier = EXP_LOOT_COMMON as num, atom/container = null) as null
	var/atom/dest = container || where
	if(!dest)
		return
	var/list/pool /*: list(path = num) */ = expedition_loot_pool(tier)
	if(!length(pool))
		return
	var/itype = pickweight(pool)
	new itype(dest)

// Roll a loot tier for a site. Difficulty + size set the centre of mass; a
// random spread keeps any site able to surprise, and a rare jackpot can drop
// exotic gear anywhere.
/proc/expedition_roll_tier(difficulty = EXP_DIFF_LOW as num, size = EXP_SIZE_SMALL as num) as num
	if(prob(4))
		return EXP_LOOT_EXOTIC // jackpot
	var/base = difficulty + (size - 1) // 1..5
	var/roll = base + pick(-1, 0, 0, 1)
	return clamp(roll, EXP_LOOT_SCRAP, EXP_LOOT_EXOTIC)

// ---------------------------------------------------------------------------
// LOCATION SIZE
// ---------------------------------------------------------------------------

/proc/expedition_roll_size() as num
	return pick(EXP_SIZE_SMALL, EXP_SIZE_SMALL, EXP_SIZE_SMALL, EXP_SIZE_MEDIUM, EXP_SIZE_MEDIUM, EXP_SIZE_LARGE)

/proc/expedition_size_name(size) as text
	switch(size)
		if(EXP_SIZE_SMALL)
			return "Small"
		if(EXP_SIZE_MEDIUM)
			return "Medium"
		if(EXP_SIZE_LARGE)
			return "Large"
	return "Unknown"

// ---------------------------------------------------------------------------
// DECORATION
// ---------------------------------------------------------------------------

// Set-dressing pool (weighted toward cheap non-dense decals, with the odd structural prop).
GLOBAL_LIST_INIT(expedition_cave_decor_pool, list( //: list(path = num)
	/obj/effect/decal/cleanable/dirt = 8,
	/obj/effect/decal/cleanable/cobweb = 5,
	/obj/effect/decal/remains/lizard = 4,
	/obj/effect/decal/remains/mouse = 4,
	/obj/effect/decal/remains/ribcage = 3,
	/obj/structure/flora/mushroom = 4,
	/obj/structure/flora/bush = 2,
))

// Scatter `count` pieces of decoration on walkable floors
// within `radius` of a centre, leaving out the turfs of `exclude` (turf -> TRUE).
/proc/expedition_decorate(turf/center, radius as num, count as num, list/exclude = null) as null
	if(!isturf(center))
		return
	var/list/pool /*: list(path = num) */ = GLOB.expedition_cave_decor_pool
	if(!length(pool))
		return
	var/list/spots /*: list(/turf) */ = list()
	for(var/turf/T in exterior_range(radius, center))
		if(expedition_is_walkable(T) && !exclude?[T])
			spots += T
	for(var/i in 1 to count)
		if(!length(spots))
			break
		var/turf/T = pick_n_take(spots)
		var/dtype = pickweight(pool)
		new dtype(T)

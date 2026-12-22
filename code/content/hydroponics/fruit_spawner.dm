/obj/fruitspawner //this doesn't need to do anything but make the stack and die so it's light
	name = "fruit spawner"
	desc = "This item spawns harvested seed items."
	icon = 'icons/obj/seeds.dmi'
	icon_state = "no name"
	var/seedtype = null //: text|null
	var/variant //: text|null

CAPABILITIES(/obj/fruitspawner)
	variants(nameof(variant), PROC_REF(variant_table))
	map_resolver(GLOBAL_PROC_REF(resolve_fruitspawner), reads = list("seedtype", "variant"))

/// The variant rows (variants(), code/engine/lifeforms/variants.dm).
/obj/fruitspawner/proc/variant_table() as /list /*returns: list(text = list(text = text))*/
	return GLOB.variants_fruitspawner

/// The map resolver of fruit spawners: one harvest of the seed, into the closet on the tile if any
/// (or into what holds the spawner).
/proc/resolve_fruitspawner(atom/loc, path /*: path */, list/varedits /*: record(seedtype = text|null, variant = text|null) */) as num
	var/obj/fruitspawner/P /*: path /obj/fruitspawner */ = path
	var/seedtype = MAP_VAR(P, varedits, seedtype)
	if(!seedtype)
		// Made with a variant key (a compiled map, variant_new()): the resolver runs before the row is applied, so it reads the row itself.
		var/list/row = variant_vars(path, MAP_VAR(P, varedits, variant))
		seedtype = row?["seedtype"]
	if(!seedtype || !SSplants.seeds[seedtype])
		return TRUE
	var/datum/seed/S = SSplants.seeds[seedtype]
	S.harvest(map_spawn_container(loc), 0, 0, 1)
	return TRUE

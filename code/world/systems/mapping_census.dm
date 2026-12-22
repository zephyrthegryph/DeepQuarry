// The spatial census (doc/rewrite/proposals/continuous_space.md, step 1): the new spatial queries (mapping_api.dm) run beside the old
// helpers they will replace, over every level of the loaded map, and every disagreement is returned and logged, classified by the
// physical policy it falls under (SPATIAL_POLICY_*). Asked by an admin (call SSmapping.spatial_census()) or a test, never per tick.
// It changes nothing: no link, no edge behaviour, no level.

/// One disagreement of the census: on level z, the old helper said `old_value` and the new query `new_value`, `count` times.
/datum/spatial_disagreement
	var/z = 0 as num
	/// What was compared (the old helper's name).
	var/check = "" as text
	var/old_value = "" as text
	var/new_value = "" as text
	/// SPATIAL_POLICY_*.
	var/policy = "" as text
	var/count = 1 as num

/datum/spatial_disagreement/New(level as num, what as text, old_said as text, new_said as text, under as text, times = 1 as num)
	..()
	z = level
	check = what
	old_value = old_said
	new_value = new_said
	policy = under
	count = times

/// What touch_map_edge() (code/domains/world_model/atom/atoms_movable.dm) would do for a thing entering perimeter turf T, without
/// moving anything (LEGACY_EDGE_*). It follows that proc's order; the round-state and ghost conditions of /turf/space/Entered() are left out.
/datum/system/mapping/proc/legacy_edge_outcome(turf/T) as text
	if(!istype(T, /turf/space))
		return LEGACY_EDGE_NO_TRIGGER
	var/turf/space/S = T
	if(!S.edge || S.density)
		return LEGACY_EDGE_NO_TRIGGER
	if(T.z in using_map.sealed_levels)
		return LEGACY_EDGE_SEALED
	if(using_map.use_overmap)
		return get_overmap_sector(T.z) ? LEGACY_EDGE_OVERMAP : LEGACY_EDGE_OVERMAP_NO_SECTOR
	var/list/candidates /*: list(text = num) */ = using_map.accessible_z_levels.Copy()
	candidates -= "[T.z]"
	return length(candidates) ? LEGACY_EDGE_RANDOM : LEGACY_EDGE_NO_DESTINATION

/// The census: every disagreement between the old helpers and the new queries on the loaded map (list of /datum/spatial_disagreement).
/// Compares, per level: HasAbove()/HasBelow() and GetAbove()/GetBelow() with deck_above()/deck_below(); the atmos vertical traits
/// (multiz_levels) with the deck links; GetConnectedZlevels() with the frame's deck stack; get_map_levels() with the space; an
/// expedition site's deck order with the linked one; and, at every perimeter turf, touch_map_edge()'s outcome and the dock seam rule
/// of /turf/Adjacent() (code/host/adjacent.dm) with edge_kind(). Then one space split into several frames. Logged with log_world.
/datum/system/mapping/proc/spatial_census() as /list /*returns: list(/datum/spatial_disagreement)*/
	var/started = TICK_USAGE
	var/list/rows /*: list(/datum/spatial_disagreement) */ = list()
	var/list/frames_by_space /*: list(text = list(text)) */ = list()
	var/identified = 0
	var/perimeter_turfs = 0
	for(var/z in 1 to world.maxz)
		var/datum/level_identity/here = level_identity(z)
		if(!here)
			rows += new /datum/spatial_disagreement(z, "level identity", "an ordinary level", "no identity", SPATIAL_POLICY_UNIDENTIFIED)
			continue
		identified++
		var/list/frames /*: list(text) */ = frames_by_space[here.space_id]
		if(!frames)
			frames = list()
			frames_by_space[here.space_id] = frames
		if(!(here.frame_id in frames))
			frames.Add(here.frame_id)
		census_vertical(rows, here)
		census_groupings(rows, here)
		perimeter_turfs += census_edges(rows, here)
	for(var/space_id in frames_by_space)
		var/list/frames /*: list(text) */ = frames_by_space[space_id]
		if(length(frames) > 1)
			rows += new /datum/spatial_disagreement(0, "space [space_id]", "one map", "[length(frames)] frames: [jointext(frames, ", ")]", SPATIAL_POLICY_SPLIT_FRAMES)
	var/list/by_policy /*: list(text = num) */ = list()
	for(var/datum/spatial_disagreement/row as anything in rows)
		by_policy[row.policy] = (by_policy[row.policy] || 0) + row.count
		log_world("SPATIAL CENSUS: z[row.z] [row.check]: old [row.old_value] / new [row.new_value] -> [row.policy] (x[row.count])")
	var/list/summary /*: list(text) */ = list()
	for(var/policy in by_policy)
		summary += "[policy] [by_policy[policy]]"
	log_world("SPATIAL CENSUS: [world.maxz] level(s), [identified] identified, [length(frames_by_space)] space(s), [perimeter_turfs] perimeter turf edge(s); [length(rows)] disagreement row(s)[length(summary) ? ": [jointext(summary, "; ")]" : ""]; [round(TICK_USAGE_TO_MS(started), 0.01)] ms.")
	// Exterior streaming (continuous_space.md step 5): pages admitted, evicted, saved, restored, regenerated, refused, and what that cost.
	log_world("SPATIAL CENSUS: exterior streaming: [exterior_streaming_summary()].")
	return rows

/// The vertical checks of one level: the old multi-z helpers and the atmos traits against the logical deck links.
/datum/system/mapping/proc/census_vertical(list/rows /*: list(/datum/spatial_disagreement) */, datum/level_identity/here) as null
	PRIVATE_PROC(TRUE)
	var/z = here.z
	var/new_up = deck_above(z)
	var/new_down = deck_below(z)
	var/old_up = HasAbove(z)
	var/old_down = HasBelow(z)
	if(!!old_up != !isnull(new_up))
		rows += new /datum/spatial_disagreement(z, "HasAbove()", "[old_up ? "linked" : "none"]", "[isnull(new_up) ? "none" : "deck z[new_up]"]", SPATIAL_POLICY_VERTICAL)
	if(!!old_down != !isnull(new_down))
		rows += new /datum/spatial_disagreement(z, "HasBelow()", "[old_down ? "linked" : "none"]", "[isnull(new_down) ? "none" : "deck z[new_down]"]", SPATIAL_POLICY_VERTICAL)
	var/turf/probe = locate(1, 1, z)
	var/turf/old_above = probe ? GetAbove(probe) : null
	var/turf/old_below = probe ? GetBelow(probe) : null
	if(old_above?.z != new_up)
		rows += new /datum/spatial_disagreement(z, "GetAbove()", "[old_above ? "z[old_above.z]" : "none"]", "[isnull(new_up) ? "none" : "z[new_up]"]", SPATIAL_POLICY_VERTICAL)
	if(old_below?.z != new_down)
		rows += new /datum/spatial_disagreement(z, "GetBelow()", "[old_below ? "z[old_below.z]" : "none"]", "[isnull(new_down) ? "none" : "z[new_down]"]", SPATIAL_POLICY_VERTICAL)
	// GetAbove()/GetBelow() read the deck links now (code/content/multiz/basic.dm); the old vertical route was a raw step to the next storage
	// level. Where a link is not to that level, a raw step (get_step(UP), z + 1 arithmetic) still left in a caller lands elsewhere: listed, so
	// the contiguous allocation of linked decks is not given up while such a caller remains (continuous_space.md step 4).
	var/turf/raw_up = (probe && !isnull(new_up)) ? get_step(probe, UP) : null
	var/turf/raw_down = (probe && !isnull(new_down)) ? get_step(probe, DOWN) : null
	if(!isnull(new_up) && raw_up?.z != new_up)
		rows += new /datum/spatial_disagreement(z, "get_step(UP)", "[raw_up ? "z[raw_up.z]" : "none"]", "deck z[new_up]", SPATIAL_POLICY_VERTICAL)
	if(!isnull(new_down) && raw_down?.z != new_down)
		rows += new /datum/spatial_disagreement(z, "get_step(DOWN)", "[raw_down ? "z[raw_down.z]" : "none"]", "deck z[new_down]", SPATIAL_POLICY_VERTICAL)
	var/list/traits /*: list(num) */ = length(multiz_levels) >= z ? multiz_levels[z] : null
	if(length(traits) >= Z_LEVEL_DOWN)
		if(!!traits[Z_LEVEL_UP] != !isnull(new_up) || !!traits[Z_LEVEL_DOWN] != !isnull(new_down))
			rows += new /datum/spatial_disagreement(z, "multiz_levels traits", "up [!!traits[Z_LEVEL_UP]] down [!!traits[Z_LEVEL_DOWN]]", "up [!isnull(new_up)] down [!isnull(new_down)]", SPATIAL_POLICY_ATMOS_STALE)

/// The level groupings of one level: GetConnectedZlevels(), get_map_levels() and an expedition site's decks against the frame and space.
/datum/system/mapping/proc/census_groupings(list/rows /*: list(/datum/spatial_disagreement) */, datum/level_identity/here) as null
	PRIVATE_PROC(TRUE)
	var/z = here.z
	var/list/connected /*: list(num) */ = GetConnectedZlevels(z)
	if(length(connected ^ here.frame_levels))
		rows += new /datum/spatial_disagreement(z, "GetConnectedZlevels()", "[jointext(connected, ",")]", "[jointext(here.frame_levels, ",")]", SPATIAL_POLICY_CONNECTED)
	var/list/other_spaces /*: list(num) */ = list()
	for(var/level in using_map.get_map_levels(z))
		if(!isnum(level) || level == z || (level in here.frame_levels))
			continue
		var/datum/level_identity/there = level_identity(level)
		if(!there || there.space_id != here.space_id)
			other_spaces |= level
	if(length(other_spaces))
		rows += new /datum/spatial_disagreement(z, "get_map_levels()", "with z[jointext(other_spaces, ",z")]", "space [here.space_id]", SPATIAL_POLICY_SERVICE_GROUPING, length(other_spaces))
	if(here.owner_kind != LEVEL_OWNER_SITE)
		return
	var/datum/expedition_site/site = SSexpedition?.site_on_level(z)
	if(!site)
		return
	var/order = length(site.deck_levels) ? site.deck_levels.Find(z) : 1
	if(order != here.deck || site.deck_number != here.deck)
		rows += new /datum/spatial_disagreement(z, "expedition deck_levels", "deck [order] (deck_number [site.deck_number])", "deck [here.deck] of [here.deck_count]", SPATIAL_POLICY_SITE_DECKS)

/// The perimeter of one level: touch_map_edge()'s outcome and the dock seam rule against edge_kind(), counted per (direction, old, new).
/// Returns how many turf edges it looked at.
/datum/system/mapping/proc/census_edges(list/rows /*: list(/datum/spatial_disagreement) */, datum/level_identity/here) as num
	PRIVATE_PROC(TRUE)
	var/z = here.z
	var/max_x = world.maxx
	var/max_y = world.maxy
	var/list/counts /*: list(text = num) */ = list()
	var/list/count_rows /*: list(text = list(text)) */ = list()
	var/looked = 0
	for(var/side in GLOB.cardinal)
		var/list/edge /*: list(/turf) */
		switch(side)
			if(NORTH)
				edge = block(1, max_y, z, max_x, max_y, z)
			if(SOUTH)
				edge = block(1, 1, z, max_x, 1, z)
			if(EAST)
				edge = block(max_x, 1, z, max_x, max_y, z)
			else
				edge = block(1, 1, z, 1, max_y, z)
		for(var/turf/T as anything in edge)
			looked++
			var/kind = edge_kind_on(T, side, here)
			var/old /*: text */ = legacy_edge_outcome(T)
			var/policy /*: text|null */ = null
			var/turf/seam = kind == SPATIAL_EDGE_PORTAL ? get_step(T, side) : null
			if(seam)
				// The dock seam rule of /turf/Adjacent() accepts a cardinal step onto another level as plain adjacency.
				policy = same_space(T, seam) ? SPATIAL_POLICY_DOCK_SEAM : SPATIAL_POLICY_SEAM_SPACES
				old = "reach across seam to z[seam.z]"
			else if((old == LEGACY_EDGE_OVERMAP || old == LEGACY_EDGE_RANDOM) && kind != SPATIAL_EDGE_TRANSIT)
				// Where the edge resolution names the map's transit link (SPATIAL_EDGE_TRANSIT) the old edge and the new one agree.
				policy = kind == SPATIAL_EDGE_MISSION ? SPATIAL_POLICY_MISSION_TRANSIT : SPATIAL_POLICY_LEGACY_TRANSIT
			if(!policy)
				continue // both block (sealed, mission-held or unresolved against no transit): no disagreement
			var/key = "[side]|[old]|[kind]|[policy]"
			if(!counts[key])
				count_rows[key] = list(dir2text(side), old, spatial_edge_name(kind), policy)
			counts[key] = (counts[key] || 0) + 1
	for(var/key in counts)
		var/list/row /*: list(text) */ = count_rows[key]
		rows += new /datum/spatial_disagreement(z, "edge [row[1]]", row[2], row[3], row[4], counts[key])
	return looked

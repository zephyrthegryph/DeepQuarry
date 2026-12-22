#define KILL_CELL(CELL, NEXT_MAP) NEXT_MAP[CELL] = cell_dead_value;
#define REVIVE_CELL(CELL, NEXT_MAP) NEXT_MAP[CELL] = cell_live_value;

/datum/random_map/automata
	descriptor = "generic caves"
	initial_wall_cell = 55
	var/iterations = 0 as num               // Number of times to apply the automata rule.
	var/cell_live_value = WALL_CHAR as num  // Cell is alive if it has this value.
	var/cell_dead_value = FLOOR_CHAR as num // As above for death.

// Automata-specific procs and processing.
/datum/random_map/automata/seed_map()
	return // Do not seed, we use Verdigris for this now

/datum/random_map/automata/generate_map()
	map = native_cave_automata(limit_x, limit_y, iterations, initial_wall_cell)

/datum/random_map/automata/get_additional_spawns(value /*: num */, turf/T)
	return

#undef KILL_CELL
#undef REVIVE_CELL

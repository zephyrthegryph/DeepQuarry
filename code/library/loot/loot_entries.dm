// Loot declarations as CAPABILITIES entries (doc/rewrite/proposals/loot_and_map_resolvers.md).
//
// A loot table is declared in the CAPABILITIES block of the type it belongs to: a spawner (/obj/random/toolbox), a landmark, or a pure table
// (/loot/maint/junk, an abstract type nobody makes):
//
//   CAPABILITIES(/obj/random/toolbox)
//       loot(table = list(/obj/item/storage/toolbox/mechanical = 3, /obj/item/storage/toolbox/electrical = 2), count = 1, chance = 100)
//
// The entry carries the rows the roll engine reads (code/datums/loot/loot.dm: /datum/loot_decl, loot_spawn(), loot_emit()):
//
//   table =        the weighted table one entry is rolled from, `count` times: type paths (`/obj/item/x = 5` for weight 5, weight 1 without), a
//                  nested table or spawner (rolled in turn), a /turf path (changes the turf) and the row constructors below.
//   count =        how many rolls of the table (default 1).        chance = percent chance that anything spawns at all (default 100).
//   all =          entries that all spawn, every time, after the table rolled.
//   hook =         GLOBAL_PROC_REF(x): proc(atom/spawned, path, list/varedits, datum/loot_rng/rng) run on each atom this declaration spawns itself.
//   per_round =    TRUE: the table's first roll is made once per round per spawner type, then reused (a themed spawner picks one theme).
//   unlucky =      the tier an unlucky searcher draws from, always.  uncommon = loot_tier(chance, list(entries)), rare = loot_tier(chance, list(entries)):
//                  the tiers of a searched pile (rolled uncommon first, then rare).  gamma_chance = percent chance of a unique item from the pool.
//   depletion =    loot_depletion(left, delete): the source can be searched `left` times in total; `delete`: qdel it then.
//   repeat_search = TRUE: the same searcher may search again.
//
// Rows of a table: loot_set(weight, list(entries)) spawns the group together; loot_sub(weight, list(entries)) is a nested weighted pick;
// loot_stack(weight, path, amount); loot_types(weight, list) is a computed list of equal weight (subtypesof()).
//
// A subtype changes what it inherits with configure(loot(...)): the rows it names replace the inherited ones (what spawns, table + all + per_round,
// as one unit); the rest stay. A plain loot() under a type that inherits one is an error. A searchable pile names its table with
// loot_search(table = /loot/maint/junk). The rolls themselves, their seeds and the cache are code/datums/loot/loot.dm.

STATIC_ENTRY(loot)
STATIC_ENTRY(loot_search)

/// The root of the pure loot tables (a table that is not an atom's: a searchable pile's, a costume's, a nested theme): each is an abstract type nobody makes,
/// declaring its loot(...) in its own CAPABILITIES block, and named in other tables and in loot_search(table =) by its path.
/loot
	abstract_type = /loot

/proc/loot(table /*: list(path|text|/datum/loot_entry = num|null) */ = null, count = null as num, chance = null as num, all /*: list(path|text|/datum/loot_entry) */ = null, hook /*: /proc */ = null, per_round = null as num, unlucky /*: list(path|text|/datum/loot_entry = num|null) */ = null, uncommon /*: tuple(num, list(path|text|/datum/loot_entry = num|null)) */ = null, rare /*: tuple(num, list(path|text|/datum/loot_entry = num|null)) */ = null, gamma_chance = null as num, depletion /*: list(num) */ = null, repeat_search /*: num */ = null) as /datum/entry
	PROC_SLOT(hook)
	return entry_make(ENTRY_LOOT, null, list("table" = table, "count" = count, "chance" = chance, "all" = all, "hook" = hook, "per_round" = per_round, \
		"unlucky" = unlucky, "uncommon" = uncommon, "rare" = rare, "gamma_chance" = gamma_chance, "depletion" = depletion, "repeat_search" = repeat_search))

/// loot_tier(chance, list(entries)): a searched pile's uncommon or rare tier.
/proc/loot_tier(chance as num, list/entries /*: list(path|text|/datum/loot_entry = num|null) */) as /list /*returns: list(list(path|text|/datum/loot_entry = num|null)|num)*/
	return list(chance, entries)

/// loot_depletion(left, delete): the source can be searched `left` times in total; `delete`: qdel it then.
/proc/loot_depletion(left as num, delete as num) as /list /*returns: list(num)*/
	return list(left, delete)

/// Table row: every entry of the list spawns together, weight `weight`.
/proc/loot_set(weight as num, list/entries /*: list(path|text|/datum/loot_entry) */) as /datum/loot_entry/group
	return new /datum/loot_entry/group(weight, entries)

/// Table row: a nested weighted pick among the list's entries (`/path = weight`, weight 1 without), weight `weight`.
/proc/loot_sub(weight as num, list/entries /*: list(path|text|/datum/loot_entry = num|null) */) as /datum/loot_entry/sub
	return new /datum/loot_entry/sub(weight, entries)

/// Table row: a stack of `path` with `amount`, weight `weight`.
/proc/loot_stack(weight as num, path /*: path */, amount as num) as /datum/loot_entry/stack
	return new /datum/loot_entry/stack(weight, path, amount)

/// Table row: one of the paths in `types` (evaluated once, e.g. subtypesof()), each with weight `weight` (so the row weighs weight * the list's length).
/proc/loot_types(weight as num, list/types /*: list(path) */) as /datum/loot_entry/sub/types
	return new /datum/loot_entry/sub/types(weight, types)

/// loot_search(table = /loot/x, wake_chance = 0): the pile type searches `table` (a pure table or a spawner with a loot entry); `wake_chance` percent of the
/// time a raccoon jumps out when it yields something.
/proc/loot_search(table /*: path */ = null, wake_chance = null as num) as /datum/entry
	return entry_make(ENTRY_LOOT_SEARCH, null, list("table" = table, "wake_chance" = wake_chance))

/// What a configure(kind(...)) leaves: the inherited arguments, with the ones `changes` names (non-null) replaced. `groups` are the argument names that
/// replace one another as a unit (naming any of them drops all of the inherited ones).
/proc/entry_merge_args(datum/entry/old, datum/entry/changes, list/groups /*: list(list(text)) */ = null) as /list /*returns: list(text = json|path|/datum|/proc)*/
	var/list/merged = old.args ? old.args.Copy() : list()
	for(var/list/group as anything in groups)
		var/named = FALSE
		for(var/name in group)
			if(!isnull(changes.args?[name]))
				named = TRUE
		if(named)
			for(var/name in group)
				merged[name] = null
	for(var/name in changes.args)
		if(!isnull(changes.args[name]))
			merged[name] = changes.args[name]
	return merged

/datum/entry_engine/loot_search
	kind = ENTRY_LOOT_SEARCH
	static_kind = TRUE
	singleton = TRUE

/datum/entry_engine/loot_search/merge(datum/entry/old, datum/entry/changes)
	return entry_make(ENTRY_LOOT_SEARCH, null, entry_merge_args(old, changes))

/// The table a pile of `type` searches (its loot_search(table =) entry, inherited), or null.
/proc/loot_search_table(type /*: path */) /*returns: path|null*/
	var/datum/entry/E = static_entry_of(type, ENTRY_LOOT_SEARCH)
	return E?.args["table"]

/// Percent chance that a search of a pile of `type` wakes a raccoon.
/proc/loot_search_wake_chance(type /*: path */) as num
	var/datum/entry/E = static_entry_of(type, ENTRY_LOOT_SEARCH)
	return E?.args["wake_chance"] || 0

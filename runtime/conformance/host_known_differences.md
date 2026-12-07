# Known differences between bworld and DreamDaemon (host corpus)

Each heading is a snippet of `runtime/conformance/host`; the block says why it differs (golden is DreamDaemon 516.1687,
`host_golden.txt`). `crates/bworld/tests/host_conformance.rs` fails on a difference not listed here, and on a listed one that
now matches.

## op_callext_arglist

`call_ext()` of a library that does not exist: DreamDaemon's error text is Windows' "The specified procedure could not be
found."; bworld names the missing library. Same failure, different text.

## op_callext_missing

As `op_callext_arglist`.

## op_callext_noargs

As `op_callext_arglist`.

## rng_seed_neg

`rand_seed()` of a negative seed: the first draw is off by one (97633 against 97632). The seed folding of a negative number
differs from BYOND's; positive seeds match (`rng2.dm`'s other snippets).

## rng_swapped_values

`rand(9, 1)` (bounds swapped): BYOND draws a different sequence than `rand(1, 9)`; bworld swaps the bounds.

## s4_enumerated_kinds

`for(var/datum/D)` and `for(var/image/I)` over the world: DreamDaemon lists matrices but not images or mutable appearances
(they are appearances, not world datums); bworld lists all three (and counts a mutable appearance as an image). The live-object
census of speed lane 3 (5 073 `/image` and 1 750 `/mutable_appearance` more than DreamDaemon) compared things DreamDaemon does not
enumerate; only its 4 499 extra `/matrix` are comparable. World-loop enumeration is host built-in behaviour (the match lane's).

## vars_write_new_key

`d.vars["zz"] = 1` raises the same error with the same text, but DreamDaemon's exception `name` ends with a newline (the
golden block has an empty second line).

## world_view_reads_radius

A world that never sets `view`: DreamDaemon reads 2 on this 5x5 map (the default view of 5 clamped to the map), bworld 5. The
image does not record that the view was left implicit (header flag 0x200), so the clamp cannot be told from an explicit
`view = 5`.

## savefile_roundtrip_fresh

A second `new /savefile(path)` of a path a first handle still holds: DreamDaemon's first `>>` through the second handle reads
null, the next reads the value (`savefile_reopen_variants` shows it on two reads of one key). bworld reads the value both
times. Not modelled: the game opens each savefile once.

## savefile_reopen_variants

As `savefile_roundtrip_fresh`.


## lt_assoc_counts

`refcount()` of a list key: DreamDaemon also counts the key once more while it has an associated value (its second, keyed
structure) and while the last list write's key register still names it; bworld counts each list slot once (key, value) and its
registers do not hold the key after the write. The objects go at the same moment; only the reported number is lower (2 for 3,
7 for 8). The game's garbage check (`refcount(D) == 2` on a queue item, `lt_gc_pattern`) matches.

## lt_overlays

An object added to `overlays` stays held by the overlays list on bworld until the list or its holder goes; DreamDaemon stores
an appearance copy and lets the object go when `vis_contents` (its last real holder) is cut. The overlay object goes later
(with its holder), never earlier.

## lt_refcount_places

`refcount()` in two transient positions: `L[x] = x` reads 3 (DreamDaemon 4: its key register still names `x` after the write)
and `refcount(src)` in a method called as `x.f()` reads 4 (DreamDaemon 3: bworld also counts the caller's `cache` register
naming `x` beside the callee's `src`). Every stored place (locals, args, list items, vars, tag, `vars` lists) reads the same.

## sp2h_recursion_limit

The recursion limit is 200 frames per thread on both sides (a spawned thread reaches 199 calls below its own frame on both: corpus
`sp2_recursion_limit_spawned`), but the depth DreamDaemon's main thread reaches here moves with the size of the corpus (196, 197 and
198 in successive goldens of this lane as snippets were added; bworld stays at 197). What DreamDaemon counts on the main thread is not
identified.

## vis_locs_same_list

`x.vis_locs` read twice: DreamDaemon hands out the same list (`L1 == L2` is 1); bworld builds a new list on each read from the
`vis_contents` lists that hold `x` (the same owners, so a loop over it, `in` and `length()` agree). Keeping one list per atom
would make it a counted holder of its owners. The order of the owners is not compared either: DreamDaemon's follows its own
object ids (`vis_locs_owners`), bworld's is by object id.

## overlays_appearance_values

An atom's `overlays` and `underlays` hold appearances in DreamDaemon: an image added is converted, so an equal image removes it
(`-=`, `Remove()`), and the list compares equal item by item with an earlier copy of it (`overlays ^ copy` is empty after the same
look is rebuilt from new images). bworld keeps the image objects themselves, so `-=` and `Remove()` of an equal image remove
nothing, and a rebuilt look differs from a saved copy item by item (test `worn_redraw_glasses_toggle`). Converting needs an
appearance value for every item added (an interned look per distinct set of appearance vars, as `x.appearance` reads already
are) and a host hook on `+=`/`-=` of those lists in the interpreter; not done in lane 7.

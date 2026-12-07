# Known differences between bworld and DreamDaemon (host corpus)

Each heading is a snippet of `runtime/conformance/host`; the block says why it differs (golden is DreamDaemon 516.1687,
`host_golden.txt`). `crates/bworld/tests/host_conformance.rs` fails on a difference not listed here, and on a listed one that
now matches.

## op_browse_opt

`browse()` with options to `world`: DreamDaemon does nothing (no client). bworld raises `BrowseOpt (0xab) is not implemented`.
Missing piece: `BrowseOpt`/`BrowseRsc` as no-ops when the receiver has no client, as `WinOutput`/`WinSet` are.

## op_browse_rsc_world

As `op_browse_opt` (`BrowseRsc 0x27`).

## op_browse_world

As `op_browse_opt`.

## op_callext_arglist

`call_ext()` of a library that does not exist: DreamDaemon's error text is Windows' "The specified procedure could not be
found."; bworld names the missing library. Same failure, different text.

## op_callext_missing

As `op_callext_arglist`.

## op_callext_noargs

As `op_callext_arglist`.

## op_savefile_index_value

`var/x = S["a"]` (read a savefile key by index): bworld raises `Cannot index object` (the read goes to `operator[]`, which a
savefile does not have). Missing piece: an index read on a savefile handled by the host, as `S["a"] >> x` is.

## rng_seed_neg

`rand_seed()` of a negative seed: the first draw is off by one (97633 against 97632). The seed folding of a negative number
differs from BYOND's; positive seeds match (`rng2.dm`'s other snippets).

## rng_swapped_values

`rand(9, 1)` (bounds swapped): BYOND draws a different sequence than `rand(1, 9)`; bworld swaps the bounds.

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

## image_template

`image(icon_object)`: DreamDaemon stores the /icon as a cache resource (`istype(I.icon, /icon)` is false, `isicon` true);
bworld keeps the /icon object (both true). Converting would encode a DMI per image made from an icon; nothing in the game
tests the image's icon for `/icon`.

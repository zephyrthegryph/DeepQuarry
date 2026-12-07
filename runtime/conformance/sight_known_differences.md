# Known differences between bworld and DreamDaemon (sight corpus)

Each heading is a snippet of `runtime/conformance/sight`; the block says why it differs (golden is DreamDaemon 516.1687,
`sight_golden.txt`). `crates/bworld/tests/sight_conformance.rs` fails on a difference not listed here, and on a listed one
that now matches. The rule bworld follows is in `runtime/docs/sight.md`.

## world_view_value

A world that never sets `view` reads 10 on DreamDaemon for this 21x21 map (the default view clamped to the map, here a radius of 10) and 5 on
bworld. Same cause as the host corpus's `world_view_reads_radius`: the image does not record that the view was left implicit
(header flag 0x200). The game sets `world.view` explicitly, so it is not affected.

## shape_odd_dist

Its last line, `view(null, T)`, reads `world.view`: as `world_view_value`. The other four lines match.

## shape_world_view

Its first line reads the implicit `world.view` (as `world_view_value`). DreamDaemon then refuses `world.view = "9x7"` with
`undefined variable world/var/view` on a world that never declared a view, and the snippet stops; bworld accepts the write and
goes on. The game declares its view, so the write path it uses is the one bworld follows.

## random_dark_00

A dark level with light sources of luminosity above 1 (a turf and an obj) and a mob eye: DreamDaemon leaves some walls at
the edge of a light dark that bworld lights (every differing tile is an opaque turf on the last lit ring of a source, which
bworld lights when the source's own diagonal pass reaches it). Open floor matches everywhere, and every scene with luminosity
0/1 sources and `see_in_dark` matches (`random_lum1_*`, `random_sid_*`, `light_*`); the game's lighting sets turf luminosity
to 0 or 1 only, so the game never reaches this case.

## random_dark_01

As `random_dark_00`.

## random_dark_02

As `random_dark_00`.

## random_dark_03

As `random_dark_00`.

## random_dark_04

As `random_dark_00`.

## random_dark_05

As `random_dark_00`.

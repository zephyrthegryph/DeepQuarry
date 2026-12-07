# Sight: how bworld answers view(), viewers() and hearers()

`crates/bworld/src/sight.rs` holds one kernel, `World::visible_turfs`, and every sight built-in reads its result:
`view`, `oview`, `viewers`, `oviewers`, `hearers`, `ohearers` (and `range`/`orange` share its box and list order). The rule
was fitted to DreamDaemon 516.1687 output, not taken on trust: the corpus `runtime/conformance/sight` (163 snippets: shapes,
line of sight through wall patterns, 20 random walled scenes, darkness, lights, `see_in_dark`, invisibility, blindness, list
order) runs on DreamDaemon through `bash runtime/tools/conformance_golden.sh --sight` into `conformance/sight_golden.txt`, and
`crates/bworld/tests/sight_conformance.rs` runs it on bworld. 154 of 163 match; the 9 left are in
`conformance/sight_known_differences.md`.

## The visibility rule

The box is the distance argument around the eye's turf (a number is truncated, a negative number gives nothing, null is
`world.view`, `"WxH"` gives half-sizes W/2, (W-1)/2, H/2, (H-1)/2, the two arguments may come in either order) clipped to the
map. Inside it (Lummox JR's algorithm, BYOND forum post 2130277; implemented here from the goldens):

1. Diagonal loop, by Chebyshev ring k = 1, 2, ...: a tile is reached when an 8-neighbour on ring k - 1 was reached and is clear.
   Ring 1 is always reached. An opaque tile reached is marked and passes nothing on.
2. Straight loop, by Manhattan distance m = 1, 2, ...: a tile is seen when an 8-neighbour was seen at m - 1; a clear tile also
   needs to have been reached by step 1.
3. The eye's tile is seen. Unlit tiles are then unseen.
4. Walls: an opaque tile still unseen is seen when its east and west, or its north and south neighbours are seen. Then corners,
   over the result of the walls pass: an opaque unseen tile with a seen clear diagonal neighbour whose two in-between tiles are
   seen and opaque. Each pass collects first and applies after, so its scan order does not matter.

## Light

A tile is lit when its area has luminosity, or a light reaches it. A light is a turf, or a movable directly on a turf, inside
the box, with luminosity L: it lights every tile closer than L - 1 (Chebyshev), and the tiles on ring L - 1 that its own
diagonal loop reaches. A mob eye with `see_in_dark` S is a light of S at the eye (a mob's default `see_in_dark` is 2: it sees
its own 3x3 in the dark). Turf and obj eyes have none. Luminosity 1 lights only its own tile. Lights outside the box and lights
inside containers do not count. The one case not matched: lights above 1 next to walls (see the known differences); the
game's lighting only sets 0 or 1.

## Lists

- `view`/`oview`: rings by Chebyshev distance, the eye first; inside a ring by x then y. Each visible turf is followed by its
  area the first time the area appears, then by its contents (a turf holds its objs before its mobs, each in arrival order).
- `oview` of a turf leaves out the turf and its contents; of a movable, only the movable.
- A centre inside a container sees the container and the container's contents.
- A blind mob (`sight & BLIND`) sees nothing; `SEE_TURFS`/`SEE_OBJS`/`SEE_MOBS` change nothing here. A mob eye drops movables
  and turfs above its `see_invisible`, and lists itself when its invisibility is within that or it has `SEE_SELF`. A non-mob
  eye sees every invisibility.
- `hearers`: the mobs on the tiles the centre sees ignoring light, scanning by x then y; it ignores blindness and invisibility.
- `viewers`: of the hearers, those that see the centre: not blind, the centre's invisibility within their `see_invisible`, and
  the centre's turf seen in their own view (same distance, their own darkness and `see_in_dark`).
- The `o` forms leave out the centre itself.

## Cost

The kernel keeps its grids (`SightCache.grid`, `light`) between calls and allocates nothing per tile. Opacity and luminosity
come from a per-cell cache (`CellSight`: opaque things on the cell, the largest luminosity of the turf and its direct contents)
updated where they change: `World::relocate`, a write of `opacity` or `luminosity`, `World::replace_turf`; `grow_z` drops it.
`BWORLD_SIGHT_CHECK=1` recounts every box cell on each call and logs a stale entry as `[sight]`.

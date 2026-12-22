# Occupied stations

## Plan before placement

1. Start with a purpose, arrival and protected sight lines. For larger sites attach a two-wide public concourse early, then prefer its walls when connecting suites. Give it seating alcoves or a canteen. Keep the working lane clear.
2. After selecting an assembly, trace a narrow service walk through empty perimeter space. Join separate hull doors, preserve berthing clearance and existing windows and avoid cutting through a controlled room. Spend remaining space on another return on larger sites. A tiny site may have no suitable perimeter span.
3. Give rooms distinct activities. Install equipment against the working wall and add a surface for its supplies. Keep approaches free, protect authored seating and landmarks and verify the floor and all interactive fronts again with the gate shut. Reserve plant space for the real power and atmosphere sources.
4. Stock work surfaces and racks with portable supplies. Mark thresholds, service hatches, loading edges and public lanes using the game's floor decal system. Use one emitted plan for the runtime and review images.
5. Resolve console fronts against the finished furniture layout. Prefer a chair facing the controls or a free aisle. Reject a plan without a usable operator position.
5. Check the corpus independently at every budget. Exercise representative sites through the RustyDream materializer and check the power, air, control and route results after installation.

## Linked expeditions

Low, medium and high difficulty request one, two and three decks respectively. A launch reserves its share of the eight-level pool before the first map job. A crowded pool can reduce a new station to the length of the available contiguous run. The first level is the only flight destination. The rest have their own power, air, controls and defenders. The station shares a faction and one mission, tracks participants on every level and holds all its levels until the last wipe completes. A failed multi-deck build scraps its staged levels together.

The station profile selects a sequence of distinct principal buildings within a single industry. Deck budgets are 135, 110 and 160 credits in ascent order. All levels use the same public terminal footprint. Transform the principal building to fit the common outward axis. Align the bulkhead with the center of the world after cropping the blueprint. Reserve consecutive Z levels, register the actual vertical neighbors with mapping and reject any shaft whose endpoints disagree on X or Y. The freight elevator checks both power supplies before taking its rider and a pulled load. The escape ladder needs no power. These are enclosed, adjacent-deck transfers. Each pressure volume stays sealed. Teardown removes the mapping connections.

The yard adds the rolling mill and salvage exchange. The clinic adds the operating theatre and recovery atrium. The listening station adds the antenna array and customs archive. Worktops draw from specialty pools of tools, medical supplies, food, electronics, consumables and personal effects. Start with the least repeated matching specialty, break ties at random, and optionally draw a different second item including personal effects. A department can run out of distinct tools. A working room can still have several screwdrivers.

## Review

The [crew and port guide](expedition_encounters.md) covers trading, guard responses and station incidents. For the alignment check, open Rivet Works, select Deck 1, then switch to Deck 2 or 3. On a 256 × 256 world the elevator stays at (124, 117) and the ladder at (124, 125). The terminal and its airlock line up even when the workshops extend in different directions.

The 80-profile per industry batch produced 240 complete stations with 600 decks. Each had a maintenance route and a path from entry to both shafts and to the customer position with the security threshold blocked and all three public posts occupied. Across those decks the work surfaces carried 49,739 items from 92 distinct DM types. Individual decks ranged from 35 to 145 supplies, excluding display inventory and objective loot.

[Open six example stations](expedition_decks/index.html). Each map is a full-resolution sprite preview. The markers show the actual transfer and recovery cells. Player positions, runtime lighting, defenders and randomized shift prizes are omitted.

For a repeatable batch, run the vg-layout expedition example with a fresh output folder, a profile count and the final argument `decks`. Odd profiles request three decks and even profiles request two. Run `tools/mapstudio/audit_workplaces.py` against that folder. Export sprites into its parent with `tools/mapstudio/station_sprites.py`, then pass the folder, gallery destination and `decks` to `tools/mapstudio/workplace_review.py`. Use at least six profiles for the curated gallery.

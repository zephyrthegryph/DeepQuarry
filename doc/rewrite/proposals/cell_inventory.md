# Cell inventory

Status: implemented on branch `feature/cell-inventory` (not landed). Replaces the storage capacity model (storage-cost units and slot counts).

## What it is

Every holder a player puts things into or takes things out of keeps them on a **grid of cells**. Each thing takes a rectangle of cells
(its footprint), sits at a chosen cell, may lie turned (width and height swapped), and is refused where it does not fit. The window
shows the grid with each thing drawn at its place: on the HUD for a holder the viewer carries, over the holder in the world otherwise.

## Data model

| What | Where | Form |
|---|---|---|
| The grid of a holder | `cell_grid(w =, h =, slot =, holds =, opens =)` in the holder's `CAPABILITIES` | capability `CAP_CELL_GRID`, `code/library/containers/cell_grid.dm` |
| Grid size | a number in the declaration, or the name of a holder var (`/obj/item/storage::grid_w`, `grid_h`) | plain vars, tracked setters (`set_grid_w()`) |
| Where a thing sits | on the thing: `grid_cell` (one number, `CELL_MAKE(x, y, rotated)`) and `grid_holder` (weak ref) in the `movable_misc` lazy state | `STATE_PEEK` / `STATE_SET`, `STATE_REF` / `STATE_REF_SET` |
| What is free | worked out from the placements of what the holder holds now (`occupancy()`) | no stored occupancy table (no shadow state) |
| Open windows | `/datum/cap_data/cell_grid` (the capability's activation data) owns one `/datum/cell_grid_view` per viewer. The viewer's `mob_misc.open_grids` lists open views in opening order. Escape closes the newest one. | `owns_many`, `ref_many` |

What a holder keeps is either a containment-ledger slot (`slot = CONTAINER_SLOT_STORAGE`: storage items) or declared relation vars
(`holds = nameof(held_container)` or a list of names: machines). For a slot holder, room is a requirement of the slot
(`/datum/entry/part/req/storage/cells`), so every path that puts an item in (`move_into()`, `insert_item()`, gather, transfer) is refused when
there is no free rectangle. For a relation holder the machine's own ops still decide what goes in; the grid only says where it sits.

A thing with no valid placement in the holder it is in (just put in, an old save, a grid that shrank) is placed at the first free cell by
`settle()`: storage items settle on every move in (`on_slot_changed()`), machines when a window opens or refreshes. A placement set before an
insertion is a request for that cell (the requirement checks exactly that cell).

## Footprints

| w_class | cells |
|---|---|
| tiny, small | 1x1 |
| normal | 1x2 |
| large | 2x2 |
| huge | 2x3 |
| bigger | 3x4 (no container takes it: size rules refuse it first) |

A type whose w_class gives the wrong shape declares `configure(item_rules(footprint = list(w, h)))`. The only one so far: the bag of
holding, `8x2` (wider than a backpack's 7x2 grid, within a duffel's 9x2, as its storage cost of 29 sat between them). Non-items in a machine
grid: living things 2x3, anything else 2x2.

## Grid sizes

Every `/obj/item/storage` type's `max_storage_space` / `storage_slots` lines were converted by a script into `grid_w` / `grid_h`
(inheritance resolved, written only where a type differs from its parent):

- Count-limited types (`storage_slots = N`, largest size M): N footprints of M side by side, wrapped at 12 wide; N is first capped by the old
  space (N tiny things could never exceed it). Belt: 7 slots of normal = 7x2.
- Volume types (`max_storage_space = S`, largest size M): `ceil(S / 2)` cells (S cells when M is tiny), at least as tall as M's footprint and
  2 tall from 4 cells up, wrapped to at most 12 wide. Backpack 28 = 7x2 (7 normal or 3 large, as before), duffel 36 = 9x2, box 14 = 4x2,
  default 8 = 2x2, pill bottle 14 tiny = 7x2.
- Cap: 12x10 (one cell per screen tile). Four types held more than that and lose capacity: the Santa bag (400 units), the advanced RPED
  (200 slots) and both bluespace RPEDs (400 slots). See open questions.
- Run-time sizing (`hold.max_storage_space = slots * 2` and the like: accessory pockets, PDA cartridge, vox mesh, xenoarch boxes, the mail
  bag upgrade, the pneumatic cannon hopper) is `size_grid_for(count, biggest)`. `calibrate_size()` grows rows for a bag that starts fuller
  than its grid; `make_exact_fit()` cuts a fitted kit's grid to its contents.

Effects to note: tiny things in a small-or-larger bag now take a whole cell (a box of 14 units held 14 tiny things, now 8); a slot-counted
container of tiny things holds up to its cell count (a belt holds 14 small things, was 7).

## The window

`/datum/cell_grid_view` (one per viewer) owns a `/atom/movable/screen/grid_cell` per cell, a `/atom/movable/screen/grid_piece` per thing
and the close button. A piece draws the thing's appearance moved to the middle of its rectangle and turned with it. Anchor:

- carried (the holder is in the viewer at any depth): bottom left of the HUD, tile 4,2, as the old storage bar was;
- otherwise: `CENTER+dx,CENTER+dy` from the viewer's eye, on the tile above the holder, centred over it. When the viewer moves and the holder
  is still adjacent the window is laid out again; out of reach it closes (`living_movement.dm`).

## Input (kernel input path only; no native mouse override)

| Input | Entry | Effect |
|---|---|---|
| click a cell with a thing in hand | `grid_cell` `click_on()` | `cell_grid_place()`: into the holder at that cell, lying as it lies (never turned by itself; shifted back inside the grid where it would hang off an edge, `anchor_at()`; else refused) |
| right click a cell or a piece, or R over the grid, with a thing in hand | `grid_cell`/`grid_piece` `click_on()`, `/client/Southwest()` (`cell_grid_turn_held()`) | the held thing is turned before it goes down (`held_turned_for`); the preview shows it, the left click puts it in that way; never an insert |
| click a cell or a piece with an empty hand | `click_on()` | a click on the thing (it is taken out, examined with shift, ...), submitted to the inbox |
| click a piece with another thing in hand | `grid_piece` `click_on()` | a click of the held thing on the holder: quick insert at the first free cell |
| R (the throw-mode key) or a right click while dragging a piece | `/client/Southwest()` keybinding, the living mob's `input_client_mouse()` hook; the piece's `drag_over()` marks the drag | `cell_grid_turn_dragged()`: the piece is drawn turned and dropped turned |
| drag a piece onto a cell (any open grid) | `grid_piece` `drag_onto()` | `cell_grid_place(turned =)`: moves within the holder or into the other one |
| drag a piece anywhere else | `drag_onto()` | the drag goes on as the thing's own drag (`input_submit()` of a drag event) |
| click a holder with a thing in hand | the holder's own ops (`storage.put_in`, the machine's op) | quick insert: first free cell |
| right click a holder (in the world, worn, in hand, on its HUD slot, or shown as a piece inside another open grid) | `atom/proc/input_right_click()` (engine hook, `code/engine/kernel/inbox.dm`, run first in `input_event/click/resolve()` for a plain right click), `/atom/movable/input_right_click()` in `cell_grid_input.dm`; the HUD slot (`click_input()`) and the grid piece (`piece_clicked()`) forward it to their item | `toggle_cell_grid()`: closes the grid when the actor has it open, else opens it: storage by its own override (carried: `storage.open`; in reach: `storage.toggle_open`), a machine by the `cell_grid.open` op. The interaction menu no longer opens for a container (it stays on everything else); a non-living actor keeps it. Double click and alt-click open nothing, and no container declares `double_click_on()`, so a click on one is never held. A right click over a grid cell (turning what is held, above) is not on the container and still turns |

Every placement decision is logged as `CELL_GRID: ...` in the world log (automatic first-free placements only with `GLOB.cell_grid_trace`).

Live windows: `cell_grid()` declares `on_change()` of each held var and of the slot's published occupancy
(`cond_published(SLOT_OCCUPANCY_KEY)`), so an open window redraws whenever the contents change by any path (a machine's own op, a timer, another
player), with no polling.

Tool steps: a holder whose part today needs a step to come out or go in (a screwdriver, an open panel or hatch, a machine not busy) declares
it as `access = needs(...)` on its `cell_grid()`. Through the grid a thing is taken out by the op `cell_grid.take_out` and put in by
`cell_grid.put_in` (`cell_grid_take()`, `cell_grid_insert()`), and both ops carry that requirement; put in then goes on through the holder's own
ops, which keep their own requirements. A held-tool step is `grid_screwdriver_held()` (`code/content/items/grid_access.dm`), an open state reuses
the holder's own requirement proc or `req_is(var)`. An empty-hand click on a piece of such a holder takes the thing out through the op; a storage
item's thing is clicked as ever (picked up).

Sizes from a proc: `cell_grid(size = PROC_REF(x))` sizes the grid from the holder (a magazine: `max_ammo` cells, ten to a row, so 100 rounds is
10x10). The magazine's `stored_ammo` stays the one count; loading, unloading and firing are unchanged, the grid only places the rounds.

## Closets and crates

The interior slot's capacity units are gone: `/obj/structure/closet` has `grid_w`/`grid_h` (a locker 8x5, a crate 10x8; the lockers that
had more units got more rows, body bags 8x5, the mass body bag 12x10) and the interior admits what has a free rectangle
(`req_loose()` plus the cells requirement). Footprints of what goes in a closet: items by w_class, creatures by `mob_size`
(`/mob/living/grid_footprint()`, `code/content/inventory/footprints.dm`: miniscule 1x1, tiny 2x2, small 2x4, medium 4x5, large 5x6, bigger 8x5), a
closet by its `storage_cost` in cells (8 wide), other structures 2x2. Lockers keep item placements across door cycles. Right-click an open locker to view its grid. Shutting it closes every view, takes in occupants that fit and leaves loose items on the turf. Opening releases occupants. Crates retain floor collection and unloading. A mapped closet grows rows for its starting contents (`rows_short(extra =)`).

## Player saves

`data/player_saves` holds loadout and persistent-item types, not positions: a loadout item spawned into a bag has no placement and is placed
at the first free cell. A placement saved with an object by the state schema (`lazy.movable_misc.grid_cell`, `lazy_state_saved.dm`) comes
back without its holder (a weak reference is not saved) and is kept if that cell is free, else the first free cell is used. A bag that
loads fuller than its grid grows rows (`calibrate_size()`).

## Holders covered

Ledger slots: every `/obj/item/storage` subtype (`CONTAINER_SLOT_STORAGE`), every `/obj/structure/closet` (crates, lockers, body bags:
`CONTAINER_SLOT_INTERIOR`) and the bonfire (`CONTAINER_SLOT_FUEL`).

Relation vars (`holds =`, opened by a right click; a subtype that holds more uses `configure(cell_grid(...))`):

- Chemistry and medical machines: hot plate, bunsen burner, condenser, ice machine, chem master (beaker, pill bottle), grinder (beaker, items),
  chem dispenser, chem synthesizer (catalyst), injector maker, distillery (tank, cell, both beakers), cryo cell, sleeper, clone pod (beakers),
  biogenerator (beaker), DNA console and cloning console (disk), medical records console (ID).
- Power and engineering: cell charger, recharger, space heater, APC, battery rack, abductor RTG, emergency shield generator, mining drill,
  fusion core (sample), fuel injector (assembly), particle smasher, portable atmospherics (tank; powered ones also the cell), fuel tank (rig).
- Other machines and structures: vending machines (coin), mining equipment vendor (ID), parts lathe (board), washing machine, maintenance
  recycler, janitor cart (bag, mop, replacer, spray), potted plant and plushie structure (hidden item), noticeboard (papers).
- Items: flashlight, baton, energy melee, defibrillator, suit cooling unit, personal shield generator, UAV, translocator, radio jammer, mapping
  unit, rig (cell), headset (encryption keys), tape recorder, PDA (cartridge, pAI, ID), chem grenade (beakers, detonator), flamethrower (tank),
  hypospray (vial), funnel (filter), pizza box, locket, dosimeter, gaiter (mask), shoes (boot knife), plushie, grenade circuit, backup implanter.

### Left out, with reasons (each needs a decision or a model change first)

Out of scope by decision (2026-12-03), they keep their menus: smartfridges and vending stock (counted records), seed storage, lathes
(material amounts), hydroponics trays (a seed datum), ovens, fryers and grills (cooking records), the and the item bank (stores a type, holds nothing).

Disposal units (2026-12-03, reversing the earlier call): the bin's ledger slot is an 8x6 grid (two people at 4x5, or one and the trash around
them); what has no free rectangle is refused; flushing empties it as before.

Creatures scale: a creature's footprint is its mob_size band's shape times its `size_multiplier`, rounded, at least 1x1
(`/mob/living/grid_footprint()`); a creature carried as an item (`/obj/item/holder`) takes its own scaled cells in any grid. A creature resized
while stored (an `on_change(nameof(size_multiplier))` part on `/mob/living`) is placed again for its new size, and put out on the holder's turf
(logged) when no rectangle is free for it any more.

Converted to a real slot (2026-12-03): the microwave's ingredients, the biogenerator's plants and the toilet cistern's stash each have a ledger slot
of their own that the grid shows, with the holder's other contents (parts, board, beaker) left out of it.

Kept as is by decision, noted: the mass body bag holds 6 bodies (12x10 cap, a person 4x5), it held 12.
- **Ceiling lights**: thousands of instances, and the bulb is changed with a click already.
- **Parts fitted by a construction step** (frames, circuits, airlock electronics, modular computer hardware, mech parts), mob and AI internals,
  datum or record vars.

## Tests

`code/tests/unit_tests/cell_grid_tests.dm`: footprints (and a declared footprint), placement and refusal (taken cell, off the grid, full),
rotation (lying across to fit, turning in place, turning refused, turning while dragging), quick insert from the hand, moving between containers (and a refused move),
old-save auto-placement (a saved cell kept, no cell placed first free, a taken saved cell moved, a bag growing rows), a machine holder (the
hot plate's container gets a cell, its window is anchored in the world, and redraws live), one representative per family (a device's cell, a
machine's cell, people in a locker), a carried storage's window on the HUD, and a roundstart census (`cell_grid_roundstart_census`, run with
`--full-map`) that every starting item has a cell. The storage tests
(`storage_tests.dm`, `p2_storage_behaviour.dm`, the `interim_storage_*` and toolbox tests) were moved from storage-cost units and slot
counts to cells.

## Decided (2026-12-03)

1. The 12x10 cap stays: the Santa bag and the RPEDs hold less.
2. Tiny things take a whole cell.
3. Rotation is R or a right click while dragging (middle click removed).
4. Windows update live (on_change of the contents).
5. The per-item placement row is accepted; its roundstart count is measured by the census test (Southern Cross: 1714 storage items, 11377
   stored items, 11377 placement rows, 0 unplaced).
6. Tool steps are requirements on the grid's take and put (`access`).
7. Ammo magazines get grids (one cell a round, ten to a row); the families above stay off the grid.
8. Disposals get a grid; creature footprints scale with size_multiplier, and a creature that outgrows its grid is put out.

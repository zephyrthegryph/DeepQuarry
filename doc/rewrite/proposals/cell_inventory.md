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
| Open windows | `/datum/cap_data/cell_grid` (the capability's activation data) owns one `/datum/cell_grid_view` per viewer; `mob.s_active` names the holder | `owns_many`, `ref_one` |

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
| click a cell with a thing in hand | `grid_cell` `click_on()` | `cell_grid_place()`: into the holder at that cell (turned if only that fits) |
| click a cell or a piece with an empty hand | `click_on()` | a click on the thing (it is taken out, examined with shift, ...), submitted to the inbox |
| click a piece with another thing in hand | `grid_piece` `click_on()` | a click of the held thing on the holder: quick insert at the first free cell |
| middle click a piece | `grid_piece` `click_on()` | `cell_grid_turn()` |
| drag a piece onto a cell (any open grid) | `grid_piece` `drag_onto()` | `cell_grid_place()`: moves within the holder or into the other one |
| drag a piece anywhere else | `drag_onto()` | the drag goes on as the thing's own drag (`input_submit()` of a drag event) |
| click a holder with a thing in hand | the holder's own ops (`storage.put_in`, the machine's op) | quick insert: first free cell |
| double click a holder | `double_click_on()` | storage: its own `open_on_double_click()`; a machine: `double_click_on("cell_grid.open")` runs the `cell_grid.open` op |

Every placement decision is logged as `CELL_GRID: ...` in the world log (automatic first-free placements only with `GLOB.cell_grid_trace`).

## Player saves

`data/player_saves` holds loadout and persistent-item types, not positions: a loadout item spawned into a bag has no placement and is placed
at the first free cell. A placement saved with an object by the state schema (`lazy.movable_misc.grid_cell`, `lazy_state_saved.dm`) comes
back without its holder (a weak reference is not saved) and is kept if that cell is free, else the first free cell is used. A bag that
loads fuller than its grid grows rows (`calibrate_size()`).

## Holders covered

Ledger slot (`slot = CONTAINER_SLOT_STORAGE`): every `/obj/item/storage` subtype (bags, backpacks, boxes, belts, pockets
(`/obj/item/storage/internal`), pouches, wallets, toolboxes, kits, lockboxes, RPEDs, eggs and cocoons).

Relation vars (`holds =`, with `double_click_on("cell_grid.open")`):

| Holder | Holds | Grid |
|---|---|---|
| `/obj/machinery/chem_hot_plate` | `held_container` | 1x2 |
| `/obj/machinery/bunsen_burner` | `held_container` | 1x2 |
| `/obj/machinery/chem_condenser` | `held_container` | 1x2 |
| `/obj/machinery/chem_ice_machine` | `held_container` | 1x2 |
| `/obj/machinery/chem_master` | `beaker`, `loaded_pill_bottle` | 2x2 |
| `/obj/machinery/reagentgrinder` | `beaker`, `holdingitems` | 6x2 |
| `/obj/machinery/chemical_dispenser` | `container` | 1x2 |
| `/obj/machinery/injector_maker` | `beaker` | 1x2 |
| `/obj/machinery/cell_charger` | `charging` | 1x2 |
| `/obj/machinery/recharger` | `charging` | 2x2 |
| `/obj/machinery/atmospherics/unary/cryo_cell` | `beaker` | 1x2 |
| `/obj/machinery/sleeper` | `beaker` | 1x2 |
| `/obj/machinery/portable_atmospherics` | `holding` | 2x2 |

### Left out, with reasons

- **Closets and crates** (`/obj/structure/closet`): their interior holds mobs and structures as well as items, measured by `storage_capacity`
  units with its own sizing (`closet_fit_log`); a grid needs footprints for mobs and closets first. Next lane.
- **Ore bag** (`/obj/item/ore_bag`) and **the dogborg sleeper**: counters of ore and prey, not storage; nothing to place.
- **Machines holding parts or boards only** (APCs, lights, airlock electronics, telecomms radios, fusion cores, port generators, battery
  racks): their contents are fitted by a construction step, not put in and taken out as inventory.
- **Remaining one-slot machines** not in the table (vending, smartfridges, microwaves, ovens, biogenerator, autolathe/protolathe material
  slots, the item bank, hydroponics trays, bodyscanners): each needs its insert path checked against `cell_grid_insert()` (which submits the
  held thing as a click on the machine) and a grid sized to its own limits; about 180 files declare item relations or slots. They take the same
  two lines (`cell_grid(...)`, `double_click_on("cell_grid.open")`).
- **Tables**: not containers.

## Tests

`code/tests/unit_tests/dq_cell_grid_tests.dm`: footprints (and a declared footprint), placement and refusal (taken cell, off the grid, full),
rotation (lying across to fit, turning in place, turning refused), quick insert from the hand, moving between containers (and a refused move),
old-save auto-placement (a saved cell kept, no cell placed first free, a taken saved cell moved, a bag growing rows), a machine holder (the
hot plate's container gets a cell, its window is anchored in the world) and a carried storage's window on the HUD. The storage tests
(`dq_storage_tests.dm`, `dq_p2_storage_behaviour.dm`, the `interim_storage_*` and toolbox tests) were moved from storage-cost units and slot
counts to cells.

## Open questions

1. Bulk containers over 12x10 (the Santa bag, the advanced and bluespace RPEDs) lose capacity. Keep the cap, page the window, or give them a
   count model of their own?
2. Tiny things now take a full cell in small-item containers (boxes hold 8 tiny things, were 14). Should tiny be a half cell (two per cell)?
3. Rotation is a middle click on the piece. Another binding (a key while dragging, the R key)?
4. A machine's window does not redraw when its contents change by another path while it is open (it redraws on any grid action and on
   reopen). Should `cell_grid(holds =)` add an `on_change()` of the held vars?
5. Which of the left-out holders come next, and should closets get footprints for mobs and structures?

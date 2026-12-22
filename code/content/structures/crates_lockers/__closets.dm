/// Per closet, how its capacity was sized at init (boot diagnostics for "no room" refusals): "type @x,y,z" -> text.
GLOBAL_LIST_EMPTY(closet_fit_log) //: list(text = text)

/// What a random-item spawner inside a closet is reserved as: the most any item it turns into can take (the largest item class, ITEMSIZE_HUGE). The
/// closet sizes itself for what it holds when it initializes, and a spawner there becomes its item afterwards: counted as one unit, a locker
/// that starts with a riot shield or a boxed set of gloves was a few units short and refused its own contents (the full-map boot gate).

// Someone should really merge secure closets and crates into this, which Bay has done already.
/obj/structure/closet
	name = "closet"
	/// Made closed in play (not by the map), it takes in the loose items on its turf (closet_after_init()).
	var/collects_in_play = TRUE as num
	desc = "It's a basic storage unit."
	icon = 'icons/obj/closets/bases/closet.dmi'
	icon_state = "base"
	density = TRUE
	w_class = ITEMSIZE_HUGE
	layer = UNDER_JUNK_LAYER
	flags = REMOTEVIEW_ON_ENTER

	/// The door is open. Written through set_opened(); a map says a closet starts open with `opened = 1`.
	var/opened = 0 as num
	/// Whether the closet takes a tool to seal it shut (a welder; a coffin is screwed, a grave has no lid to seal): see `sealable`.
	var/sealable = TRUE as num
	var/wall_mounted = 0 as num //never solid (You can always pass over it)
	max_integrity = 100
	/// Sheet metal and an air gap (containment paths, C2).

	var/breakout_time = 2 as num //2 minutes by default
	var/breakout_sound = SFX_EFFECTS_GRILLEHIT as text	//Sound that plays while breaking out

	/// Columns of its cell grid (code/library/containers/cell_grid.dm): an item takes its w_class's cells, a mob its size's (/mob/living/grid_footprint()),
	/// a closet its storage_cost's. 8x5 holds two people side by side; it keeps anyone from packing hundreds of items in a locker.
	var/grid_w = 8 as num
	/// Rows of its cell grid.
	var/grid_h = 5 as num
	/// The cells this closet takes when stuffed in another closet (8 wide, as many rows as it needs: 40 is a whole locker).
	var/storage_cost = 40 as num

	var/open_sound = SFX_EFFECTS_CLOSET_OPEN as text
	var/close_sound = SFX_EFFECTS_CLOSET_CLOSE as text

	var/store_misc = 1 as num		//Chameleon item check
	var/store_items = 1 as num		//Will the closet store items?
	var/store_mobs = 1 as num		//Will the closet store mobs?
	var/max_closets = 0 as num		//Number of other closets allowed on tile before it won't close.

	var/stage_contents = FALSE as num
	var/list/starts_with /* List of type = count (or just type for 1) */ //: list(path)

	/// The /datum/decl type that defines what decals we end up with, that makes our look unique (closet_looks() finds the decl); null for a
	/// closet that draws its own icon.
	var/closet_appearance_type = /datum/decl/closet_appearance //: path /datum/decl/closet_appearance|null

	/// Currently animating the door transform
	var/is_animating_door = FALSE as num
	/// Our visual object for the closet door, if we're animating
	var/obj/effect/overlay/closet_door/door_obj
	var/list/loose_items //: list(/obj/item)
	var/vore_sound = SFX_EFFECTS_METALSCRAPE2 as text


MSG_DEF_SELF(closet/wont_budge, "It won't budge!")
MSG_DEF_SELF(closet/bolts_unreachable, "You can't reach the anchoring bolts when the door is closed!")
MSG_DEF_SELF(closet/cant_put_down, "You can't put that down there.")
MSG_DEF_SELF(closet/too_small, "The locker is too small to stuff anyone into!")
MSG_DEF_SELF(closet/no_targets, "No eligible targets found.")
MSG_DEF_SELF(closet/cant_break_out, "You can't push the door open from in here.")
MSG_DEF(closet/cut_apart, "You cut %T% apart with %I%.", "%U% cuts %T% apart with %I%.")
MSG_DEF(closet/emptied_basket, "You empty %I% into %T%.", "%U% empties %I% into %T%.")
MSG_DEF(closet/break_begin, "You lean on the back of %T% and start pushing the door open.", "%T% begins to shake violently!")

// A closet is a door over an interior (the ledger slot below). The door is `opened`, the weld (a coffin's screws) is the library's weld_shut(), the bolts
// the library's anchor(), the lock a secure closet's lock(). What the door does (open(), close(), the sounds and the animation, how it handles
// occupants) stays the closet's own procs: the ops below only start it. A hand toggles the door; set down on an open one, a held thing
// enters its grid; an open one is cut apart with a welder; somebody shut in a sealed one breaks out after breakout_time minutes (a player-facing wait,
// started by the Resist verb through container_resist()).
CAPABILITIES(/obj/structure/closet)
	param(nameof(stage_contents))
	cell_grid(w = nameof(/obj/structure/closet::grid_w), h = nameof(/obj/structure/closet::grid_h), slot = CONTAINER_SLOT_INTERIOR,
		holds = nameof(loose_items), opens = nameof(opened), access = needs(req_is(nameof(opened), because = MSG(closet/wont_budge))))
	configure(obj_rules(insulation = 0.5))
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_GENERIC))
	click_order(TOOL_WELDER, "cut_apart", "weld_shut.toggle")
	silicon_hand(adjacent = TRUE)
	drag_onto(PROC_REF(collect_dragged_over), onto = /obj/item)
	ref_many(nameof(bluespace_exit_points))
	blast_contents(shield = 1) // a closet shields its contents a step
	after_init(0, then(PROC_REF(closet_after_init)))
	space(SPACE_INTERIOR, door = nameof(opened))
	owns_one(nameof(door_obj), /obj/effect/overlay/closet_door)
	ref_many(nameof(loose_items), /obj/item)
	anchor()
	extend("anchor.toggle", wait(2 SECONDS), needs(req_is(nameof(opened), because = MSG(closet/bolts_unreachable))))
	weld_shut(offered = proc_value(PROC_REF(can_seal)))
	extend("weld_shut.toggle", wait(2 SECONDS), needs(req_is(nameof(opened), FALSE, because = MSG(closet/wont_budge))))
	op("door", inputs(hand(), menu()), answers(INTENT_USE), label("Toggle Open"), when(req(PROC_REF(bare_hand_or_menu))),
		needs(req(PROC_REF(door_ready))), then(PROC_REF(door_toggled)))
	op("cut_apart", tool(TOOL_WELDER), label("Cut apart"), at(SPACE_INTERIOR), wait(0), costs(RES_FUEL, 0),
		needs(req(PROC_REF(welder_lit))), then(PROC_REF(cut_apart)), says(MSG(closet/cut_apart)))
	op("empty_basket", item(/obj/item/storage/laundry_basket), label("Empty into"), at(SPACE_INTERIOR), priority(OP_PRIORITY_PART),
		then(PROC_REF(basket_emptied)), says(MSG(closet/emptied_basket)))
	op("stuff_grab", item(/obj/item/grab), label("Stuff inside"), at(SPACE_INTERIOR), priority(OP_PRIORITY_PART),
		needs(req(PROC_REF(grab_fits))), then(PROC_REF(stuff_grabbed)))
	op("set_down", item(/obj/item), label("Put down"), at(SPACE_INTERIOR), priority(OP_PRIORITY_DEFAULT),
		needs(req(PROC_REF(can_set_down))), then(PROC_REF(set_down)))
	op("stuff", item(/atom/movable), gesture(GESTURE_DRAG), label("Stuff inside"), at(SPACE_INTERIOR), then(PROC_REF(stuff_dragged)))
	op("break_out", ai(), label("Break out"), wait(PROC_REF(breakout_wait), keeps = TARGET_PRESENT | ALIVE),
		needs(req_capable(), req(PROC_REF(can_break_out))),
		begins(MSG(closet/break_begin)), then(PROC_REF(broke_out)), logs(LOG_GAME))
	op("devour", menu(inspect_only = TRUE), label("Devour Occupants"), when_proc(PROC_REF(actor_shut_in)),
		needs(req(PROC_REF(has_prey))),
		asks(/datum/prompt/choice/prey),
		then(PROC_REF(devoured)))
	trait(TRAIT_ALT_CLICK_BLOCKER)


/// Declares what it starts with and takes in the loose items on its turf, once the map around it exists. A closet loaded with the map while the kernel runs
/// (the map's atoms initialize over ticks) does not make its spawn list in this call: a closet's spawn list is ten items or more at 4 ms each, and a hundred
/// closets of one tick's timers were calls of 140-230 ms. It joins the fill queue (code/content/structures/crates_lockers/closet_fill.dm), which makes one item
/// at a time inside a budget.
/obj/structure/closet/proc/closet_after_init(datum/act/timer/A) as null
	if(stage_contents)
		return
	if(A?.mapload && length(starts_with) && closet_fill_enqueue(src))
		return
	// starts_with is the spawn list: its contents are made now.
	create_spawn_contents(starts_with)
	set_starts_with(null)
	closet_collect_loose(A?.mapload)

/// A closed closet takes in the loose items on its turf; a body bag unfolded in play (collects_in_play FALSE) leaves the floor alone. After its contents exist.
/obj/structure/closet/proc/closet_collect_loose(mapload as num, datum/closet_fill/queue = null) as null
	if(!opened && (collects_in_play || mapload))
		if(isliving(loc)) return
		var/started = TICK_USAGE_REAL
		var/list/loose /*: list(/obj/item) */ = list()
		for(var/obj/item/I in turf_contents_of_type(loc, /obj/item))
			if(I.density || I.anchored) continue
			loose += I
		// The grid grows rows until what it starts with and what lies on its turf all have cells.
		var/datum/capability/lib/cell_grid/G = cell_grid_of(src)
		var/already = containment_ledger()?.tracked || 0
		var/lookup_end = TICK_USAGE_REAL
		var/datum/ledger/interior = ledger_probe(src) // adopt before counting the grid
		var/ledger_end = TICK_USAGE_REAL
		var/adopted = (interior?.tracked || 0) - already
		var/short = G?.rows_short(src, loose)
		if(length(GLOB.closet_fit_log) < 400 && (short || length(loose)))
			// The sizing, kept for the refusal line and the locker test: what it took in and what grid it chose.
			GLOB.closet_fit_log["[type] @[x],[y],[z]"] = "took [length(loose)] loose things ([length(contents)] in all), grid [grid_w]x[grid_h][short ? " grown by [short] row\s" : " kept"]"
		if(short)
			set_grid_h(min(CELL_GRID_MAX_H, grid_h + short))
		// At the height cap, only widen a starting layout that still fails
		// the same placement pass used below. Normal insertions never resize.
		if(G && grid_h == CELL_GRID_MAX_H)
			var/starting_width = grid_w
			while(grid_w < CELL_GRID_MAX_W && length(G.settle(src, grid_h, loose)))
				set_grid_w(grid_w + 1)
			if(grid_w != starting_width)
				log_world("CELL_GRID: [src] ([type]) widened from [starting_width] to [grid_w] columns at height [grid_h] for starting contents")
		var/sizing_end = TICK_USAGE_REAL
		G?.settle(src)
		var/settle_end = TICK_USAGE_REAL
		for(var/obj/item/I as anything in loose)
			if(queue)
				rel_add(queue, nameof(queue.floor_items), I)
			else
				move_into(src, null, I)
		var/end = TICK_USAGE_REAL
		if(mapload && TICK_DELTA_TO_MS(end - started) >= 5)
			log_world("CLOSET_SWEEP: [type] adopted=[adopted] existing=[already] floor=[length(loose)] lookup_ms=[round(TICK_DELTA_TO_MS(lookup_end - started), 0.01)] ledger_ms=[round(TICK_DELTA_TO_MS(ledger_end - lookup_end), 0.01)] sizing_ms=[round(TICK_DELTA_TO_MS(sizing_end - ledger_end), 0.01)] settle_ms=[round(TICK_DELTA_TO_MS(settle_end - sizing_end), 0.01)] [queue ? "enqueue_ms" : "moves_ms"]=[round(TICK_DELTA_TO_MS(end - settle_end), 0.01)]")

// ---- Containment (C1): one interior slot. The base Destroy() spills it.
// C2: the interior is internal (it shares the room's air, so not sealed);
// heat reaches it through the closet's insulation, and only rounds and stabs
// that get through the sheet metal, and seeping acid, reach its contents. ----

/datum/relation_definition/slot/closet_interior
	holder = /obj/structure/closet
	slot_id = CONTAINER_SLOT_INTERIOR
	name = "interior"
	capacity_model = SLOT_CAPACITY_NONE
	drop_policy = SLOT_DROP_SPILL
	exposure = SLOT_EXPOSURE_INTERNAL
	damage_transmission = list(0, 0, 0.25, 0, 0, 0, 0.25, 0, 0, 0, 0, 0)

/// Loose (not anchored, buckled or pinned), and a free rectangle of the closet's cell grid for it.
/datum/relation_definition/slot/closet_interior/accepts_requirements()
	return list(req_loose(), part_make(/datum/entry/part/req/storage/cells))

/// Every move in or out: a newcomer gets the first free cell, a leaver gives its cell up (open windows follow through cell_grid's own reaction).
/obj/structure/closet/on_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	. = ..()
	if(!inserted && STATE_REF(thing, movable_misc, grid_holder) == src)
		cell_place_set(thing, null, null)
	if(inserted)
		// Closed queued stock has no final grid size until closet_collect_loose
		// accounts for both stock and floor items. Keep slot events live but
		// avoid packing each prefix. Actual moves and opened closets still settle.
		if(GLOB.ledger_adopting && !opened && !isliving(loc) && length(GLOB.closet_fill.waiting) && GLOB.closet_fill.waiting[1] == src)
			return .
		cell_grid_of(src)?.settle(src)

/obj/structure/closet/move_refusal_detail(datum/item)
	var/atom/movable/thing = item
	var/list/fp /*: list(num) */ = istype(thing, /atom/movable) ? cell_footprint(thing) : null
	return " (holds [LAZYLEN(contents)] thing(s), [cell_grid_free_cells(src)] of [grid_w * grid_h] cells free; it takes [fp ? "[fp[1]]x[fp[2]]" : "?"]; sizing: [GLOB.closet_fit_log["[type] @[x],[y],[z]"] || "never sized"])"

/// A closet stuffed in another takes storage_cost cells, eight wide.
/obj/structure/closet/grid_footprint()
	var/area = max(1, storage_cost)
	return list(min(8, area), CEILING(area / 8, 1))

/// Slot acceptance (P2 proc clause): whether this can be put away loose.
/atom/movable/proc/slot_loose(mob/actor, atom/target, obj/item/held) as num
	return !anchored

/mob/living/slot_loose(mob/actor, atom/target, obj/item/held)
	return !anchored && !src?.buckled_to() && !LAZYLEN(pinned)

//Cham Projector Exception: the dummy is anchored but hides in closets.
/obj/effect/dummy/chameleon/slot_loose(mob/actor, atom/target, obj/item/held)
	return TRUE


/obj/structure/closet/examine(mob/user)
	. = ..()
	if(Adjacent(user) || isobserver(user))
		var/content_size = cell_grid_taken_cells(src)
		var/cells = grid_w * grid_h
		if(!content_size)
			. += "It is empty."
		else if(cells > content_size*4)
			. += "It is barely filled."
		else if(cells > content_size*2)
			. += "It is less than half full."
		else if(cells > content_size)
			. += "There is still some free space."
		else
			. += "It is full."

	if(!opened && isobserver(user))
		. += "It contains: [counting_english_list(user.client, contents)]"

/obj/structure/closet/CanPass(atom/movable/mover, turf/target)
	if(wall_mounted)
		return TRUE
	return ..()

/obj/structure/closet/proc/can_open() as num
	if(weld_shut_welded(src, null))
		return 0
	return 1

/obj/structure/closet/proc/can_close() as num
	var/closet_count = 0
	for(var/obj/structure/closet/closet in get_turf(src))
		if(closet != src)
			if(!closet.anchored)
				closet_count ++
	if(closet_count > max_closets)
		return 0
	return 1

/obj/structure/closet/proc/dump_contents() as null
	slot_empty(CONTAINER_SLOT_INTERIOR, loc)

/// Open grid items rest on the tile. A successful move leaves them there.
/// Release only the grid placements. Nothing on the floor moves with the door.
/obj/structure/closet/Moved(atom/old_loc, direction as num, forced = FALSE as num, movetime as num)
	if(length(loose_items) && old_loc != loc)
		for(var/obj/item/I in loose_items?.Copy())
			release_floor_item(I)
	. = ..()
	if(!opened || !keeps_grid_items() || !isturf(old_loc) || !isturf(loc) || old_loc == loc || old_loc.z != z || get_dist(old_loc, loc) != 1)
		return
	// The container is already over these items. During a push or a diagonal
	// step the pull relation and the actor's reach can be temporarily absent.
	// No actor is taking anything here, and no item changes physical location.
	var/datum/capability/lib/cell_grid/grid = cell_grid_of(src)
	if(!grid)
		return
	var/added = 0
	for(var/obj/item/I in turf_contents_of_type(loc, /obj/item))
		if(I.loc != loc || I.density || I.anchored || (I in loose_items))
			continue
		// A previous grid may have left a preferred cell on a dropped item.
		// Only a live membership in another grid reserves the item.
		var/atom/previous = STATE_REF(I, movable_misc, grid_holder)
		if(previous && previous != src && (I in cell_grid_of(previous)?.things_in(previous)))
			continue
		if(ledger_refusal(I, src, CONTAINER_SLOT_INTERIOR, null))
			continue
		var/cell = grid.room_for(src, I)
		if(cell)
			track_floor_item(I, cell, FALSE)
			added++
	if(added)
		cell_grid_changed(src)

/// Dragging the container onto an item is the reverse of stuffing it by hand.
/obj/structure/closet/proc/collect_dragged_over(datum/act/input/A) as num|text
	var/obj/item/I = A.over
	var/mob/user = A.actor
	if(!isliving(user) || !keeps_grid_items() || !isturf(loc) || !istype(I) || !isturf(I.loc) || I.density || !stuffable(user, I))
		return INPUT_FALLTHROUGH
	if(!opened)
		perform_op(user, src, "door", origin = ORIGIN_MENU)
	if(opened && isturf(I.loc) && stuffable(user, I))
		grid_put_in(I, user)
	return TRUE

/// The door state must change the composed density, not overwrite the stat's served value.
/obj/structure/closet/set_density(new_density as num)
	new_density = !!new_density
	var/old_density = density
	// Record the door state even when a stronger hold currently masks its result.
	hold(src, STAT_DENSITY, new_density, SRC_DOOR_STATE, priority = PRIORITY_FORCE)
	return density != old_density

/// Open grids reference real turf items. Only closed storage owns them.
/obj/structure/closet/proc/track_floor_item(obj/item/I, cell as num, refresh = TRUE as num) as null
	if(I.loc != loc || !isturf(loc) || (I in loose_items))
		return
	cell_place_set(I, src, cell)
	rel_add(src, nameof(loose_items), I)
	observe(I, /datum/notice/moved, src, then(PROC_REF(floor_item_left)))
	if(refresh)
		cell_grid_changed(src)

/obj/structure/closet/proc/floor_item_left(datum/act/notice/A) as null
	var/obj/item/I = A.target
	if(I.loc != loc)
		release_floor_item(I)

/obj/structure/closet/proc/release_floor_item(obj/item/I) as null
	unobserve(I, /datum/notice/moved, src)
	if(cell_placement(I, src))
		cell_place_set(I, null, null)
	if(I in loose_items)
		rel_remove(src, nameof(loose_items), I)
	cell_grid_changed(src)

/obj/structure/closet/proc/show_grid_contents() as null
	for(var/atom/movable/thing as anything in slot_contents(CONTAINER_SLOT_INTERIOR))
		var/cell = cell_placement(thing, src)
		slot_remove(thing, loc)
		if(isitem(thing) && keeps_grid_items() && isturf(loc))
			track_floor_item(thing, cell)
	cell_grid_of(src)?.settle(src)

/obj/structure/closet/proc/hide_grid_contents() as null
	for(var/obj/item/I in loose_items?.Copy())
		var/cell = cell_placement(I, src)
		release_floor_item(I)
		if(I.loc == loc)
			cell_place_set(I, src, cell)
			if(!move_into(src, CONTAINER_SLOT_INTERIOR, I))
				cell_place_set(I, null, null)

/obj/structure/closet/grid_take_out(atom/movable/thing, mob/user)
	if(thing.loc != loc)
		return ..()
	var/obj/item/I = thing
	if(!istype(I) || !user.put_in_hands(I))
		if(I?.loc == loc)
			rel_add(src, nameof(loose_items), I)
		return FALSE
	return TRUE

/obj/structure/closet/proc/open(mob/user) as num
	if(opened)
		return 0

	if(!can_open())
		return 0

	show_grid_contents()

	set_opened(TRUE)
	playsound(src, open_sound, 50, 1, -3)
	if(initial(density))
		set_density(FALSE)
	animate_door()
	return 1

/obj/structure/closet/proc/close() as num
	if(!opened)
		return 0
	if(!can_close())
		return 0
	// Retire all viewers before the floor-to-slot transfers invalidate their layouts.
	cell_grid_close_all(src)

	// The interior's cell grid decides: whatever has no free cells stays out.
	if(store_misc)
		store_misc()
	if(store_mobs)
		store_mobs()
	if(max_closets)
		store_closets()

	hide_grid_contents()
	set_opened(FALSE)

	playsound(src, close_sound, 50, 1, -3)
	if(initial(density))
		set_density(TRUE)
	animate_door(TRUE)
	PUBLISH(src, closet_closed)
	return 1

// Each store_* proc moves what it finds on the turf into the interior slot and
// returns how many went in. The slot refuses anchored or BUCKLED(src) things and
// anything that has no free rectangle in the cell grid.

//Cham Projector Exception
/obj/structure/closet/proc/store_misc() as num
	. = 0
	for(var/obj/effect/dummy/chameleon/AD in turf_contents_of_type(loc, /obj/effect/dummy/chameleon))
		if(move_into(src, null, AD))
			.++

/obj/structure/closet/proc/store_items() as num
	. = 0
	for(var/obj/item/I in turf_contents_of_type(loc, /obj/item))
		if(move_into(src, null, I))
			.++

/obj/structure/closet/proc/store_mobs() as num
	. = 0
	for(var/mob/living/M in turf_contents_of_type(loc, /mob/living))
		if(move_into(src, null, M))
			.++

/obj/structure/closet/proc/store_closets() as num
	. = 0
	for(var/obj/structure/closet/C in turf_contents_of_type(loc, /obj/structure/closet))
		if(C == src)	//Don't store ourself
			continue
		if(C.max_closets)	//Prevents recursive storage
			continue
		if(move_into(src, null, C))
			.++

/obj/structure/closet/proc/toggle(mob/user as mob) as null
	if(is_animating_door)
		return
	if(!(opened ? close() : open(user)))
		to_chat(user, span_notice("It won't budge!"))
		return

// ---- the ops: what they read and what they do ----

/// The door can move now: it is not mid-swing, and the closet lets it (an open one can be shut, a shut one opened).
/obj/structure/closet/proc/door_ready(datum/act/A) /*returns: path*/
	return (!is_animating_door && (opened ? can_close() : can_open())) ? null : /datum/msg/closet/wont_budge


/// An empty hand works the door (a held thing has its own ops), and so does the menu's pick whatever is held.
/obj/structure/closet/proc/bare_hand_or_menu(datum/act/op/A) /*returns: path*/
	return (isnull(A.held) || A.origin != ORIGIN_CLICK) ? null : /datum/msg/req_failed

/// A hand or the menu's pick works the door.
/obj/structure/closet/proc/door_toggled(datum/act/op/A) as num
	add_fingerprint(A.actor)
	toggle(A.actor)
	return OP_OK

/// A shut closet that has something to seal it with can be sealed.
/obj/structure/closet/proc/can_seal(datum/act/A) as num
	return sealable && !opened

/// The welder is lit.
/obj/structure/closet/proc/welder_lit(datum/act/op/A) /*returns: path*/
	var/obj/item/weldingtool/welder = A.held?.get_welder()
	return (!welder || welder.isOn()) ? null : /datum/msg/weld/needs_lit


/// Dismantling spills the contents even though opening no longer does.
/obj/structure/closet/proc/cut_apart(datum/act/op/A) as num
	playsound(src, sounds_of(A.held).use, 50)
	dump_contents()
	replace_with(src, /obj/item/stack/material/steel)
	return OP_OK

/// Transfer only what fits and leave the excess in the basket.
/obj/structure/closet/proc/basket_emptied(datum/act/op/A) as num
	var/obj/item/storage/laundry_basket/LB = A.held
	if(!length(LB.slot_contents()))
		return isnull(can_set_down(A)) ? set_down(A) : OP_OK
	var/turf/T = get_turf(src)
	for(var/obj/item/I in LB.slot_contents())
		if(keeps_grid_items())
			grid_put_in(I, A.actor)
		else
			LB.remove_from_storage(I, T)
	return OP_OK

/// The held item is in the actor's own hands (not a module mounted on a cyborg), and the actor is no cyborg: only those let go of things at a closet.
/obj/structure/closet/proc/can_set_down(datum/act/op/A) /*returns: path*/
	return (A.actor.lets_go_of_held() && A.held.loc == A.actor) ? null : /datum/msg/closet/cant_put_down


/obj/structure/closet/proc/keeps_grid_items() as num
	return store_items

/obj/structure/closet/grid_put_in(atom/movable/thing, mob/user)
	if(!opened || !keeps_grid_items() || !isitem(thing) || !user)
		return FALSE
	if(thing.loc == user && (!user.lets_go_of_held() || user.get_active_hand() != thing))
		return FALSE
	if(!isturf(loc) || !cell_grid_reachable(src, user) || (thing in loose_items) || ledger_refusal(thing, src, CONTAINER_SLOT_INTERIOR, user))
		return FALSE
	var/atom/previous = STATE_REF(thing, movable_misc, grid_holder)
	if(thing.loc == loc && previous && previous != src)
		return FALSE
	var/cell = cell_grid_of(src)?.room_for(src, thing)
	if(!cell)
		return FALSE
	// Turfs have no inventory. Release held items through their source slot.
	if(thing.loc != loc)
		if(isturf(thing.loc))
			if(!stuffable(user, thing))
				return FALSE
			thing.forceMove(loc)
		else if(thing.loc == user)
			// Release the screen object, hand appearance and equipped effects too.
			var/obj/item/held = thing
			if(!user.unEquip(held, FALSE, loc) || QDELETED(held) || held.loc != loc)
				return FALSE
		else if(!thing.loc?.slot_remove(thing, loc, user))
			return FALSE
	track_floor_item(thing, cell)
	return thing in loose_items

/// Put the held item straight into an open locker. A refused item stays in hand.
/obj/structure/closet/proc/set_down(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(keeps_grid_items())
		return grid_put_in(W, user) ? OP_OK : OP_REFUSED
	user.drop_item()
	if(W)
		W.do_drop_animation(user)
		W.forceMove(loc)
	return OP_OK

/// Whether `user` can stuff `O` into the open closet by dragging it here: the user acts, both are within reach, `O` is no HUD element and not fastened down,
/// and a closet is never stuffed into a closet.
/obj/structure/closet/proc/stuffable(mob/user, atom/movable/O) as num
	if(!istype(user) || !istype(O) || istype(O, /atom/movable/screen) || istype(O, /obj/structure/closet))
		return FALSE
	if(O.loc == user || O.anchored || user.contents.Find(src) || !isturf(user.loc))
		return FALSE
	if(user.restrained() || user.stat || user.has_status(STAT_WEAKENED) || user.has_status(STAT_STUNNED) || user.has_status(STAT_PARALYZED))
		return FALSE
	return Adjacent(user) && Adjacent(O) && user.Adjacent(O)

/// Puts `O` on the tile of the open closet (a mob walks in; a thing is pulled onto it).
/obj/structure/closet/proc/stuff_in(mob/user, atom/movable/O) as null
	step_towards(O, loc)
	if(user != O)
		user.show_viewers(span_danger("[user] stuffs [O] into [src]!"))
	add_fingerprint(user)

/// A thing dragged onto the open closet.
/obj/structure/closet/proc/stuff_dragged(datum/act/op/A) as num
	if(stuffable(A.actor, A.dragged))
		if(isitem(A.dragged) && keeps_grid_items())
			return grid_put_in(A.dragged, A.actor) ? OP_OK : OP_REFUSED
		stuff_in(A.actor, A.dragged)
	return OP_OK

/// Whether a grab can stuff the one it holds in: closets take anyone (a locker too small, a crate, say otherwise).
/obj/structure/closet/proc/grab_fits(datum/act/op/A) /*returns: path*/
	return null

/// What the lock of a secure locker or crate just did, in the library's words.
/obj/structure/closet/proc/lock_toggled_message(datum/act/A) /*returns: path*/
	return lock_locked(A.holder) ? /datum/msg/lock/locked : /datum/msg/lock/unlocked

/// A held grab stuffs the one it holds in, as if they were dragged onto the closet.
/obj/structure/closet/proc/stuff_grabbed(datum/act/op/A) as num
	var/obj/item/grab/G = A.held
	var/atom/movable/victim = G?.grab_target()
	if(victim && stuffable(A.actor, victim))
		stuff_in(A.actor, victim)
	return OP_OK

/obj/structure/closet/relaymove(mob/user as mob)
	if(user.stat || !isturf(loc))
		return

	if(!open(user))
		to_chat(user, span_notice("It won't budge!"))

// tk grab then use on self
/obj/structure/closet/attack_self_tk(mob/user as mob)
	add_fingerprint(user)
	if(!toggle(user))
		to_chat(user, span_notice("It won't budge!"))

/// The decl that defines what decals the closet shows (looked up from its mapped path), or null for a closet with its own icon.
/obj/structure/closet/proc/closet_looks() as /datum/decl/closet_appearance
	if(ispath(closet_appearance_type))
		return GLOB.closet_appearances[closet_appearance_type]
	return null

/obj/structure/closet/draw(datum/look/look)
	..()
	closet_look(look)

/// The closet's own sprite: its decal icon, then the door open, or shut (and sealed: welded, or screwed down for a coffin) with the lock it shows. A type that
/// shows something else overrides it and does not call the parent.
/obj/structure/closet/proc/closet_look(datum/look/look) as null
	var/datum/decl/closet_appearance/decor = closet_looks()
	if(decor)
		look.set_icon(decor.icon)
	if(opened || is_animating_door)
		look.state("open")
		return
	look.state("closed_[closet_lock_look()][is_welded(src) ? "_welded" : ""]")

/// The lock as the shut sprite shows it.
/obj/structure/closet/proc/closet_lock_look() as text
	return "unlocked"

/obj/structure/closet/smashed_by(datum/act/hit/generic/A)
	var/mob/user = A.attacker
	var/damage = A.damage
	var/attack_message = A.attack_verb || "destroys"
	if(damage < STRUCTURE_MIN_DAMAGE_THRESHOLD)
		return OP_OK
	user.do_attack_animation(src)
	act_message(user, src, others = span_danger("%U% [attack_message] %T%!"))
	dump_contents()
	expire(0.1 SECONDS)
	return OP_OK

/obj/structure/closet/proc/req_breakout() as num
	if(opened)
		return 0 //Door's open... wait, why are you in it's contents then?
	if(!weld_shut_welded(src, null))
		return 0 //closed but not sealed...
	return 1

/// The Resist verb of somebody shut in: the break-out op, once. A second push while one is under way is left alone.
/obj/structure/closet/container_resist(mob/living/escapee)
	if(op_pending_of(escapee) || !req_breakout())
		return

	escapee.setClickCooldown(10 SECONDS)
	perform_op(escapee, src, "break_out", origin = ORIGIN_SYSTEM)

/// How long the shove takes: breakout_time minutes.
/obj/structure/closet/proc/breakout_wait(datum/act/A) as num
	return breakout_time MINUTES

/// The actor is shut inside, and the closet holds them (still shut, and sealed or locked).
/obj/structure/closet/proc/can_break_out(datum/act/op/A) /*returns: path*/
	return (A.actor?.loc == src && !!req_breakout()) ? null : /datum/msg/closet/cant_break_out


/// The shove goes through: the closet is broken open.
/obj/structure/closet/proc/broke_out(datum/act/op/A) as num
	var/mob/living/escapee = A.actor
	to_chat(escapee, span_warning("You successfully break out!"))
	visible_message(span_danger("\The [escapee] successfully broke out of \the [src]!"), chat_type = MESSAGE_TYPE_WARNING)
	add_fingerprint(escapee)
	playsound(src, breakout_sound, 100, 1)
	break_open()
	animate_shake()
	return OP_OK

/obj/structure/closet/proc/break_open() as null
	set_welded(src, FALSE)
	//Do this to prevent contents from being opened into nullspace (read: bluespace)
	if(istype(loc, /obj/structure/bigDelivery))
		var/obj/structure/bigDelivery/BD = loc
		BD.unwrap()
	open()

/obj/structure/closet/onDropInto(atom/movable/AM)
	return

/obj/structure/closet/AllowDrop()
	return TRUE

/obj/structure/closet/return_air_for_internal_lifeform(mob/living/L)
	if(loc)
		if(istype(loc, /obj/structure/closet))
			return (loc.return_air_for_internal_lifeform(L))
	return return_air()

// Reaching 0 integrity spills the closet's contents before it's destroyed.
/obj/structure/closet/atom_destruction(damage_flag as num|text)
	dump_contents()
	return ..()

/obj/structure/closet/proc/animate_door(closing = FALSE as num) as null
	var/datum/decl/closet_appearance/decor = closet_looks()
	if(!decor?.door_anim_time)
		return
	if(!door_obj)
		rel_set(src, nameof(door_obj), new /obj/effect/overlay/closet_door)
	vis_include(src, door_obj)
	door_obj.icon = decor.icon
	set_is_animating_door(TRUE)
	// The client interpolates poses on independently addressed doors. Composed
	// doors share the same timeline with the holder's appearance renderer.
	var/steps = max(2, ceil(decor.door_anim_time / world.tick_lag))
	var/duration = decor.door_anim_time / steps
	door_obj.transform = get_door_transform(closing ? decor.door_anim_angle : 0)
	door_obj.icon_state = closing ? "door_back" : "door_front"
	door_obj.layer = closing ? FLOAT_LAYER : ABOVE_MOB_LAYER
	for(var/index in 1 to steps)
		var/angle = decor.door_anim_angle * (closing ? steps - index : index) / steps
		var/matrix/pose = get_door_transform(angle)
		var/state = angle >= 90 ? "door_back" : "door_front"
		var/pose_layer = angle >= 90 ? FLOAT_LAYER : ABOVE_MOB_LAYER
		if(index == 1)
			animate(door_obj, transform = pose, icon_state = state, layer = pose_layer, time = duration, flags = ANIMATION_END_NOW)
		else
			animate(transform = pose, icon_state = state, layer = pose_layer, time = duration)
	after(src, decor.door_anim_time, PROC_REF(end_door_animation), key = "door_animation", with = list(closing))

/obj/structure/closet/proc/end_door_animation(closing as num) as null
	set_is_animating_door(FALSE)
	if(closing && door_obj)
		vis_remove(src, door_obj)

/obj/structure/closet/proc/get_door_transform(angle as num) as /matrix
	var/matrix/M = matrix()
	var/datum/decl/closet_appearance/decor = closet_looks()
	if(!decor)
		return M
	M.Translate(-decor.door_hinge, 0)
	M.Multiply(matrix(cos(angle), 0, 0, -sin(angle) * decor.door_anim_squish, 1, 0))
	M.Translate(decor.door_hinge, 0)
	return M

/obj/structure/closet/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

//the menu entry to eat people in the same closet as yourself

/// The actor is a living thing shut in this closet.
/obj/structure/closet/proc/actor_shut_in(datum/act/op/A) as num
	return isliving(A.actor) && A.actor.loc == src

/// Each devourable one shut in with `user`, other than `user`, by the name the choice shows (two with one name are told apart with a number). Names to mobs.
/obj/structure/closet/proc/prey_by_name(mob/living/user) as /list /*returns: list(text = /mob/living)*/
	var/list/by_name /*: list(text = /mob/living) */ = list()
	for(var/mob/living/L in contents_of(src, /mob/living))
		if(L == user || !pref_allowed(L, user, PREF_DEVOUR, PREF_ROLE_PREY)) //no eating yourself. 1984.
			continue
		var/label = "[L]"
		var/n = 2
		while(label in by_name)
			label = "[L] ([n++])"
		by_name[label] = L
	return by_name

/obj/structure/closet/proc/has_prey(datum/act/op/A) /*returns: path*/
	return (length(prey_by_name(A.actor)) > 0) ? null : MSG(closet/no_targets)

/// The choice a hidden devour offers: the ones shut in with the asker that can be eaten.
/datum/prompt/choice/prey
	question = "Please select a target."
	title = "Victim"

/datum/prompt/choice/prey/prepare(datum/act/A)
	var/datum/act/op/O = A
	var/obj/structure/closet/C = O?.holder
	choices = list()
	if(istype(C))
		for(var/label in C.prey_by_name(O.actor))
			LAZYADD(choices, label)

/// The chosen one is eaten, if both are still in.
/obj/structure/closet/proc/devoured(datum/act/op/A) as num
	var/mob/living/user = A.actor
	var/datum/request/R = A.answer
	var/mob/living/target = R ? prey_by_name(user)[R.value] : null
	if(!isliving(target)) //Safety.
		return OP_REFUSED
	if(get_dist(src, target) >= 1 || get_dist(src, user) >= 1) //in case they leave the locker
		return OP_REFUSED
	playsound(src, vore_sound, 25)
	user.begin_instant_nom(user, target, user, vore_selected_of(user))
	return OP_OK

CAPABILITIES(/obj/structure/closet/bluespace)
	after_init(0, then(PROC_REF(init_join_network)))

/obj/structure/closet/bluespace/proc/init_join_network(datum/act/timer/A) as null
	join_bluespace_network()


/// The icon is derived from closet_appearance_type by the look (C5 parity).
/obj/structure/closet/state_exclude()
	return ..() + list("icon")


/obj/structure/closet/proc/set_storage_cost(value as num) as num
	if(storage_cost == value)
		return FALSE
	storage_cost = value
	tracked_changed(src, nameof(storage_cost))
	return TRUE
SETTER(/obj/structure/closet, storage_cost)

/datum/relation_definition/slot/closet_interior/admission_read_keys(obj/structure/closet/holder, atom/movable/thing, mob/actor)
	. = ..()
	. += list(list(holder, nameof(holder.grid_w)), list(holder, nameof(holder.grid_h)), list(holder, CELL_GRID_KEY), list(thing, nameof(thing.anchored)))
	// Room depends on every resident's footprint too.
	FOR_REAL_CONTENTS(var/atom/movable/resident, holder)
		if(isitem(resident))
			var/obj/item/RI = resident
			. += list(list(RI, nameof(RI.w_class)), list(RI, ITEM_RULES_KEY))
		else if(isliving(resident))
			var/mob/living/RL = resident
			. += list(list(RL, nameof(RL.mob_size)))
		else if(istype(resident, /obj/structure/closet))
			var/obj/structure/closet/RC = resident
			. += list(list(RC, nameof(RC.storage_cost)))
	for(var/obj/item/loose in holder.loose_items)
		. += list(list(loose, nameof(loose.w_class)), list(loose, ITEM_RULES_KEY))
	if(istype(thing, /obj/item))
		var/obj/item/I = thing
		. += list(list(I, nameof(I.w_class)))
	else if(istype(thing, /mob/living))
		var/mob/living/L = thing
		. += list(list(L, nameof(L.mob_size)), list(L, nameof(L.pinned)), list(L, LK_BUCKLED_TO))
	else if(istype(thing, /obj/structure/closet))
		var/obj/structure/closet/C = thing
		. += list(list(C, nameof(C.storage_cost)))


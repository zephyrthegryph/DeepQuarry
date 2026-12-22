// storage(...) (doc/rewrite/final_api.html, section 11 "Containers and slots"; section 16): a holder that keeps items in its storage slot and the
// ops that put things in, open it and empty it.
//
//   CAPABILITIES(/obj/item/storage)
//       storage(max_size = ITEMSIZE_SMALL)
//       cell_grid(w = nameof(/obj/item/storage::grid_w), h = nameof(/obj/item/storage::grid_h), slot = CONTAINER_SLOT_STORAGE, opens = FALSE)
//   CAPABILITIES(/obj/item/storage/belt/utility, configure(storage(accepts = list(/obj/item/tool/crowbar, ...), max_size = ITEMSIZE_NORMAL)))
//
// What a storage takes is a fact of its type, so `accepts`, `refuses` and `max_size` are written in its declaration; the switches are the name of a
// var of the holder that says them: a type keeps those on its own var lines, defaults and all, and a subtype or a map changes them there. A single
// instance narrows what it takes with storage_restrict() (an exact-fit kit). How much it holds is its cell grid (cell_grid(), code/library/containers/
// cell_grid.dm): every item takes a rectangle of cells, and an item that has no free rectangle does not go in.
//
//   accepts    types it takes (null: anything that fits by size; an empty list takes nothing)
//   refuses    types it never takes
//   max_size   the largest w_class it takes (null: any)
//   empties    the use in hand and the menu entry "Empty Contents" dump everything on the floor
//   gather_toggle  the menu entry "Switch Gathering Method" (quick gather: the whole tile, or one item)
//   special    the use in hand is the type's own (it never empties)
//   pocketable it can be used while it sits in a pocket (an empty hand on a pocketed one otherwise takes it to the hand)
//   quiet      types of held item whose refusal is not said (a tool that does something else to the storage: a hand labeler)
//
// The contents live in the storage slot of the containment ledger (CONTAINER_SLOT_STORAGE): the slot's refusal is this capability's rules (room
// in the cell grid among them), so move_into(), slot_transfer() and every code path that puts an item in apply them. Ops (all keyed "storage.<name>"):
//
//   put_in          a held item clicked on the storage, when it fits
//   refuse          the same click when it does not fit: the reason is said, and the click goes on (passes()) to the held item's own use of its target
//   gather          a held pickup bag clicked on a storage: gathers its tile (or takes it in), and then the click goes on to put_in: the bag may go into it
//   open            an empty hand on a storage that is carried: opens it (a pocketed one comes to the hand). A player reaches it by a double
//                   click or the menu entry "Open": /obj/item/storage's own "hold" op answers the single click (code/content/items/weapons/storage/storage.dm)
//   toggle_open     an alt-click: opens or closes it
//   empty_out       the held storage used in hand (quick-empty types): dumps everything on the floor
//   empty           the grid window's Empty button (cell_grid.dm) and the Inspect tab's "Empty contents"
//   gather_mode     the grid window's Gather button and the Inspect tab's "Switch gathering method"
//   climb_in        a small mob dragged onto the storage by itself (a micro, a mouse) climbs in as a held creature
//
// Picking the storage up closes the windows of whoever was looking inside (/obj/item/storage/pickup()); taking an item out is the item's own
// pickup (remove_from_storage()).

MSG_DEF_SELF(storage/not_empty, "There is something in it.")

CAPABILITY_TYPE(storage, CAP_STORAGE, /datum/capability/lib/storage, key = NONE, accepts /*: list(path)|null */ = null, refuses /*: list(path)|null */ = null, max_size /*: num|null */ = null, empties /*: text|null */ = null, gather_toggle /*: text|null */ = null, special /*: text|null */ = null, pocketable /*: text|null */ = null, quiet /*: list(path)|null */ = null)

/datum/capability/lib/storage

/datum/capability/lib/storage/entries()
	return list(
		op("gather", item(/obj/item/storage), when_proc(CAP_PROC(gathers_here)), label("Gather"), \
			then(CAP_PROC(gather_here)), passes()),
		op("put_in", item(/obj/item), when_proc(CAP_PROC(takes_it)), label("Put in"), \
			needs(req(CAP_PROC(fits))), \
			then(CAP_PROC(put_in_item))),
		op("refuse", item(/obj/item), priority(OP_PRIORITY_DEFAULT), when_proc(CAP_PROC(refuses_it)), label("Put in"), \
			then(CAP_PROC(say_refusal)), passes()),
		op("open", hand(), when_proc(CAP_PROC(opens_by_hand)), label("Open"), then(CAP_PROC(open_or_unpocket))),
		op("toggle_open", hand(), answers(INTENT_TOGGLE), label("Open"), then(CAP_PROC(toggle_window))),
		op("empty_out", in_hand(), priority(OP_PRIORITY_PART), when_proc(CAP_PROC(empties_in_hand)), label("Empty out"), then(CAP_PROC(empty_it))),
		op("empty", menu(by_key = TRUE), when_proc(CAP_PROC(empties_by_menu)), label("Empty contents"), then(CAP_PROC(empty_it))),
		op("gather_mode", menu(by_key = TRUE), when_proc(CAP_PROC(switches_gathering)), label("Switch gathering method"), needs(carried()), then(CAP_PROC(switch_gathering))), 		op("climb_in", item(/mob/living), gesture(GESTURE_DRAG), by(0), when_proc(CAP_PROC(small_self_drag)), label("Climb in"), needs(req(CAP_PROC(creature_fits))), then(CAP_PROC(climb_in))))

// ---- a micro climbing in ----

MSG_DEF_SELF(storage/too_big_to_climb, "You don't fit in there.")

/// The dragged mob is the actor itself, small enough for a bag (a player at a quarter of normal size or less, a mouse at normal size or less), free to move,
/// and not wearing the storage. What it takes beyond that (room, what the storage accepts) is asked when it climbs.
/datum/capability/lib/storage/proc/small_self_drag(datum/act/op/A) as num
	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living))
		return FALSE
	var/mob/living/user = acting_mob
	if(A.dragged != user)
		return FALSE
	if(user.buckled_to() || get_holder_of_type(A.holder, /mob/living/carbon/human) == user)
		return FALSE
	if(ishuman(user))
		return user.get_effective_size(TRUE) <= 0.25
	if(ismouse(user))
		return user.get_effective_size(TRUE) <= 1
	return FALSE

/// A stand-in for a creature in a bag, made to ask whether the bag would take one of that size (a holder cannot be made without its mob).
/obj/item/size_probe
	name = "creature"
	w_class = ITEMSIZE_SMALL

/obj/item/size_probe/tiny
	w_class = ITEMSIZE_TINY

/// Why the storage would not take a held creature of the climber's kind (a stand-in of its size is asked), or null.
/datum/capability/lib/storage/proc/creature_refusal(atom/holder, mob/living/user) as text
	var/probe_type = ismouse(user) ? /obj/item/size_probe/tiny : /obj/item/size_probe
	// This runs inside a requirement, which may write nothing; the stand-in's own init and delete write only to itself, which nothing has seen.
	var/pure_depth = GLOB.op_pure_depth
	GLOB.op_pure_depth = 0
	var/obj/item/size_probe/probe = new probe_type
	GLOB.op_pure_depth = pure_depth
	var/refused = entry_refusal(holder, probe, user)
	GLOB.op_pure_depth = 0
	qdel(probe) // ALLOW(lifecycle): a probe made to measure the fit is dropped at once, it never held anything
	GLOB.op_pure_depth = pure_depth
	return refused

/// needs: the storage would take a held creature of the climber's kind.
/datum/capability/lib/storage/proc/creature_fits(datum/act/op/A) /*returns: path*/
	return creature_refusal(A.holder, A.actor) ? MSG(storage/too_big_to_climb) : null

/// The mob is scooped into a holder the size of its kind, which goes into the storage, if the storage would take one.
/datum/capability/lib/storage/proc/climb_in(datum/act/op/A) as num
	var/mob/living/user = A.actor
	var/obj/item/storage/bag = A.holder
	if(creature_refusal(bag, user))
		log_world("STORAGE: [bag] refused [user] as a creature after the fit check")
		return OP_FAILED
	var/obj/item/holder/H = new user.holder_type(get_turf(user), user)
	if(!bag.insert_item(H, null, TRUE))
		log_world("STORAGE: [bag] would not take the holder of [user] after the fit check")
		return OP_FAILED
	to_chat(user, span_notice("You climb into \the [bag]."))
	return OP_OK

// ---- conditions about the contents ----

/// How many things the holder's storage holds.
/proc/storage_total(atom/holder) as num
	return length(holder.slot_contents(CONTAINER_SLOT_STORAGE))

/// req_storage_empty(): the participant's storage holds nothing (default: the holder's own).
/proc/req_storage_empty(because /*: text|path */ = null, of = ON_HOLDER as num, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/storage_empty, list("because" = because, "of" = of)), fails)

/datum/entry/part/req/storage_empty
	part_name = "req_storage_empty"
	default_reason = /datum/msg/storage/not_empty

/datum/entry/part/req/storage_empty/holds(datum/act/op/A)
	var/atom/holder = op_subject(A, src.args["of"])
	return istype(holder) && storage_total(holder) == 0

/datum/entry/part/req/storage_empty/read_keys(datum/act/op/A)
	var/atom/holder = op_subject(A, src.args["of"])
	return holder ? list(list(holder, STORAGE_CONTENTS_KEY)) : list()

// ---- settings ----

/// A setting: the value written in the declaration, or what the holder's var of that name says now; `fallback` when neither is a value.
/datum/capability/lib/storage/proc/setting(atom/holder, value, fallback as num) as num
	if(istext(value))
		value = holder.get_var_by_name(value)
	return isnull(value) ? fallback : value

/// What one instance has been narrowed to (storage_restrict()): the activation's own data, never made by a read.
/datum/cap_data/storage
	var/list/accepts //: list(path)
	var/has_accepts = FALSE as num
	var/max_size as num|null
	var/has_max_size = FALSE as num

/datum/capability/lib/storage/cap_data_type()
	return /datum/cap_data/storage

/// The data of this holder's storage activation when it has any (a read never makes it: it may run inside a condition).
/datum/capability/lib/storage/proc/narrowed(atom/holder) as /datum/cap_data
	var/datum/activation/act_state = cap_activation(holder, CAP_STORAGE, null)
	return act_state?.data

/// Narrows one storage to `types` (null keeps what its type accepts) and `max_size` (null keeps its type's).
/proc/storage_restrict(atom/holder, list/types /*: list(path) */, max_size as num) as null
	var/datum/activation/act_state = cap_activation_make(holder, CAP_STORAGE, null)
	var/datum/cap_data/storage/D = activation_data(act_state)
	if(!D)
		return
	if(!isnull(types))
		D.set_accepts(types.Copy())
		D.set_has_accepts(TRUE)
	if(!isnull(max_size))
		D.set_max_size(max_size)
		D.set_has_max_size(TRUE)

// ---- the rules: the storage slot's accepts (admission.md D4c: containers are slots, their checks are requirements) ----

MSG_DEF_SELF(storage/not_an_item, "that can't go in a container")

/// The storage requirements, in their stated order (D2h): an item, one the mover can let go of, the kind (narrowed per instance), the size, no
/// container as big as the bag, nothing stuck to a hand, and a free rectangle of cells for it. Each reads the holder's storage() or cell_grid() capability.
/proc/storage_requirements() as /list /*returns: list(/datum/entry/part/req/storage)*/
	return list(part_make(/datum/entry/part/req/storage/item), part_make(/datum/entry/part/req/storage/released),
		part_make(/datum/entry/part/req/storage/kind), part_make(/datum/entry/part/req/storage/size), part_make(/datum/entry/part/req/storage/not_as_big),
		part_make(/datum/entry/part/req/storage/not_stuck), part_make(/datum/entry/part/req/storage/cells))

/datum/entry/part/req/storage
	part_name = "req_storage"

/datum/entry/part/req/storage/holds(datum/act/op/A)
	return isnull(refusal(A))

/datum/entry/part/req/storage/proc/cap(datum/act/op/A) as /datum/capability
	return cap_of(A.holder, CAP_STORAGE)

/datum/entry/part/req/storage/item/refusal(datum/act/op/A)
	return isitem(A.target) ? null : /datum/msg/storage/not_an_item

/datum/entry/part/req/storage/released
	reads_actor = TRUE
/datum/entry/part/req/storage/released/refusal(datum/act/op/A)
	var/obj/item/W = A.target
	var/mob/actor = A.mover
	if(istype(W) && actor && actor.isEquipped(W) && !W.mob_can_unequip(actor, actor.inventory_slot_id(W)))
		return msg_reason("you can't let go of \the [W]")
	return null

/// Room in the cell grid: a free rectangle for the item (the cell it asks for, when it asks for one: cell_grid_place()).
/datum/entry/part/req/storage/cells/refusal(datum/act/op/A)
	var/datum/capability/lib/cell_grid/G = cell_grid_of(A.holder)
	var/atom/movable/thing = A.target
	if(!G || !istype(thing))
		return null
	return G.room_refusal(A.holder, thing)

/datum/entry/part/req/storage/kind/refusal(datum/act/op/A)
	var/datum/capability/lib/storage/C = cap(A)
	var/obj/item/W = A.target
	if(!C || !istype(W))
		return null
	var/datum/cap_data/storage/narrow = C.narrowed(A.holder)
	var/list/only /*: list(path) */ = narrow?.has_accepts ? narrow.accepts : C.accepts
	if(!isnull(only) && !is_type_in_list(W, only))
		return /datum/msg/slot/doesnt_take
	if(length(C.refuses) && is_type_in_list(W, C.refuses))
		return /datum/msg/slot/doesnt_take
	return null

/datum/entry/part/req/storage/size/refusal(datum/act/op/A)
	var/datum/capability/lib/storage/C = cap(A)
	var/obj/item/W = A.target
	if(!C || !istype(W))
		return null
	var/datum/cap_data/storage/narrow = C.narrowed(A.holder)
	var/biggest = narrow?.has_max_size ? narrow.max_size : C.max_size
	if(!isnull(biggest) && W.w_class > biggest)
		return msg_reason("\the [W] is too big for \the [A.holder]")
	return null

/datum/entry/part/req/storage/not_as_big/refusal(datum/act/op/A)
	var/obj/item/W = A.target
	var/obj/item/bag = A.holder
	if(istype(W) && istype(bag) && W.w_class >= bag.w_class && istype(W, /obj/item/storage))
		return msg_reason("it's a container as big as \the [bag]")
	return null

/datum/entry/part/req/storage/not_stuck/refusal(datum/act/op/A)
	var/obj/item/W = A.target
	if(istype(W) && has_trait(W, TRAIT_NODROP))
		return msg_reason("\the [W] is stuck to your hand")
	return null

/// The whole answer the ledger would give: this capability's rules, then room, then the hooks on the slot. A reason, or null.
/datum/capability/lib/storage/proc/entry_refusal(atom/holder, atom/movable/thing, mob/actor) as text
	return ledger_refusal(thing, holder, CONTAINER_SLOT_STORAGE, actor)

// ---- the slot ----

/// The slot of a storage item: internal, with no capacity of its own (room is the cell grid's, a requirement). Destroyed, it spills its contents (a
/// forced delete deletes them: admission.md D10). Its refusal is the holder's storage() capability's.
/datum/relation_definition/slot/storage
	holder = /obj/item/storage
	slot_id = CONTAINER_SLOT_STORAGE
	name = "storage"
	exposure = SLOT_EXPOSURE_INTERNAL
	capacity_model = SLOT_CAPACITY_NONE
	drop_policy = SLOT_DROP_SPILL

/datum/relation_definition/slot/storage/accepts_requirements()
	return storage_requirements()

/datum/relation_definition/slot/storage/refusal(atom/holder, atom/movable/thing, mob/actor)
	if(!cap_of(holder, CAP_STORAGE))
		return "\the [holder] can't hold anything"
	return ..()

// ---- put in ----

/// A held item is a candidate for the storage: it is not the storage itself, and it is not a silicon's hand (a robot's grippers have their own).
/datum/capability/lib/storage/proc/offered(datum/act/op/A) as num
	var/obj/item/W = A.held
	return istype(W) && W != A.holder && A.actor.lets_go_of_held()

/// The held item would go in.
/datum/capability/lib/storage/proc/takes_it(datum/act/op/A) as num
	return offered(A) && isnull(entry_refusal(A.holder, A.held, A.actor))

/// The held item would not go in.
/datum/capability/lib/storage/proc/refuses_it(datum/act/op/A) as num
	return offered(A) && !isnull(entry_refusal(A.holder, A.held, A.actor))

/datum/capability/lib/storage/proc/fits(datum/act/op/A) as text
	var/why = entry_refusal(A.holder, A.held, A.actor)
	return isnull(why) ? null : refusal_text(A.holder, A.held, why)

/// "The pen won't go in the box: it doesn't take that."
/datum/capability/lib/storage/proc/refusal_text(atom/holder, obj/item/W, reason as text) as text
	return "\The [W] won't go in \the [holder]: [reason]."

/datum/capability/lib/storage/proc/put_in_item(datum/act/op/A) as num
	var/obj/item/storage/S = A.holder
	var/obj/item/W = A.held
	var/mob/user = A.actor
	if(W.storage_balks(S, user))
		return OP_REFUSED
	W.add_fingerprint(user)
	if(!S.insert_item(W, user))
		return OP_REFUSED
	return OP_OK

/// Says why the item did not go in. A hand labeler is not told: what it does next is the point of the click.
/datum/capability/lib/storage/proc/say_refusal(datum/act/op/A) as num
	var/obj/item/W = A.held
	var/list/silent = setting(A.holder, quiet, null)
	if(!is_type_in_list(W, silent))
		to_chat(A.actor, span_notice(refusal_text(A.holder, W, entry_refusal(A.holder, W, A.actor))))
	return OP_OK

// ---- gathering ----

/// A held storage that picks things up, clicked on a storage: it gathers (a bag in hand clicks the tile's contents into itself).
/datum/capability/lib/storage/proc/gathers_here(datum/act/op/A) as num
	var/obj/item/storage/bag = A.held
	return istype(bag) && bag != A.holder && A.actor.lets_go_of_held() && bag.use_to_pickup

/datum/capability/lib/storage/proc/gather_here(datum/act/op/A) as num
	var/obj/item/storage/bag = A.held
	bag.try_collect(A.holder, A.actor)
	return OP_OK

// ---- opening ----

/// An empty hand on a storage that is on the person: it opens it, or takes it from a pocket.
/datum/capability/lib/storage/proc/opens_by_hand(datum/act/op/A) as num
	var/atom/holder = A.holder
	return isnull(A.held) && holder.loc == A.actor

/datum/capability/lib/storage/proc/open_or_unpocket(datum/act/op/A) as num
	var/obj/item/storage/S = A.holder
	var/mob/user = A.actor
	if(ishuman(user) && !setting(S, pocketable, FALSE))
		var/mob/living/carbon/human/H = user
		if((H.get_equipped_item(SLOT_ID_POCKET_L) == S || H.get_equipped_item(SLOT_ID_POCKET_R) == S) && !H.get_active_hand())
			H.put_in_hands(S)
			return OP_OK
	S.open(user)
	S.add_fingerprint(user)
	return OP_OK

/// An alt-click closes the storage for someone looking into it, else opens it for a person in reach.
/datum/capability/lib/storage/proc/toggle_window(datum/act/op/A) as num
	var/obj/item/storage/S = A.holder
	return S.toggle_window(A.actor) ? OP_OK : OP_REFUSED

// ---- emptying and gathering by the verbs ----

/// The held storage is used in hand and it is one that dumps its contents.
/datum/capability/lib/storage/proc/empties_in_hand(datum/act/op/A) as num
	return setting(A.holder, empties, FALSE) && !setting(A.holder, special, FALSE)

/// The menu entry Empty Contents: the type dumps its contents.
/datum/capability/lib/storage/proc/empties_by_menu(datum/act/op/A) as num
	return !!setting(A.holder, empties, FALSE)

/datum/capability/lib/storage/proc/empty_it(datum/act/op/A) as num
	var/obj/item/storage/S = A.holder
	S.try_quick_empty(A.actor)
	return OP_OK

/// The menu entry Switch Gathering Method: the type picks things up by quick gather, and it is carried.
/datum/capability/lib/storage/proc/switches_gathering(datum/act/op/A) as num
	return !!setting(A.holder, gather_toggle, FALSE)

/datum/capability/lib/storage/proc/switch_gathering(datum/act/op/A) as num
	var/obj/item/storage/S = A.holder
	S.toggle_gathering(A.actor)
	return OP_OK


// RES_REAGENTS (doc/rewrite/final_api.html, section 9 "Resource transactions (X2)"; section 16.5): a reagent transfer is one reservation on the
// source's volume and one reservation of capacity on the sink, committed together. A full sink refuses before anything leaves the source, and an
// op that ends any other way releases both, so neither end is ever half moved.
//
// Which entity is the source and which the sink is the capability's answer: its `flow_of(datum/act/op/A)` returns list(source, sink, mode)
// (mode is a REAGENT_FLOW_* value). A capability that owns reagent ops without the reagent_container library (a tank, a vending machine) gives its
// own `flow_of`; with none, the held item is the source and the target the sink.

/// Mode of a flow: the source's reagents move into the sink's holder.
#define REAGENT_FLOW_TRANSFER 1
/// Mode of a flow: the reagents are splashed over the target (a mob, a turf, an object): no capacity is reserved, and they touch what they land on.
#define REAGENT_FLOW_SPLASH 2
/// Mode of a flow: the reagents are sprayed at the target: the source's holder says what becomes of them (atom/reagent_spray_at(): a puff, a splash).
/// No capacity is reserved.
#define REAGENT_FLOW_SPRAY 4
/// Mode of a flow: the reagents are swallowed by the target mob (what a drink or a feeding does): no capacity is reserved, and they go where a mouth
/// sends them (the ingested holder, with the taste).
#define REAGENT_FLOW_INGEST 3
/// Mode of a flow: the reagents go on the target mob's skin (a patch): no capacity is reserved.
#define REAGENT_FLOW_TOUCH 6

/// A reservation of reagents: the source side carries the sink's capacity reservation as its peer, so the one the engine tracks ends both.
/datum/reservation/reagents
	/// The sink of a transfer (or the thing splashed).
	var/atom/sink
	var/flow_mode = REAGENT_FLOW_TRANSFER as num
	/// The capacity reserved on the sink, ended with this reservation.
	var/datum/reservation/reagents/peer
	/// TRUE for the sink-side record: it holds capacity, not volume.
	var/capacity_hold = FALSE as num

/// The (source, sink, mode) an act's reagent op moves: the capability's flow_of(), else the held item into the target.
/proc/reagent_flow_of(datum/act/op/A) as /list /*returns: list(/datum|/obj/item|num)*/
	var/datum/capability/def = A.cap
	if(def)
		return def.flow_of(A)
	return list(A.held, A.target, REAGENT_FLOW_TRANSFER)

/datum/capability/proc/flow_of(datum/act/op/A) as /list /*returns: list(/datum|/obj/item|num)*/
	return list(A.held, A.target, REAGENT_FLOW_TRANSFER)

/// Units of `holder` already set aside: as a source (volume) or as a sink (capacity).
/proc/reagents_reserved(atom/holder, capacity as num) as num
	. = 0
	for(var/datum/reservation/reagents/R in holder.rx?.reservations)
		if(R.res_id == RES_REAGENTS && !R.ended && R.capacity_hold == capacity)
			. += R.amount

/// What a source can still give now: its volume less what other ops set aside.
/proc/reagents_giveable(atom/source) as num
	return source?.reagents ? max(0, source.reagents.total_volume - reagents_reserved(source, FALSE)) : 0

/// What a sink can still take now: its free space less what other ops set aside.
/proc/reagents_takeable(atom/sink) as num
	return sink?.reagents ? max(0, sink.reagents.get_free_space() - reagents_reserved(sink, TRUE)) : 0

/// RES_REAGENTS: the source's volume and the sink's capacity.
/datum/resource/reagents
	res_id = RES_REAGENTS
	name = "reagents"

/datum/resource/reagents/holder_of(datum/act/op/A)
	var/list/flow = reagent_flow_of(A)
	return flow[1]

/// How much the flow can carry now: the source's volume, and with a sink the sink's free space (the smaller). Reserved amounts are the engine's to subtract.
/datum/resource/reagents/available(datum/act/op/A)
	var/list/flow = reagent_flow_of(A)
	var/atom/source = flow[1]
	if(!source?.reagents)
		return 0
	var/amount = source.reagents.total_volume
	if(flow[3] == REAGENT_FLOW_TRANSFER)
		var/atom/sink = flow[2]
		if(!sink?.reagents)
			return 0
		amount = min(amount, reagents_takeable(sink) + reserved_total(source, RES_REAGENTS))
	return amount

/datum/resource/reagents/refusal(datum/act/op/A, n as num)
	var/list/flow = reagent_flow_of(A)
	var/atom/source = flow[1]
	if(!source?.reagents || !reagents_giveable(source))
		return /datum/msg/reagent_container/empty
	return /datum/msg/reagent_container/full

/// Sets `n` aside on the source and, for a transfer, `n` of capacity on the sink. All or nothing.
/datum/resource/reagents/reserve(datum/act/op/A, n as num)
	if(!isnum(n) || n <= 0)
		return null
	var/list/flow = reagent_flow_of(A)
	var/atom/source = flow[1]
	var/atom/sink = flow[2]
	var/mode = num_or_null(flow[3])
	if(!source || QDELETED(source) || reagents_giveable(source) < n)
		return null
	if(mode == REAGENT_FLOW_TRANSFER && (!sink || QDELETED(sink) || reagents_takeable(sink) < n))
		return null
	var/datum/reservation/reagents/R = new
	R.res_id = res_id
	R.holder = source // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
	R.amount = n
	R.op_key = A.key
	R.held = A.held // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
	R.actor = A.actor // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
	R.sink = sink // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
	R.flow_mode = mode
	var/datum/rx_state/source_rx_state = rx_of(source)
	rel_add(source_rx_state, nameof(source_rx_state.reservations), R)
	if(mode == REAGENT_FLOW_TRANSFER)
		var/datum/reservation/reagents/P = new
		P.res_id = res_id
		P.holder = sink // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
		P.amount = n
		P.op_key = A.key
		P.capacity_hold = TRUE
		var/datum/rx_state/sink_rx_state = rx_of(sink)
		rel_add(sink_rx_state, nameof(sink_rx_state.reservations), P)
		R.peer = P // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
	return R

/// Moves the reserved amount: the source gives it up and the sink takes it, or the target is splashed. The sink's capacity hold ends with it.
/datum/resource/reagents/commit(datum/reservation/R)
	var/datum/reservation/reagents/RR = R
	var/atom/source = RR.holder
	var/moved = 0
	if(QDELETED(source) || !source.reagents)
		reagent_flow_end(RR)
		return OP_FAILED
	switch(RR.flow_mode)
		if(REAGENT_FLOW_TRANSFER)
			var/atom/sink = RR.sink
			if(QDELETED(sink) || !sink.reagents)
				reagent_flow_end(RR)
				return OP_FAILED
			reagent_flow_end(RR) // the capacity hold goes first: the move below is what takes the space
			moved = source.reagents.trans_to_holder(sink.reagents, RR.amount)
		if(REAGENT_FLOW_INGEST)
			var/mob/eater = RR.sink
			if(QDELETED(eater))
				return OP_FAILED
			moved = source.reagents.trans_to_mob(eater, RR.amount, CHEM_INGEST) || 0
		if(REAGENT_FLOW_TOUCH)
			var/mob/wearer = RR.sink
			if(QDELETED(wearer))
				return OP_FAILED
			moved = source.reagents.trans_to_mob(wearer, RR.amount, CHEM_TOUCH) || 0
		if(REAGENT_FLOW_SPLASH)
			moved = reagent_splash_exactly(source, RR.sink, RR.amount)
		if(REAGENT_FLOW_SPRAY)
			var/atom/aim = RR.sink
			var/mob/sprayer = RR.actor
			var/before = source.reagents.total_volume
			moved = min(RR.amount, before)
			source.reagent_spray_at(aim, sprayer, moved)
			moved = before - source.reagents.total_volume
	return moved > 0 ? OP_OK : OP_FAILED

/// Splashes `amount` of `source`'s reagents over `target` and spends exactly that: splash() may leave part of what it was given in the source.
/proc/reagent_splash_exactly(atom/source, atom/target, amount as num) as num
	var/moved = min(amount, source.reagents.total_volume)
	var/volume_before = source.reagents.total_volume
	source.reagents.splash(target, moved)
	var/left_over = source.reagents.total_volume - (volume_before - moved)
	if(left_over > 0)
		source.reagents.remove_any(left_over)
	return moved

/// What a sprayer does with `amount` of its reagents at `target`. Base: splash them over it. A type that makes a puff of them overrides this.
/atom/proc/reagent_spray_at(atom/target, mob/user, amount as num) as null
	reagent_splash_exactly(src, target, amount)

/datum/resource/reagents/release(datum/reservation/R)
	reagent_flow_end(R)

/// Ends the sink-side capacity hold of a reagent reservation, if it has one.
/proc/reagent_flow_end(datum/reservation/reagents/R) as null
	var/datum/reservation/reagents/P = R.peer
	if(P)
		R.peer = null // ALLOW(ownership): a reservation lives until its op ends, then the engine drops it
		reservation_forget(P)

/// req_reagents(units, more =, because =, of =): the holder has at least `units` of reagents in it (`more` = TRUE: more than `units`). Read as a
/// boolean it is a condition: a paint can paints while it has more than 5 units.
/proc/req_reagents(units = 1 as num, more = FALSE as num, because /*: text|path */ = null, of = ON_HOLDER as num, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/reagents, list("units" = units, "more" = more, "because" = because, "of" = of, "id" = id)), fails)

/datum/entry/part/req/reagents
	part_name = "req_reagents"
	default_reason = /datum/msg/reagent_container/empty

/datum/entry/part/req/reagents/holds(datum/act/op/A)
	var/atom/subject = op_subject(A, src.args["of"])
	var/volume = subject?.reagents ? subject.reagents.total_volume : 0
	return src.args["more"] ? volume > src.args["units"] : volume >= src.args["units"]

/// req_reagent_room(of =, because =, id =): the holder of the subject (the target by default) has free space in it.
/proc/req_reagent_room(of = ON_TARGET as num, because /*: text|path */ = null, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/reagent_room, list("because" = because, "of" = of, "id" = id)), fails)

/datum/entry/part/req/reagent_room
	part_name = "req_reagent_room"
	default_reason = /datum/msg/reagent_container/full

/datum/entry/part/req/reagent_room/holds(datum/act/op/A)
	var/atom/subject = op_subject(A, src.args["of"])
	return !!subject?.reagents && subject.reagents.get_free_space() > 0

/// How much one transfer from `thing` moves by its own say: what its reagent_container() says it was set to, else the setting of an old-style
/// container or tank (atom/legacy_transfer_amount()); null when it has none.
/proc/reagent_transfer_amount(atom/thing) as num
	var/datum/capability/lib/reagent_container/C = cap_of(thing, CAP_REAGENT_CONTAINER)
	if(C)
		return C.chosen_amount(thing)
	return thing?.legacy_transfer_amount()

/// The amount one transfer from this moves, for a thing that has the setting as a var of its own (a tank, a container not yet converted).
/atom/proc/legacy_transfer_amount() as num
	return null

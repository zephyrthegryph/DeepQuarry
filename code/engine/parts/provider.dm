#define HANDS_KEY "working_hands"

// Providers, the actor gate and the reach gate (doc/rewrite/final_api.html, section 8 "Origin, reach, provider, authority and channel", "Who may
// act, and what they can reach"; section 19 "E2, parts").
//
// Five separate facts describe an input: origin, reach policy, provider, authority and channel. A PROVIDER is what performs an op: a hand, a
// held tool, a telekinesis mutation, a robot's interface. It is declared where it comes from (provides(AFF_X, reach =, line_of_sight =,
// authority =, accepts =) in a capability or an item's own declarations), and the gates read what the actor and the held item provide now:
//
//   Actor gate. The origin the input arrived on has to be in the actor's acts_via mask (ORIGIN_SYSTEM is not masked); an op with a physical
//   binding also gets an implicit req_capable().
//   Reach gate. For REACH_ADJACENT: collect the candidate providers, take the largest reach among them, ask whether the target is that near,
//   walk the containment chain from the target up to the first container the actor can touch (every bay on the way exposed), then each op
//   checks its own provider. REACH_RANGE(n) and REACH_VIEW skip the two distance steps; the exposure walk applies to every spatial policy.
//
// There is no hand provider on /mob/living: a species with hands grants hands() (provides(AFF_MANIPULATE | AFF_ATTACK | AFF_HOLD, reach = 1)),
// a mob with no species declares its own. The provider that performs an op is the held item's, then the hand, then any other by shortest reach.

/// A provider declaration: what its holder can do for an actor. Interned like every entry.
/proc/provides(aff as num, reach = null as num, line_of_sight = FALSE as num, authority = AUTH_PHYSICAL as num, accepts = null, key = null) as /datum/entry
	return entry_make(ENTRY_PROVIDES, key, list("aff" = aff, "reach" = reach, "los" = line_of_sight, "authority" = authority, "accepts" = accepts))

/// hands(): the hand provider a species grants: provides(AFF_MANIPULATE | AFF_ATTACK | AFF_HOLD, reach = 1) while the body has a working hand
/// (when_proc(PROC_REF(has_working_hand), ...), hands.dm). The condition is read when the provider set is read; what changes it (a limb attached or lost)
/// publishes HANDS_KEY and bumps the actor's provider set generation (hands_refresh()), so a cached menu is stale at once.
/proc/hands() as /datum/entry
	return when_proc(TYPE_PROC_REF(/datum, can_provide_hands), provides(AFF_MANIPULATE | AFF_ATTACK | AFF_HOLD, reach = 1), reads = list(HANDS_KEY))

/// One provider in play: the declaration and the entity that gives it.
/datum/prov
	var/datum/entry/entry
	var/datum/source

/// The engine for provides entries of a granted capability: the actor's provider set changed.
/datum/entry_engine/provides
	kind = ENTRY_PROVIDES

/datum/entry_engine/provides/apply(datum/activation/A, datum/entry/E, datum/centry/C)
	provider_set_changed(A.holder())
	return TRUE

/datum/entry_engine/provides/remove(datum/activation/A, datum/entry/E)
	provider_set_changed(A.holder())

/datum/rx_state
	/// The provider set generation: bumped when an activation with provides attaches or detaches (menus and reach walks key on it).
	var/provider_gen = 0 as num
	/// The act generation: bumped when a published key, relation or containment of this entity changes (caches key on it).
	var/act_gen = 0 as num
	/// The place generation: bumped when this entity, or something it holds down its contents, moves, or its provider set changes. A cached
	/// Menu keys on it instead of the act generation: what the rows read is tracked per key (menu_keys), only reach and contents here.
	var/place_gen = 0 as num
	/// key -> generation of the published keys a cached Menu read on this entity (op_menu_record_reads()): bumped by state_changed() for a
	/// watched key only, so an unrelated change of a crewmate leaves a menu cached on its other keys valid.
	var/list/menu_keys //: list(text = num)
	/// The waiting claiming op (claims()) that holds this entity, or null.
	var/datum/pending_op/claimed_by

/proc/provider_set_changed(datum/D) as null
	if(!D)
		return
	var/datum/rx_state/S = rx_of(D)
	S.provider_gen++
	S.act_gen++
	S.place_gen++

/// The provider set generation of an entity.
/proc/provider_gen_of(datum/D) as num
	return D?.rx ? D.rx.provider_gen : 0

/// The act generation of an entity.
/proc/act_gen_of(datum/D) as num
	return D?.rx ? D.rx.act_gen : 0

/// An entity's state state_changed (a published key, a relation, a stat, its contents or its place): the menus cached on its generation are unreachable now.
/// An entity nobody has asked about yet has no record and nothing cached on it.
/proc/op_changed(datum/D) as null
	if(D?.rx)
		D.rx.act_gen++

/// A thing entered or left a container (or a turf): it and the container have changed what an op can reach, and a wait that keeps it in place re-checks.
/proc/op_moved(atom/movable/AM, atom/container) as null
	var/datum/rx_state/moved_state = AM.rx
	if(moved_state)
		moved_state.act_gen++
		moved_state.place_gen++
		if(moved_state.observed?[OP_KEEP_MOVED])
			publish_change(AM, OP_KEEP_MOVED)
	if(isturf(container))
		return
	var/datum/rx_state/container_state = container.rx
	if(container_state)
		container_state.act_gen++
		container_state.place_gen++
		if(container_state.observed?[OP_KEEP_HAND])
			publish_change(container, OP_KEEP_HAND)
	// What a container holds inside its contents changed what it carries too (an implant put into an organ of a body): every holder up the
	// chain, to its turf, has changed for a menu or a wait cached on it.
	for(var/atom/up = container.loc; up && !isturf(up); up = up.loc)
		if(up.rx)
			up.rx.act_gen++
			up.rx.place_gen++

/// A keep of a waiting op on `D` state_changed (the actor swapped hands): published when something watches it.
/proc/op_keep_poke(datum/D, key as text) as null
	if(D.rx?.observed?[key])
		publish_change(D, key)

/// The providers an actor holding `held` has now: its own table's, its live activations', the held item's, and the carrier's (what holds `held` for
/// the actor: a cyborg's gripper). Each is a /datum/prov.
/proc/providers_for(mob/actor, obj/held) as /list /*returns: list(/datum/prov)*/
	. = list()
	if(actor && !QDELETED(actor))
		provider_collect(actor, actor, .)
		var/obj/carrier = actor.held_carrier()
		if(carrier && carrier != held && !QDELETED(carrier))
			provider_collect(carrier, carrier, .)
	if(held && !QDELETED(held) && op_item_like(held)) // a dragged mob is no provider
		provider_collect(held, held, .)

/// What the actor's ops see as its held item (A.held): what is in its active hand. A cyborg with a gripper selected holds what the gripper carries.
/mob/proc/held_for_ops() as /obj/item
	return null

/// Is `target` an item in one of this actor's own hands or inventory slots? A plain click on it runs its alt action when it has one (input_resolve_click()).
/mob/proc/clicks_own_item(atom/target) as num
	return FALSE

/// The item that carries the actor's held item for it and is a provider in its own right (a cyborg's selected gripper), or null. It counts as the
/// held item when the provider of an op is chosen, and what an op takes out goes into it (op_deliver()).
/mob/proc/held_carrier() as /obj/item/gripper
	return null

/// Can this item carry `thing` for `actor` now? An item that provides AFF_HOLD or AFF_HOLD_SMALL and carries things (a gripper) overrides it.
/obj/proc/can_carry(obj/thing, mob/actor) as num
	return FALSE

/// Carries `thing` for `actor` (it is already out of where it was). TRUE when it holds it now.
/obj/proc/carry(obj/thing, mob/actor) as num
	return FALSE

/// Adds the providers `D` gives now to `into`. A holder with grants reads its merged provider rows (provider_rows(): made once per capability
/// generation) and asks only their when() conditions; one with none walks its table's few provides() entries.
/proc/provider_collect(datum/D, datum/source, list/into /*: list(/datum/prov) */) as null
	if(source != D || !length(D.rx?.activations) || GLOB.op_resolver_legacy)
		provider_scan(D, source, into)
		return
	var/list/memo = provider_rows(D)
	var/list/provs = memo[2]
	var/list/conds = memo[3]
	var/list/acts = memo[4]
	// The same when() block guards several providers (a species' hands() reached through more than one grant): each block is asked once.
	var/list/answered = null
	for(var/i in 1 to length(provs))
		var/datum/activation/granted_by = acts[i]
		if(granted_by && (granted_by.dead || !granted_by.runs))
			continue
		var/list/whens = conds[i]
		if(!length(whens))
			into += provs[i]
			continue
		var/whens_key = ""
		for(var/datum/entry/W as anything in whens)
			whens_key += "[REF(W)],"
		if(isnull(answered))
			answered = list()
		var/known = answered[whens_key]
		if(isnull(known))
			known = op_whens_hold(D, whens) ? TRUE : FALSE
			answered[whens_key] = known
		if(known)
			into += provs[i]

/// Every provider `D` could give, its when() blocks and the activation that brought it (null for the table's own), in collection order: interned on
/// the holder until its capability generation moves (or the count of its activations, while a grant is being attached).
/// list(activation count, providers, conditions, activations).
/proc/provider_rows(datum/D) as /list /*returns: tuple(num, list(/datum/prov), list(list(/datum/entry)|null), list(/datum/activation|null))*/
	var/datum/rx_state/state = D.rx
	var/count = length(state.activations)
	var/list/memo = state.op_provider_memo
	if(memo && memo[1] == count)
		return memo
	var/list/provs = list()
	var/list/conds = list()
	var/list/acts = list()
	provider_scan(D, D, provs, conds, acts)
	memo = list(count, provs, conds, acts)
	state.op_provider_memo = memo
	return memo

/// The providers of `D` (its table's provides() entries, then each running grant's) added to `into`: those whose when() blocks hold, or, with
/// `conds_out`, every one with its when() blocks in `conds_out` and its activation in `acts_out`.
/proc/provider_scan(datum/D, datum/source, list/into /*: list(/datum/prov) */, list/conds_out = null, list/acts_out /*: list(/datum/activation|null) */ = null) as null
	var/datum/type_table/T = table_of(D)
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_PROVIDES))
		if(conds_out || op_whens_hold(D, C.whens))
			var/datum/prov/P = new
			var/datum/entry/provided_entry = C.item
			P.entry = provided_entry // ALLOW(ownership): a transient record of one resolution: dropped with it
			P.source = source // ALLOW(ownership): a transient record of one resolution: dropped with it
			into += P
			if(conds_out)
				conds_out += list(C.whens)
				acts_out += list(null)
	for(var/datum/activation/A as anything in D.rx?.activations)
		if(A.dead || !A.runs)
			continue
		if(T.caps[A.def.key])
			continue // a type-level capability: its entries are in the table already
		for(var/datum/centry/C as anything in activation_provides(A.def))
			if(conds_out || op_whens_hold(D, C.whens))
				var/datum/prov/P = new
				var/datum/entry/provided_entry = C.item
				P.entry = provided_entry // ALLOW(ownership): a transient record of one resolution: dropped with it
				P.source = source // ALLOW(ownership): a transient record of one resolution: dropped with it
				into += P
				if(conds_out)
					conds_out += list(C.whens)
					acts_out += A

/datum/capability
	/// The provides() entries (centry) of activation_plan(src), in order, made on first use (activation_provides()).
	var/tmp/list/provides_plan //: list(/datum/centry)

/// The provides() entries of a definition's expansion. The plan is built once per interned definition, so its provides are too: a provider read
/// walks only them, not every entry of every activation the holder has.
/proc/activation_provides(datum/capability/def) as /list /*returns: list(/datum/centry)*/
	if(isnull(def.provides_plan))
		var/list/found /*: list(/datum/centry) */ = list()
		for(var/datum/centry/C as anything in activation_plan(def))
			var/datum/table_item = C.item
			if(istype(table_item, /datum/entry))
				var/datum/entry/E = table_item
				if(E.kind == ENTRY_PROVIDES)
					found += C
		def.provides_plan = found
	return def.provides_plan

/// Do the when() blocks an entry sits inside all hold on `holder`? (Evaluated when read: a condition used for matching.)
/proc/op_whens_hold(datum/holder, list/whens /*: list(/datum/entry) */) as num
	for(var/datum/entry/W as anything in whens)
		if(!condition_holds(holder, W.args["cond"]))
			return FALSE
	return TRUE

/datum/prov/proc/aff() as num
	return entry.args["aff"] || 0

/datum/prov/proc/reach() as num
	return entry.args["reach"]

/datum/prov/proc/authority_mask() as num
	return entry.args["authority"] || AUTH_PHYSICAL

/// Does the provider accept `thing` (a hold filter: provides(accepts = list(types)))? No filter: anything.
/datum/prov/proc/accepts(thing /*: /obj */) as num
	var/list/filter = entry.args["accepts"]
	if(!length(filter))
		return TRUE
	for(var/path in filter)
		if(istype(thing, path))
			return TRUE
	return FALSE

// ---- the actor gate ----

/// The authority an actor's clicks and menu picks carry (what its providers give: a mob with hands, AUTH_PHYSICAL; an AI's interface,
/// AUTH_REMOTE_ACCESS; a cyborg's gripper and interface, both). The mob's own choice: /mob/proc/click_authority().
/proc/actor_authority(mob/actor) as num
	return actor ? actor.click_authority() : AUTH_PHYSICAL

/// The authority this mob's clicks and menu picks carry. A silicon overrides it (code/library/mob/silicon.dm).
/mob/proc/click_authority() as num
	return AUTH_PHYSICAL

/// Can this mob see `target` for a REACH_VIEW op (a remote() op on what it sees)? An AI sees through its cameras (silicon.dm).
/mob/proc/reach_view_sees(atom/target) as num
	var/turf/here = get_turf(src)
	return here && (target in dview(world.view, here)) // dview(): a dark room is still seen, as in reach_line_clear()

/// The mask of origins the actor can act through (acts_via), ORIGIN_ALL for what has none.
/proc/actor_acts_via(mob/actor) as num
	if(actor?.op_uses_actor_stats())
		var/mask = stat_value(actor, STAT_ACTS_VIA)
		return isnull(mask) ? ORIGIN_ALL : mask
	return ORIGIN_ALL

/// The reason the actor gate drops an input of `origin`, or null when it passes. ORIGIN_SYSTEM is never masked, AUTH_ADMIN bypasses it.
/proc/actor_gate_reason(mob/actor, origin as num, authority as num) as text
	if(origin == ORIGIN_SYSTEM || (authority & AUTH_ADMIN) || !actor)
		return null
	if(actor_acts_via(actor) & origin)
		return null
	return reason_text(stat_hold_reason(actor, STAT_ACTS_VIA) || /datum/msg/req_not_capable)

/// The strongest hold's reason on a stat of an entity, or null (the actor gate shows it: "You can't act from inside it").
/proc/stat_hold_reason(datum/D, stat_id as num) /*returns: msg|/datum/msg|null*/
	var/datum/stat_def/def = stat_def_of(stat_id)
	if(!def)
		return null
	var/best_priority = null
	var/best_reason = null
	for(var/list/row as anything in D?.rx?.stats?.holds)
		if(row[H_STAT] != def.id || !row[H_REASON])
			continue
		if(isnull(best_priority) || row[H_PRIORITY] > best_priority)
			best_priority = row[H_PRIORITY]
			best_reason = row[H_REASON]
	return best_reason

// ---- the reach gate ----

/// The container of `target` the actor can touch: the target itself when it is on a turf or on the actor, else the outermost thing up the
/// chain before a turf (a locker's contents are reached through the locker). Null when the chain never reaches the actor's surroundings.
/proc/reach_surface(mob/actor, atom/target) as /atom
	if(!isatom(target))
		return null
	var/atom/at = target
	while(at.loc && !isturf(at) && !isturf(at.loc)) // a turf is its own surface (its loc is an area, which is nothing to touch)
		if(at.loc == actor)
			return at
		at = at.loc
	return at

/// Whether an op of `plan` can reach `target`: the provider that does it (a /datum/prov), null when it reaches with no provider, else the reason
/// it cannot (a /datum/msg type or text). Providers are the actor's and the held item's now; nothing is allocated.
/// `provs`, when given, is providers_for(actor, held) already read (a resolution reads it once for all its candidates).
/// The providers in `provs` that fit a (need, authority, policy), and the one that would perform it, as list(fitting providers, best). A resolution
/// asks the gate for every candidate and the fit depends only on these, so with a `memo` (the resolution's own list) it is worked out once each.
/proc/reach_gate_fitting(list/provs /*: list(/datum/prov) */, need /*: num|/datum/entry */, authority as num, policy as num, obj/held, obj/carrier, list/memo) as /list /*returns: tuple(list(/datum/prov), /datum/prov|null)*/
	var/key = memo ? "[need]|[authority]|[policy]" : null
	var/list/known = key ? memo[key] : null
	if(known)
		return known
	var/list/fitting /*: list(/datum/prov) */ = list()
	var/datum/prov/best = null
	for(var/datum/prov/V as anything in provs)
		if(!reach_gate_fits(V, need, authority, policy, held))
			continue
		fitting += V
		best = reach_better_provider(best, V, held, carrier)
	known = list(fitting, best)
	if(key)
		memo[key] = known
	return known

/proc/reach_gate(mob/actor, atom/target, obj/held, datum/op_plan/P, datum/entry/part/bind/B, authority as num, list/provs /*: list(/datum/prov) */ = null, list/fit_memo = null) /*returns: msg|/datum/prov|null*/
	var/policy = op_reach_policy(P, B)
	var/need = op_affordance(P, B, held)
	if(isnull(provs))
		provs = providers_for(actor, held)
	// The authority a provider has to carry is the input's narrowed to what the binding accepts: a borg's click carries both physical and remote
	// access, and a hand op takes only its hand, a remote() op only its interface.
	if(!(authority & AUTH_ADMIN))
		var/chosen_authority = LAZYACCESS(P.selects, "authority")
		authority &= isnull(chosen_authority) ? B.authority_mask() : chosen_authority
	// Past here the answer depends only on (target, need, authority, policy) and the resolution's providers: a resolution's candidates share a few
	// of these, so with a memo each is worked out once.
	if(isnull(fit_memo))
		return reach_gate_answer(actor, target, held, policy, need, authority, provs, null)
	var/gate_key = "g|[need]|[authority]|[policy]|[isdatum(target) ? REF(target) : target]"
	var/list/kept = fit_memo[gate_key]
	if(kept)
		return kept[1]
	. = reach_gate_answer(actor, target, held, policy, need, authority, provs, fit_memo)
	fit_memo[gate_key] = list(.)

/// reach_gate() past its per-op inputs: the providers that fit (the affordance, the authority, what they carry) and the one that performs it, the
/// distance, the policy's own test and the exposure.
/proc/reach_gate_answer(mob/actor, atom/target, obj/held, policy as num, need /*: num|/datum/entry */, authority as num, list/provs /*: list(/datum/prov) */, list/fit_memo) /*returns: msg|/datum/prov|null*/
	var/obj/carrier = length(provs) ? actor?.held_carrier() : null
	var/list/known = reach_gate_fitting(provs, need, authority, policy, held, carrier, fit_memo)
	var/list/fitting = known[1]
	var/fits = length(fitting)
	var/datum/prov/best = known[2]
	if(need && !fits)
		return /datum/msg/op/no_hands
	// Distance (REACH_ADJACENT only), then exposure (every spatial policy), then each op's own provider.
	var/atom/surface = isatom(target) ? reach_surface(actor, target) : null
	var/dist = null
	if(policy == REACH_ADJACENT || policy >= REACH_RANGE_BASE)
		if(!isatom(target))
			return /datum/msg/op/unreachable
		dist = surface ? reach_distance(actor, surface) : null
		if(isnull(dist))
			return /datum/msg/op/unreachable
	switch(policy)
		if(REACH_ADJACENT)
			// Each provider reaches the surface when its reach covers the distance (and a clear line when it asks for one).
			if(!need && !fits)
				// an op that needs nothing of its provider (by(0): a mouse climbing into a bag) reaches what is next to the actor
				if(dist > 1)
					return /datum/msg/op/too_far
			else
				// The preferred provider was already selected across all fits.
				// Only rank the smaller set if that provider cannot reach.
				var/preferred_range = best.reach()
				var/datum/prov/best_able = null
				var/in_range = !isnull(preferred_range) && preferred_range >= dist
				if(!isnull(preferred_range) && preferred_range >= dist && (!best.entry.args["los"] || !dist || reach_line_clear(actor, surface)))
					best_able = best
				else
					for(var/datum/prov/V as anything in fitting)
						if(V == best)
							continue
						var/range = V.reach()
						if(isnull(range) || range < dist)
							continue
						in_range = TRUE
						if(V.entry.args["los"] && dist > 0 && !reach_line_clear(actor, surface))
							continue
						best_able = reach_better_provider(best_able, V, held, carrier)
				if(!best_able)
					return in_range ? /datum/msg/op/blocked_reach : /datum/msg/op/too_far
				best = best_able
		if(REACH_INSIDE)
			var/inside = FALSE
			if(isatom(target) && actor)
				for(var/atom/up = actor.loc; up; up = up.loc)
					if(up == target)
						inside = TRUE
						break
			if(!inside)
				return /datum/msg/op/not_inside
		if(REACH_VIEW)
			if(!isatom(target) || !actor || !actor.reach_view_sees(target))
				return /datum/msg/op/not_visible
		if(REACH_ANY)
			pass()
		else
			if(policy >= REACH_RANGE_BASE && dist > (policy - REACH_RANGE_BASE))
				return /datum/msg/op/too_far
	// Exposure: every bay between the target and the surface the actor touches is open for this authority.
	if(isatom(target) && policy != REACH_ANY && policy != REACH_INSIDE)
		var/why = reach_exposure(actor, target, authority)
		if(why)
			return why
	// The provider: the held item's (or its carrier's) first, then the hand, then any other by shortest reach.
	return best

/// Does provider V fit an op that needs affordances `need` under `authority` (a REACH_ANY op asks no authority of it), holding `held`?
/proc/reach_gate_fits(datum/prov/V, need /*: num|/datum/entry */, authority /*: num */, policy, obj/held) as num
	if(need && (V.aff() & need) != need)
		return FALSE
	if(!(V.authority_mask() & authority) && (policy != REACH_ANY))
		return FALSE
	return V.accepts(held)

/// The provider that performs an op among `fits`: the held item's (or the carrier's that holds it: a cyborg's gripper), else the shortest reach.
/proc/reach_pick_provider(list/fits /*: list(/datum/prov) */, obj/held, obj/carrier = null) as /datum/prov
	var/datum/prov/best = null
	for(var/datum/prov/V as anything in fits)
		best = reach_better_provider(best, V, held, carrier)
	return best

/// The better of `best` (or null) and V, met in this order, to perform an op: one the held item (or its carrier) gives beats one it does not,
/// then the shorter reach; a tie keeps the one met first.
/proc/reach_better_provider(datum/prov/best, datum/prov/V, obj/held, obj/carrier) as /datum/prov
	if(!best)
		return V
	var/best_held = (best.source == held) || (carrier && best.source == carrier)
	var/this_held = (V.source == held) || (carrier && V.source == carrier)
	if(this_held != best_held)
		return this_held ? V : best
	var/best_reach = best.reach()
	var/this_reach = V.reach()
	if(isnull(best_reach))
		best_reach = 1000
	if(isnull(this_reach))
		this_reach = 1000
	return this_reach < best_reach ? V : best

/// Chebyshev distance from the actor to the surface the target is reached through, or null on another z-level.
/proc/reach_distance(mob/actor, atom/surface) as num
	if(!actor)
		return 0
	var/turf/A = get_turf(actor)
	var/turf/B = get_turf(surface)
	if(!A || !B)
		return null
	if(A.z != B.z)
		// Across a page seam of the continuous exterior (doc/rewrite/proposals/continuous_space.md step 4): two levels of one route deck are one
		// grid, measured on the canonical cells; anything else on two levels is out of reach. With no live route this is the old refusal.
		return length(GLOB.exterior_route_levels) ? exterior_frame_dist(A, B) : null
	if(surface.loc == actor || surface == actor)
		return 0
	return max(abs(A.x - B.x), abs(A.y - B.y))

/// Is there a clear line from the actor to the surface? (A provider with line_of_sight = TRUE: telekinesis.) The step-towards walk of can_see() asks
/// for opaque turfs and things on the way, not for light: view() would call a dark room unseen.
/proc/reach_line_clear(mob/actor, atom/surface) as num
	if(!actor)
		return TRUE
	return !!can_see(actor, surface, TK_MAXRANGE)

/// Is the path from the actor to `target` open for `authority` at every container on the way? (A closed cover is part of reach: each container
/// answers space_blocked(), the path through its spaces and doors, code/engine/parts/spaces.dm.)
/proc/reach_exposure(mob/actor, atom/target, authority as num) /*returns: msg|null*/
	var/atom/at = target
	while(at.loc && !isturf(at) && !isturf(at.loc) && at.loc != actor)
		var/atom/container = at.loc
		var/why = container.space_blocked(at, authority, actor)
		if(why)
			return why
		at = container
	return null

/// The reach policy an op's binding gives: the select reach(), else the binding's own.
/proc/op_reach_policy(datum/op_plan/P, datum/entry/part/bind/B) /*returns: num|/datum/entry*/
	var/chosen = LAZYACCESS(P.selects, "reach")
	return isnull(chosen) ? B.reach_policy() : chosen

/// The affordance mask an op's binding needs of its provider (a tool binding needs the held tool's own).
/proc/op_affordance(datum/op_plan/P, datum/entry/part/bind/B, obj/held) /*returns: num|/datum/entry*/
	var/chosen = LAZYACCESS(P.selects, "by")
	return isnull(chosen) ? B.affordance() : chosen

// ---- what a binding implies (the preset table of section 8) ----

/datum/entry/part/bind/proc/origins() as num
	switch(bind_kind)
		if(BIND_HAND, BIND_TOOL, BIND_ITEM, BIND_STACK, BIND_IN_HAND, BIND_AT_TARGET, BIND_INSIDE, BIND_TK)
			return ORIGIN_CLICK | ORIGIN_MENU | ORIGIN_AI
		if(BIND_REMOTE)
			return ORIGIN_CLICK | ORIGIN_MENU | ORIGIN_UI
		if(BIND_OBSERVE)
			return ORIGIN_CLICK | ORIGIN_MENU
		if(BIND_MENU)
			return ORIGIN_VERB | ORIGIN_HOTKEY | ORIGIN_MENU
		if(BIND_UI, BIND_TOPIC)
			return ORIGIN_UI
		if(BIND_AI)
			return ORIGIN_AI
		if(BIND_CLICKS)
			return ORIGIN_CLICK
	return ORIGIN_NONE

/datum/entry/part/bind/proc/reach_policy() as num
	switch(bind_kind)
		if(BIND_INSIDE)
			return REACH_INSIDE
		if(BIND_REMOTE)
			return REACH_VIEW
		if(BIND_MENU, BIND_UI, BIND_TOPIC, BIND_AI, BIND_OBSERVE)
			return REACH_ANY
	return REACH_ADJACENT

/// The affordance bits the provider has to give (0: none needed).
/datum/entry/part/bind/proc/affordance() as num
	switch(bind_kind)
		if(BIND_HAND, BIND_ITEM, BIND_STACK, BIND_INSIDE)
			return AFF_MANIPULATE
		if(BIND_IN_HAND, BIND_AT_TARGET)
			return AFF_HOLD
		if(BIND_REMOTE)
			return AFF_INTERFACE
		if(BIND_TK)
			return AFF_TELEKINESIS
		if(BIND_OBSERVE)
			return AFF_OBSERVE
	return 0

/datum/entry/part/bind/proc/authority_mask() as num
	switch(bind_kind)
		if(BIND_REMOTE)
			return AUTH_REMOTE_ACCESS
		if(BIND_UI, BIND_TOPIC)
			return AUTH_PHYSICAL | AUTH_REMOTE_ACCESS
		if(BIND_AI)
			return AUTH_AI
	return AUTH_PHYSICAL | AUTH_AI

/// Is this a physical binding (hand, tool, item, stack, in_hand, at_target, inside)?
/datum/entry/part/bind/proc/physical() as num
	return bind_kind in list(BIND_HAND, BIND_TOOL, BIND_ITEM, BIND_STACK, BIND_IN_HAND, BIND_AT_TARGET, BIND_INSIDE, BIND_CLICKS, BIND_TK)

/// The origins the op accepts through this binding: the select origin() when the op names one.
/proc/op_accepts_origin(datum/op_plan/P, datum/entry/part/bind/B, origin /*: num */) as num
	if(origin == ORIGIN_SYSTEM)
		return TRUE
	var/chosen = LAZYACCESS(P.selects, "origin")
	return !!(origin & (isnull(chosen) ? B.origins() : chosen))

/// Does the binding accept the authority in use?
/proc/op_accepts_authority(datum/op_plan/P, datum/entry/part/bind/B, authority /*: num */) as num
	if(authority & AUTH_ADMIN)
		return TRUE
	var/chosen = LAZYACCESS(P.selects, "authority")
	return !!(authority & (isnull(chosen) ? B.authority_mask() : chosen))

/// Gameplay adapters may withdraw manipulation providers when a body loses its hands.
/datum/proc/can_provide_hands(datum/act/A) as num
	return TRUE

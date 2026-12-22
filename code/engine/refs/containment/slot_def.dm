// Slot definitions (doc/rewrite/containment.md Ãƒ‚Ã‚§3, object_model_core.md).
//
// A slot is a relation (/datum/relation_definition/slot) that also owns loc: linking a
// thing into a slot (a ledger move) links it to the holder by this same
// relation, so a slot gets everything an ordinary relation gets for free --
// declared view fields, `changes` channels on link/unlink, on_link/on_unlink
// for side effects, contributes/grants -- on top of what only a container
// needs: where the thing physically is, capacity, exposure and propagation.
//
// A slot decl is a shared singleton, subtyping /datum/relation_definition/slot and
// declaring `holder` (a holder type, or list of them) instead of overriding
// /atom/proc/slot_def_types(). The registry (registry.dm) builds each holder
// type's slot list once, from every decl whose `holder` matches. It says what
// the slot accepts (native requirements with the inserted thing as the
// candidate and the mover as actor), how much it holds, and what the
// base Destroy() does with its contents. The ledger (ledger.dm) keeps each
// holder's per-instance state.

/datum/relation_definition/slot
	parent_type = /datum/relation_definition
	abstract_type = /datum/relation_definition/slot
	/// CONTAINER_SLOT_* id, unique among one holder's slots. Distinct from the
	/// relation base's own numeric `id` (the registry's index into `relations`).
	var/slot_id as text|null
	name = "contents"
	/// The holder type this slot belongs to, or a list of holder types. The
	/// registry groups every decl sharing an entry here into one holder's slot
	/// list (slot_defs_for()), replacing the old slot_def_types() override:
	/// a holder's own key (slot_holder_key(), by default its type) is matched
	/// against every declared holder type, most-derived match wins, same as a
	/// proc override would.
	var/holder //: path|list(path)|null
	/// Tie-break among a holder's slots when order matters (worn-protection
	/// layering caches, state serialization numbering): lower first. Ties fall
	/// back to registration order. Most holders don't need to set this.
	var/order = 0 as num
	/// SLOT_EXPOSURE_*.
	var/exposure = SLOT_EXPOSURE_INTERNAL as num
	/// SLOT_CAPACITY_*.
	var/capacity_model = SLOT_CAPACITY_NONE as num
	/// Limit in the capacity model's units. See capacity_for().
	var/capacity = 0 as num
	/// The holder var that holds the limit (a slot(capacity = nameof(v)) entry): per instance. Null: `capacity` is the limit.
	var/capacity_var as text|null
	/// Whether the slot takes a quantity: a thing carrying several units (a stack, a shell count) may go in partly, as many units as
	/// there is room for (move_into(amount =)). The cost of a thing is its unit cost times its units.
	var/quantity = FALSE as num
	/// What the slot admits besides its type list, as requirements (accepts_requirements()), compiled once: an acceptance plan, or null. A declared
	/// slot's `accepts =` splits into accepts_type (the type list) and this.
	var/accepts_plan //: /datum/entry/part|null
	var/accepts_planned = FALSE as num
	/// The requirement on size and shape (a slot(fits =)), compiled the same way; asked after accepts and before capacity.
	var/fits_plan //: /datum/entry/part|null
	var/fits_planned = FALSE as num
	/// What a full slot does with a newcomer: REFUSE (default), REPLACE (the oldest occupant leaves) or REPLACE_IF_BETTER (the worst occupant leaves when
	/// the newcomer is better by the stat `replace_by`). A displaced occupant goes to where the newcomer came from, else to the holder's turf.
	var/replace = REFUSE as num
	var/replace_by //: num|text|null
	/// CONSTRAINT_* kind the holder declares for this slot (P3), such as
	/// CONSTRAINT_HOLD for storage: checked after slot requirements, for holders whose
	/// acceptance varies by type. Null for none.
	var/holder_constraint //: text|path|null
	/// SLOT_DROP_*.
	var/drop_policy = SLOT_DROP_SPILL as num
	/// SLOT_DROP_HOLDER slots only: the types of thing the contents phase still puts out when the holder is destroyed (spill()), though the holder
	/// keeps the rest of what the slot holds (a machine's internals keep their board and parts but put an occupant out). Null: none.
	var/list/spills //: list(path)
	/// Legacy moves into the holder (forceMove, new(holder)) land in the
	/// default slot. The first declared slot is the default unless another
	/// sets this.
	var/is_default = FALSE as num
	/// Keyed slot (J4): a thing's `slot_key()` is stored on its ledger entry
	/// at insert and indexed for O(1) `slot_lookup()`. A second thing with
	/// the same key is refused. Only keyed slots pay for the index.
	var/keyed = FALSE as num
	/// L1 (doc/rewrite/lifecycle.md Ãƒ‚Ã‚§2 phase 0.5, Ãƒ‚Ã‚§3): a TRANSFER slot whose
	/// contents must resolve in the destroy transaction's mind pre-order
	/// pass, before anything else -- while the mob tree is still fully
	/// registered and has a loc. Body plans declare this on the mind slot
	/// (FluffStation Medical, O2). Nothing else may set it.
	var/is_mind_slot = FALSE as num

	// ---- Propagation (containment.md Ãƒ‚Ã‚§3.2, C2; paths.dm walks these) ----
	/// SLOT_LAYER_*: order among this holder's layered slots, higher is further
	/// out. Everything in a layer further out covers what is in this one.
	var/layer = SLOT_LAYER_NONE as num
	/// Fraction of heat that crosses this slot's own boundary, before the
	/// holder's insulation (internal and sealed slots) and outer layers.
	var/heat_transmission = 1 as num
	/// Fraction of radiation that crosses this slot's own boundary, before the
	/// holder's radiation armour and outer layers.
	var/radiation_transmission = 1 as num
	/// Share of each damage kind (DAMAGE_* order) that passes from a hit on the
	/// holder to this slot's contents, before armour. Null: the exposure's
	/// default (path_default_damage()).
	var/list/damage_transmission //: list(num)
	/// Whether living things in this slot take the heat and damage paths. Off:
	/// mobs get heat from their environment (H2) and hits through their own
	/// occupant rules (C8).
	var/reaches_mobs = FALSE as num

	// ---- Operations (operations/routes.dm) ----
	/// AFF_* mask of what the holder can do through this slot (a hand: hold, manipulate,
	/// hold small, interface). the provider picks the slot that gives an op's affordance.
	var/provides = NONE as num
	/// BAY_*: the compartment of the holder this slot sits in; paths cross that bay's boundary.
	var/at //: text|null

/// A `spills` thing of a SLOT_DROP_HOLDER slot, put out by the destroy transaction's contents phase: moved to the holder's drop location through
/// the ledger (a destroying move, so no slot hook re-derives anything). A slot whose holder puts things out another way overrides it.
/datum/relation_definition/slot/proc/spill(atom/holder, atom/movable/thing, atom/drop) as null
	if(drop && !QDELETED(drop))
		ledger_force_move(thing, drop, LEDGER_MOVE_FORCED | LEDGER_MOVE_DESTROYING)

/// SLOT_DROP_TRANSFER's destination (doc/rewrite/lifecycle.md Ãƒ‚Ã‚§3). The
/// default reproduces the pre-L1 behaviour: the holder's own container, if
/// it has slots, else null (the caller falls back to spill). Override for
/// anything else: occupant ejection to a turf, mind transfer to a ghost or
/// MMI, a bellied mob to the predator's turf.
/datum/relation_definition/slot/proc/drop_resolver(atom/holder, atom/movable/thing, atom/drop) as /atom
	if(holder.loc && slot_defs_for(holder.loc))
		return holder.loc
	return null

/// SLOT_DROP_KEEP_WITH's destination slot id on replace_with()'s successor
/// (doc/rewrite/lifecycle.md Ãƒ‚Ã‚§3 and Ãƒ‚Ã‚§5). Null names the successor's default
/// slot.
/datum/relation_definition/slot/proc/keep_with_slot() as null
	return null

/// The singleton for a slot decl type: the registry's relation instance.
/proc/slot_def(path /*: path */) as /datum/relation_definition/slot
	var/datum/relation_definition/R = definition_registry().relation(path)
	if(!istype(R, /datum/relation_definition/slot))
		CRASH("[path] is not a /datum/relation_definition/slot")
	return R

/// The slot decls a holder declares, in order, or null. Cached per key
/// (slot_holder_key()). Resolved from the registry's holder groups (built at
/// boot by /datum/definition_registry/proc/build_slot_holders(), registry.dm), unless
/// the holder overrides slot_relation_overrides() to decide dynamically.
/proc/slot_defs_for(atom/holder) /*returns: num|list(/datum/relation_definition/slot)*/
	var/key = holder.slot_holder_key()
	return CACHED_KEY(slot_defs_for, key, holder, key) || null

DECLARE_SHARED_CACHE(slot_defs_for, GLOBAL_PROC_REF(build_slot_defs_for), SC_NEVER) //: list(text = num|list(/datum/relation_definition/slot))

/// Builder for slot_defs_for(): `holder` is any instance answering `key`. The registry's relation decls first, then the slots the holder's
/// CAPABILITIES declare (slot() entries, and the slot each construction or deployment graph puts its parts in).
/proc/build_slot_defs_for(atom/holder, key /*: text */) /*returns: num|list(/datum/relation_definition/slot)*/
	var/list/defs = holder.slot_relation_overrides()
	if(isnull(defs))
		defs = definition_registry().slot_group_for(key)
	var/list/declared /*: list(/datum/relation_definition/slot|null) */ = declared_slot_defs(holder, defs)
	if(length(declared))
		defs = (defs || list()) + declared
	return length(defs) ? defs : FALSE

// ---- slots declared as entries ----

/// A ledger slot made from a declaration, not a relation type of its own: a slot(SLOT_X, ...) entry of the holder's CAPABILITIES, or the slot a
/// state graph's put_in(SLOT_X) puts its parts in (the APC's board in SLOT_CONSTRUCTION). One shared instance per holder type and slot id
/// (declared_slot_def()); the ledger moves link things under this one registered relation type.
/// The declared slots of `holder` that its relation decls (`defs`) do not already give, in declaration order: its slot() entries, then each
/// graph's put_in() slots. Built once per holder type (slot_defs_for() caches the list).
/proc/declared_slot_defs(atom/holder, list/defs /*: list(/datum/relation_definition/slot) */) as /list /*returns: list(/datum/relation_definition/slot|null)*/
	. = list()
	var/list/taken = list()
	for(var/datum/relation_definition/slot/S as anything in defs)
		taken[S.slot_id] = TRUE
	var/datum/type_table/T = table_of(holder)
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_SLOT))
		var/datum/entry/E = C.item
		var/id = E.args["id"]
		if(isnull(id) || taken[id] || (istext(id) && (id in holder.vars)))
			continue
		taken[id] = TRUE
		. += declared_slot_def(holder.type, id, E.args["capacity"], E.args["at"], E.args["accepts"], !length(defs) && !length(.), E.args["exposure"], E.args["on_destroy"], E.args["unit"], E.args["quantity"], E.args["fits"], E.args["replace"], E.args["replace_by"])
	var/list/graph_slots /*: list(/datum/relation_definition/slot|null) */ = holder.construction_slot_declarations(taken, defs, length(.))
	if(length(graph_slots))
		. += graph_slots

/// The shared declared slot of holder type `holder_type` with id `id`: `capacity` (a number, 0: no limit; or the name of a holder var that holds it) in
/// `unit` (a SLOT_CAPACITY_* model, default COUNT; `quantity` lets a thing go in by units), in space `at`, of type `accepts`. An
/// `exposure` of SLOT_EXPOSURE_SEALED makes it a sealed slot (an occupant pod's): what is inside lives in the holder's shell. An `on_destroy` of
/// ON_DESTROY_DELETE deletes the contents with the holder; otherwise they spill.
/proc/declared_slot_def(holder_type /*: path */, id as text, capacity as num, at as text, accepts /*: path */, is_default as num, exposure = null as num, on_destroy = null, unit = null as num, quantity = FALSE as num, fits = null, replace = null as num, replace_by = null) as /datum/relation_definition/slot
	var/static/list/made /*: list(text = /datum/relation_definition/slot) */ = list()
	var/cache_key = "[holder_type]|[id]"
	var/datum/relation_definition/slot/S = made[cache_key]
	if(S)
		return S
	S = containment_slot_factory().create(exposure)
	S.holder = holder_type
	S.slot_id = id
	S.name = "[id]"
	if(istext(capacity))
		S.capacity_var = capacity
	else if(isnum(capacity))
		S.capacity = capacity
	S.capacity_model = (S.capacity || S.capacity_var) ? (unit || SLOT_CAPACITY_COUNT) : SLOT_CAPACITY_NONE
	S.quantity = !!quantity
	S.at = at
	S.set_declared_accepts(accepts)
	S.set_declared_fits(fits)
	if(replace)
		S.replace = replace
		S.replace_by = replace_by
	S.is_default = is_default
	if(on_destroy == ON_DESTROY_DELETE) // slot(..., on_destroy =): what the slot holds goes with the holder instead of spilling
		S.drop_policy = SLOT_DROP_DELETE
	made[cache_key] = S
	return S

/// What a holder's slot set is cached by. A holder whose slots depend on more
/// than its own type (a mob's body plan) overrides this to return that type
/// instead -- the registry's holder groups (build_slot_holders()) are matched
/// against whatever this returns, not necessarily the holder's own type.
/atom/proc/slot_holder_key() /*returns: path*/
	return type

/// Escape hatch for a holder whose slot set can't be expressed as a static
/// per-type declaration (a decision that depends on more than the holder's
/// type or body plan, e.g. an instance flag). Returning null (the default)
/// means "use the registry's declared groups, keyed by slot_holder_key()".
/atom/proc/slot_relation_overrides() as null
	return null

/// The limit for this holder: a declared capacity_var is read off the holder (per instance); override for any other rule.
/datum/relation_definition/slot/proc/capacity_for(atom/holder) as num
	if(capacity_var)
		var/limit = holder.get_var_by_name(capacity_var)
		return isnum(limit) ? limit : 0
	return capacity

/// What `thing` costs in this slot, in the capacity model's units: one unit's cost, times its units in a quantity slot.
/datum/relation_definition/slot/proc/cost(atom/holder, atom/movable/thing) as num
	if(quantity)
		return unit_cost(holder, thing) * thing.slot_units()
	return unit_cost(holder, thing)

/// What one unit of `thing` costs in this slot (a thing that is not a quantity is one unit).
/datum/relation_definition/slot/proc/unit_cost(atom/holder, atom/movable/thing) as num
	switch(capacity_model)
		if(SLOT_CAPACITY_NONE)
			return 0
		if(SLOT_CAPACITY_COUNT)
			return 1
		if(SLOT_CAPACITY_SIZE)
			return PROPERTY(thing, PROP_SIZE_CLASS) || 0
		if(SLOT_CAPACITY_MASS)
			return PROPERTY(thing, PROP_MASS) || 0
	return 1

/// How many units of `thing` (a thing carrying several: a stack) fit in this slot of `holder` now, counting the stock records: INFINITY when
/// the slot has no limit. Whole numbers; 0 when full.
/datum/relation_definition/slot/proc/room_for(atom/holder, atom/movable/thing) as num
	if(capacity_model == SLOT_CAPACITY_NONE)
		return INFINITY
	var/limit = capacity_for(holder)
	if(limit == INFINITY)
		return INFINITY
	var/datum/ledger/L = ledger_probe(holder)
	var/free = limit - (L ? L.current_used(slot_id) : 0) - record_used(holder)
	var/each = unit_cost(holder, thing)
	if(each <= 0)
		return INFINITY
	return max(0, round(free / each))

/// The reads that decide capacity_for(): a per-instance limit is a var of the holder.
/datum/relation_definition/slot/proc/capacity_read_keys(atom/holder) as /list /*returns: list(tuple(/datum, text))*/
	. = list()
	if(capacity_var)
		for(var/key in change_read_keys(holder, capacity_var))
			. += list(list(holder, key))

/// What this slot admits besides a type list, as native requirements (pure: null or a /datum/msg reason): a registry decl overrides this. Compiled once.
/datum/relation_definition/slot/proc/accepts_requirements() /*returns: list(/datum/entry/part)|/datum/entry/part*/
	return null

/// The requirement on size and shape (see fits_plan): a registry decl overrides this.
/datum/relation_definition/slot/proc/fits_requirements() as null
	return null

/// The compiled accepts plan, or null when the slot has none.
/datum/relation_definition/slot/proc/accepts_plan_of() as /datum/entry/part
	if(!accepts_planned)
		accepts_planned = TRUE
		var/list/parts = entry_flatten(list(accepts_requirements()))
		if(length(parts))
			accepts_plan = acceptance_compile(list(acceptance(slot_id, parts, mode = ACCEPTANCE_REPLACE)))
	return accepts_plan

/// The compiled fits plan, or null when the slot has none.
/datum/relation_definition/slot/proc/fits_plan_of() as /datum/entry/part
	if(!fits_planned)
		fits_planned = TRUE
		var/list/parts = entry_flatten(list(fits_requirements()))
		if(length(parts))
			fits_plan = acceptance_compile(list(acceptance(slot_id, parts, mode = ACCEPTANCE_REPLACE)))
	return fits_plan

/// Why `thing` can't go in this slot on `holder`, not counting capacity, or null. The order is the stated one (admission.md D2h): the slot's
/// accepts (its type list and requirements), then fits, then the holder's constraint; capacity, occupancy and the insert action's needs() follow in
/// ledger_refusal().
/datum/relation_definition/slot/proc/refusal(atom/holder, atom/movable/thing, mob/actor) /*returns: text|path|/datum/msg*/
	var/datum/entry/part/acceptance_plan/accepts_compiled = accepts_plan_of()
	if(accepts_compiled)
		. = acceptance_plan_query(accepts_compiled, holder, slot_id, holder, thing, mover = actor, slot_id = slot_id)
		if(.)
			return .
	var/datum/entry/part/acceptance_plan/fits_compiled = fits_plan_of()
	if(fits_compiled)
		. = acceptance_plan_query(fits_compiled, holder, slot_id, holder, thing, mover = actor, slot_id = slot_id)
		if(.)
			return .
	. = acceptance_reason(holder, slot_id, holder, thing, mover = actor, slot_id = slot_id)
	if(.)
		return .
	if(holder_constraint)
		return holder.containment_constraint_refusal(holder_constraint, thing, actor)
	return null

/// The reads behind refusal(): the accepts and fits plans' requirements.
/datum/relation_definition/slot/proc/plan_read_keys(atom/holder, atom/movable/thing, mob/actor) as /list /*returns: list(tuple(/datum, text))*/
	. = list()
	var/datum/entry/part/acceptance_plan/accepts_compiled = accepts_plan_of()
	if(accepts_compiled)
		. += acceptance_plan_query(accepts_compiled, holder, slot_id, holder, thing, mover = actor, slot_id = slot_id, reads_only = TRUE)
	var/datum/entry/part/acceptance_plan/fits_compiled = fits_plan_of()
	if(fits_compiled)
		. += acceptance_plan_query(fits_compiled, holder, slot_id, holder, thing, mover = actor, slot_id = slot_id, reads_only = TRUE)

/// The occupant a full slot would give up for `thing` (replace policy), or null when it refuses a newcomer when full.
/datum/relation_definition/slot/proc/displaced_for(atom/holder, atom/movable/thing) /*returns: num|/atom/movable*/
	if(replace == REFUSE)
		return null
	var/list/there = holder.slot_contents(slot_id)
	if(!length(there))
		return null
	if(replace == REPLACE)
		return there[1]
	var/atom/movable/worst = null
	var/worst_value = null
	for(var/atom/movable/occupant as anything in there)
		var/value = op_key_value(occupant, replace_by)
		if(!isnum(value))
			value = 0
		if(isnull(worst_value) || value < worst_value)
			worst = occupant
			worst_value = value
	var/mine = op_key_value(thing, replace_by)
	return (isnum(mine) && mine > worst_value) ? worst : null

/// Why `thing` can't leave this slot on `holder`, or null. Default: it can.
/datum/relation_definition/slot/proc/removal_refusal(atom/holder, atom/movable/thing, mob/actor) as null
	return null

/// Share of damage kind `kind` passing into this slot, before armour.
/datum/relation_definition/slot/proc/damage_share(kind as num) as num
	var/list/shares /*: list(num) */ = damage_transmission || path_default_damage(exposure)
	return shares[kind]

/// Whether gas from the holder's surroundings reaches this slot.
/datum/relation_definition/slot/proc/passes_gas() as num
	return exposure != SLOT_EXPOSURE_SEALED

/// Whether this slot is inside the holder's shell (the holder's own
/// insulation and armour cover it).
/datum/relation_definition/slot/proc/is_inside() as num
	return exposure != SLOT_EXPOSURE_EXTERNAL

/// Capacity used by stock records that have no atom (a vending machine's counts).
/datum/relation_definition/slot/proc/record_used(atom/holder) as num
	return 0

/// Applies the drop policy to the stock records when the holder is destroyed:
/// make them real at `drop` or let them go. The ledger then applies the
/// policy to the real contents. Default: there are none.
/datum/relation_definition/slot/proc/drop_records(atom/holder, atom/drop) as null
	return

/atom/proc/construction_slot_declarations(list/taken, list/defs, existing_count) as /list /*returns: list(/datum/relation_definition/slot|null)*/
	return null

/atom/proc/containment_constraint_refusal(kind /*: path|text */, atom/movable/thing, mob/actor) as text
	return null

/atom/proc/containment_ambient_temperature() as num
	return T20C

GLOBAL_DATUM(containment_slot_factory, /datum/containment_slot_factory)

/datum/containment_slot_factory

/datum/containment_slot_factory/proc/create(exposure) as /datum/relation_definition/slot
	return canonical_create(exposure)

/datum/containment_slot_factory/proc/canonical_create(exposure) as /datum/relation_definition/slot/declared
	return exposure == SLOT_EXPOSURE_SEALED ? new /datum/relation_definition/slot/declared/sealed : new /datum/relation_definition/slot/declared

/datum/relation_definition/slot/proc/set_declared_accepts(accepts /*: path */) as null
	CRASH("Not a declared containment slot")

/datum/relation_definition/slot/proc/set_declared_fits(fits) as null
	CRASH("Not a declared containment slot")

/datum/relation_definition/slot/declared
	name = "declared slot"
	capacity_model = SLOT_CAPACITY_COUNT
	drop_policy = SLOT_DROP_SPILL
	/// Immutable native acceptance plan, or transitional type-path/type-list declaration.
	var/accepts_type //: list(path)|null

/datum/relation_definition/slot/declared/refusal(atom/holder, atom/movable/thing, mob/actor)
	. = declared_slot_type_refusal(accepts_type, thing)
	if(.)
		return .
	return ..()

/// A declared slot that is sealed (slot(..., exposure = SLOT_EXPOSURE_SEALED)): what is inside lives in the holder's shell, as a pod's patient
/// does: no gas reaches them, no heat or blast crosses it (containment.md section 10). Spilled onto the floor when the holder is destroyed.
/datum/relation_definition/slot/declared/sealed
	name = "sealed slot"
	exposure = SLOT_EXPOSURE_SEALED
	reaches_mobs = TRUE
	heat_transmission = 0
	radiation_transmission = 1
	damage_transmission = list(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)



/// `accepts` is a type, a list of types, requirements, or any mix: the types are a type-list check (accepts_type), the requirements a compiled plan
/// (accepts_plan); both must pass.
/datum/relation_definition/slot/declared/set_declared_accepts(accepts /*: path */)
	var/list/types /*: list(path) */ = list()
	var/list/reqs /*: list(/datum/entry/part/req) */ = list()
	for(var/part in entry_flatten(list(accepts)))
		if(istype(part, /datum/entry/part/req))
			reqs += part
		else if(ispath(part))
			types += part
		else
			CRASH("slot accepts takes types and requirements, got [part]")
	accepts_type = length(types) ? types : null
	accepts_planned = TRUE
	accepts_plan = length(reqs) ? acceptance_compile(list(acceptance(slot_id, reqs, mode = ACCEPTANCE_REPLACE))) : null

/datum/relation_definition/slot/declared/set_declared_fits(fits)
	var/list/reqs /*: list(/datum/entry/part/req) */ = list()
	for(var/part in entry_flatten(list(fits)))
		if(!istype(part, /datum/entry/part/req))
			CRASH("slot fits takes requirements, got [part]")
		reqs += part
	fits_planned = TRUE
	fits_plan = length(reqs) ? acceptance_compile(list(acceptance(slot_id, reqs, mode = ACCEPTANCE_REPLACE))) : null

/proc/declared_slot_type_refusal(accepts_type /*: path */, atom/movable/thing) as text
	// A declared slot accepts either one type or a list of types.
	if(accepts_type && !(islist(accepts_type) ? is_type_in_list(thing, accepts_type) : istype(thing, accepts_type)))
		return "\The [thing] doesn't go there."
	return null

/proc/containment_slot_factory() as /datum/containment_slot_factory
	if(!GLOB.containment_slot_factory)
		GLOB.containment_slot_factory = new /datum/containment_slot_factory
	return GLOB.containment_slot_factory

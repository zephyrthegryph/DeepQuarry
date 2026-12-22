// Bulk heat-body binds (doc/rewrite/init_and_turfs.md sec 4.6).
//
// create_heat_body() used to make one Rust call per body, because every caller
// uses the handle at once (keep, power, couple, set a temperature). Inside a
// bind scope -- heat_bind_begin()/_end(), opened around each map-load batch
// by SSatoms.InitializeAtoms() -- it instead:
//
//   1. takes a pre-reserved handle from a pool filled by one
//      vg heat_body_reserve(n) call. The handle is a live, kept, inert Rust body
//      at once, so every write works on it immediately;
//   2. queues the real configuration (capacity, temperature, environment,
//      keep) and configures every queued body in one heat_body_configure_list()
//      call when the scope ends.
//
// Handle-validity invariants (tested in verdigris/ffi/src/heat.rs and
// code/tests/unit_tests/boot_bind_tests.dm):
//   - a reserved handle resolves to a live body from the moment it is taken;
//   - the configure never undoes a write made in between (temperature set,
//     slot 0 coupled, keep changed, heat added: see heat.rs `Reserved`);
//   - a pending body is configured before anything reads it:
//     resolve_heat_body() runs at every DM read site (get_temperature(),
//     heat_capacity_changed(), heat_recouple(), watch registration);
//   - a body released while pending leaves the queue (drop_heat_body()),
//     and the configure skips handles that are no longer reserved, so a stale
//     handle is never configured into someone else's body;
//   - handles left in the pool when the outermost scope ends are released.

/// Open bind scopes; create_heat_body() reserves while > 0.
GLOBAL_VAR_INIT(heat_bind_depth, 0) //: num|null
/// Atom handle (handle_of) -> its queued configure args (`handle, capacity, temperature, kind, target, conductance, keep`).
GLOBAL_ALIST_EMPTY(heat_bind_pending) //: alist(num|text = tuple(num, num, num, num, num, num, num))
/// Reserved handles not yet handed out.
GLOBAL_LIST_EMPTY(heat_body_pool) //: list(num)
/// Diagnostics: bodies configured by bulk flushes, and flush calls.
GLOBAL_VAR_INIT(heat_bind_configured, 0) //: num|null
GLOBAL_VAR_INIT(heat_bind_flushes, 0) //: num|null

/// How many handles one reserve call asks for.
#define HEAT_RESERVE_CHUNK 64

/// Configures `A`'s pending heat body now if it has one (every read site calls this first).
/// Bodies are queued only inside a bind scope (heat_bind_depth), so outside one nothing is pending; inside one the lookup is a single alist read.
/// Never length(GLOB.heat_bind_pending): an alist's length counts its keys, and a map load queues every body.
#define HEAT_BODY_RESOLVE(A) if(GLOB.heat_bind_depth && GLOB.heat_bind_pending[entity_handle_of(A)]) { heat_bind_flush(list(A)) }

/proc/heat_bind_begin() as null
	GLOB.heat_bind_depth++

/// Closes a scope; the outermost one configures everything queued and returns the pool.
/proc/heat_bind_end() as null
	if(GLOB.heat_bind_depth <= 0)
		stack_trace("heat_bind_end() without a matching heat_bind_begin(): a scope was closed twice")
		return
	GLOB.heat_bind_depth--
	if(GLOB.heat_bind_depth)
		return
	heat_bind_flush()
	var/list/pool /*: list(num) */ = GLOB.heat_body_pool
	if(length(pool))
		heat_drop_log(vg_heat_body_drop_list(pool.Copy()))
		pool.Cut()

/// A reserved handle from the pool (refilled in one call), or null if Rust refused.
/proc/heat_body_take() as num
	var/list/pool /*: list(num) */ = GLOB.heat_body_pool
	if(!length(pool))
		var/list/fresh /*: list(num) */ = vg_heat_body_reserve(HEAT_RESERVE_CHUNK)
		if(!length(fresh))
			return null
		pool += fresh
	. = pool[length(pool)]
	pool.len--

/// Queues `A`'s body configuration and returns its reserved handle (null: bind now instead).
/proc/heat_body_reserve_for(atom/A, capacity, temperature as num, kind, target, conductance as num, keep as num) as num
	var/handle = heat_body_take()
	if(isnull(handle))
		return null
	GLOB.heat_bind_pending[handle_of(A)] = list(handle, capacity, temperature, kind, target, conductance, keep ? TRUE : FALSE)
	return handle

/// Configures the pending bodies of `atoms` (default: all) in one Rust call, then runs
/// each one's heat_body_created() (watch relinks, rule subscriptions).
/proc/heat_bind_flush(list/atoms /*: list(/atom) */) as null
	var/alist/pending = GLOB.heat_bind_pending
	var/list/which
	if(atoms)
		which = list()
		for(var/atom/want as anything in atoms)
			var/want_h = entity_handle_of(want)
			if(want_h)
				which += want_h
	else
		which = list()
		for(var/queued in pending)
			which += queued
	var/list/configure_args = list()
	var/list/done /*: list(/atom) */ = list()
	for(var/h in which)
		var/list/spec = pending[h]
		if(!spec)
			continue
		pending -= h
		// An entry whose atom no longer resolves is dropped.
		var/atom/A = handle_get(h)
		if(!A)
			continue
		// Released or replaced while pending: nothing to configure.
		if(A.heat_body != spec[1])
			continue
		configure_args += spec
		done += A
	if(!length(configure_args))
		return
	GLOB.heat_bind_flushes++
	GLOB.heat_bind_configured += vg_heat_body_configure_list(configure_args)
	for(var/atom/A as anything in done)
		A.heat_body_created()

/// `A`'s heat body is leaving: it is no longer pending.
/proc/heat_bind_forget(atom/A) as null
	if(GLOB.heat_bind_depth)
		GLOB.heat_bind_pending?.Remove(entity_handle_of(A))

/// The boot DAG (doc/rewrite/kernel.md sec 1.5). Nodes are systems; a system's `needs` names other systems by typepath.
/// Ordering is boot_dependency_order() (boot_dependencies.dm), which keeps the old newest-ready tie-break, so a system
/// that needs system X boots directly after X.

/// The systems the boot DAG initializes, in a stable order.
/proc/kernel_boot_systems() as /list /*returns: list(/datum/system)*/
	. = list()
	for(var/datum/system/S as anything in kernel_systems())
		if(S.boots_in_dag())
			. += S
	// The sorter pops the newest ready node, so the reversed list boots siblings in registry order.
	reverse_range(.)

/// Resolves every system's `needs` into system instances. `type_to_node` maps a typepath to the system that is that type.
/// A need that names no system is appended to `errors` and dropped.
/// Returns system -> list of nodes it must follow.
/proc/kernel_system_deps(list/systems /*: list(/datum/system) */, list/type_to_node /*: list(path = /datum/system) */, list/errors /*: list(text) */) as /list /*returns: list(/datum/system = list(/datum/system))*/
	. = list()
	for(var/datum/system/S as anything in systems)
		var/list/resolved /*: list(/datum/system) */ = list()
		for(var/need in S.needs)
			var/node = type_to_node[need]
			if(!node)
				errors += "[S.type] needs [need], which is not a boot node"
				continue
			resolved += node
		.[S] = resolved
	return .

/// The init stage a system boots in: the latest stage among its needs and its own `init_stage`.
/proc/kernel_system_stage(datum/system/S, list/deps) as num
	. = S.init_stage
	for(var/datum/system/need as anything in deps[S])
		. = max(., kernel_system_stage(need, deps))
	return .

/// Boots one system: its initialize(), timed and logged. A system already initialized (a hand boot got
/// there first, or a lazy first use) is left alone.
/proc/kernel_boot_system(datum/system/S) as null
	if(S.initialized)
		return
	rustg_time_reset(KERNEL_INIT_TIMER_KEY)
	// The system's declared work (every() in reactions()) registers with the kernel as its reaction table is built.
	rx_table_of(S)
	// A throw out of initialize() is a boot failure: reported as a runtime (the boot gate counts it) and named in
	// GLOB.boot_system_failures, and the boot goes on with the next system rather than aborting the whole DAG.
	try
		S.initialize()
	catch(var/exception/init_e)
		LAZYADD(GLOB.boot_system_failures, "[S.name]: [init_e.name]")
		report_caught_exception(init_e, "system [S.name] initialize")
	S.initialized = TRUE
	var/ms = rustg_time_milliseconds(KERNEL_INIT_TIMER_KEY)
	S.init_time_ms = ms
#ifdef BENCHMARK
	benchmark_rust_mark("init [S.name]")
#endif
	feedback_set_details("subsystem_initialize", "[ms] [S.name]")
	log_world("System [S.name] initialized in [round(ms / 1000, 0.01)]s.")
	// A slow system is worth a line in the round's debug chat.
	if(ms >= 1000)
		to_chat(world, span_boldannounce("Initialized [S.name] within [round(ms / 1000, 0.01)] seconds!"), MESSAGE_TYPE_DEBUG)

/// Runs the bulk first-evaluation pass of every system, after the whole DAG has initialized.
/proc/kernel_members_ready() as null
	for(var/datum/system/S as anything in kernel_systems())
		S.kernel_members_ready()

/// The registered systems, in registry order. Systems already created only: nothing here instantiates.
/proc/kernel_pure_systems() as /list /*returns: list(/datum/system)*/
	. = list()
	var/list/table = system_table()
	for(var/path in table)
		. += table[path]

/// Server shutdown: on_shutdown() of each one that booted, in reverse registry order.
/proc/kernel_shutdown_systems() as null
	var/list/systems = kernel_pure_systems()
	reverse_range(systems)
	for(var/datum/system/S as anything in systems)
		if(S.initialized)
			log_world("Shutting down [S.name] system...")
			S.on_shutdown()

/// Creates every pure system, so the SS<X> globals (SYSTEM_DEF) exist before anything reads them. Called once the GLOB is up
/// (Kernel.preboot); creating a system twice is harmless, the registry keeps the first.
/proc/kernel_create_systems() as null
	for(var/path /*: path /datum/system */ in subtypesof(/datum/system))
		if(system_instantiable(path) && !system_lazy_only(path))
			system(path)

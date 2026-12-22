// Boot phase timers: wall-clock microseconds of the steps one atom's init is made of, summed over the whole map load and printed to the
// init log ("Atoms boot phase: ..."). Debug tracing, off unless the world starts with `-params boot_phase_timers=1`
// (WORLD_PARAMS=boot_phase_timers=1 for a build target); off costs one global read per phase. A phase is inclusive: it contains
// the phases and the nested atom inits it triggers, so the rows overlap and do not add up to the total.
#define BOOT_PHASE_CLOCK "boot_phase_clock"
#define BOOT_PHASE_BEGIN(v) var/v = GLOB?.boot_phase_on ? rustg_time_microseconds(BOOT_PHASE_CLOCK) : null
#define BOOT_PHASE_END(v, phase, A) if(!isnull(v)) boot_phase_add(phase, rustg_time_microseconds(BOOT_PHASE_CLOCK) - v, A)
/// The clock of the boot split (`Atoms boot split:`, code/engine/kernel/boot_phase.dm): always on during the boot map load, a few reads in all.
#define ATOMS_SPLIT_CLOCK "atoms_boot_split"
/// " (space)", " (turf)", " (mob)" or " (obj)": a phase row per kind of atom, for the steps that run on every atom.
#define BOOT_KIND(A) boot_kind(A)
/// Counts one occurrence of `what` (a text built only while the timers run) for the report's "counted" row.
#define BOOT_PHASE_COUNT(what) if(GLOB?.boot_phase_on) GLOB.boot_phase_counts[what]++
/// TRUE when a bench build asked for the old per-instance starting lists (`--arg=cow_lists_eager=1`, GLOB.cow_lists_eager in code/engine/kernel/boot_phase.dm); FALSE outside BENCHMARK.
#if defined(BENCHMARK)
#define COW_LISTS_EAGER (GLOB.cow_lists_eager)
#else
#define COW_LISTS_EAGER FALSE
#endif

/// The stages of the atoms system's table warm-up job (SSatoms table_warm_step(), code/world/systems/atoms.dm): the baked tables read,
/// then the atom types' static tables, then the read tables' memos.
#define TABLE_WARM_READS 1
#define TABLE_WARM_STATICS 2
#define TABLE_WARM_MEMOS 3

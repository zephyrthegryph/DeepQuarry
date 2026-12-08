// CTOR_* bits of a construction plan (code/engine/declare/ctor_plan.dm).
/// Has owns_*(early = TRUE) starting occupants (own_table.early_vars).
#define CTOR_EARLY_STARTS (1<<0)
/// Declares a param(early = TRUE) (lifeform_plan.param_early).
#define CTOR_PARAM_EARLY (1<<1)
/// Declares a setup(early = TRUE) (lifeform_plan.setup_rows_early).
#define CTOR_SETUP_EARLY (1<<2)
/// On the init_from_table path (GLOB.init_from_table_types).
#define CTOR_FROM_TABLE (1<<3)
/// A map resolver (map_resolver_info_of()).
#define CTOR_RESOLVER (1<<4)
/// engine_holder_preinit() has work (own_table.engine_hooks & ENGINE_HOOK_PREINIT).
#define CTOR_PREINIT (1<<5)
/// Has starting occupants (own_table.start_vars).
#define CTOR_STARTS (1<<6)
/// Its lifecycle declarations have init work (gas).
#define CTOR_DECLS_INIT (1<<7)
/// engine_holder_init() has work (own_table.engine_hooks & ENGINE_HOOK_INIT).
#define CTOR_ENGINE_INIT (1<<8)
/// Declares per-instance every() work (rx_type_enrols()).
#define CTOR_ENROLS (1<<9)
/// engine_holder_init()'s only work is noting the setup() rows (the init plan's one step is the lifecycle forms, and their only init form is plain
/// setup rows): caps_init() skips the engine init and InitAtom() runs the rows itself, without setup_pending.
#define CTOR_SETUP_ONLY (1<<11)
/// The type's materialize work (atom_type_table() & TYPE_TABLE_MATERIALIZE_WORK) is worked out: CTOR_MATERIALIZE_WORK holds the answer. Filled by
/// InitAtom() (code/world/systems/atoms_init.dm, ctor_materialize_work()), which may read the world model's table; the engine may not.
#define CTOR_MATERIALIZE_KNOWN (1<<12)
/// The type has on_materialize() work: registries, rules, the scheduler or materialize declarations.
#define CTOR_MATERIALIZE_WORK (1<<13)
/// A map-loaded instance (one argument, no mapper colour) needs of InitAtom() only what InitAtomInert() does (code/world/systems/atoms_init.dm): its
/// setup(early = TRUE) rows, the table_initialize() chain, its plain setup() rows (CTOR_SETUP_ONLY), the construction flags, materializing and the
/// location's notice. On the init_from_table path, and none of CTOR_EARLY_STARTS, CTOR_PARAM_EARLY, CTOR_RESOLVER, or engine init work beyond the
/// setup rows (which is what notes setup_pending, keeps_if, param drops and after_init rows on an instance). CreateAtoms() takes InitAtomInert() for it.
#define CTOR_INERT (1<<14)
/// Set on every built plan, so a plan with no other fact is still told from "not built".
#define CTOR_PLANNED (1<<10)
/// The CTOR_* bits of `D` when it is the atom whose Initialize() chain InitAtom() is running, else 0 (the caller takes its old path).
#define CTOR_PLAN_FOR(D) ((ctor_plan_current && (D) == GLOB.atom_initializing) ? ctor_plan_current : 0)

// Proc-ref slots and the calls planned from them (runtime/docs/typed_contracts.md section 9, change 9).

/// Opens a proc's body: its parameter `param` is a proc-ref slot. Every call of the proc passes a PROC_REF() / TYPE_PROC_REF() literal, null,
/// or a proc-ref slot of the calling proc itself; the `proc_slots` lint proves it (no ALLOW, no run-time check). Expands to nothing.
#define PROC_SLOT(param)

/// `call(target, name)` by a name a plan row read from a proc-ref slot (setup()'s handler, per_type()'s build): a proc the code names with
/// PROC_REF(), so runtime/crates/type-infer bounds it by the callable names, with no guard and no lookup per call. Only the plan
/// dispatchers write it (`open_call` rule `planned`).
#define PLANNED_CALL(target, name) call(target, name)

/// `call(path)`: PLANNED_CALL() for a global proc held in a proc-ref slot (safe_call()'s GLOBAL_PROC_REF()). The same rules.
#define PLANNED_CALL_GLOBAL(path) call(path)

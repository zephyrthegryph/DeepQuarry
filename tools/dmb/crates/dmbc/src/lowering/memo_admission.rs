//! Consuming admission result; only misses own a pending cold producer.
use super::*;
#[cfg(test)]
#[path = "memo_admission_tests.rs"]
mod tests;
pub(in crate::lowering) enum Admission<'a> {
    Admitted(CompletedInput),
    NeedsLowering(Box<dyn FnOnce() -> Result<CompletedInput, Vec<LoweringDiagnostic>> + Send + 'a>),
}
impl Admission<'_> {
    pub(in crate::lowering) fn finish(self) -> Result<CompletedInput, Vec<LoweringDiagnostic>> {
        match self {
            Self::Admitted(input) => Ok(input),
            Self::NeedsLowering(produce) => produce(),
        }
    }
}

/// Admission and production share the existing bracketed executor and retain source positions.
/// A panicked phase leaves an empty slot for the caller's ordinary diagnostic.
pub(in crate::lowering) fn map_stage<I: Sync, O: Send>(
    executor: &dm_exec::BuildExecutor,
    inputs: &[I],
    chunk: usize,
    map: &(impl Fn(&I) -> O + Sync),
) -> Vec<Option<O>> {
    use rayon::prelude::*;
    // Indexed collection writes results in input order. Split even the
    // final expensive range without a result mutex or a second worker pass.
    executor.install(|| {
        inputs.par_iter().with_max_len(chunk.clamp(1, 256))
            .map(|input| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| map(input))).ok())
            .collect()
    })
}
#[cfg(test)]
pub(in crate::lowering) fn lower_one_input<'frontend, R: Resolver, P: AbiPolicy>(
    frontend: &'frontend ColdFrontend,
    body: &BodyOccurrence,
    host: &R,
    request_admission: Option<&symbolic_input::RequestAdmission<'_, R>>,
    policy: &P,
    startup: Option<&crate::startup::CapturedStartup<'frontend>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    bodies: &dm_tree::frontend::BodyArena<'frontend>,
    symbolic: bool,
    capture_references: bool,
    selections_only: bool,
    disk_replay_bindings: Option<DiskReplayBindings<'_>>,
    prepared_body: Option<&PreparedBody<'frontend>>,
) -> Result<CompletedInput, Vec<LoweringDiagnostic>> {
    super::admit_one_input(
        frontend,
        body,
        host,
        request_admission,
        None,
        None,
        policy,
        startup,
        memo,
        bodies,
        symbolic,
        capture_references,
        selections_only,
        disk_replay_bindings,
        prepared_body,
    )
    .and_then(Admission::finish)
}

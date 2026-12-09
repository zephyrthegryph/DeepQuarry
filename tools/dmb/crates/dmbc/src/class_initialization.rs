//! Admission of classified defaults against their exact captured source ledger.
//! Runtime code coverage is checked before any default records are written.
use crate::{
    initializer_policy::{ClassifiedInitializers, DefaultValue},
    symbolic::FrozenBatch,
};
use dm_ir::InitializerTarget;
use dm_link::InitializerIdentity;
use dm_tree::{initializers::InitializerPlan, OccurrenceId};
use std::collections::HashSet;

pub struct CapturedDefault {
    pub origin_kind: dm_tree::initializers::InitializerOriginKind,
    pub source_ordinal: usize,
    pub occurrence: OccurrenceId,
    pub value: DefaultValue,
    pub runtime: bool,
    pub initializer: InitializerIdentity,
}
pub struct DefaultLedger {
    pub tree_identity: u128,
    pub source_identity: u128,
    pub defaults: Vec<CapturedDefault>,
}
/// Current request-only admission view; never a retained semantic artifact.
pub(crate) struct BorrowedDefault<'a> {
    pub origin_kind: dm_tree::initializers::InitializerOriginKind,
    pub source_ordinal: usize,
    pub occurrence: OccurrenceId,
    pub value: &'a DefaultValue,
    pub runtime: bool,
    pub initializer: InitializerIdentity,
}
fn validate_presence(
    plan: &InitializerPlan,
    classified: &ClassifiedInitializers,
    presence: &crate::initializer_lowering::DeclarationPresence,
) -> Result<(), String> {
    let write = plan
        .writes
        .get(presence.source_ordinal())
        .ok_or("declaration presence source absent")?;
    if !matches!(write.target, InitializerTarget::Instance { receiver_owner, .. } if receiver_owner == presence.owner())
        || write.source_site != dm_ir::InitializerSite::Declaration
        || !matches!(write.value, dm_ir::InitializerValue::NoAuthoredValue)
        || !write
            .declared_array
            .as_ref()
            .is_some_and(|array| array.dimensions.len() == 1 && array.dimensions[0].is_none())
        || !classified.writes.get(presence.classified_ordinal()).is_some_and(|fact| {
            fact.source_ordinal == presence.source_ordinal()
                && fact.write == *write
                && fact.phase.is_none()
        })
    {
        return Err("declaration presence differs from captured current field".into());
    }
    Ok(())
}
pub(crate) fn admit_lowered_borrowed<'a>(
    plan: &InitializerPlan,
    classified: &'a ClassifiedInitializers,
    units: &[crate::initializer_lowering::LoweredInitializerUnit],
) -> Result<Vec<BorrowedDefault<'a>>, String> {
    for unit in units {
        if let Some(presence) = &unit.declaration_presence {
            validate_presence(plan, classified, presence)?;
        }
    }
    admit_coverage_with(
        plan,
        classified,
        units.iter().map(|unit| {
            (
                match unit.scope {
                    dm_ir::InitializerScope::Global => InitializerIdentity::Global,
                    dm_ir::InitializerScope::Instance(owner) => InitializerIdentity::Class(owner),
                },
                unit.write_ordinals.as_slice(),
            )
        }),
        |row| row,
    )
}
pub fn admit(
    plan: &InitializerPlan,
    classified: &ClassifiedInitializers,
    batch: &FrozenBatch,
) -> Result<DefaultLedger, String> {
    for unit in &batch.initializers {
        if let crate::initialization_artifact::InitializationCoverage::DeclarationPresence(
            presence,
        ) = &unit.coverage
        {
            if unit.identity != InitializerIdentity::Class(presence.owner()) {
                return Err("declaration presence receiver differs".into());
            }
            validate_presence(plan, classified, presence)?;
        }
    }
    admit_coverage(
        plan,
        classified,
        batch
            .initializers
            .iter()
            .map(|unit| (unit.identity, unit.declaration_writes())),
    )
}
pub fn admit_lowered(
    plan: &InitializerPlan,
    classified: &ClassifiedInitializers,
    units: &[crate::initializer_lowering::LoweredInitializerUnit],
) -> Result<DefaultLedger, String> {
    for unit in units {
        if let Some(presence) = &unit.declaration_presence {
            validate_presence(plan, classified, presence)?;
        }
    }
    admit_coverage(
        plan,
        classified,
        units.iter().map(|unit| {
            (
                match unit.scope {
                    dm_ir::InitializerScope::Global => InitializerIdentity::Global,
                    dm_ir::InitializerScope::Instance(owner) => InitializerIdentity::Class(owner),
                },
                unit.write_ordinals.as_slice(),
            )
        }),
    )
}
fn admit_coverage<'a>(
    plan: &InitializerPlan,
    classified: &ClassifiedInitializers,
    units: impl IntoIterator<Item = (InitializerIdentity, &'a [usize])>,
) -> Result<DefaultLedger, String> {
    let defaults = admit_coverage_with(plan, classified, units, |row| CapturedDefault {
        origin_kind: row.origin_kind,
        source_ordinal: row.source_ordinal,
        occurrence: row.occurrence,
        value: row.value.clone(),
        runtime: row.runtime,
        initializer: row.initializer,
    })?;
    Ok(DefaultLedger {
        tree_identity: plan.source.tree.identity(),
        source_identity: plan.identity,
        defaults,
    })
}
fn admit_coverage_with<'units, 'values, T>(
    plan: &InitializerPlan,
    classified: &'values ClassifiedInitializers,
    units: impl IntoIterator<Item = (InitializerIdentity, &'units [usize])>,
    mut emit: impl FnMut(BorrowedDefault<'values>) -> T,
) -> Result<Vec<T>, String> {
    if plan.writes.len() != plan.origins.len() || classified.writes.len() != plan.writes.len() {
        return Err("classified defaults do not cover captured source ledger".into());
    }
    // Every per-write and per-occurrence set below is an array indexed by the dense ordinal or occurrence id: one slot
    // per write, no hashing or tree insertion (incremental_core.md section 23, piece 7d).
    let mut runtime: Vec<Option<InitializerIdentity>> = vec![None; plan.writes.len()];
    let mut uncovered = 0usize;
    for (identity, ordinals) in units {
        for &ordinal in ordinals {
            let Some(slot) = runtime.get_mut(ordinal) else {
                return Err("initializer artifact covers unknown source writes".into());
            };
            if slot.replace(identity).is_some() {
                return Err("runtime initializer write is covered more than once".into());
            }
            uncovered += 1;
        }
    }
    let mut seen = vec![false; plan.writes.len()];
    let mut occurrences = vec![false; plan.source.occurrences.source_order().len()];
    let mut statics = HashSet::new();
    let mut defaults = Vec::with_capacity(classified.writes.len());
    for fact in &classified.writes {
        let ordinal = fact.source_ordinal;
        if seen.get(ordinal).is_none_or(|seen| *seen) || plan.writes.get(ordinal) != Some(&fact.write) {
            return Err("classified default differs from captured authored write".into());
        }
        seen[ordinal] = true;
        let origin = plan
            .origins
            .get(ordinal)
            .ok_or("default source origin absent")?;
        let current = plan
            .source
            .occurrences
            .get(origin.occurrence)
            .ok_or("default occurrence absent")?;
        if current.provenance != origin.provenance {
            return Err("default source occurrence is stale or duplicated".into());
        }
        match &origin.kind {
            dm_tree::initializers::InitializerOriginKind::Declaration(member) => {
                if current.target != dm_tree::Target::Member(*member)
                    || occurrences
                        .get_mut(origin.occurrence.0 as usize)
                        .is_none_or(|seen| std::mem::replace(seen, true))
                {
                    return Err("default declaration occurrence is stale or duplicated".into());
                }
            }
            dm_tree::initializers::InitializerOriginKind::ProcedureStatic {
                identity,
                expanded_span,
            } => {
                let dm_tree::Target::Member(member) = current.target else {
                    return Err("procedure static is not anchored to a procedure occurrence".into());
                };
                let tree = &plan.source.tree;
                let node = tree.member(member).ok_or("static procedure missing")?;
                let owner = tree
                    .type_node(node.owner)
                    .ok_or("static procedure owner missing")?
                    .path;
                let verb = node.kind == dm_tree::MemberKind::Verb;
                let occurrence = tree
                    .override_chain(member)
                    .iter()
                    .filter(|entry| {
                        tree.member(**entry).is_some_and(|entry| {
                            entry.owner == node.owner
                                && entry.name == node.name
                                && entry.kind == node.kind
                        })
                    })
                    .count()
                    .checked_sub(1)
                    .ok_or("static procedure chain empty")?;
                if !matches!(
                    node.kind,
                    dm_tree::MemberKind::Proc | dm_tree::MemberKind::Verb
                ) || identity.procedure.owner != owner
                    || identity.procedure.name != node.name
                    || identity.procedure.verb != verb
                    || usize::try_from(identity.procedure.occurrence).ok() != Some(occurrence)
                    || expanded_span.end < expanded_span.start
                    || fact.write.target != InitializerTarget::ProcedureStatic(*identity)
                    || fact.write.lexical_procedure != Some(identity.procedure)
                    || !statics.insert(*identity)
                {
                    return Err("procedure static source identity is stale or duplicated".into());
                }
            }
        }
        let expected = match fact.write.target {
            InitializerTarget::Shared { .. } => InitializerIdentity::Global,
            InitializerTarget::ProcedureStatic(_) => InitializerIdentity::Global,
            InitializerTarget::Instance { receiver_owner, .. } => {
                InitializerIdentity::Class(receiver_owner)
            }
        };
        if fact.phase.is_some() {
            if runtime[ordinal].take() != Some(expected) || fact.runtime_value.is_none() {
                return Err(
                    "runtime default lacks matching executable initializer coverage".into(),
                );
            }
            uncovered -= 1;
        } else if runtime[ordinal].is_some() || fact.runtime_value.is_some() {
            return Err("scalar default has unexpected runtime initializer coverage".into());
        }
        defaults.push((
            ordinal,
            emit(BorrowedDefault {
                origin_kind: origin.kind,
                source_ordinal: ordinal,
                occurrence: origin.occurrence,
                value: &fact.default,
                runtime: fact.phase.is_some(),
                initializer: expected,
            }),
        ));
    }
    if uncovered != 0 {
        return Err("initializer artifact covers unknown source writes".into());
    }
    defaults.sort_by_key(|value| value.0);
    Ok(defaults.into_iter().map(|(_, value)| value).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Source;
    impl dm_preprocess::SourceProvider for Source {
        fn read(&self, _: &std::path::Path) -> Result<String, String> {
            Ok("/var/x = 3\n".into())
        }
    }
    struct Evaluator(bool);
    impl crate::initializer_policy::CapturedInitializerEvaluator for Evaluator {
        fn evaluate(
            &self,
            _: dm_ir::SymbolId,
            _: &dm_ir::SymbolicExpression,
        ) -> Result<crate::initializer_policy::Evaluation, String> {
            Ok(if self.0 {
                crate::initializer_policy::Evaluation::Runtime
            } else {
                crate::initializer_policy::Evaluation::Scalar(dm_ir::SemanticValue::NumberBits(
                    3f32.to_bits(),
                ))
            })
        }
    }
    #[test]
    fn actual_source_defaults_require_exact_identity_and_runtime_coverage() {
        let frontend = dm_tree::frontend::build(
            std::path::Path::new("project.dme"),
            &Source,
            &Default::default(),
            1,
        )
        .unwrap();
        let order: Vec<_> = (0..frontend.snapshot.occurrences.source_order().len())
            .map(|index| dm_tree::OccurrenceId(u32::try_from(index).unwrap()))
            .collect();
        let plan = dm_tree::initializers::plan(&frontend.snapshot, &order).unwrap();
        let batch = FrozenBatch {
            units: vec![],
            helpers: vec![],
            initializers: vec![],
            tables: dm_link::LinkTables::build(Default::default()).unwrap(),
        };
        let mut facts = crate::initializer_policy::classify(
            &plan.writes,
            frontend.snapshot.tree.symbols(),
            &Evaluator(false),
        )
        .unwrap();
        let ledger = admit(&plan, &facts, &batch).unwrap();
        assert_eq!(ledger.defaults.len(), 1);
        assert_eq!(ledger.defaults[0].occurrence, plan.origins[0].occurrence);
        let borrowed = admit_lowered_borrowed(&plan, &facts, &[]).unwrap();
        assert_eq!(borrowed.len(), ledger.defaults.len());
        assert_eq!(borrowed[0].value, &ledger.defaults[0].value);
        assert!(std::ptr::eq(borrowed[0].value, &facts.writes[0].default));
        assert_eq!(borrowed[0].occurrence, ledger.defaults[0].occurrence);
        drop(borrowed);
        facts.writes[0].source_ordinal = usize::MAX;
        assert!(admit(&plan, &facts, &batch).is_err());
        assert!(admit_lowered_borrowed(&plan, &facts, &[]).is_err());
        let runtime = crate::initializer_policy::classify(
            &plan.writes,
            frontend.snapshot.tree.symbols(),
            &Evaluator(true),
        )
        .unwrap();
        assert!(admit(&plan, &runtime, &batch).is_err());
    }
}

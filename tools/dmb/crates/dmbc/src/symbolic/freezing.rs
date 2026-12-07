//! Admission of exact typed relocations before shared direct encoding.
use super::*;
/// The source references a unit may name without admitting them itself: the current source types and the effective
/// callable units. The lowering roster holds them as a set; link setup as one sorted list (`SortedLicenses`), built by
/// one sort instead of 180k tree inserts.
pub trait SourceLicenses: Sync {
    fn licenses(&self, reference: &SymRef) -> bool;
}
impl SourceLicenses for std::collections::BTreeSet<SymRef> {
    fn licenses(&self, reference: &SymRef) -> bool {
        self.contains(reference)
    }
}
/// Sorted and free of duplicates (`SortedLicenses::new`).
pub(crate) struct SortedLicenses(Vec<SymRef>);
impl SortedLicenses {
    pub(crate) fn new(mut references: Vec<SymRef>) -> Self {
        references.sort_unstable();
        references.dedup();
        Self(references)
    }
    /// The same set from two runs, `references[..split]` and the rest, each usually already ascending (the inventory's types in
    /// key order, the units in identity order): a run that is sorted is merged in one pass, otherwise the whole is sorted.
    /// `verify` (`DMB_LINK_VERIFY=1`) also sorts and compares.
    pub(crate) fn from_runs(references: Vec<SymRef>, split: usize, verify: bool) -> Self {
        let (head, tail) = references.split_at(split.min(references.len()));
        let merged = if head.is_sorted() && tail.is_sorted() {
            let mut merged = Vec::with_capacity(references.len());
            let (mut a, mut b) = (head.iter().peekable(), tail.iter().peekable());
            loop {
                let next = match (a.peek(), b.peek()) {
                    (Some(x), Some(y)) if x <= y => a.next(),
                    (Some(_), Some(_)) => b.next(),
                    (Some(_), None) => a.next(),
                    (None, Some(_)) => b.next(),
                    (None, None) => break,
                };
                let next = *next.expect("peeked");
                if merged.last() != Some(&next) {
                    merged.push(next);
                }
            }
            Some(merged)
        } else {
            None
        };
        match merged {
            Some(merged) => {
                if verify {
                    let expected = Self::new(references);
                    if expected.0 != merged {
                        crate::daemon_eprintln!("native link verify: license runs merge MISMATCH");
                    }
                }
                Self(merged)
            }
            None => Self::new(references),
        }
    }
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}
impl SourceLicenses for SortedLicenses {
    fn licenses(&self, reference: &SymRef) -> bool {
        self.0.binary_search(reference).is_ok()
    }
}
pub(super) fn admit_artifact_to_sink(
    code: &dm_codegen_byond::lower_resolver::ResolverProc,
    identity: UnitIdentity,
    source_bindings: &dyn SourceLicenses,
    external: &ReferenceBindings,
    sink: &mut dyn InventorySink,
) -> Result<(), IntegrationError> {
    let mut admitted = std::collections::BTreeSet::new();
    for payload in &code.procedure.strings {
        if SymbolId::of_bytes(&payload.bytes) != payload.id {
            return Err(IntegrationError::MissingSpelling(payload.id));
        }
        admitted.insert(SymRef::String(payload.id));
        sink.string(payload.id, &payload.bytes);
    }
    for (reference, identity) in &code.procedure_statics {
        if *reference != SymRef::ProcedureStatic(*identity) {
            return Err(IntegrationError::ConflictingBinding(*reference));
        }
        admitted.insert(*reference);
    }
    for (reference, value) in &code.procedure_values {
        let expected = unit_reference(UnitIdentity {
            owner: value.owner,
            name: value.name,
            namespace: if value.verb {
                Namespace::Verb
            } else {
                Namespace::Proc
            },
            occurrence: value.occurrence,
        });
        if *reference != expected {
            return Err(IntegrationError::ConflictingBinding(*reference));
        }
        admitted.insert(*reference);
    }
    for (reference, slot) in &code.slots {
        if *reference != SymRef::VariableSlot(slot.symbol) {
            return Err(IntegrationError::ConflictingBinding(*reference));
        }
        admitted.insert(*reference);
        sink.slot(SlotAlias {
            symbol: slot.symbol,
            owner: slot.owner,
            name: slot.name,
        });
    }
    for (reference, captured) in &code.modified_instances {
        if *reference != SymRef::Instance(SymbolId::of(&captured.descriptor.alias())) {
            return Err(IntegrationError::InvalidInitializer(
                "modified descriptor identity differs from exact content".into(),
            ));
        }
        admitted.insert(*reference);
    }
    for (alias, instance) in &code.instances {
        if *alias != instance.alias {
            return Err(IntegrationError::InvalidInitializer(
                "instance alias differs from resolver tuple".into(),
            ));
        }
        admitted.insert(SymRef::Instance(instance.alias));
    }
    for content in code.resources.values() {
        admitted.insert(SymRef::Resource(*content));
    }
    admitted.insert(SymRef::BuiltinGlobalVars);
    let mut unlicensed = None;
    code.procedure.code.for_each_reference(|reference| {
        if matches!(reference, SymRef::SourceFile(_) | SymRef::SourceLine(_)) {
            return;
        }
        if !admitted.contains(&reference)
            && !source_bindings.licenses(&reference)
            && !external.references.contains(&reference)
        {
            unlicensed.get_or_insert(reference);
        }
    });
    if let Some(reference) = unlicensed {
        return Err(IntegrationError::Freeze {
            unit: identity,
            message: format!("uncaptured semantic reference {reference:?}"),
        });
    }
    Ok(())
}

pub(super) fn encode_admitted(
    code: &dm_codegen_byond::lower_resolver::ResolverProc,
    identity: UnitIdentity,
    freeze_detail: bool,
) -> Result<FrozenProc, IntegrationError> {
    freeze_proc_observed(&code.procedure.code, |stage| {
        freeze_detail.then(|| {
            dm_profile::item(match stage {
                FreezeStage::Encoding => "freeze.encoding",
                FreezeStage::DecodeValidation => "freeze.decode_validation",
                FreezeStage::SymbolicConstruction => "freeze.symbolic_construction",
                FreezeStage::SiteValidation => "freeze.site_validation",
            })
        })
    })
    .map_err(|error| IntegrationError::Freeze {
        unit: identity,
        message: error.to_string(),
    })
}

pub(super) fn freeze_artifact_to_sink(
    code: &dm_codegen_byond::lower_resolver::ResolverProc,
    identity: UnitIdentity,
    source_bindings: &dyn SourceLicenses,
    external: &ReferenceBindings,
    sink: &mut dyn InventorySink,
    freeze_detail: bool,
) -> Result<FrozenProc, IntegrationError> {
    admit_artifact_to_sink(code, identity, source_bindings, external, sink)?;
    encode_admitted(code, identity, freeze_detail)
}

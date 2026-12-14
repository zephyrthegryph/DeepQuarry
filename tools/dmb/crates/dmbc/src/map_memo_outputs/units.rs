//! Per-unit programs in the existing map output store. Full canonical inputs,
//! exact current expression bytes and ordinary resolver receipts admit reuse.
use super::*;
use crate::debug_sources::{DebugOriginProvider, DebugOrigins};
use crate::map_initializers::Unit;
use crate::modified_initializers::ExpressionRecipe;
use dm_codegen_byond::lower_resolver::ResolverProc;
use dm_codegen_byond::DebugSourceProvider;
use dm_ir::{SymRef, SymbolTable};

// Unit admission feeds a surrounding bundle recorder. Replaying each accepted
// edge preserves that bundle's complete dependency ledger even with versions.
struct Replay<'a, R>(&'a R);
impl<R: Resolver> Resolver for Replay<'_, R> {
    fn resolve(&self, query: dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning {
        self.0.resolve(query)
    }
}

/// A reused map unit: its code, current debug origins and, when the code is the retained object itself, the owner of its
/// frozen link contribution.
pub(crate) type MapUnitHit = Option<(
    crate::InitializerCode,
    Arc<DebugOrigins>,
    Option<Arc<crate::symbolic::InitializerEncoding>>,
)>;
pub(crate) const PREFIX: &[u8] = b"dmbc-map-unit-resident-v3-current-reflective-namespace\0";
#[derive(Clone, Copy)]
pub(crate) enum Site {
    Entry,
    Value { assignment: usize, offset: usize },
}
impl Site {
    pub(crate) fn capture(unit: &Unit, entry: usize, offset: usize) -> Option<Self> {
        if offset == entry {
            return Some(Self::Entry);
        }
        let mut matches = unit
            .origins
            .iter()
            .enumerate()
            .filter_map(|(assignment, origin)| {
                let span = origin.span.value_span;
                (offset >= span.start && offset <= span.end).then_some(Self::Value {
                    assignment,
                    offset: offset.saturating_sub(span.start),
                })
            });
        let site = matches.next()?;
        matches.next().is_none().then_some(site)
    }
    fn bind(self, unit: &Unit, entry: usize) -> Option<usize> {
        match self {
            Self::Entry => Some(entry),
            Self::Value { assignment, offset } => {
                let span = unit.origins.get(assignment)?.span.value_span;
                (offset <= span.end.checked_sub(span.start)?)
                    .then(|| span.start.checked_add(offset))
                    .flatten()
            }
        }
    }
}
pub(in crate::map_memo) struct RetainedUnit {
    code: crate::InitializerCode,
    /// The unit's frozen link contribution owner, shared by every request that reuses `code` unchanged (a unit with no
    /// modified-instance recipes): the link session then sees the same contribution and keeps the initializer clean
    /// (doc `incremental_core.md` section 12, slice a). A unit with recipes gets a new code object per request and none.
    encoding: Option<Arc<crate::symbolic::InitializerEncoding>>,
    sites: Vec<Site>,
    recipes: Vec<ExpressionRecipe>,
    root_indexes: Vec<usize>,
    references: Vec<SymRef>,
    /// The code the last request issued for `recipes`, with the owner of its frozen link contribution. A request whose
    /// reissued captures equal those takes that code object (early cutoff), so its link contributor and image stay
    /// clean instead of being frozen and bound again (doc `incremental_core.md` piece 16).
    reissued: std::sync::Mutex<Option<Reissued>>,
}
struct Reissued {
    captured: std::collections::BTreeMap<SymRef, dm_codegen_byond::lower_resolver::CapturedModifiedInstance>,
    code: crate::InitializerCode,
    encoding: Arc<crate::symbolic::InitializerEncoding>,
}
/// Two issues of a unit's modified-instance captures are the same value: every field a consumer reads, positions included.
fn same_captures(
    left: &std::collections::BTreeMap<SymRef, dm_codegen_byond::lower_resolver::CapturedModifiedInstance>,
    right: &std::collections::BTreeMap<SymRef, dm_codegen_byond::lower_resolver::CapturedModifiedInstance>,
) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|((left_key, left), (right_key, right))| {
            left_key == right_key
                && left.descriptor == right.descriptor
                && left.descriptor.runtime_type() == right.descriptor.runtime_type()
                && left.descriptor.lexical_owner() == right.descriptor.lexical_owner()
                && left.descriptor.resource_context() == right.descriptor.resource_context()
                && left.descriptor.resources() == right.descriptor.resources()
                && left.descriptor.fields() == right.descriptor.fields()
                && left.field_origins == right.field_origins
                && left.origin == right.origin
                && left.source_span == right.source_span
        })
}

impl MapMemo {
    pub(crate) fn map_unit_key(
        &self,
        unit: &Unit,
        maps: &[MapPlan],
        context: Option<u128>,
    ) -> Option<Arc<[u8]>> {
        let mut key = PREFIX.to_vec();
        key.extend_from_slice(&self.policy.to_le_bytes());
        key.push(u8::from(context.is_some()));
        if let Some(context) = context {
            key.extend_from_slice(&context.to_le_bytes());
        }
        frame(&mut key, &unit.canonical_bytes());
        if unit.assignments.len() != unit.origins.len() {
            return None;
        }
        for origin in unit.origins.iter() {
            let map = maps.get(origin.atom.map)?;
            let text = map.captured.source.get(origin.span.value_span.range())?;
            frame(&mut key, text.as_bytes());
        }
        Some(key.into())
    }
    pub(crate) fn map_unit<R: Resolver>(
        &self,
        key: &Arc<[u8]>,
        unit: &Unit,
        maps: &[MapPlan],
        entry: usize,
        origins: &(impl DebugOriginProvider + DebugSourceProvider),
        symbols: &SymbolTable,
        host: &R,
        fresh: impl FnOnce() -> Result<
            (
                ResolverProc,
                Arc<DebugOrigins>,
                Vec<crate::lowering_memo::ResolverRead>,
            ),
            String,
        >,
    ) -> Result<MapUnitHit, String> {
        let verify = self.verification.select();
        let Some((code, debug, original, encoding)) =
            self.admitted_map_unit(key, unit, maps, entry, origins, symbols, host, verify)
        else {
            return Ok(None);
        };
        if let Some(original) = original {
            self.verify_map_unit(&code, &debug, &original, fresh)?;
        }
        self.counts.unit_hits.fetch_add(1, Ordering::Relaxed);
        Ok(Some((code, debug, encoding)))
    }
    fn admitted_map_unit<R: Resolver>(
        &self,
        key: &Arc<[u8]>,
        unit: &Unit,
        maps: &[MapPlan],
        entry: usize,
        origins: &(impl DebugOriginProvider + DebugSourceProvider),
        symbols: &SymbolTable,
        host: &R,
        verify: bool,
    ) -> Option<(
        crate::InitializerCode,
        Arc<DebugOrigins>,
        Option<Vec<crate::lowering_memo::ResolverRead>>,
        Option<Arc<crate::symbolic::InitializerEncoding>>,
    )> {
        self.pending_maps.as_ref()?;
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outputs
            .push(key.clone());
        let hit = self
            .with_pending_maps(|leases| {
                let mut accept =
                    |value: &Arc<MapOutputs>| matches!(value.as_ref(), MapOutputs::Unit(_));
                if verify {
                    leases
                        .outputs
                        .visit_explained_accepted(key, &Replay(host), &mut accept)
                        .0
                        .map(|hit| {
                            (
                                hit.value,
                                Some(hit.reads.iter().cloned().collect::<Vec<_>>()),
                            )
                        })
                } else {
                    leases
                        .outputs
                        .visit_explained(key, &Replay(host), &mut accept)
                        .0
                        .map(|hit| (hit, None))
                }
            })
            .flatten()?;
        let (hit, original_reads) = hit;
        let MapOutputs::Unit(value) = hit.as_ref() else {
            return None;
        };
        if value.recipes.len() != value.root_indexes.len() {
            return None;
        }
        // Recreate the ordinal sequence through the same current issuer before
        // attaching descriptors, whose field origins reference those ordinals.
        let mut debug = DebugOrigins::default();
        for (ordinal, site) in value.sites.iter().enumerate() {
            let offset = site.bind(unit, entry)?;
            if origins.ordinal(offset).ok()? as usize != ordinal {
                return None;
            }
            debug.entries.push(origins.origin(offset).ok()?);
        }
        let (code, encoding) = if value.recipes.is_empty() {
            (value.code.clone(), value.encoding.clone())
        } else {
            let roots = crate::map_initializers::prepare_unit_expressions(unit, maps).ok()?;
            let recording = RecordingResolver::new(host);
            let captured = value
                .recipes
                .iter()
                .zip(&value.root_indexes)
                .map(|(recipe, index)| recipe.reissue(&roots.get(*index)?.2, &recording, symbols))
                .collect::<Option<std::collections::BTreeMap<_, _>>>()?;
            if captured
                .keys()
                .copied()
                .ne(value.references.iter().copied())
            {
                return None;
            }
            let mut reissued = value.reissued.lock().unwrap_or_else(|e| e.into_inner());
            match reissued.as_ref().filter(|last| same_captures(&last.captured, &captured)) {
                Some(last) => (last.code.clone(), Some(Arc::clone(&last.encoding))),
                None => {
                    let mut code = value.code.as_ref().clone();
                    code.modified_instances = captured.clone();
                    let code = crate::InitializerCode::from_admitted(code, value.code.requests().clone());
                    let encoding = Arc::new(crate::symbolic::InitializerEncoding::new(code.as_ref()));
                    *reissued = Some(Reissued { captured, code: code.clone(), encoding: Arc::clone(&encoding) });
                    (code, Some(encoding))
                }
            }
        };
        Some((code, Arc::new(debug), original_reads, encoding))
    }
    pub(crate) fn remember_map_unit<R: Resolver>(
        &self,
        key: Arc<[u8]>,
        unit: &Unit,
        maps: &[MapPlan],
        code: &crate::InitializerCode,
        entry: usize,
        offsets: &[usize],
        recording: &RecordingResolver<'_, R>,
        encoding: Option<&Arc<crate::symbolic::InitializerEncoding>>,
    ) {
        let Some(_) = &self.pending_maps else {
            return;
        };
        let Some(sites) = offsets
            .iter()
            .map(|offset| Site::capture(unit, entry, *offset))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let mut recipes = Vec::new();
        let mut root_indexes = Vec::new();
        if !code.modified_instances.is_empty() {
            let Ok(roots) = crate::map_initializers::prepare_unit_expressions(unit, maps) else {
                return;
            };
            for (reference, captured) in &code.modified_instances {
                let mut matches = roots
                    .iter()
                    .enumerate()
                    .filter_map(|(index, (_, _, root))| {
                        ExpressionRecipe::from_capture(*reference, captured, root)
                            .map(|recipe| (index, recipe))
                    });
                let Some((index, recipe)) = matches.next() else {
                    return;
                };
                if matches.next().is_some() {
                    return;
                }
                root_indexes.push(index);
                recipes.push(recipe);
            }
        }
        let references = code.modified_instances.keys().copied().collect();
        let stripped = if code.modified_instances.is_empty() {
            code.clone()
        } else {
            let mut stripped: ResolverProc = code.as_ref().clone();
            stripped.modified_instances.clear();
            crate::InitializerCode::from_admitted(stripped, code.requests().clone())
        };
        // This request's issue of the recipes is the first one a later request can take again.
        let issued = (!recipes.is_empty()).then_some(encoding).flatten().map(|encoding| Reissued {
            captured: code.modified_instances.clone(),
            code: code.clone(),
            encoding: Arc::clone(encoding),
        });
        let reads = recording.reads();
        let Some(weight) = crate::heap_census::resident_map_unit_weight(
            &stripped,
            &key,
            &reads,
            &recipes,
            &references,
            &sites,
            &root_indexes,
        ) else {
            return;
        };
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outputs
            .push(key.clone());
        self.with_pending_maps(|leases| {
            leases
                .outputs
                .insert_with(key, reads, weight, || {
                    MapOutputs::Unit(RetainedUnit {
                        // Only a unit stored unstripped shares its owner: the owner belongs to that exact code.
                        encoding: recipes.is_empty().then(|| encoding.cloned()).flatten(),
                        code: stripped,
                        sites,
                        recipes,
                        root_indexes,
                        references,
                        reissued: std::sync::Mutex::new(issued),
                    })
                })
        });
    }
}

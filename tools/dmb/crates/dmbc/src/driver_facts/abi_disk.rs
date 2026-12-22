//! Optional ABI transport. The shared store remains the sole admitted answer owner.
//! No source positions, dense member IDs or process-issued versions cross disk.
use super::{observations, UnitArtifact};
use crate::{
    procedure_policy::{PreparedAbi, PreparedUnit},
    runner_host::disk::LazyDisk,
};
use dm_codegen_byond::{
    procedure_abi::{ArgumentSource, Category, ProcLayout},
    ProcedureInputs,
};
use dm_ir::{ProcedureIdentity, ResolveQuery, ResolvedMeaning, Resolver};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};
const SCHEMA: u32 = 0x0204_0015;
const ENGINE_SCHEMA: u32 = 0x0204_0011;
const LIMIT: usize = 1024 * 1024;
const VERSION: u32 = 4;
#[derive(Serialize, Deserialize, PartialEq)]
struct EngineProof {
    bytes: Vec<u8>,
    schema: u128,
    bootstrap: bool,
    compiler: u128,
    pure_policy: Option<Vec<u8>>,
}
#[derive(Serialize, Deserialize, PartialEq)]
struct InputsProof {
    engine: (u128, bool, u128),
    pure_policy: Option<Vec<u8>>,
    metadata: Vec<u8>,
    predecessor: Option<Vec<u8>>,
    boundary: Vec<u8>,
    resource: Option<u128>,
    evaluation_resource: Option<u128>,
    lexical: bool,
}
#[derive(Serialize, Deserialize)]
struct InputWire {
    identity: Option<ProcedureIdentity>,
    procedure: Option<String>,
    owner: Option<String>,
    parameters: Vec<String>,
    flags: Vec<u32>,
    sources: Vec<u32>,
    defaults: Vec<Option<String>>,
    types: BTreeMap<String, String>,
    readonly: BTreeSet<u32>,
    resource: Option<u128>,
}
#[derive(Serialize, Deserialize)]
struct AbiWire {
    display: Option<Vec<u8>>,
    description: Option<Vec<u8>>,
    category: u8,
    text: Vec<u8>,
    source_kind: u8,
    source_parameter: u8,
    flags: u32,
    invisibility: Option<u8>,
    arguments: Vec<(u8, u8)>,
    helpers: Vec<(usize, Vec<u8>)>,
}
#[derive(Serialize, Deserialize)]
struct UnitWire {
    identity: ProcedureIdentity,
    key: Vec<u8>,
    proof: InputsProof,
    inputs: InputWire,
    abi: AbiWire,
    reads: Vec<(ResolveQuery, Vec<u8>)>,
    /// The typed form of each read's answer, aligned with `reads` (`None` where the answer has no
    /// portable form). Evidence only: a certified record (`crate::dep_index`) takes these as the
    /// current answers of the reads its world fixes, after checking them against `reads`.
    typed: Vec<Option<dm_ir::PortableResolvedAnswer>>,
}
/// Shared exact engine-proof record format used by ABI and initializer transport.
/// The hash locates a bucket; callers must compare this complete payload before
/// admitting any associated unit. No process-local identity is restored.
pub(crate) fn initializer_engine_record(
    engine: &crate::runner_host::EnginePayload,
    policy: u128,
    evaluator_policy: &[u8],
) -> Option<dm_cache::Record> {
    let (bytes, schema, bootstrap, compiler) = engine.disk_abi_authority();
    if bytes != include_bytes!("../../../../fixtures/native_template.bin") {
        return None;
    }
    let proof = EngineProof {
        bytes: bytes.to_vec(),
        schema,
        bootstrap,
        compiler,
        pure_policy: Some(evaluator_policy.to_vec()),
    };
    let bytes = dm_wire::encode(ENGINE_SCHEMA, &proof).ok()?;
    let mut locator = policy.to_le_bytes().to_vec();
    locator.extend_from_slice(&bytes);
    Some(dm_cache::Record {
        key: dm_cache::RecordKey {
            stage: 10,
            version: VERSION,
            content: xxhash_rust::xxh3::xxh3_128(&locator),
        },
        symbols: Vec::new(),
        payload: bytes.into(),
    })
}
pub(crate) fn admit_initializer_engine_bucket(
    bytes: &[u8],
    expected: &[u8],
) -> Result<bool, String> {
    let variants = dm_cache::decode_variants(bytes)?;
    // Type every row before a matching row is accepted.
    let decoded = variants
        .iter()
        .map(|row| dm_wire::decode::<EngineProof>(ENGINE_SCHEMA, row, 32 * LIMIT))
        .collect::<Result<Vec<_>, _>>()?;
    let current: EngineProof = dm_wire::decode(ENGINE_SCHEMA, expected, 32 * LIMIT)?;
    Ok(decoded.iter().any(|old| old == &current))
}
pub(super) struct Transport {
    disk: Arc<LazyDisk>,
    policy: u128,
    engine_owner: Arc<crate::runner_host::EnginePayload>,
    engine_admitted: OnceLock<(Option<Vec<u8>>, bool)>,
    template: Option<(u128, bool, u128)>,
    engine_staged: OnceLock<()>,
    index: Option<Arc<crate::dep_index::DepIndex>>,
}
impl Transport {
    pub(super) fn new(
        disk: Arc<LazyDisk>,
        policy: u128,
        engine_owner: Arc<crate::runner_host::EnginePayload>,
    ) -> Self {
        // Every row is checked against this same immutable owner by pointer
        // identity. Compare the entire template once per transport.
        let (bytes, schema, bootstrap, compiler) = engine_owner.disk_abi_authority();
        let template = (bytes == include_bytes!("../../../../fixtures/native_template.bin"))
            .then_some((schema, bootstrap, compiler));
        Self {
            disk,
            policy,
            template,
            engine_owner,
            engine_admitted: OnceLock::new(),
            engine_staged: OnceLock::new(),
            index: None,
        }
    }
    /// Certify rows through the request's persisted dependency index.
    pub(super) fn with_index(mut self, index: Option<Arc<crate::dep_index::DepIndex>>) -> Self {
        self.index = index;
        self
    }
    fn key(&self, stage: u32, bytes: &[u8]) -> dm_cache::RecordKey {
        let mut locator = self.policy.to_le_bytes().to_vec();
        locator.extend_from_slice(bytes);
        dm_cache::RecordKey {
            stage,
            version: VERSION,
            content: xxhash_rust::xxh3::xxh3_128(&locator),
        }
    }
    fn engine(&self, current: &observations::Inputs, pure: Option<&[u8]>) -> EngineProof {
        // Every caller authenticates this transport's live issuer first.
        debug_assert!(observations::same_engine(
            &current.engine,
            &Arc::downgrade(&self.engine_owner)
        ));
        let (bytes, schema, bootstrap, compiler) = self.engine_owner.disk_abi_authority();
        EngineProof {
            bytes: bytes.to_vec(),
            schema,
            bootstrap,
            compiler,
            pure_policy: pure.map(<[u8]>::to_vec),
        }
    }
    fn engine_key(&self, proof: &EngineProof) -> Option<dm_cache::RecordKey> {
        let bytes = dm_wire::encode(ENGINE_SCHEMA, proof).ok()?;
        Some(self.key(10, &bytes))
    }
    fn admit_engine(&self, current: &observations::Inputs, pure: Option<&[u8]>) -> bool {
        if !observations::same_engine(&Arc::downgrade(&self.engine_owner), &current.engine) {
            return false;
        }
        let (policy, admitted) = self.engine_admitted.get_or_init(|| {
            let proof = self.engine(current, pure);
            let admitted = self
                .engine_key(&proof)
                .and_then(|key| {
                    self.disk.snapshot()?.get_candidate(key, |bytes, symbols| {
                        if !symbols.is_empty() {
                            return Err("ABI engine spelling sidecar".into());
                        }
                        let candidates = dm_cache::decode_variants(bytes)?;
                        let decoded: Vec<EngineProof> = candidates
                            .iter()
                            .map(|bytes| dm_wire::decode(ENGINE_SCHEMA, bytes, 32 * LIMIT))
                            .collect::<Result<_, _>>()?;
                        Ok(decoded.iter().any(|old| old == &proof))
                    })
                })
                .is_some();
            (pure.map(<[u8]>::to_vec), admitted)
        });
        policy.as_deref() == pure && *admitted
    }

    pub(super) fn lookup(
        &self,
        key: &[u8],
        identity: ProcedureIdentity,
        current: &observations::Current<'_>,
        pure: Option<&[u8]>,
        recording: &dyn Resolver,
    ) -> Option<PreparedUnit> {
        static PROOF: dm_profile::Accumulator = dm_profile::Accumulator::new("abi.disk_proof");
        static CANDIDATE: dm_profile::Accumulator = dm_profile::Accumulator::new("abi.disk_candidate");
        static REPLAY: dm_profile::Accumulator = dm_profile::Accumulator::new("abi.disk_reads_replay");
        let proof_timer = PROOF.time();
        let template = self.template?;
        if !self.admit_engine(&current.inputs, pure) {
            return None;
        }
        let proof = InputsProof::capture(&current.inputs, pure, template)?;
        drop(proof_timer);
        let _candidate_timer = CANDIDATE.time();
        let snapshot = self.disk.snapshot()?;
        let accepted = std::cell::RefCell::new(None);
        snapshot.get_candidate(self.key(9, key), |bytes, symbols| {
            if !symbols.is_empty() {
                return Err("ABI unit spelling sidecar".into());
            }
            // Validate the entire bucket before semantic callbacks. A malformed
            // older variant must not be hidden by an otherwise matching first row.
            let decoded = decode_bucket(bytes)?;
            for wire in decoded {
                if wire.key != key || wire.identity != identity || wire.proof != proof {
                    continue;
                }
                let _replay_timer = REPLAY.time();
                // The replay resolves through the request's provider and hands the receipt its
                // answers afterwards, so a row accepted under a known world records typed answers
                // and issues no domain version per read (`crate::dep_index::replay_reads`).
                let observer = recording.transparent_receipt_observer();
                let provider: &dyn Resolver = match &observer {
                    Some(observer) => observer.provider(),
                    None => recording,
                };
                let Some(current_reads) = crate::dep_index::replay_reads(
                    // Without a transparent observer the replay itself must record the reads.
                    self.index.as_deref().filter(|_| observer.is_some()),
                    crate::dep_index::Scope::Abi,
                    provider,
                    &wire.key,
                    &wire.reads,
                    &wire.typed,
                ) else {
                    continue;
                };
                let Some(unit) = wire.hydrate_current(&current.inputs.metadata) else {
                    continue;
                };
                if let Some(observer) = &observer {
                    for read in &current_reads {
                        observer.record_answer(read.query, &read.answer, read.domain);
                    }
                }
                *accepted.borrow_mut() = Some(unit);
                return Ok(true);
            }
            Ok(false)
        })?;
        accepted.into_inner()
    }
    pub(super) fn stage(
        &self,
        key: &[u8],
        identity: ProcedureIdentity,
        current: &observations::Inputs,
        pure: Option<&[u8]>,
        artifact: &UnitArtifact,
        reads: &[dm_session::ResolverRead],
        provider: Option<&dyn Resolver>,
    ) {
        if !observations::same_engine(&current.engine, &Arc::downgrade(&self.engine_owner)) {
            return;
        }
        let Some(template) = self.template else { return };
        let Some(proof) = InputsProof::capture(current, pure, template) else {
            return;
        };
        let Some(abi) = AbiWire::capture(&artifact.abi) else {
            return;
        };
        if artifact
            .abi
            .source_helpers
            .iter()
            .any(|helper| helper.frame_parameters != artifact.inputs.parameters)
        {
            return;
        }
        if reads.iter().any(|read| !portable(&read.answer)) {
            return;
        }
        let mut wire = UnitWire {
            identity,
            key: key.to_vec(),
            proof,
            inputs: InputWire::capture(&artifact.inputs),
            abi,
            reads: reads
                .iter()
                .map(|read| (read.query, read.answer.canonical_bytes()))
                .collect(),
            typed: reads
                .iter()
                .map(|read| dm_ir::PortableResolvedAnswer::capture_declared(&read.answer))
                .collect(),
        };
        if wire.validate().is_err() {
            return;
        }
        // The reads were just computed through `provider`: the record is current under its world.
        crate::dep_index::staged(
            self.index.as_deref(),
            crate::dep_index::Scope::Abi,
            provider,
            key,
            &wire.reads,
        );
        let bytes = match dm_wire::encode_bounded(SCHEMA, &wire, LIMIT) {
            Ok(bytes) => bytes,
            Err(_) => {
                // Declaration chains made the record too large: keep it with scalar answers only.
                wire.typed = reads
                    .iter()
                    .map(|read| dm_ir::PortableResolvedAnswer::capture(&read.answer))
                    .collect();
                let Ok(bytes) = dm_wire::encode_bounded(SCHEMA, &wire, LIMIT) else {
                    return;
                };
                bytes
            }
        };
        let Ok(payload) = dm_cache::encode_variants(&[bytes]) else {
            return;
        };
        self.engine_staged.get_or_init(|| {
            let proof = self.engine(current, pure);
            if let (Some(key), Ok(bytes)) = (
                self.engine_key(&proof),
                dm_wire::encode_bounded(ENGINE_SCHEMA, &proof, 32 * LIMIT),
            ) {
                if let Ok(payload) = dm_cache::encode_variants(&[bytes]) {
                    let _ = self.disk.append_records(vec![dm_cache::Record {
                        key,
                        symbols: Vec::new(),
                        payload: payload.into(),
                    }]);
                }
            }
        });
        // Cache failures are optional optimization failures; the common request
        // batch is poisoned/cleaned by LazyDisk and valid compiler output survives.
        let _ = self.disk.append_records(vec![dm_cache::Record {
            key: self.key(9, key),
            symbols: Vec::new(),
            payload: payload.into(),
        }]);
    }
}
fn decode_bucket(bytes: &[u8]) -> Result<Vec<UnitWire>, String> {
    let candidates = dm_cache::decode_variants(bytes)?;
    let decoded: Vec<UnitWire> = candidates
        .iter()
        .map(|bytes| dm_wire::decode(SCHEMA, bytes, LIMIT))
        .collect::<Result<_, _>>()?;
    for wire in &decoded {
        wire.validate()?;
    }
    Ok(decoded)
}
fn portable(value: &ResolvedMeaning) -> bool {
    match value {
        ResolvedMeaning::Unsupported(_) | ResolvedMeaning::RetainedProc { .. } => false,
        ResolvedMeaning::Members(values) => values.iter().all(portable),
        _ => true,
    }
}
impl InputsProof {
    fn capture(
        inputs: &observations::Inputs,
        pure: Option<&[u8]>,
        engine: (u128, bool, u128),
    ) -> Option<Self> {
        let boundary = match &inputs.boundary {
            observations::Boundary::Absent => vec![0],
            observations::Boundary::Fresh => vec![1],
            observations::Boundary::Engine { owner, name, kind } => {
                let mut bytes = vec![2];
                bytes.extend_from_slice(&owner.bits().to_le_bytes());
                bytes.extend_from_slice(&name.bits().to_le_bytes());
                bytes.push(match kind {
                    dm_tree::MemberKind::Proc => 0,
                    dm_tree::MemberKind::Verb => 1,
                    _ => return None,
                });
                bytes
            }
            // This receipt includes a process-issued intrinsic identity. Never
            // turn it into a persistent authority by hashing or truncating it.
            observations::Boundary::Intrinsic { .. } => return None,
        };
        Some(Self {
            engine,
            pure_policy: pure.map(<[u8]>::to_vec),
            metadata: inputs.metadata.canonical_bytes(),
            predecessor: inputs.predecessor.as_ref().map(|abi| abi.canonical_bytes()),
            boundary,
            resource: inputs.resource,
            evaluation_resource: inputs.evaluation_resource,
            lexical: inputs.lexical,
        })
    }
}
impl InputWire {
    fn capture(inputs: &ProcedureInputs) -> Self {
        Self {
            identity: inputs.procedure_identity,
            procedure: inputs.current_proc_path.clone(),
            owner: inputs.current_type_path.clone(),
            parameters: inputs.parameters.clone(),
            flags: inputs.parameter_type_flags.clone(),
            sources: inputs.parameter_value_sources.clone(),
            defaults: inputs.parameter_defaults.clone(),
            types: inputs
                .parameter_types
                .iter()
                .map(|(a, b)| (a.clone(), b.clone()))
                .collect(),
            readonly: inputs.readonly_parameters.clone(),
            resource: inputs.resource_search_context,
        }
    }
    fn hydrate(self) -> ProcedureInputs {
        ProcedureInputs {
            procedure_identity: self.identity,
            current_proc_path: self.procedure,
            current_type_path: self.owner,
            parameters: self.parameters,
            parameter_type_flags: self.flags,
            parameter_value_sources: self.sources,
            parameter_defaults: self.defaults,
            parameter_types: self.types.into_iter().collect(),
            readonly_parameters: self.readonly,
            resource_search_context: self.resource,
        }
    }
}
impl AbiWire {
    fn capture(abi: &PreparedAbi) -> Option<Self> {
        let arguments = abi
            .argument_sources
            .iter()
            .map(|source| match source {
                ArgumentSource::Builtin { kind, parameter } => Some((*kind, *parameter)),
                ArgumentSource::Helper { argument } => Some((0, u8::try_from(*argument).ok()?)),
            })
            .collect::<Option<Vec<_>>>()?;
        let (category, text) = match &abi.layout.category {
            Category::Default => (0, Vec::new()),
            Category::Null => (1, Vec::new()),
            Category::Text(text) => (2, text.clone()),
        };
        Some(Self {
            display: abi.layout.display_name.clone(),
            description: abi.layout.description.clone(),
            category,
            text,
            source_kind: abi.layout.source_kind,
            source_parameter: abi.layout.source_parameter,
            flags: abi.layout.flags,
            invisibility: abi.layout.invisibility,
            arguments,
            helpers: abi
                .source_helpers
                .iter()
                .map(|helper| (helper.argument, helper.expression.canonical_bytes()))
                .collect(),
        })
    }
    fn hydrate(self) -> PreparedAbi {
        PreparedAbi {
            layout: ProcLayout {
                display_name: self.display,
                description: self.description,
                category: match self.category {
                    0 => Category::Default,
                    1 => Category::Null,
                    _ => Category::Text(self.text),
                },
                source_kind: self.source_kind,
                source_parameter: self.source_parameter,
                flags: self.flags,
                invisibility: self.invisibility,
            },
            argument_sources: self
                .arguments
                .into_iter()
                .map(|(kind, parameter)| {
                    if kind == 0 {
                        ArgumentSource::Helper {
                            argument: usize::from(parameter),
                        }
                    } else {
                        ArgumentSource::Builtin { kind, parameter }
                    }
                })
                .collect(),
            source_helpers: Vec::new(),
        }
    }
}
fn identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}
fn path(value: &str, root: bool) -> bool {
    (root && value == "/")
        || value
            .strip_prefix('/')
            .is_some_and(|rest| !rest.is_empty() && rest.split('/').all(identifier))
}
impl UnitWire {
    fn validate(&self) -> Result<(), String> {
        let identity = self.identity;
        let issued_locator = observations::locator(crate::lowering::UnitIdentity {
            owner: identity.owner,
            name: identity.name,
            occurrence: identity.occurrence,
            namespace: if identity.verb {
                crate::lowering::Namespace::Verb
            } else {
                crate::lowering::Namespace::Proc
            },
        });
        let mandatory = [
            ResolveQuery::Ancestry(identity.owner),
            ResolveQuery::DeclarationChain {
                owner: identity.owner,
                name: identity.name,
                verb: identity.verb,
            },
        ];
        let mandatory_reads = mandatory.iter().all(|query| {
            self.reads.iter().any(|(old, answer)| {
                old == query
                    && answer.starts_with(b"dm-resolved-meaning-v1\0")
                    && answer
                        .get(b"dm-resolved-meaning-v1\0".len())
                        .is_some_and(|tag| *tag != 1)
            })
        });
        let count = self.inputs.parameters.len();
        let input = &self.inputs;
        // Production prepare_verified_procedure populates every vector once per
        // formal, including absent defaults. The helper-free transport must also
        // carry exactly one encoded builtin source for each formal.
        let vectors = input.flags.len() == count
            && (if self.abi.helpers.is_empty() {
                input.sources.len() == count
            } else {
                input.sources.is_empty()
            })
            && input.defaults.len() == count
            && self.abi.arguments.len() == count;
        let sources =
            if self.abi.helpers.is_empty() {
                self.abi
                    .arguments
                    .iter()
                    .zip(&input.sources)
                    .all(|((kind, parameter), encoded)| {
                        matches!(*kind, 1 | 2 | 5 | 8 | 16)
                            && *encoded == ((u32::from(*parameter) << 8) | u32::from(*kind))
                            && (*kind != 8 && *kind != 16 || *parameter == 127)
                    })
            } else {
                self.abi
                    .arguments
                    .iter()
                    .enumerate()
                    .all(|(index, (kind, parameter))| {
                        if *kind == 0 {
                            usize::from(*parameter) == index
                                && self.abi.helpers.iter().any(|(argument, bytes)| {
                                    *argument == index && !bytes.is_empty()
                                })
                        } else {
                            matches!(*kind, 1 | 2 | 5 | 8 | 16)
                                && (*kind != 8 && *kind != 16 || *parameter == 127)
                        }
                    })
                    && self
                        .abi
                        .helpers
                        .windows(2)
                        .all(|pair| pair[0].0 < pair[1].0)
                    && self.abi.helpers.iter().all(|(argument, bytes)| {
                        !bytes.is_empty()
                            && self.abi.arguments.get(*argument) == Some(&(0, *argument as u8))
                    })
            };
        let paths = match (&input.identity, &input.procedure, &input.owner) {
            // This is the actual unbound preparation producer's representation.
            (None, None, None) => true,
            (Some(identity), Some(procedure), Some(owner)) => {
                path(owner, true)
                    && path(procedure, false)
                    && dm_ir::SymbolId::of(owner) == identity.owner
                    && procedure.rsplit('/').next().is_some_and(|name| {
                        identifier(name) && dm_ir::SymbolId::of(name) == identity.name
                    })
            }
            _ => false,
        };
        let boundary = matches!(self.proof.boundary.as_slice(), [0] | [1])
            || (self.proof.boundary.len() == 18
                && self.proof.boundary[0] == 2
                && self.proof.boundary[17] <= 1);
        if self.key != issued_locator.as_ref()
            || !mandatory_reads
            || input.identity.is_some_and(|current| current != identity)
            || self.key.is_empty()
            || self.key.len() > 128
            || count > 255
            || !vectors
            || !sources
            || !paths
            || !boundary
            || input.resource != self.proof.resource
            || input.parameters.iter().any(|name| !identifier(name))
            || input.flags.iter().any(|flags| flags & !0x1fff != 0)
            || input
                .types
                .iter()
                .any(|(name, ty)| !input.parameters.contains(name) || !path(ty, false))
            || self.reads.len() > 65536
            || self.typed.len() != self.reads.len()
            || self.reads.windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || self.abi.category > 2
            || (self.abi.category != 2 && !self.abi.text.is_empty())
            || !matches!(self.abi.source_kind, 0 | 1 | 2 | 3 | 5 | 8 | 16)
            || input.readonly.iter().any(|slot| *slot as usize >= count)
        {
            return Err("malformed ABI unit recipe".into());
        }
        Ok(())
    }
    fn hydrate(self) -> PreparedUnit {
        let mut unit = PreparedUnit {
            canonical: None,
            inputs: Arc::new(self.inputs.hydrate()),
            abi: Some(Arc::new(self.abi.hydrate())),
            executable_body: Vec::new(),
        };
        unit.issue_canonical();
        unit
    }
    fn hydrate_current(self, metadata: &dm_ir::ProcedureMetadata) -> Option<PreparedUnit> {
        let helpers = self
            .abi
            .helpers
            .iter()
            .map(|(argument, bytes)| {
                let expression = metadata
                    .signature
                    .parameters
                    .get(*argument)?
                    .source_expression
                    .as_ref()?;
                if expression.canonical_bytes() != *bytes {
                    return None;
                }
                Some(dm_codegen_byond::procedure_abi::ArgumentSourceHelper {
                    argument: *argument,
                    expression: expression.clone(),
                    frame_parameters: self.inputs.parameters.clone(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let mut unit = self.hydrate();
        unit.canonical = None;
        Arc::get_mut(unit.abi.as_mut()?)?.source_helpers = helpers;
        unit.issue_canonical();
        Some(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_neutral_wire_roundtrips_all_supported_fields() {
        let mut inputs = ProcedureInputs::default();
        inputs.parameters = vec!["value".into()];
        inputs.parameter_type_flags = vec![8];
        inputs.parameter_value_sources = vec![(125 << 8) | 1];
        inputs.parameter_defaults = vec![Some("7".into())];
        inputs
            .parameter_types
            .insert("value".into(), "/datum".into());
        inputs.readonly_parameters.insert(0);
        let abi = PreparedAbi {
            layout: ProcLayout {
                category: Category::Text(b"Tools".to_vec()),
                invisibility: Some(0),
                ..ProcLayout::default()
            },
            argument_sources: vec![ArgumentSource::Builtin {
                kind: 1,
                parameter: 125,
            }],
            source_helpers: Vec::new(),
        };
        let identity = ProcedureIdentity {
            owner: dm_ir::SymbolId::of("/"),
            name: dm_ir::SymbolId::of("probe"),
            verb: false,
            occurrence: 0,
        };
        let locator = observations::locator(crate::lowering::UnitIdentity {
            owner: identity.owner,
            name: identity.name,
            occurrence: identity.occurrence,
            namespace: crate::lowering::Namespace::Proc,
        });
        let engine = crate::runner_host::EnginePayload::capture(
            include_bytes!("../../../../fixtures/native_template.bin").to_vec(),
            1,
            true,
            0,
        )
        .unwrap();
        let frontend = super::super::production_tests::frontend(
            "/proc/probe(value=7)\n    return value\n",
            &engine.snapshot,
        );
        let mut reads = [
            ResolveQuery::Ancestry(identity.owner),
            ResolveQuery::DeclarationChain {
                owner: identity.owner,
                name: identity.name,
                verb: false,
            },
        ]
        .into_iter()
        .map(|query| {
            let answer = Resolver::resolve(frontend.snapshot.tree.as_ref(), query);
            assert!(portable(&answer));
            (query, answer.canonical_bytes())
        })
        .collect::<Vec<_>>();
        reads.sort_by_key(|(query, _)| *query);
        let wire = UnitWire {
            identity,
            key: locator.to_vec(),
            proof: InputsProof {
                engine: (1, true, 0),
                pure_policy: None,
                metadata: vec![1],
                predecessor: None,
                boundary: vec![1],
                resource: None,
                evaluation_resource: None,
                lexical: false,
            },
            inputs: InputWire::capture(&inputs),
            abi: AbiWire::capture(&abi).unwrap(),
            typed: vec![None; reads.len()],
            reads,
        };
        let bytes = dm_wire::encode(SCHEMA, &wire).unwrap();
        let corruptions: &[fn(&mut UnitWire)] = &[
            |wire| {
                wire.reads
                    .retain(|(query, _)| !matches!(query, ResolveQuery::Ancestry(_)));
                wire.typed = vec![None; wire.reads.len()];
            },
            |wire| {
                wire.reads
                    .retain(|(query, _)| !matches!(query, ResolveQuery::DeclarationChain { .. }));
                wire.typed = vec![None; wire.reads.len()];
            },
            |wire| {
                wire.identity.occurrence += 1;
            },
            |wire| {
                wire.key[0] ^= 1;
            },
            |wire| {
                wire.reads[0].1.clear();
            },
            |wire| {
                wire.inputs.flags.clear();
            },
            |wire| {
                wire.inputs.defaults.clear();
            },
            |wire| {
                wire.inputs.sources[0] = 0;
            },
            |wire| {
                wire.abi.arguments.clear();
            },
            |wire| {
                wire.inputs.types.insert("unknown".into(), "/datum".into());
            },
            |wire| {
                wire.inputs.owner = Some("/datum".into());
            },
            |wire| {
                wire.inputs.readonly.insert(1);
            },
            |wire| {
                wire.inputs.resource = Some(99);
            },
        ];
        for corrupt in corruptions {
            let mut row: UnitWire = dm_wire::decode(SCHEMA, &bytes, LIMIT).unwrap();
            corrupt(&mut row);
            let malformed = dm_wire::encode(SCHEMA, &row).unwrap();
            let bucket = dm_cache::encode_variants(&[bytes.clone(), malformed]).unwrap();
            assert!(
                decode_bucket(&bucket).is_err(),
                "malformed later row must reject all candidates"
            );
        }
        let decoded: UnitWire = dm_wire::decode(SCHEMA, &bytes, LIMIT).unwrap();
        decoded.validate().unwrap();
        let helper_front = super::super::production_tests::frontend(
            "/proc/probe(value in list(1,2))\n    return value\n",
            &engine.snapshot,
        );
        let helper_metadata = helper_front
            .snapshot
            .tree
            .member(helper_front.bodies[0].member)
            .unwrap()
            .metadata
            .procedure
            .as_ref()
            .unwrap()
            .clone();
        let mut helper_wire: UnitWire = dm_wire::decode(SCHEMA, &bytes, LIMIT).unwrap();
        helper_wire.inputs.sources.clear();
        helper_wire.abi.arguments = vec![(0, 0)];
        helper_wire.abi.helpers = vec![(
            0,
            helper_metadata.signature.parameters[0]
                .source_expression
                .as_ref()
                .unwrap()
                .canonical_bytes(),
        )];
        helper_wire.validate().unwrap();
        let helper_bytes = dm_wire::encode(SCHEMA, &helper_wire).unwrap();
        let current: UnitWire = dm_wire::decode(SCHEMA, &helper_bytes, LIMIT).unwrap();
        let rebound = current.hydrate_current(&helper_metadata).unwrap();
        assert_eq!(
            rebound.abi.as_ref().unwrap().source_helpers[0].expression,
            *helper_metadata.signature.parameters[0]
                .source_expression
                .as_ref()
                .unwrap()
        );
        helper_wire.abi.helpers[0].1[0] ^= 1;
        assert!(helper_wire.hydrate_current(&helper_metadata).is_none());
        let mut malformed: UnitWire = dm_wire::decode(SCHEMA, &helper_bytes, LIMIT).unwrap();
        malformed.abi.helpers.push((0, vec![1]));
        assert!(malformed.validate().is_err());
        let unit = decoded.hydrate();
        assert_eq!(unit.abi.as_ref().unwrap().as_ref(), &abi);
        assert_eq!(unit.inputs.parameter_types, inputs.parameter_types);
        assert_eq!(unit.inputs.parameter_defaults, inputs.parameter_defaults);
        assert_eq!(unit.inputs.readonly_parameters, inputs.readonly_parameters);
        assert!(unit.canonical_metadata().is_some());
        assert!(dm_wire::decode::<UnitWire>(SCHEMA + 1, &bytes, LIMIT).is_err());
        // A later validly framed but invalid typed candidate rejects the whole
        // bucket before the common lookup can invoke its semantic resolver.
        let mut malformed: UnitWire = dm_wire::decode(SCHEMA, &bytes, LIMIT).unwrap();
        malformed.abi.category = 99;
        let bad = dm_wire::encode(SCHEMA, &malformed).unwrap();
        let bucket = dm_cache::encode_variants(&[bytes, bad]).unwrap();
        assert!(decode_bucket(&bucket).is_err());
        assert!(!portable(&ResolvedMeaning::Unsupported(
            ResolveQuery::GlobalProc(dm_ir::SymbolTable::default().intern("missing").unwrap())
        )));
    }
}

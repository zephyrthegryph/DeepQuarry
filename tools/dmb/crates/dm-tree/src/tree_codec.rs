//! The stored form of a resolved front end: a `SemanticTree` with the skeleton leaves, symbol table and engine seed it was
//! built from (`RetainedSemanticTree`'s `Entry`), so a new process admits it by the same comparison a retained session
//! makes (the same rows, the same ordered symbols, the same engine) instead of resolving the tree again.
//!
//! Every field is written (maps and sets in sorted order), so a decoded tree equals the built one field for field and
//! re-encoding it gives the same bytes. Member metadata is written once per shared `Arc` (an interning table); when the
//! stored leaves equal the request's, the tree's metadata is bound to the request's own leaf `Arc`s, so a restored tree
//! shares its metadata with the current skeletons exactly as a built one does. Derived and per-revision fields
//! (`change_since`, `default_edits`, `appended_callables`) are not stored: a tree built without a retained predecessor
//! has none, and only such trees are stored.
use crate::frontend::EngineSeed;
use crate::skeleton_roster::SkeletonRoster;
use crate::{
    DefinitionMode, IntrinsicMember, MemberId, MemberKind, MemberMetadata, MemberNode, SemanticTree, Skeleton, Target,
    TypeNode,
};
use dm_ir::exact_codec::{CodecError, CodecResult, Reader, Writer};
use dm_ir::{OpaqueFieldBase, SymbolId, SymbolTable, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

const MAGIC: &[u8] = b"dm-tree-stored-v4\0";
/// The stored-record format version (part of the cache key).
pub(crate) const VERSION: u32 = 4;

fn error<T>(message: impl Into<String>) -> CodecResult<T> {
    Err(CodecError(message.into()))
}
pub(crate) fn write_kind(out: &mut Writer, kind: MemberKind) {
    out.u8(match kind {
        MemberKind::Var => 0,
        MemberKind::Proc => 1,
        MemberKind::Verb => 2,
    });
}
pub(crate) fn read_kind(input: &mut Reader<'_>) -> CodecResult<MemberKind> {
    Ok(match input.u8()? {
        0 => MemberKind::Var,
        1 => MemberKind::Proc,
        2 => MemberKind::Verb,
        other => return error(format!("invalid member kind {other}")),
    })
}
fn write_mode(out: &mut Writer, mode: DefinitionMode) {
    out.u8(match mode {
        DefinitionMode::Declare => 0,
        DefinitionMode::Override => 1,
        DefinitionMode::Reopen => 2,
        DefinitionMode::Implicit => 3,
    });
}
fn read_mode(input: &mut Reader<'_>) -> CodecResult<DefinitionMode> {
    Ok(match input.u8()? {
        0 => DefinitionMode::Declare,
        1 => DefinitionMode::Override,
        2 => DefinitionMode::Reopen,
        3 => DefinitionMode::Implicit,
        other => return error(format!("invalid definition mode {other}")),
    })
}
pub(crate) fn write_intrinsic(out: &mut Writer, member: &IntrinsicMember) {
    out.symbol(member.owner);
    out.symbol(member.name);
    write_kind(out, member.kind);
    out.option_symbol(member.shared_owner);
    out.bool(member.instance_storage_proven);
}
pub(crate) fn read_intrinsic(input: &mut Reader<'_>) -> CodecResult<IntrinsicMember> {
    Ok(IntrinsicMember {
        owner: input.symbol()?,
        name: input.symbol()?,
        kind: read_kind(input)?,
        shared_owner: input.option_symbol()?,
        instance_storage_proven: input.bool()?,
    })
}
fn write_option_index(out: &mut Writer, value: Option<u32>) {
    out.var(value.map_or(0, |value| u64::from(value) + 1));
}
fn read_option_index(input: &mut Reader<'_>) -> CodecResult<Option<u32>> {
    let value = input.var()?;
    if value == 0 {
        return Ok(None);
    }
    u32::try_from(value - 1).map(Some).map_err(|_| CodecError("index overflow".into()))
}
fn write_symbols(out: &mut Writer, list: &[SymbolId]) {
    out.usize(list.len());
    for &id in list {
        out.symbol(id);
    }
}
fn read_symbols(input: &mut Reader<'_>) -> CodecResult<Arc<[SymbolId]>> {
    let count = input.count()?;
    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        list.push(input.symbol()?);
    }
    Ok(list.into())
}

/// A symbol table as its sorted spellings; `base` (already written) supplies spellings by position, so a table that
/// repeats most of another costs a varint per symbol.
fn write_table(out: &mut Writer, table: &SymbolTable, base: Option<&[(SymbolId, &str)]>) {
    let ordered = table.ordered();
    out.usize(ordered.len());
    for (id, text) in ordered {
        match base.and_then(|base| base.binary_search_by_key(&id, |&(id, _)| id).ok()) {
            Some(position) => out.usize(position + 1),
            None => {
                out.usize(0);
                out.str(text);
            }
        }
    }
}
fn read_table<'a>(
    input: &mut Reader<'a>,
    base: Option<&[&'a str]>,
) -> CodecResult<(SymbolTable, Vec<&'a str>, Vec<SymbolId>)> {
    let count = input.count()?;
    let mut table = SymbolTable::default();
    let mut texts = Vec::with_capacity(count);
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        let text = match input.usize()? {
            0 => input.str()?,
            position => *base
                .and_then(|base| base.get(position - 1))
                .ok_or_else(|| CodecError("symbol position outside the base table".into()))?,
        };
        ids.push(table.intern(text).map_err(|collision| CodecError(collision.to_string()))?);
        texts.push(text);
    }
    Ok((table, texts, ids))
}

/// The cache key of a front end: the skeleton rows (identity fields and content hashes) and the engine seed identity.
/// A hint only: admission compares the stored rows, symbols and engine with the request's exactly.
pub(crate) fn key(leaves: &SkeletonRoster, engine: Option<&EngineSeed>) -> u128 {
    let mut hasher = xxhash_rust::xxh3::Xxh3::new();
    hasher.update(MAGIC);
    hasher.update(&(leaves.len() as u64).to_le_bytes());
    for row in leaves.iter() {
        match row {
            Skeleton::Type { path, explicit_parent } => {
                hasher.update(&[0]);
                hasher.update(&path.bits().to_le_bytes());
                hasher.update(&explicit_parent.map_or(0, SymbolId::bits).to_le_bytes());
                hasher.update(&[u8::from(explicit_parent.is_some())]);
            }
            Skeleton::Member { owner, name, kind, mode, content, .. } => {
                hasher.update(&[1, *kind as u8, *mode as u8]);
                hasher.update(&owner.bits().to_le_bytes());
                hasher.update(&name.bits().to_le_bytes());
                hasher.update(&content.to_le_bytes());
            }
        }
    }
    match engine {
        Some(engine) => {
            hasher.update(&[1]);
            hasher.update(&engine.identity.to_le_bytes());
        }
        None => hasher.update(&[0]),
    }
    hasher.digest128()
}

/// Shared metadata, written once each.
#[derive(Default)]
struct Interned<'a> {
    rows: Vec<&'a Arc<MemberMetadata>>,
    index: HashMap<*const MemberMetadata, u32>,
}
impl<'a> Interned<'a> {
    fn add(&mut self, metadata: &'a Arc<MemberMetadata>) {
        let rows = &mut self.rows;
        self.index.entry(Arc::as_ptr(metadata)).or_insert_with(|| {
            rows.push(metadata);
            (rows.len() - 1) as u32
        });
    }
    fn of(&self, metadata: &Arc<MemberMetadata>) -> u32 {
        self.index[&Arc::as_ptr(metadata)]
    }
}

fn write_engine(out: &mut Writer, engine: &EngineSeed, base: &[(SymbolId, &str)]) {
    out.u128(engine.identity);
    write_table(out, &engine.symbols, Some(base));
    out.u128(engine.hierarchy.schema);
    out.usize(engine.hierarchy.parents.len());
    for &(path, parent) in &engine.hierarchy.parents {
        out.symbol(path);
        out.option_symbol(parent);
    }
    out.usize(engine.intrinsics.len());
    for member in engine.intrinsics.iter() {
        write_intrinsic(out, member);
    }
    out.usize(engine.fields.len());
    for field in engine.fields.iter() {
        field.encode_exact(out);
    }
}
fn read_engine<'a>(input: &mut Reader<'a>, base: &[&'a str]) -> CodecResult<EngineSeed> {
    let identity = input.u128()?;
    let (symbols, _, _) = read_table(input, Some(base))?;
    let schema = input.u128()?;
    let count = input.count()?;
    let mut parents = Vec::with_capacity(count);
    for _ in 0..count {
        parents.push((input.symbol()?, input.option_symbol()?));
    }
    let count = input.count()?;
    let mut intrinsics = Vec::with_capacity(count);
    for _ in 0..count {
        intrinsics.push(read_intrinsic(input)?);
    }
    let count = input.count()?;
    let mut fields = Vec::with_capacity(count);
    for _ in 0..count {
        fields.push(OpaqueFieldBase::decode_exact(input)?);
    }
    Ok(EngineSeed {
        identity,
        symbols,
        hierarchy: crate::EngineHierarchy { schema, parents },
        intrinsics: intrinsics.into(),
        fields: fields.into(),
    })
}

/// Encode a tree built without a retained predecessor, with the leaves, entry symbols and engine it was built from.
/// `Err` when a part has no stored form (nothing is stored then).
pub(crate) fn encode(
    tree: &SemanticTree,
    leaves: &SkeletonRoster,
    symbols: &SymbolTable,
    engine: Option<&EngineSeed>,
) -> CodecResult<Vec<u8>> {
    let mut out = Writer::with_capacity(64 << 20);
    out.bytes.extend_from_slice(MAGIC);
    let tree_symbols = tree.symbols.ordered();
    write_table(&mut out, &tree.symbols, None);
    // Every later symbol the tree's table holds is written by its position there.
    out.use_dictionary(dm_ir::exact_codec::Dictionary::new(
        tree_symbols.iter().map(|&(id, _)| (id, tree.symbols.shared_text(id).cloned())),
    ));
    write_table(&mut out, symbols, Some(&tree_symbols));
    out.bool(engine.is_some());
    if let Some(engine) = engine {
        write_engine(&mut out, engine, &tree_symbols);
    }
    drop(tree_symbols);
    let symbols_end = out.bytes.len();
    // Metadata, once per shared owner: the leaves' first, then any the tree holds of its own.
    let mut interned = Interned::default();
    for row in leaves.iter() {
        if let Skeleton::Member { metadata, .. } = row {
            interned.add(metadata);
        }
    }
    for member in tree.members.iter() {
        interned.add(&member.metadata);
    }
    // Each meaning sized, so a reader can compare one with the request's by its bytes without decoding it.
    out.usize(interned.rows.len());
    for metadata in &interned.rows {
        let start = out.begin_sized();
        metadata.encode_exact(&mut out)?;
        out.end_sized(start)?;
    }
    let meanings_end = out.bytes.len();
    // Leaves.
    out.usize(leaves.len());
    for row in leaves.iter() {
        match row {
            Skeleton::Type { path, explicit_parent } => {
                out.u8(0);
                out.symbol(*path);
                out.option_symbol(*explicit_parent);
            }
            Skeleton::Member { owner, name, kind, mode, metadata, content } => {
                out.u8(1);
                out.symbol(*owner);
                out.symbol(*name);
                write_kind(&mut out, *kind);
                write_mode(&mut out, *mode);
                out.u32(interned.of(metadata));
                out.u128(*content);
            }
        }
    }
    let leaves_end = out.bytes.len();
    // The tree.
    out.usize(tree.types.len());
    for node in tree.types.iter() {
        out.symbol(node.path);
        write_option_index(&mut out, node.parent.map(|parent| parent.0));
        out.bool(node.explicit_parent);
        out.bool(node.synthetic);
        out.usize(node.members.len());
        for id in node.members.iter() {
            out.u32(id.0);
        }
    }
    out.usize(tree.members.len());
    for member in tree.members.iter() {
        write_mode(&mut out, member.definition);
        out.u32(member.owner.0);
        out.symbol(member.name);
        write_kind(&mut out, member.kind);
        out.u32(interned.of(&member.metadata));
        out.u128(member.content);
        write_option_index(&mut out, member.previous.map(|previous| previous.0));
    }
    out.usize(tree.member_order.len());
    for id in tree.member_order.iter() {
        out.u32(id.0);
    }
    out.usize(tree.host_selections.len());
    for (owner, selection) in tree.host_selections.iter() {
        out.symbol(*owner);
        write_symbols(&mut out, &selection.callable_names);
        write_symbols(&mut out, &selection.declared_variable_names);
        out.usize(selection.scalar_requests.len());
        for request in selection.scalar_requests.iter() {
            use crate::constant_resolution::ScalarQuery;
            let (tag, owner, name) = match *request {
                ScalarQuery::Const { owner, name } => (0, owner, name),
                ScalarQuery::DeclaredDefault { owner, name } => (1, owner, name),
                ScalarQuery::EffectiveDefault { owner, name } => (2, owner, name),
            };
            out.u8(tag);
            out.symbol(owner);
            out.symbol(name);
        }
    }
    out.usize(tree.member_callable_names.len());
    for (name, bits) in tree.member_callable_names.iter() {
        out.symbol(*name);
        out.u8(*bits);
    }
    out.usize(tree.owner_ancestry.len());
    for (owner, ancestry) in tree.owner_ancestry.iter() {
        out.symbol(*owner);
        write_symbols(&mut out, ancestry);
    }
    write_option_index(&mut out, tree.authored_type_start);
    let mut by_path: Vec<_> = tree.by_path.iter().map(|(path, id)| (*path, id.0)).collect();
    by_path.sort_unstable();
    out.usize(by_path.len());
    for (path, id) in by_path {
        out.symbol(path);
        out.u32(id);
    }
    let mut direct: Vec<_> =
        tree.direct.iter().map(|((owner, name, kind), id)| (owner.0, *name, *kind, id.0)).collect();
    direct.sort_unstable();
    out.usize(direct.len());
    for (owner, name, kind, id) in direct {
        out.u32(owner);
        out.symbol(name);
        write_kind(&mut out, kind);
        out.u32(id);
    }
    out.usize(tree.declaration_targets.len());
    for target in tree.declaration_targets.iter() {
        match target {
            Target::Type(id) => out.var(u64::from(id.0) << 1),
            Target::Member(id) => out.var((u64::from(id.0) << 1) | 1),
        }
    }
    out.u128(tree.identity);
    tree.inventory.encode_exact(&mut out);
    let mut fields: Vec<_> = tree.intrinsic_fields.iter().collect();
    fields.sort_unstable_by_key(|((owner, name), _)| (*owner, *name));
    out.usize(fields.len());
    for ((owner, name), field) in fields {
        out.symbol(*owner);
        out.symbol(*name);
        field.encode_exact(&mut out);
    }
    crate::change_set::record_outcome(format!(
        "frontend stored tree sizes: symbols={} meanings={} ({}) leaves={} tree={}",
        symbols_end,
        meanings_end - symbols_end,
        interned.rows.len(),
        leaves_end - meanings_end,
        out.bytes.len() - leaves_end
    ));
    Ok(out.bytes)
}

/// A decoded entry whose leaves equal the request's.
pub(crate) struct Restored {
    pub(crate) tree: SemanticTree,
    pub(crate) symbols: SymbolTable,
    pub(crate) engine: Option<EngineSeed>,
}

/// Decode a stored entry against the request's leaves. `Ok(None)` when the stored leaves are not the request's rows (the
/// same row-by-row equality as `SkeletonRoster::same_rows`); `Err` for bytes this version could not have written.
pub(crate) fn decode(
    bytes: &[u8],
    current: &SkeletonRoster,
    executor: &dm_exec::BuildExecutor,
) -> CodecResult<Option<Restored>> {
    Ok(decode_against(bytes, Some(current), executor)?.map(|(restored, _)| restored))
}

/// Decode a stored entry with the leaves it was built from (read from the record, every meaning decoded as its own owner):
/// the predecessor of a request whose own rows have no stored tree (`RetainedSemanticTree::hint_predecessors`).
pub(crate) fn decode_standalone(
    bytes: &[u8],
    executor: &dm_exec::BuildExecutor,
) -> CodecResult<(Restored, SkeletonRoster)> {
    match decode_against(bytes, None, executor)? {
        Some((restored, Some(leaves))) => Ok((restored, leaves)),
        _ => error("a standalone decode returned no leaves"),
    }
}

/// A stored leaf before its meaning is decoded (`decode_standalone`).
enum StoredLeaf {
    Type { path: SymbolId, explicit_parent: Option<SymbolId> },
    Member { owner: SymbolId, name: SymbolId, kind: MemberKind, mode: DefinitionMode, index: u32, content: u128 },
}

/// `decode` against the request's leaves (`Some`), or `decode_standalone` (`None`: the leaves are rebuilt and returned).
fn decode_against(
    bytes: &[u8],
    current: Option<&SkeletonRoster>,
    executor: &dm_exec::BuildExecutor,
) -> CodecResult<Option<(Restored, Option<SkeletonRoster>)>> {
    let started = std::time::Instant::now();
    let mut input = Reader::new(bytes);
    let magic = input.bytes_exact(MAGIC.len())?;
    if magic != MAGIC {
        return error("not a stored front-end tree");
    }
    let (tree_symbols, texts, ids) = read_table(&mut input, None)?;
    input.use_dictionary(dm_ir::exact_codec::Dictionary::new(
        ids.into_iter().map(|id| (id, tree_symbols.shared_text(id).cloned())),
    ));
    let (symbols, _, _) = read_table(&mut input, Some(&texts))?;
    let engine = if input.bool()? { Some(read_engine(&mut input, &texts)?) } else { None };
    drop(texts);
    let count = input.count()?;
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        parts.push(input.sized()?);
    }
    let tables = started.elapsed();
    // Leaves, compared with the request's row by row. A stored meaning is compared by its bytes with the encoding of the
    // request's meaning (the encoding is exact, so equal bytes are equal meanings); once proven, the tree takes the request's
    // own owner of it, as a tree built from these leaves does.
    let leaf_count = input.usize()?;
    let mut bound: Vec<Option<&Arc<MemberMetadata>>> = vec![None; parts.len()];
    // (stored meaning, request meaning) pairs still to compare by bytes.
    let mut checks: Vec<(usize, &Arc<MemberMetadata>)> = Vec::new();
    // Without the request's leaves the stored ones are read as they are; every meaning is then decoded.
    let Some(current) = current else {
        let mut stored_leaves = Vec::with_capacity(leaf_count.min(1 << 24));
        for _ in 0..leaf_count {
            stored_leaves.push(match input.u8()? {
                0 => StoredLeaf::Type { path: input.symbol()?, explicit_parent: input.option_symbol()? },
                1 => StoredLeaf::Member {
                    owner: input.symbol()?,
                    name: input.symbol()?,
                    kind: read_kind(&mut input)?,
                    mode: read_mode(&mut input)?,
                    index: input.u32()?,
                    content: input.u128()?,
                },
                other => return error(format!("invalid leaf tag {other}")),
            });
        }
        let leaves = DecodedHead { symbols, tree_symbols, engine, tables, started };
        return decode_tree(input, &parts, &bound, 0, Some(stored_leaves), leaves, executor).map(Some);
    };
    if leaf_count != current.len() {
        return Ok(None);
    }
    for row in current.iter() {
        let equal = match (input.u8()?, row) {
            (0, Skeleton::Type { path, explicit_parent }) => {
                input.symbol()? == *path && input.option_symbol()? == *explicit_parent
            }
            (1, Skeleton::Member { owner, name, kind, mode, metadata, content }) => {
                let same = input.symbol()? == *owner
                    && input.symbol()? == *name
                    && read_kind(&mut input)? == *kind
                    && read_mode(&mut input)? == *mode;
                let index = input.u32()? as usize;
                let stored_content = input.u128()?;
                let slot = bound.get_mut(index).ok_or_else(|| CodecError("metadata index outside the table".into()))?;
                match slot {
                    Some(owner) if Arc::ptr_eq(owner, metadata) => {}
                    Some(_) => checks.push((index, metadata)),
                    None => {
                        *slot = Some(metadata);
                        checks.push((index, metadata));
                    }
                }
                same && stored_content == *content
            }
            (0 | 1, _) => false,
            (other, _) => return error(format!("invalid leaf tag {other}")),
        };
        if !equal {
            return Ok(None);
        }
    }
    let encoder = input.writer_for_comparison();
    let same = parallel_chunks(executor, &checks, |chunk| {
        let mut out = encoder.sibling();
        chunk.iter().all(|&(index, metadata)| {
            out.bytes.clear();
            metadata.encode_exact(&mut out).is_ok() && out.bytes == parts[index]
        })
    });
    if !same.into_iter().all(|same| same) {
        return Ok(None);
    }
    let compared = checks.len();
    drop(checks);
    let head = DecodedHead { symbols, tree_symbols, engine, tables, started };
    decode_tree(input, &parts, &bound, compared, None, head, executor).map(Some)
}

/// What `decode_against` read before the leaves.
struct DecodedHead {
    symbols: SymbolTable,
    tree_symbols: SymbolTable,
    engine: Option<EngineSeed>,
    tables: std::time::Duration,
    started: std::time::Instant,
}

/// The meanings and the tree after the leaves (`decode_against`); with `stored_leaves`, the leaves are rebuilt from the
/// record and returned with the tree.
fn decode_tree(
    mut input: Reader<'_>,
    parts: &[&[u8]],
    bound: &[Option<&Arc<MemberMetadata>>],
    compared: usize,
    stored_leaves: Option<Vec<StoredLeaf>>,
    head: DecodedHead,
    executor: &dm_exec::BuildExecutor,
) -> CodecResult<(Restored, Option<SkeletonRoster>)> {
    let DecodedHead { symbols, tree_symbols, engine, tables, started } = head;
    // The meanings no leaf holds (the tree's normalized ones) are decoded.
    let unbound: Vec<usize> = (0..parts.len()).filter(|&index| bound[index].is_none()).collect();
    let decoded = parallel_chunks(executor, &unbound, |chunk| {
        chunk
            .iter()
            .map(|&index| {
                let mut reader = input.sibling(parts[index]);
                let meaning = MemberMetadata::decode_exact(&mut reader)?;
                if !reader.is_empty() {
                    return error("trailing bytes after a stored meaning");
                }
                Ok((index, Arc::new(meaning)))
            })
            .collect::<CodecResult<Vec<_>>>()
    });
    let mut table: Vec<Option<Arc<MemberMetadata>>> = bound.iter().map(|owner| owner.map(Arc::clone)).collect();
    for chunk in decoded {
        for (index, meaning) in chunk? {
            table[index] = Some(meaning);
        }
    }
    let table: Vec<Arc<MemberMetadata>> =
        table.into_iter().map(|meaning| meaning.expect("every meaning bound or decoded")).collect();
    let leaves = started.elapsed() - tables;
    let metadata = |index: u32| -> CodecResult<Arc<MemberMetadata>> {
        table
            .get(index as usize)
            .cloned()
            .ok_or_else(|| CodecError("metadata index outside the table".into()))
    };
    let stored_leaves = match stored_leaves {
        Some(rows) => Some(SkeletonRoster::from_owned(
            rows.into_iter()
                .map(|row| {
                    Ok(match row {
                        StoredLeaf::Type { path, explicit_parent } => Skeleton::Type { path, explicit_parent },
                        StoredLeaf::Member { owner, name, kind, mode, index, content } => {
                            Skeleton::Member { owner, name, kind, mode, metadata: metadata(index)?, content }
                        }
                    })
                })
                .collect::<CodecResult<Vec<_>>>()?,
        )),
        None => None,
    };
    let count = input.count()?;
    let mut types = Vec::with_capacity(count);
    for _ in 0..count {
        let path = input.symbol()?;
        let parent = read_option_index(&mut input)?.map(TypeId);
        let explicit_parent = input.bool()?;
        let synthetic = input.bool()?;
        let members = input.count()?;
        let mut ids = Vec::with_capacity(members);
        for _ in 0..members {
            ids.push(MemberId(input.u32()?));
        }
        types.push(TypeNode { path, parent, explicit_parent, synthetic, members: ids.into() });
    }
    let count = input.count()?;
    let mut members = Vec::with_capacity(count);
    for _ in 0..count {
        members.push(MemberNode {
            definition: read_mode(&mut input)?,
            owner: TypeId(input.u32()?),
            name: input.symbol()?,
            kind: read_kind(&mut input)?,
            metadata: metadata(input.u32()?)?,
            content: input.u128()?,
            previous: read_option_index(&mut input)?.map(MemberId),
        });
    }
    let count = input.count()?;
    let mut order = Vec::with_capacity(count);
    for _ in 0..count {
        order.push(MemberId(input.u32()?));
    }
    let count = input.count()?;
    let mut host_selections = BTreeMap::new();
    for _ in 0..count {
        let owner = input.symbol()?;
        let callable_names = read_symbols(&mut input)?;
        let declared_variable_names = read_symbols(&mut input)?;
        let requests = input.count()?;
        let mut scalar_requests = Vec::with_capacity(requests);
        for _ in 0..requests {
            use crate::constant_resolution::ScalarQuery;
            let tag = input.u8()?;
            let (owner, name) = (input.symbol()?, input.symbol()?);
            scalar_requests.push(match tag {
                0 => ScalarQuery::Const { owner, name },
                1 => ScalarQuery::DeclaredDefault { owner, name },
                2 => ScalarQuery::EffectiveDefault { owner, name },
                other => return error(format!("invalid scalar query {other}")),
            });
        }
        host_selections.insert(
            owner,
            Arc::new(crate::HostDeclarationSelection {
                callable_names,
                declared_variable_names,
                scalar_requests: scalar_requests.into(),
            }),
        );
    }
    let count = input.count()?;
    let mut member_callable_names = BTreeMap::new();
    for _ in 0..count {
        member_callable_names.insert(input.symbol()?, input.u8()?);
    }
    let count = input.count()?;
    let mut owner_ancestry = BTreeMap::new();
    for _ in 0..count {
        owner_ancestry.insert(input.symbol()?, read_symbols(&mut input)?);
    }
    let authored_type_start = read_option_index(&mut input)?;
    let count = input.count()?;
    let mut by_path = HashMap::with_capacity(count);
    for _ in 0..count {
        by_path.insert(input.symbol()?, TypeId(input.u32()?));
    }
    let count = input.count()?;
    let mut direct = HashMap::with_capacity(count);
    for _ in 0..count {
        let owner = TypeId(input.u32()?);
        let name = input.symbol()?;
        let kind = read_kind(&mut input)?;
        direct.insert((owner, name, kind), MemberId(input.u32()?));
    }
    let count = input.count()?;
    let mut declaration_targets = Vec::with_capacity(count);
    for _ in 0..count {
        let value = input.var()?;
        let id = u32::try_from(value >> 1).map_err(|_| CodecError("target overflow".into()))?;
        declaration_targets.push(if value & 1 == 0 { Target::Type(TypeId(id)) } else { Target::Member(MemberId(id)) });
    }
    let identity = input.u128()?;
    let inventory = crate::resolver::ResolverInventory::decode_exact(&mut input)?;
    let count = input.count()?;
    let mut intrinsic_fields = HashMap::with_capacity(count);
    for _ in 0..count {
        let key = (input.symbol()?, input.symbol()?);
        intrinsic_fields.insert(key, OpaqueFieldBase::decode_exact(&mut input)?);
    }
    if !input.is_empty() {
        return error("trailing bytes after a stored front-end tree");
    }
    // Every slot a row names must exist; a stored tree is never trusted to index out of bounds.
    let slots = members.len();
    let type_count = types.len();
    let valid_member = |id: MemberId| id.index() < slots;
    let valid_type = |id: TypeId| id.index() < type_count;
    if !types.iter().all(|node| node.parent.is_none_or(valid_type) && node.members.iter().all(|&id| valid_member(id)))
        || !members.iter().all(|member| valid_type(member.owner) && member.previous.is_none_or(valid_member))
        // A stable splice frees the slots of removed members: the order names at most every slot, each once.
        || order.len() > slots
        || {
            let mut seen = vec![false; slots];
            !order.iter().all(|id| id.index() < slots && !std::mem::replace(&mut seen[id.index()], true))
        }
        || !order.iter().all(|&id| valid_member(id))
        || !by_path.values().all(|&id| valid_type(id))
        || !direct.iter().all(|(&(owner, _, _), &id)| valid_type(owner) && valid_member(id))
        || !declaration_targets.iter().all(|target| match *target {
            Target::Type(id) => valid_type(id),
            Target::Member(id) => valid_member(id),
        })
    {
        return error("stored front-end tree names a slot it does not hold");
    }
    let tree = SemanticTree {
        symbols: Arc::new(tree_symbols),
        types: types.into(),
        members: members.into(),
        member_order: crate::MemberOrder::from_ids(order),
        host_selections: Arc::new(host_selections),
        member_callable_names: Arc::new(member_callable_names),
        owner_ancestry: Arc::new(owner_ancestry),
        change_since: None,
        authored_type_start,
        default_edits: None,
        appended_callables: None,
        by_path: Arc::new(by_path),
        direct: Arc::new(direct),
        declaration_targets: declaration_targets.into(),
        identity,
        inventory: Arc::new(inventory),
        intrinsic_fields: Arc::new(intrinsic_fields),
    };
    crate::change_set::record_outcome(format!(
        "frontend stored tree decode: symbols and metadata={:.3}s ({} meanings, {} compared, {} decoded) leaves={:.3}s tree={:.3}s",
        tables.as_secs_f64(),
        table.len(),
        compared,
        unbound.len(),
        leaves.as_secs_f64(),
        (started.elapsed() - tables - leaves).as_secs_f64()
    ));
    Ok((Restored { tree, symbols, engine }, stored_leaves))
}

/// The first field in which two trees differ, comparing every stored field exactly (slots included); `None` when equal.
/// `DMB_FRONTEND_VERIFY=1` compares a restored tree with the one built for the same request.
pub(crate) fn first_difference(a: &SemanticTree, b: &SemanticTree) -> Option<String> {
    if a.symbols.ordered() != b.symbols.ordered() {
        return Some("symbols".into());
    }
    if a.types.len() != b.types.len() {
        return Some("type count".into());
    }
    for (index, (x, y)) in a.types.iter().zip(b.types.iter()).enumerate() {
        if x.path != y.path
            || x.parent != y.parent
            || x.explicit_parent != y.explicit_parent
            || x.synthetic != y.synthetic
            || x.members != y.members
        {
            return Some(format!("type {index}"));
        }
    }
    if a.members.len() != b.members.len() {
        return Some("member slots".into());
    }
    for (slot, (x, y)) in a.members.iter().zip(b.members.iter()).enumerate() {
        if x != y {
            return Some(format!("member slot {slot}: {x:?} vs {y:?}"));
        }
    }
    if !a.member_order.iter().eq(b.member_order.iter()) {
        return Some("member order".into());
    }
    if a.host_selections != b.host_selections {
        return Some("host selections".into());
    }
    if a.member_callable_names != b.member_callable_names {
        return Some("callable names".into());
    }
    if a.owner_ancestry != b.owner_ancestry {
        return Some("owner ancestry".into());
    }
    if a.authored_type_start != b.authored_type_start {
        return Some("authored type start".into());
    }
    if a.by_path != b.by_path {
        return Some("type paths".into());
    }
    if a.direct != b.direct {
        return Some("direct members".into());
    }
    if a.declaration_targets != b.declaration_targets {
        return Some("declaration targets".into());
    }
    if a.identity != b.identity {
        return Some("identity".into());
    }
    let inventory = |tree: &SemanticTree| {
        let mut out = Writer::default();
        tree.inventory.encode_exact(&mut out);
        out.bytes
    };
    if inventory(a) != inventory(b) {
        return Some("resolver inventory".into());
    }
    if a.intrinsic_fields != b.intrinsic_fields {
        return Some("intrinsic fields".into());
    }
    if a.change_since.is_some() || b.change_since.is_some() {
        return Some("change since".into());
    }
    if a.default_edits.is_some() != b.default_edits.is_some() || a.appended_callables.is_some() != b.appended_callables.is_some()
    {
        return Some("per-revision edits".into());
    }
    None
}

#[cfg(test)]
#[path = "tree_codec_tests.rs"]
mod tests;

/// `work` over `items` in chunks on the request's executor, results in chunk order.
fn parallel_chunks<T: Sync, R: Send>(
    executor: &dm_exec::BuildExecutor,
    items: &[T],
    work: impl Fn(&[T]) -> R + Sync,
) -> Vec<R> {
    let chunk = items.len().div_ceil(executor.workers().max(1) * 4).max(1024);
    let chunks: Vec<&[T]> = items.chunks(chunk).collect();
    if chunks.len() <= 1 {
        return chunks.into_iter().map(&work).collect();
    }
    let results: Vec<std::sync::Mutex<Option<R>>> = chunks.iter().map(|_| std::sync::Mutex::new(None)).collect();
    executor.scope(|scope| {
        for (slot, chunk) in results.iter().zip(&chunks) {
            let work = &work;
            scope.spawn(move |_| {
                *slot.lock().unwrap_or_else(|error| error.into_inner()) = Some(work(chunk));
            });
        }
    });
    results
        .into_iter()
        .map(|slot| slot.into_inner().unwrap_or_else(|error| error.into_inner()).expect("every chunk ran"))
        .collect()
}

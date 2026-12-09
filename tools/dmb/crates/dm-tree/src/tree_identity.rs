use super::*;
use xxhash_rust::xxh3::Xxh3;

#[cfg(test)]
pub(crate) fn declaration_identity(
    skeletons: &[Skeleton],
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    declaration_identity_rows(skeletons.iter().map(|row| (row, None)), fields)
}
pub(crate) fn declaration_identity_view(
    rows: crate::skeleton_roster::SkeletonView<'_>,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    declaration_identity_rows(rows.iter().map(|row| (row, None)), fields)
}
/// Byte sink of the identity rows: the streaming hasher, or a buffer hashed in one call (the same
/// digest; one update per field over 344k rows cost a few hundred ms per request).
trait RowSink {
    fn update(&mut self, bytes: &[u8]);
}
impl RowSink for Xxh3 {
    fn update(&mut self, bytes: &[u8]) {
        Xxh3::update(self, bytes);
    }
}
impl RowSink for Vec<u8> {
    fn update(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }
}
fn update_row(bytes: &mut impl RowSink, skeleton: &Skeleton, fingerprint: Option<u128>) {
    match skeleton {
        Skeleton::Type {
            path,
            explicit_parent,
        } => {
            bytes.update(&[0]);
            bytes.update(&path.bits().to_le_bytes());
            bytes.update(&[u8::from(explicit_parent.is_some())]);
            bytes.update(
                &explicit_parent
                    .map(SymbolId::bits)
                    .unwrap_or(0)
                    .to_le_bytes(),
            );
        }
        Skeleton::Member {
            owner,
            name,
            kind,
            mode,
            metadata,
            content,
        } => {
            bytes.update(&[1]);
            bytes.update(&owner.bits().to_le_bytes());
            bytes.update(&name.bits().to_le_bytes());
            bytes.update(&[*kind as u8]);
            bytes.update(&[*mode as u8]);
            bytes.update(&content.to_le_bytes());
            bytes.update(
                &fingerprint
                    .unwrap_or_else(|| metadata_fingerprint(metadata))
                    .to_le_bytes(),
            );
        }
    }
}
fn finish_identity(mut bytes: Xxh3, fields: &[dm_ir::OpaqueFieldBase]) -> u128 {
    let mut catalog = fields.iter().collect::<Vec<_>>();
    catalog.sort_by_key(|field| (field.owner, field.name));
    catalog.dedup();
    for field in catalog {
        let data = field.canonical_bytes();
        bytes.update(&(data.len() as u64).to_le_bytes());
        bytes.update(&data);
    }
    bytes.digest128()
}
fn row_owner(skeleton: &Skeleton) -> SymbolId {
    match skeleton {
        Skeleton::Type { path, .. } => *path,
        Skeleton::Member { owner, .. } => *owner,
    }
}
/// The digest of one owner's rows in their order: the identity's per-owner part. A
/// `TypeContribution` computes it once, when the owner's rows change.
pub(crate) fn owner_digest<'a>(rows: impl IntoIterator<Item = (&'a Skeleton, Option<u128>)>) -> u128 {
    let mut bytes = Xxh3::new();
    for (row, fingerprint) in rows {
        update_row(&mut bytes, row, fingerprint);
    }
    bytes.digest128()
}
/// The declaration identity (v4) from its two parts: the owner of every row in declaration order
/// (which fixes how the owners' rows interleave) and, per owner in symbol order, the digest of its
/// rows. A request that changes a few owners hashes the order (8 bytes a row, no lookup) and
/// takes every other owner's digest as it was, instead of every row's bytes.
fn compose_identity(
    order: impl IntoIterator<Item = SymbolId>,
    owners: impl IntoIterator<Item = (SymbolId, u128)>,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    let mut buffer: Vec<u8> = Vec::with_capacity(1 << 22);
    buffer.extend_from_slice(b"dm-tree-v4\0");
    let mut rows = 0u64;
    for owner in order {
        buffer.extend_from_slice(&owner.bits().to_le_bytes());
        rows += 1;
    }
    buffer.extend_from_slice(&rows.to_le_bytes());
    for (owner, digest) in owners {
        buffer.extend_from_slice(&owner.bits().to_le_bytes());
        buffer.extend_from_slice(&digest.to_le_bytes());
    }
    let mut hasher = Xxh3::new();
    hasher.update(&buffer);
    finish_identity(hasher, fields)
}
/// The identity of a flat row sequence (no retained contributions): rows grouped by owner here.
fn declaration_identity_rows<'a>(
    rows: impl IntoIterator<Item = (&'a Skeleton, Option<u128>)>,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    let mut order = Vec::new();
    let mut owners: std::collections::BTreeMap<SymbolId, Xxh3> = std::collections::BTreeMap::new();
    for (row, fingerprint) in rows {
        let owner = row_owner(row);
        order.push(owner);
        update_row(owners.entry(owner).or_insert_with(Xxh3::new), row, fingerprint);
    }
    compose_identity(order, owners.into_iter().map(|(owner, bytes)| (owner, bytes.digest128())), fields)
}
#[cfg(test)]
pub(crate) fn retained_declaration_identity(
    prefix: &[Skeleton],
    index: &crate::declaration_contributions::KeyedDeclarations,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    retained_identity(prefix.iter(), index, fields)
}
pub(crate) fn retained_declaration_identity_view(
    prefix: crate::skeleton_roster::SkeletonView<'_>,
    index: &crate::declaration_contributions::KeyedDeclarations,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    retained_identity(prefix.iter(), index, fields)
}
/// The identity of `prefix` rows (engine rows, not in the index) followed by the index's rows,
/// equal to the flat identity of the same sequence. An owner with no prefix row takes its
/// contribution's digest; one with prefix rows (an engine type) hashes them and its index rows.
fn retained_identity<'a>(
    prefix: impl Iterator<Item = &'a Skeleton>,
    index: &crate::declaration_contributions::KeyedDeclarations,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    let prefix: Vec<&Skeleton> = prefix.collect();
    let mut prefixed: std::collections::BTreeMap<SymbolId, Vec<&Skeleton>> = std::collections::BTreeMap::new();
    for row in &prefix {
        prefixed.entry(row_owner(row)).or_default().push(row);
    }
    let order = prefix
        .iter()
        .map(|row| row_owner(row))
        .chain(index.roster().iter().map(|handle| handle.owner));
    let mut owners: Vec<(SymbolId, u128)> = Vec::with_capacity(index.owners().len() + prefixed.len());
    let mut indexed = index.owners().peekable();
    let mut prefix_owners = prefixed.iter().peekable();
    loop {
        let next_indexed = indexed.peek().map(|(owner, _)| **owner);
        let next_prefixed = prefix_owners.peek().map(|(owner, _)| **owner);
        match (next_indexed, next_prefixed) {
            (None, None) => break,
            (Some(owner), prefixed_owner) if prefixed_owner.is_none_or(|other| owner < other) => {
                let (_, contribution) = indexed.next().expect("peeked");
                owners.push((owner, contribution.digest()));
            }
            (indexed_owner, Some(owner)) => {
                let (_, rows) = prefix_owners.next().expect("peeked");
                let contribution = (indexed_owner == Some(owner)).then(|| indexed.next().expect("peeked").1);
                let digest = owner_digest(
                    rows.iter()
                        .map(|row| (*row, None))
                        .chain(contribution.into_iter().flat_map(|contribution| {
                            contribution.rows().iter().map(|row| (&row.skeleton, Some(row.metadata_fingerprint())))
                        })),
                );
                owners.push((owner, digest));
            }
            (Some(_), None) => unreachable!("handled by the first arm"),
        }
    }
    compose_identity(order, owners, fields)
}
pub(crate) fn retained_projected_identity(
    parents: impl IntoIterator<Item = (SymbolId, Option<SymbolId>)>,
    index: &crate::declaration_contributions::KeyedDeclarations,
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    let prefix: Vec<Skeleton> = parents
        .into_iter()
        .map(|(path, explicit_parent)| Skeleton::Type { path, explicit_parent })
        .collect();
    retained_identity(prefix.iter(), index, fields)
}
#[cfg(test)]
pub(crate) fn projected_declaration_identity(
    parents: impl IntoIterator<Item = (SymbolId, Option<SymbolId>)>,
    skeletons: &[Skeleton],
    fields: &[dm_ir::OpaqueFieldBase],
) -> u128 {
    let prefix: Vec<Skeleton> = parents
        .into_iter()
        .map(|(path, explicit_parent)| Skeleton::Type { path, explicit_parent })
        .collect();
    declaration_identity_rows(
        prefix.iter().map(|row| (row, None)).chain(skeletons.iter().map(|row| (row, None))),
        fields,
    )
}

pub(crate) fn metadata_fingerprint(metadata: &MemberMetadata) -> u128 {
    let mut bytes = Xxh3::new();
    bytes.update(&[u8::from(metadata.inherited_opaque.is_some())]);
    if let Some(base) = &metadata.inherited_opaque {
        bytes.update(&base.canonical_bytes());
    }
    for symbol in [
        metadata.declared_type,
        metadata.list_element_type,
        metadata.display_name,
    ] {
        bytes.update(&[u8::from(symbol.is_some())]);
        bytes.update(&symbol.map(SymbolId::bits).unwrap_or(0).to_le_bytes());
    }
    bytes.update(&[u8::from(metadata.array.is_some())]);
    if let Some(array) = &metadata.array {
        let data = array.canonical_bytes();
        bytes.update(&(data.len() as u64).to_le_bytes());
        bytes.update(&data);
    }
    bytes.update(&[u8::from(metadata.procedure.is_some())]);
    if let Some(procedure) = &metadata.procedure {
        let value = procedure.canonical_bytes();
        bytes.update(&(value.len() as u64).to_le_bytes());
        bytes.update(&value);
    }
    bytes.update(&[u8::from(metadata.declared_initializer.is_some())]);
    if let Some(initializer) = &metadata.declared_initializer {
        let data = initializer.canonical_bytes();
        bytes.update(&(data.len() as u64).to_le_bytes());
        bytes.update(&data);
    }
    bytes.update(&[u8::from(metadata.initializer.is_some())]);
    if let Some(initializer) = &metadata.initializer {
        let data = initializer.canonical_bytes();
        bytes.update(&(data.len() as u64).to_le_bytes());
        bytes.update(&data);
    }
    bytes.update(&[u8::from(metadata.resolved_constant.is_some())]);
    if let Some(value) = &metadata.resolved_constant {
        let data = value.canonical_bytes();
        bytes.update(&(data.len() as u64).to_le_bytes());
        bytes.update(&data);
    }
    bytes.update(&metadata.flags.to_le_bytes());
    bytes.update(&metadata.canonical);
    bytes.digest128()
}

#[cfg(test)]
mod tests;

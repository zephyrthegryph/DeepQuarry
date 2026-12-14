//! Captured map/resource output stage over the common frozen linker inventory.
use crate::{
    assets::{self, ResourceProjection},
    map_output::{self, DescriptorPlan},
    map_projection::{InstanceKind, Projection},
    symbolic::FrozenBatch,
};
use dm_link::Key;
use dm_tree::{frontend::ColdFrontend, maps::MapPlan};
use std::collections::{BTreeMap, BTreeSet};
pub struct CapturedOutputStage<'a> {
    pub source: &'a ColdFrontend,
    pub maps: &'a [MapPlan],
    pub map: Option<&'a Projection>,
    pub descriptors: Option<&'a DescriptorPlan>,
    pub resources: &'a ResourceProjection,
    pub skin: Option<&'a crate::skin::Plan>,
}
impl crate::composition::NonTextOutputStage for CapturedOutputStage<'_> {
    fn required_types(&self) -> Vec<dm_ir::SymbolId> {
        let mut seen = BTreeSet::new();
        self.map
            .into_iter()
            .flat_map(|map| map.instances.iter())
            .map(|instance| instance.atom.type_path)
            .filter(|path| seen.insert(*path))
            .collect()
    }
    fn resource_contents(&self) -> Option<u128> {
        Some(resource_contents(self.resources))
    }
    fn resource_names(&self) -> Vec<(u128, dm_ir::SymbolId)> {
        self.resources.roster.iter().map(|row| (row.content, row.alias)).collect()
    }
    fn validate_source(&self, frontend: &ColdFrontend) -> Result<(), String> {
        if frontend.snapshot.tree.identity() != self.source.snapshot.tree.identity()
            || frontend.snapshot.occurrences.tree_identity()
                != self.source.snapshot.occurrences.tree_identity()
        {
            return Err("nontext stage differs from source model".into());
        }
        let mut included = Vec::new();
        for item in &frontend.plan.items {
            if let dm_preprocess::regions::OrderedItem::NonText { occurrence, kind } = *item {
                match kind {
                    dm_preprocess::regions::NonTextKind::Map => included.push(occurrence),
                    dm_preprocess::regions::NonTextKind::Skin => {}
                }
            }
        }
        let expected_skin_count = frontend
            .plan
            .non_text(dm_preprocess::regions::NonTextKind::Skin)
            .count();
        match self.skin {
            Some(skin) => {
                let expected = crate::skin::plan(frontend, &skin.sources)?;
                if expected.model != skin.model {
                    return Err("skin projection source identity mismatch".into());
                }
            }
            None if expected_skin_count != 0 => {
                return Err("included skin output projection absent".into())
            }
            None => (),
        }
        if included.len() != self.maps.len() {
            return Err("nontext map occurrence coverage mismatch".into());
        }
        for (map, occurrence) in self.maps.iter().zip(included) {
            if usize::try_from(map.captured.include_occurrence).ok() != Some(occurrence) {
                return Err("map encounter order differs from manifest".into());
            }
            crate::map_identity::capture(frontend, map)?;
        }
        match (self.map, self.descriptors, self.maps.is_empty()) {
            (None, None, true) => (),
            (Some(map), Some(descriptors), false) => {
                let expected = map_output::descriptors(frontend, map, self.maps)
                    .map_err(|error| format!("map descriptor coverage: {error:?}"))?;
                if expected.keys != descriptors.keys
                    || expected.initializers != descriptors.initializers
                    || expected.entries.len() != descriptors.entries.len()
                    || expected
                        .entries
                        .iter()
                        .zip(descriptors.entries.iter())
                        .any(|(left, right)| left.key != right.key || left.content != right.content)
                {
                    return Err("map descriptor source identity mismatch".into());
                }
            }
            _ => return Err("map projection/descriptors occurrence coverage mismatch".into()),
        }
        Ok(())
    }
    fn apply(
        &self,
        dmb: &mut byond_dmb::dmb::Dmb,
        batch: &FrozenBatch,
    ) -> Result<BTreeSet<Key>, String> {
        apply_output(
            dmb,
            batch,
            self.map,
            self.descriptors,
            self.resources,
            self.skin,
        )
    }
}
/// The content keys of every archived alias, in archive order.
fn resource_contents(resources: &ResourceProjection) -> u128 {
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    hash.update(b"dm-resource-contents-v1\0");
    for row in resources.roster.iter() {
        hash.update(&row.alias.bits().to_le_bytes());
        hash.update(&row.content.to_le_bytes());
    }
    hash.digest128()
}
fn apply_output(
    dmb: &mut byond_dmb::dmb::Dmb,
    batch: &FrozenBatch,
    map: Option<&Projection>,
    descriptors: Option<&DescriptorPlan>,
    resources: &ResourceProjection,
    skin: Option<&crate::skin::Plan>,
) -> Result<BTreeSet<Key>, String> {
    assets::attach_resources(dmb, resources, &batch.tables)
        .map_err(|error| format!("resource composition: {error:?}"))?;
    if let Some(skin) = skin {
        crate::skin::attach(dmb, skin, resources, &batch.tables)?;
    }
    let mut covered = resources
        .inventory
        .iter()
        .map(|entry| entry.key)
        .collect::<BTreeSet<_>>();
    if let (Some(projection), Some(descriptors)) = (map, descriptors) {
        // Wire identity validation after class projection, not a source
        // ancestry query against mutable output records.
        let mut class_mobs = BTreeMap::new();
        for (index, mob) in dmb.mobs.iter().enumerate() {
            let index = u32::try_from(index).map_err(|_| "mob descriptor index overflow")?;
            if class_mobs.insert(mob.class, index).is_some() {
                return Err("ambiguous emitted mob class descriptor".into());
            }
        }
        let mut mob_descriptors = BTreeMap::new();
        for instance in projection
            .instances
            .iter()
            .filter(|instance| instance.kind == InstanceKind::Mob)
        {
            let class = batch
                .tables
                .index(Key::Type(instance.atom.type_path))
                .ok_or("map mob type binding absent")?;
            let descriptor = *class_mobs
                .get(&class)
                .ok_or("emitted map mob descriptor absent")?;
            mob_descriptors.insert(instance.atom.type_path, descriptor);
        }
        map_output::attach(
            dmb,
            projection,
            descriptors,
            &batch.tables,
            &mob_descriptors,
        )
        .map_err(|error| format!("map composition: {error:?}"))?;
        covered.extend(descriptors.keys.iter().copied());
        covered.extend(
            descriptors
                .initializers
                .iter()
                .flatten()
                .copied()
                .map(Key::Initializer),
        );
    }
    Ok(covered)
}

/// Privately issued only after validating the complete captured source model.
/// Parsed map documents and origin arrays are not retained by this writer.
pub struct PreparedOutputStage {
    receipt: SourceReceipt,
    map: Option<Projection>,
    descriptors: Option<DescriptorPlan>,
    resources: ResourceProjection,
    skin: crate::skin::Plan,
}
#[derive(PartialEq, Eq)]
struct SourceReceipt {
    tree: u128,
    occurrence_tree: u128,
    occurrences: Vec<(dm_tree::Target, dm_tree::Provenance)>,
    includes: Vec<IncludeReceipt>,
    items: Vec<(u8, usize)>,
}
#[derive(PartialEq, Eq)]
struct IncludeReceipt {
    path: std::sync::Arc<std::path::PathBuf>,
    semantic_path: std::sync::Arc<str>,
    parent: Option<usize>,
    directive_span: dm_syntax::Span,
    directive_line: usize,
    suppressed: bool,
}
impl SourceReceipt {
    fn matches(&self, source: &ColdFrontend) -> bool {
        use dm_preprocess::regions::{NonTextKind, OrderedItem};
        let occurrences = source.snapshot.occurrences.source_order();
        self.tree == source.snapshot.tree.identity()
            && self.occurrence_tree == source.snapshot.occurrences.tree_identity()
            && self.occurrences.len() == occurrences.len()
            && self
                .occurrences
                .iter()
                .zip(occurrences)
                .all(|((target, provenance), entry)| {
                    *target == entry.target && provenance == &entry.provenance
                })
            && self.includes.len() == source.plan.occurrences.len()
            && self
                .includes
                .iter()
                .zip(&source.plan.occurrences)
                .all(|(saved, entry)| {
                    saved.path == entry.path
                        && saved.semantic_path == entry.semantic_path
                        && saved.parent == entry.parent
                        && saved.directive_span == entry.directive_span
                        && saved.directive_line == entry.directive_line
                        && saved.suppressed == entry.suppressed
                })
            && self.items.len() == source.plan.items.len()
            && self
                .items
                .iter()
                .zip(&source.plan.items)
                .all(|(saved, item)| {
                    *saved
                        == match *item {
                            OrderedItem::Text(index) => (0, index),
                            OrderedItem::NonText {
                                occurrence,
                                kind: NonTextKind::Map,
                            } => (1, occurrence),
                            OrderedItem::NonText {
                                occurrence,
                                kind: NonTextKind::Skin,
                            } => (2, occurrence),
                        }
                })
    }
    fn capture(source: &ColdFrontend) -> Self {
        use dm_preprocess::regions::{NonTextKind, OrderedItem};
        Self {
            tree: source.snapshot.tree.identity(),
            occurrence_tree: source.snapshot.occurrences.tree_identity(),
            occurrences: source
                .snapshot
                .occurrences
                .source_order()
                .iter()
                .map(|entry| (entry.target, entry.provenance.clone()))
                .collect(),
            includes: source
                .plan
                .occurrences
                .iter()
                .map(|entry| IncludeReceipt {
                    path: entry.path.clone(),
                    semantic_path: entry.semantic_path.clone(),
                    parent: entry.parent,
                    directive_span: entry.directive_span,
                    directive_line: entry.directive_line,
                    suppressed: entry.suppressed,
                })
                .collect(),
            items: source
                .plan
                .items
                .iter()
                .map(|item| match *item {
                    OrderedItem::Text(index) => (0, index),
                    OrderedItem::NonText {
                        occurrence,
                        kind: NonTextKind::Map,
                    } => (1, occurrence),
                    OrderedItem::NonText {
                        occurrence,
                        kind: NonTextKind::Skin,
                    } => (2, occurrence),
                })
                .collect(),
        }
    }
}
impl PreparedOutputStage {
    pub(super) fn new(
        source: &ColdFrontend,
        maps: &[MapPlan],
        map: Option<Projection>,
        descriptors: Option<DescriptorPlan>,
        resources: ResourceProjection,
        skin: crate::skin::Plan,
    ) -> Result<Self, String> {
        use crate::composition::NonTextOutputStage;
        CapturedOutputStage {
            source,
            maps,
            map: map.as_ref(),
            descriptors: descriptors.as_ref(),
            resources: &resources,
            skin: Some(&skin),
        }
        .validate_source(source)?;
        Ok(Self {
            receipt: SourceReceipt::capture(source),
            map,
            descriptors,
            resources,
            skin,
        })
    }
    pub(super) fn extend_inventory(
        &self,
        inventory: &mut dm_link::LinkInventory,
        symbols: &dm_ir::SymbolTable,
    ) -> Result<(), String> {
        self.resources.extend_inventory(inventory);
        for (id, text) in symbols.ordered() {
            inventory.spellings.push((id, text.as_bytes().into()));
        }
        if let (Some(map), Some(descriptors)) = (&self.map, &self.descriptors) {
            descriptors
                .extend_inventory(map, inventory)
                .map_err(|error| format!("map inventory: {error:?}"))?;
        }
        Ok(())
    }
    pub(super) fn into_archive(self) -> crate::assets::ResourceArchive {
        self.resources.archive
    }
    /// The resource rows, inventory and alias roster this stage writes (a patch renames resources from them).
    pub fn resources(&self) -> &ResourceProjection {
        &self.resources
    }
    /// Identity of the archive this stage will publish.
    pub(crate) fn archive_identity(&self) -> crate::publish::ResourceIdentity {
        self.resources.archive.identity()
    }
    /// Transfer publication bytes while retaining the same authenticated archive
    /// identity. DMB/skin emission reads resource rows and inventory, not RSC bytes.
    pub(super) fn take_archive(&mut self) -> crate::assets::ResourceArchive {
        let identity = self.resources.archive.identity();
        std::mem::replace(
            &mut self.resources.archive,
            crate::assets::ResourceArchive::Retained(identity),
        )
    }
}
impl crate::composition::NonTextOutputStage for PreparedOutputStage {
    fn required_types(&self) -> Vec<dm_ir::SymbolId> {
        let mut seen = BTreeSet::new();
        self.map
            .iter()
            .flat_map(|map| map.instances.iter())
            .map(|instance| instance.atom.type_path)
            .filter(|path| seen.insert(*path))
            .collect()
    }
    fn resource_contents(&self) -> Option<u128> {
        Some(resource_contents(&self.resources))
    }
    fn resource_names(&self) -> Vec<(u128, dm_ir::SymbolId)> {
        self.resources.roster.iter().map(|row| (row.content, row.alias)).collect()
    }
    /// What `apply_output` reads: the map projection and descriptors, the resource rows, inventory, aliases and archive,
    /// and the skin selection with its captured sources (the source receipt only validates, it writes nothing). A skin
    /// source's include occurrence is not read (`skin::attach` reads the sources' count and the selected one's text): an
    /// include added before it moves that number and nothing written.
    fn output_identity(&self) -> Option<Box<dyn crate::composition::OutputIdentity>> {
        let skin_sources: Vec<_> = self
            .skin
            .sources
            .iter()
            .map(|skin| (std::sync::Arc::clone(&skin.path), skin.source_identity, std::sync::Arc::clone(&skin.source)))
            .collect();
        use crate::composition::output_identity;
        Some(Box::new(crate::composition::PartsIdentity(vec![
            output_identity("map projection", self.map.clone()),
            output_identity("map descriptors", self.descriptors.clone()),
            output_identity("resource records", self.resources.records.clone()),
            output_identity("resource inventory", self.resources.inventory.clone()),
            output_identity("resource aliases", std::sync::Arc::clone(&self.resources.roster)),
            output_identity("resource archive", self.resources.archive.identity()),
            output_identity("skin selection", self.skin.model.clone()),
            output_identity("skin sources", skin_sources),
        ])))
    }
    fn validate_source(&self, source: &ColdFrontend) -> Result<(), String> {
        if !self.receipt.matches(source) {
            return Err(
                "prepared nontext stage differs from exact source occurrence/provenance roster"
                    .into(),
            );
        }
        Ok(())
    }
    fn apply(
        &self,
        dmb: &mut byond_dmb::dmb::Dmb,
        batch: &FrozenBatch,
    ) -> Result<BTreeSet<Key>, String> {
        apply_output(
            dmb,
            batch,
            self.map.as_ref(),
            self.descriptors.as_ref(),
            &self.resources,
            Some(&self.skin),
        )
    }
}

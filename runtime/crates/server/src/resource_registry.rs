//! Adapter from protocol-neutral runtime resources to the existing server
//! registration and resource-request boundary.

use crate::{RegisteredResource, ResourceRegistrationTable};
use anyhow::{Context, Result};
use rustydream_protocol::resources::ResourceCacheAdvertisement;
use rustydream_resources::{
    ResourceId, RscResource,
    runtime::{ResourceDeliveryPlan, ResourceRegistry, RscProvenance},
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryResourceBinding {
    pub content_id: ResourceId,
    pub registration: u32,
    pub wire_id: u32,
    pub logical_path: String,
    pub dependencies: Vec<u32>,
    /// Protocol-neutral cache/storage chunks from the registry plan. These are
    /// not treated as DreamSeeker packet boundaries.
    pub planned_chunks: Vec<Range<usize>>,
}

#[derive(Clone, Debug)]
struct OwnedRegisteredResource {
    wire_id: u32,
    resource_type: u8,
    name: String,
    bytes: Vec<u8>,
    provenance: Option<RscProvenance>,
    transfer_id: Option<u32>,
}

/// Owned, stable server view of one registry delivery closure.
///
/// Content and names are snapshotted so later generated-resource mutations do
/// not invalidate an active session. Rebuild the adapter for a later manifest
/// revision; an already connected session continues serving its original
/// advertised bytes.
#[derive(Clone, Debug)]
pub struct RegistryDeliveryAdapter {
    resources: Vec<OwnedRegisteredResource>,
    bindings: Vec<RegistryResourceBinding>,
    by_content: BTreeMap<ResourceId, u32>,
    total_bytes: usize,
}

impl RegistryDeliveryAdapter {
    pub fn from_plan(registry: &ResourceRegistry, plan: &ResourceDeliveryPlan) -> Result<Self> {
        let mut resources = Vec::with_capacity(plan.resources.len());
        let mut bindings = Vec::with_capacity(plan.resources.len());
        let mut by_content = BTreeMap::new();
        let mut used_wire_ids = BTreeSet::new();
        let mut observed_total = 0usize;

        // Compiler ids are externally meaningful and take priority over ids
        // assigned to generated resources, independent of plan order.
        for content_id in &plan.resources {
            let resource = registry.get(*content_id).with_context(|| {
                format!("delivery plan references unknown resource {content_id}")
            })?;
            if let Some(provenance) = resource.provenance {
                anyhow::ensure!(
                    used_wire_ids.insert(provenance.compiler_unique_id),
                    "delivery closure has duplicate compiler resource id {}",
                    provenance.compiler_unique_id
                );
            }
        }

        for (position, content_id) in plan.resources.iter().copied().enumerate() {
            anyhow::ensure!(
                !by_content.contains_key(&content_id),
                "delivery plan contains duplicate resource {content_id}"
            );
            let resource = registry.get(content_id).with_context(|| {
                format!("delivery plan references unknown resource {content_id}")
            })?;
            let registration = u32::try_from(position).context("too many planned resources")?;
            let wire_id = resource.provenance.map_or_else(
                || allocate_wire_id(content_id, &mut used_wire_ids),
                |provenance| provenance.compiler_unique_id,
            );
            let planned_chunks = plan
                .chunks
                .iter()
                .filter(|chunk| chunk.id == content_id)
                .map(|chunk| {
                    anyhow::ensure!(
                        chunk.range.start <= chunk.range.end
                            && chunk.range.end <= resource.bytes.len(),
                        "resource plan chunk is outside {content_id}"
                    );
                    Ok(chunk.range.clone())
                })
                .collect::<Result<Vec<_>>>()?;
            validate_chunk_partition(resource.bytes.len(), &planned_chunks)?;
            observed_total = observed_total
                .checked_add(resource.bytes.len())
                .context("planned resource byte count overflow")?;
            let resource_type = resource
                .provenance
                .map_or(0, |provenance| provenance.resource_type & 0x7f);
            resources.push(OwnedRegisteredResource {
                wire_id,
                resource_type,
                name: resource.logical_path.clone(),
                bytes: resource.bytes.clone(),
                provenance: resource.provenance,
                transfer_id: resource
                    .provenance
                    .filter(|provenance| provenance.resource_type & 0x7f != 0)
                    .map(|_| allocate_transfer_id(content_id, wire_id)),
            });
            by_content.insert(content_id, registration);
            bindings.push(RegistryResourceBinding {
                content_id,
                registration,
                wire_id,
                logical_path: resource.logical_path.clone(),
                dependencies: Vec::new(),
                planned_chunks,
            });
        }
        anyhow::ensure!(
            observed_total == plan.total_bytes,
            "delivery plan total byte count does not match registry contents"
        );

        for binding in &mut bindings {
            let resource = registry
                .get(binding.content_id)
                .expect("validated while building adapter");
            binding.dependencies = resource
                .dependencies()
                .map(|dependency| {
                    by_content.get(&dependency).copied().with_context(|| {
                        format!(
                            "delivery plan omitted dependency {dependency} of {}",
                            binding.content_id
                        )
                    })
                })
                .collect::<Result<Vec<_>>>()?;
        }

        Ok(Self {
            resources,
            bindings,
            by_content,
            total_bytes: observed_total,
        })
    }

    pub fn bindings(&self) -> &[RegistryResourceBinding] {
        &self.bindings
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn registration_for(&self, content_id: ResourceId) -> Option<u32> {
        self.by_content.get(&content_id).copied()
    }

    pub fn advertisements(&self) -> Vec<ResourceCacheAdvertisement> {
        self.resources
            .iter()
            .map(|resource| ResourceCacheAdvertisement {
                resource_id: resource.wire_id,
                resource_type: resource.resource_type,
            })
            .collect()
    }

    /// Borrow this immutable snapshot through the existing table and encoder.
    pub fn registration_table(&self) -> Result<ResourceRegistrationTable<'_>> {
        let mut table = ResourceRegistrationTable::new();
        for resource in &self.resources {
            let registered = match (resource.provenance, resource.transfer_id) {
                (Some(provenance), Some(transfer_id)) => RegisteredResource::compiler_binary(
                    RscResource {
                        resource_type: provenance.resource_type,
                        unique_id: provenance.compiler_unique_id,
                        archive_timestamp: provenance.archive_timestamp,
                        original_timestamp: provenance.original_timestamp,
                        name: &resource.name,
                        data: &resource.bytes,
                    },
                    transfer_id,
                )?,
                _ => RegisteredResource::plain(
                    resource.wire_id,
                    resource.resource_type,
                    &resource.name,
                    &resource.bytes,
                )?,
            };
            table.register(registered)?;
        }
        Ok(table)
    }
}

fn allocate_wire_id(content_id: ResourceId, used: &mut BTreeSet<u32>) -> u32 {
    let mut candidate = u32::from_le_bytes(content_id.as_bytes()[..4].try_into().unwrap());
    while !used.insert(candidate) {
        candidate = candidate.wrapping_add(1);
    }
    candidate
}

fn allocate_transfer_id(content_id: ResourceId, advertised_id: u32) -> u32 {
    let mut candidate = u32::from_le_bytes(content_id.as_bytes()[4..8].try_into().unwrap());
    if candidate == advertised_id {
        candidate = candidate.wrapping_add(1);
    }
    candidate
}

fn validate_chunk_partition(byte_len: usize, chunks: &[Range<usize>]) -> Result<()> {
    if byte_len == 0 {
        anyhow::ensure!(chunks.is_empty(), "empty resource has planned chunks");
        return Ok(());
    }
    anyhow::ensure!(
        !chunks.is_empty(),
        "non-empty resource has no planned chunks"
    );
    let mut expected = 0usize;
    for chunk in chunks {
        anyhow::ensure!(
            chunk.start == expected,
            "resource chunks have a gap or overlap"
        );
        expected = chunk.end;
    }
    anyhow::ensure!(
        expected == byte_len,
        "resource chunks do not cover its bytes"
    );
    Ok(())
}

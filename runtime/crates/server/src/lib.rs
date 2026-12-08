//! Network host for RustyDream worlds.

pub mod client_lifecycle;
pub mod mapfeed;
pub mod resource_registry;
pub mod runtime_listener;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::Hash,
    io::{Read, Seek, SeekFrom, Write},
    net::SocketAddr,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    sync::{Arc, LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
struct RuntimeResourceEntry {
    id: u32,
    resource_type: u8,
    logical_path: String,
    path: PathBuf,
    archive_range: Option<(u64, u64)>,
}

#[derive(Clone, Debug, Default)]
pub struct RuntimeResourceCatalog {
    root: PathBuf,
    entries: Vec<RuntimeResourceEntry>,
    by_path: BTreeMap<String, u32>,
    late_archive_by_path: BTreeMap<String, RuntimeResourceEntry>,
    phase_resource_count: usize,
}

fn scan_rsc_catalog(path: &Path) -> Result<Vec<(u32, u8, String, PathBuf, u64, u64)>> {
    let mut file = std::fs::File::open(path)?;
    let archive_len = file.metadata()?.len();
    let mut resources = Vec::new();
    while file.stream_position()? < archive_len {
        let mut outer = [0_u8; 5];
        file.read_exact(&mut outer)?;
        let payload_len = u64::from(u32::from_le_bytes(outer[..4].try_into().unwrap()));
        let payload_start = file.stream_position()?;
        let payload_end = payload_start
            .checked_add(payload_len)
            .context("RSC record offset overflow")?;
        anyhow::ensure!(
            payload_end <= archive_len,
            "truncated RSC record in {}",
            path.display()
        );
        if outer[4] == 1 {
            anyhow::ensure!(
                payload_len >= 18,
                "invalid RSC resource in {}",
                path.display()
            );
            let mut fixed = [0_u8; 17];
            file.read_exact(&mut fixed)?;
            let resource_type = fixed[0] & 0x7f;
            let id = u32::from_le_bytes(fixed[1..5].try_into().unwrap());
            let mut name = Vec::new();
            loop {
                anyhow::ensure!(
                    file.stream_position()? < payload_end,
                    "unterminated RSC name"
                );
                let mut byte = [0_u8; 1];
                file.read_exact(&mut byte)?;
                if byte[0] == 0 {
                    break;
                }
                name.push(byte[0]);
            }
            let data_start = file.stream_position()?;
            resources.push((
                id,
                resource_type,
                String::from_utf8(name)?,
                path.to_owned(),
                data_start,
                payload_end - data_start,
            ));
        }
        file.seek(SeekFrom::Start(payload_end))?;
    }
    Ok(resources)
}

fn load_cache_manifest_capture(path: &Path) -> Result<Vec<(u32, u8)>> {
    let text = std::fs::read_to_string(path)?;
    let line = text
        .lines()
        .find(|line| line.starts_with("type=0x000e "))
        .context("capture has no 0x000e resource table")?;
    let encoded = line
        .split_once("hex=")
        .map(|(_, encoded)| encoded.trim())
        .context("capture resource table has no hex body")?;
    let bytes = hex::decode(encoded)?;
    anyhow::ensure!(
        bytes.len().is_multiple_of(5),
        "invalid cache manifest length"
    );
    Ok(bytes
        .chunks_exact(5)
        .map(|entry| {
            (
                u32::from_le_bytes(entry[..4].try_into().expect("chunk length")),
                entry[4],
            )
        })
        .collect())
}

/// Reduce DreamMaker's append-only record stream to the initialization
/// resource identities DreamDaemon publishes. Paths are aliases for compiler
/// content ids: byte-identical resources can occur under several names, but
/// the phase-two count and packed cache table contain one entry per id.
fn canonicalize_rsc_catalog(
    records: Vec<(u32, u8, String, PathBuf, u64, u64)>,
) -> Result<Vec<(u32, u8, String, Vec<String>, PathBuf, u64, u64)>> {
    let mut final_record_by_path = BTreeMap::new();
    for (index, (_, _, logical_path, _, _, _)) in records.iter().enumerate() {
        let normalized = logical_path.replace('\\', "/");
        if !normalized.is_empty() {
            final_record_by_path.insert(normalized, index);
        }
    }

    let mut resources = Vec::<(u32, u8, String, Vec<String>, PathBuf, u64, u64)>::new();
    let mut resource_by_id = BTreeMap::<u32, usize>::new();
    for (record_index, (id, resource_type, logical_path, archive, offset, len)) in
        records.into_iter().enumerate()
    {
        let normalized = logical_path.replace('\\', "/");
        if !normalized.is_empty() && final_record_by_path.get(&normalized) != Some(&record_index) {
            continue;
        }
        if let Some(&resource_index) = resource_by_id.get(&id) {
            anyhow::ensure!(
                resources[resource_index].1 == resource_type,
                "compiler resource id {id:#010x} has conflicting types"
            );
            if resources[resource_index].2.is_empty() && !normalized.is_empty() {
                resources[resource_index].2 = normalized;
            } else if !normalized.is_empty() {
                resources[resource_index].3.push(normalized);
            }
            continue;
        }
        resource_by_id.insert(id, resources.len());
        resources.push((
            id,
            resource_type,
            normalized,
            Vec::new(),
            archive,
            offset,
            len,
        ));
    }
    Ok(resources)
}

/// Immutable initial map publication shared by every connecting client.
/// Vectors use BYOND's X-major linear order (X, then Y, then Z).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeWorldLayout {
    pub world_name: String,
    pub status: String,
    /// The world's interface (`0x00af`): its `.dmf` text, empty for the client's built-in one.
    pub interface_definition: Vec<u8>,
    /// `client.script` (`0x008d`), empty for none.
    pub client_script: Vec<u8>,
    pub tick_interval_ms: u16,
    pub icon_dimensions: [u16; 2],
    pub view_size: [u16; 2],
    pub dimensions: [u16; 3],
    pub turf_appearances: Vec<u32>,
    pub area_instances: Vec<u32>,
    pub area_appearances: BTreeMap<u32, u32>,
    pub appearances: Vec<RuntimeAppearance>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeAppearance {
    pub id: u32,
    pub kind: RuntimeAppearanceKind,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub icon_state: String,
    pub direction: i32,
    pub opacity: bool,
    pub density: bool,
    pub luminosity: u8,
    pub layer_bits: u64,
    pub plane: i16,
    pub invisibility: u8,
    pub pixel_x: i16,
    pub pixel_y: i16,
    pub pixel_w: i16,
    pub pixel_z: i16,
    pub alpha: u8,
    pub color: Option<String>,
    pub blend_mode: u8,
    pub appearance_flags: u32,
    /// The first byte of the atom's `text` var (DM defaults it to the first letter of the name). It is byte 0 of the
    /// appearance core in every retained capture: `p` for "probe turf" and for the login mob of type "probe mob" renamed
    /// to its key, `L`/`R` for "LEFT RED"/"RIGHT BLUE", `t` for "turf", `a` for "area", `c` for the "client" view center.
    /// `None` writes the kind's letter.
    pub text: Option<u8>,
    /// The atom is a mob a client plays (flag 0x40: DreamDaemon's client mob carries 0x46, an npc 0x06; scene captures).
    pub client: bool,
    /// The verbs the appearance carries (proc indices): the client mob's (`official-516.1687-login.json`: one verb, 3).
    pub verbs: Vec<u16>,
    /// `screen_loc` of a screen object: the text at core offset 33 (`docs/map-appearance-516.1687.md`), carried byte for byte.
    pub screen_loc: Option<String>,
}

impl RuntimeAppearance {
    /// The appearance's flag word (core bytes 12..16): 0x04 for an atom, opacity 0x01, density 0x02, luminosity (up to 7)
    /// in bits 3-5, 0x40 for a client's mob, 0x200 when it does not face south (every non-south atom of the scene captures
    /// has it, every south-facing one not). The view center ("client") has none. It is also the first word of the
    /// `0x0007` eye block when this is the eye's appearance.
    pub fn flag_word(&self) -> u32 {
        if self.kind == RuntimeAppearanceKind::ViewCenter {
            return 0;
        }
        let mut flags = 0x0004_u32;
        flags |= u32::from(self.opacity);
        flags |= u32::from(self.density) << 1;
        flags |= u32::from(self.luminosity.min(7)) << 3;
        if self.client {
            flags |= 0x40;
        }
        // A screen object has it too while facing south (scene 2's screen thing: 0x204).
        if self.direction != 2 || self.screen_loc.is_some() {
            flags |= 0x200;
        }
        flags
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuntimeAppearanceKind {
    Area,
    Turf,
    Movable,
    /// The client's view-center appearance (`0x0038`): DreamDaemon's is named "client", text `c`, with no atom flags and
    /// layer 0.
    ViewCenter,
}

impl RuntimeWorldLayout {
    pub fn uniform(dimensions: [u16; 3]) -> Result<Self> {
        let cells = world_layout_cell_count(dimensions)?;
        Ok(Self {
            world_name: "RustyDream".into(),
            status: String::new(),
            interface_definition: Vec::new(),
            client_script: Vec::new(),
            tick_interval_ms: 100,
            icon_dimensions: [32, 32],
            view_size: [15, 15],
            dimensions,
            turf_appearances: vec![0; cells],
            area_instances: vec![0; cells],
            area_appearances: BTreeMap::from([(0, 1)]),
            appearances: Vec::new(),
        })
    }

    /// Assign compact client area-instance ids by first occurrence while the
    /// appearance serializer is still being connected. Distinct DM areas are
    /// therefore preserved even though they temporarily share appearance 1.
    pub fn from_area_entities(dimensions: [u16; 3], areas: &[u64]) -> Result<Self> {
        let cells = world_layout_cell_count(dimensions)?;
        anyhow::ensure!(
            areas.len() == cells,
            "area topology length does not match world"
        );
        let mut by_entity = BTreeMap::<u64, u32>::new();
        let mut area_instances = Vec::with_capacity(cells);
        for &entity in areas {
            let next = u32::try_from(by_entity.len()).context("too many area instances")?;
            let instance = *by_entity.entry(entity).or_insert(next);
            area_instances.push(instance);
        }
        let area_appearances = by_entity
            .values()
            .copied()
            .map(|instance| (instance, 1))
            .collect();
        Ok(Self {
            world_name: "RustyDream".into(),
            status: String::new(),
            interface_definition: Vec::new(),
            client_script: Vec::new(),
            tick_interval_ms: 100,
            icon_dimensions: [32, 32],
            view_size: [15, 15],
            dimensions,
            turf_appearances: vec![0; cells],
            area_instances,
            area_appearances,
            appearances: Vec::new(),
        })
    }

    pub fn install_area_appearances(
        &mut self,
        area_entities: &[u64],
        appearances_by_entity: &BTreeMap<u64, RuntimeAppearance>,
    ) -> Result<()> {
        anyhow::ensure!(
            area_entities.len() == self.area_instances.len(),
            "area appearance topology length mismatch"
        );
        let mut instance_appearances = BTreeMap::new();
        let mut instance_entities = BTreeMap::new();
        let mut unique = BTreeMap::<RuntimeAppearance, u32>::new();
        let mut records = Vec::new();
        for (&entity, &instance) in area_entities.iter().zip(&self.area_instances) {
            if let Some(previous_entity) = instance_entities.get(&instance) {
                anyhow::ensure!(
                    *previous_entity == entity,
                    "one area instance resolved to multiple entities"
                );
                continue;
            }
            instance_entities.insert(instance, entity);
            let appearance = appearances_by_entity
                .get(&entity)
                .with_context(|| format!("missing appearance for area entity {entity}"))?;
            let appearance_id = if let Some(id) = unique.get(appearance) {
                *id
            } else {
                let id = 6_u32
                    .checked_add(u32::try_from(records.len())?)
                    .context("appearance id overflow")?;
                let mut record = appearance.clone();
                record.id = id;
                unique.insert(appearance.clone(), id);
                records.push(record);
                id
            };
            instance_appearances.insert(instance, appearance_id);
        }
        self.area_appearances = instance_appearances;
        self.appearances = records;
        self.validate()?;
        Ok(())
    }

    pub fn install_turf_appearances(
        &mut self,
        appearances: impl IntoIterator<Item = Result<RuntimeAppearance>>,
    ) -> Result<()> {
        let mut unique = self
            .appearances
            .iter()
            .map(|appearance| {
                let mut key = appearance.clone();
                key.id = 0;
                (key, appearance.id)
            })
            .collect::<BTreeMap<_, _>>();
        let mut turf_appearances = Vec::with_capacity(self.turf_appearances.len());
        for appearance in appearances {
            let mut appearance = appearance?;
            appearance.id = 0;
            let id = if let Some(id) = unique.get(&appearance) {
                *id
            } else {
                let id = 6_u32
                    .checked_add(u32::try_from(self.appearances.len())?)
                    .context("appearance id overflow")?;
                let mut record = appearance.clone();
                record.id = id;
                unique.insert(appearance, id);
                self.appearances.push(record);
                id
            };
            turf_appearances.push(id);
        }
        anyhow::ensure!(
            turf_appearances.len() == self.turf_appearances.len(),
            "turf appearance sequence length does not match world"
        );
        self.turf_appearances = turf_appearances;
        self.validate()?;
        Ok(())
    }

    fn validate(&self) -> Result<usize> {
        let cells = world_layout_cell_count(self.dimensions)?;
        anyhow::ensure!(
            self.turf_appearances.len() == cells,
            "turf topology length does not match world"
        );
        anyhow::ensure!(
            self.area_instances.len() == cells,
            "area topology length does not match world"
        );
        anyhow::ensure!(
            self.area_instances
                .iter()
                .all(|id| self.area_appearances.contains_key(id)),
            "area topology references an unmapped instance"
        );
        Ok(cells)
    }
}

fn world_layout_cell_count(dimensions: [u16; 3]) -> Result<usize> {
    anyhow::ensure!(
        dimensions.into_iter().all(|extent| extent != 0),
        "runtime world dimensions must be non-zero"
    );
    dimensions.into_iter().try_fold(1usize, |total, extent| {
        total
            .checked_mul(usize::from(extent))
            .context("runtime world cell count overflow")
    })
}

#[derive(Clone, Debug)]
struct LoadedRuntimeResource {
    id: u32,
    logical_path: String,
    filename: String,
    bytes: Vec<u8>,
}

impl RuntimeResourceCatalog {
    pub fn first_dmi_registration(&self) -> Option<(u32, u32, &str)> {
        self.entries.iter().enumerate().find_map(|(index, entry)| {
            if entry.resource_type != 3 {
                return None;
            }
            Some((
                u32::try_from(index).ok()?,
                entry.id,
                entry.logical_path.as_str(),
            ))
        })
    }

    pub fn from_project(
        root: impl AsRef<Path>,
        paths: impl IntoIterator<Item = String>,
    ) -> Result<Self> {
        Self::from_project_with_rsc(root, paths, None::<&Path>)
    }

    /// Build a catalog using compiler-assigned wire identities from an RSC
    /// archive when available. Dream Seeker validates these identities during
    /// initialization; a hash of the logical filename is not equivalent.
    pub fn from_project_with_rsc(
        root: impl AsRef<Path>,
        paths: impl IntoIterator<Item = String>,
        archive: Option<impl AsRef<Path>>,
    ) -> Result<Self> {
        let root = root.as_ref().canonicalize()?;
        anyhow::ensure!(root.is_dir(), "resource root is not a directory");
        let paths: Vec<String> = paths.into_iter().collect();
        if let Some(archive) = archive {
            let archive_path = archive.as_ref().canonicalize()?;
            let primary_records = scan_rsc_catalog(&archive_path)?;
            let primary = canonicalize_rsc_catalog(primary_records.clone())?;
            let phase_resource_count = primary.len();
            let dynamic_path = archive_path.with_extension("dyn.rsc");
            let all_dynamic = if dynamic_path.is_file() {
                scan_rsc_catalog(&dynamic_path)?
            } else {
                Vec::new()
            };
            // Dynamic RSC files are append-only. Keep the final record for a
            // logical path so browse_rsc uses DreamMaker's identity and body.
            let mut late_archive_by_path = BTreeMap::new();
            for (id, resource_type, logical_path, path, offset, len) in &all_dynamic {
                let normalized = logical_path.replace('\\', "/");
                if !normalized.is_empty() {
                    late_archive_by_path.insert(
                        normalized.clone(),
                        RuntimeResourceEntry {
                            id: *id,
                            resource_type: *resource_type,
                            logical_path: normalized,
                            path: path.clone(),
                            archive_range: Some((*offset, *len)),
                        },
                    );
                }
            }
            if let Some(capture_path) = std::env::var_os("RUSTYDREAM_RESOURCE_CACHE_CAPTURE") {
                let manifest = load_cache_manifest_capture(Path::new(&capture_path))?;
                let mut bodies = BTreeMap::new();
                for record in primary_records.iter().chain(all_dynamic.iter()) {
                    bodies
                        .entry((record.0, record.1))
                        .or_insert_with(|| record.clone());
                }
                let mut entries = Vec::with_capacity(manifest.len());
                let mut by_path = BTreeMap::new();
                for (id, resource_type) in manifest {
                    let (_, _, logical_path, path, offset, len) = bodies
                        .get(&(id, resource_type))
                        .with_context(|| format!("cache manifest resource {id:#010x}/{resource_type} is absent from RSC archives"))?
                        .clone();
                    let normalized = logical_path.replace('\\', "/");
                    let registration = u32::try_from(entries.len())?;
                    if !normalized.is_empty() {
                        by_path.insert(normalized.clone(), registration);
                    }
                    entries.push(RuntimeResourceEntry {
                        id,
                        resource_type,
                        logical_path: normalized,
                        path,
                        archive_range: Some((offset, len)),
                    });
                }
                return Ok(Self {
                    root,
                    entries,
                    by_path,
                    late_archive_by_path,
                    phase_resource_count,
                });
            }
            let dynamic = all_dynamic.into_iter().take(256).collect::<Vec<_>>();
            let mut entries = Vec::with_capacity(primary.len() + dynamic.len());
            let mut by_path = BTreeMap::new();
            for (id, resource_type, normalized, aliases, path, offset, len) in primary {
                let registration =
                    u32::try_from(entries.len()).expect("RSC resource count fits u32");
                if !normalized.is_empty() {
                    by_path.insert(normalized.clone(), registration);
                }
                for alias in aliases {
                    by_path.insert(alias, registration);
                }
                entries.push(RuntimeResourceEntry {
                    id,
                    resource_type,
                    logical_path: normalized,
                    path,
                    archive_range: Some((offset, len)),
                });
            }
            for (id, resource_type, logical_path, path, offset, len) in dynamic {
                let normalized = logical_path.replace('\\', "/");
                let registration =
                    u32::try_from(entries.len()).expect("RSC resource count fits u32");
                if !normalized.is_empty() {
                    by_path.insert(normalized.clone(), registration);
                }
                entries.push(RuntimeResourceEntry {
                    id,
                    resource_type,
                    logical_path: normalized,
                    path,
                    archive_range: Some((offset, len)),
                });
            }
            return Ok(Self {
                root,
                entries,
                by_path,
                late_archive_by_path,
                phase_resource_count,
            });
        }
        let mut used = BTreeSet::new();
        let mut entries = Vec::new();
        let mut by_path = BTreeMap::new();
        for logical_path in paths {
            let relative = Path::new(&logical_path);
            anyhow::ensure!(
                !relative.is_absolute()
                    && !relative.components().any(|component| matches!(
                        component,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )),
                "resource path escapes project: {logical_path}"
            );
            let normalized = logical_path.replace('\\', "/");
            if by_path.contains_key(&normalized) {
                continue;
            }
            let path = root.join(relative);
            let Ok(canonical) = path.canonicalize() else {
                continue;
            };
            if !canonical.is_file() || !canonical.starts_with(&root) {
                continue;
            }
            let digest = md5::compute(normalized.as_bytes());
            let mut id = u32::from_le_bytes(digest.0[..4].try_into().unwrap());
            while !used.insert(id) {
                id = id.wrapping_add(1);
            }
            let index = u32::try_from(entries.len()).context("too many runtime resources")?;
            by_path.insert(normalized.clone(), index);
            entries.push(RuntimeResourceEntry {
                id,
                resource_type: if normalized.to_ascii_lowercase().ends_with(".dmi") {
                    3
                } else {
                    0
                },
                logical_path: normalized,
                path: canonical,
                archive_range: None,
            });
        }
        Ok(Self {
            root,
            phase_resource_count: entries.len(),
            entries,
            by_path,
            late_archive_by_path: BTreeMap::new(),
        })
    }

    fn advertisements(&self) -> impl Iterator<Item = ResourceCacheAdvertisement> + '_ {
        self.entries.iter().map(|entry| ResourceCacheAdvertisement {
            resource_id: entry.id,
            resource_type: entry.resource_type,
        })
    }

    fn interface_resource_id(&self) -> Option<u32> {
        self.entries
            .iter()
            .find(|entry| entry.logical_path.to_ascii_lowercase().ends_with(".dmf"))
            .map(|entry| entry.id)
    }

    fn names(&self) -> impl Iterator<Item = (u32, &str)> + '_ {
        self.entries.iter().enumerate().map(|(index, entry)| {
            (
                u32::try_from(index).expect("resource count validated by construction"),
                entry.logical_path.as_str(),
            )
        })
    }

    pub fn registration_for(&self, logical_path: &str) -> Option<u32> {
        let normalized = logical_path.replace('\\', "/");
        self.by_path.get(&normalized).copied().or_else(|| {
            normalized
                .strip_prefix("icons/gen/")
                .and_then(|compiler_path| self.by_path.get(compiler_path).copied())
        })
    }

    fn load(&self, registration: u32) -> Result<(u32, u8, String, Vec<u8>)> {
        let entry = self
            .entries
            .get(usize::try_from(registration)?)
            .context("runtime resource registration is out of range")?;
        let canonical = entry
            .path
            .canonicalize()
            .with_context(|| format!("cannot resolve resource {}", entry.logical_path))?;
        anyhow::ensure!(
            canonical.starts_with(&self.root),
            "resource symlink escapes project: {}",
            entry.logical_path
        );
        let bytes = if let Some((offset, len)) = entry.archive_range {
            anyhow::ensure!(len <= 64 * 1024 * 1024, "resource exceeds 64 MiB");
            let mut file = std::fs::File::open(&canonical)?;
            file.seek(SeekFrom::Start(offset))?;
            let mut bytes = vec![0; usize::try_from(len)?];
            file.read_exact(&mut bytes)?;
            bytes
        } else {
            let metadata = std::fs::metadata(&canonical)?;
            anyhow::ensure!(
                metadata.len() <= 64 * 1024 * 1024,
                "resource exceeds 64 MiB"
            );
            std::fs::read(&canonical)?
        };
        Ok((
            entry.id,
            entry.resource_type,
            entry.logical_path.clone(),
            bytes,
        ))
    }

    fn load_path(&self, logical_path: &str) -> Result<(u32, String, Vec<u8>)> {
        let normalized = logical_path.replace('\\', "/");
        let relative = Path::new(&normalized);
        anyhow::ensure!(
            !relative.is_absolute()
                && !relative.components().any(|component| matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )),
            "runtime resource escapes project: {logical_path}"
        );
        if let Some(entry) = self.late_archive_by_path.get(&normalized) {
            let canonical = entry.path.canonicalize().with_context(|| {
                format!("cannot resolve runtime resource archive {logical_path}")
            })?;
            anyhow::ensure!(
                canonical.is_file() && canonical.starts_with(&self.root),
                "runtime resource archive escapes project: {logical_path}"
            );
            let (offset, len) = entry
                .archive_range
                .context("dynamic archive resource has no byte range")?;
            anyhow::ensure!(len <= 64 * 1024 * 1024, "resource exceeds 64 MiB");
            let mut file = std::fs::File::open(canonical)?;
            file.seek(SeekFrom::Start(offset))?;
            let mut bytes = vec![0; usize::try_from(len)?];
            file.read_exact(&mut bytes)?;
            return Ok((entry.id, normalized, bytes));
        }
        let canonical = self
            .root
            .join(relative)
            .canonicalize()
            .with_context(|| format!("cannot resolve runtime resource {logical_path}"))?;
        anyhow::ensure!(
            canonical.is_file() && canonical.starts_with(&self.root),
            "runtime resource escapes project: {logical_path}"
        );
        let metadata = std::fs::metadata(&canonical)?;
        anyhow::ensure!(
            metadata.len() <= 64 * 1024 * 1024,
            "resource exceeds 64 MiB"
        );
        let bytes = std::fs::read(canonical)?;
        // Late browse_rsc registrations must change identity when their body
        // changes; Dream Seeker's cache is keyed by the advertised id.
        let digest = md5::compute(&bytes);
        Ok((
            u32::from_le_bytes(digest.0[..4].try_into().unwrap()),
            normalized,
            bytes,
        ))
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn unique_id_count(&self) -> usize {
        self.phase_resource_count
    }

    fn contains_id(&self, id: u32) -> bool {
        self.entries.iter().any(|entry| entry.id == id)
    }
}

use anyhow::{Context, Result};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
#[cfg(test)]
use rustydream_protocol::resources::RESOURCE_EXCHANGE_TYPE;
use rustydream_protocol::{
    initialization::{
        IconDimensionControl, IconDimensions, InterfaceDefinition, InterfaceDefinitionEncoding,
        SERVER_PHASE_THREE_TYPE, SERVER_PHASE_TWO_TYPE, ServerPhaseThree5161687, ServerPhaseTwo5161687,
        TickInterval,
        ViewLayout, ViewOverscan, decode_client_phase_one_form_516_1687,
        PINNED_DEFAULT_INTERFACE_TOKEN_516_1687, PINNED_DEFAULT_INTERFACE_TOKEN_BYTES_516_1687,
        ServerInformationRemainder5161687, encode_configured_server_information_516_1687,
        encode_pinned_default_server_information_516_1687, encode_server_phase_three_516_1687,
    },
    packet::{
        BrowserContent, ClientMobReference, ConnectionProtocolState, IncomingText, InstantVerbTail,
        OrdinaryVerbTail, OutboundServerBuilder, RegisteredVerbDeclaration, RegisteredVerbTail,
        ServerPacket, SoundCommand, TargetedOutput, ViewCenterAppearance, WinsetCommand,
        kind::server::DISCONNECT as SERVER_DISCONNECT_TYPE,
    },
    query::{
        TOPIC_PACKET_ID, decode_frame, decode_topic_request, encode_topic_number_response,
        encode_topic_text_response,
    },
    resources::{
        CACHE_LIST_TYPE, CompressedResourceMetadata, RESOURCE_COMPRESSED_CHUNK_MAX,
        ResourceCacheAdvertisement, ResourceCacheOutcome, ResourceContent, ResourceExchangePayload,
        RESOURCE_ACTION_OUTPUT_FILE, ResourceMetadata, ResourceName, ResourceRequest,
        ResourceTransferHeader, encode_large_server_frame, encode_resource_cache_advertisements,
    },
    session::{
        ConnectionState, FailureDisposition, InboundPacket, InitializationSignal, ProtocolFailure,
        SessionAction, SessionError, SessionPhase, official_516_1687_failure_disposition,
    },
    transport::{
        DEFAULT_MAX_FRAME_LEN, DecodeError, ServerDisconnectCode, add_server_key_contribution,
        decode_encrypted_client_frame, decode_interactive_client_handshake,
        encode_encrypted_server_frame, encode_interactive_server_handshake,
        encode_pinned_516_1687_server_handshake, encode_server_disconnect_payload,
        generate_server_handshake_padding, pinned_516_1687_session_key, recover_interactive_key,
        terminates_server_handshake_padding_one, terminates_server_handshake_padding_two,
    },
    ui::{AlertRequest, PromptRequest, StatPanelUpdate},
    world::{
        AppearanceAssignment, AppearanceAssignmentTarget, AppearanceDescription,
        AppearanceOptionalField, AppearanceOptionalMask, AreaComposition, AreaInstanceAppearance,
        DecodedTileAppearanceOperations, TileAppearanceOperation, ViewportUpdate,
        encode_appearance_optional_fields, encode_pixel_position,
    },
};
use rustydream_resources::{
    RscRecord, RscResource, byond_516_transform_resource, byond_516_transformed_resource_id,
    encode_rsc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

// Dream Seeker can spend several seconds validating a large initialization
// cache (CHOMP advertises roughly four thousand resources) without emitting a
// byte. Keep the connection bounded, but do not mistake normal client-side
// cache work for a dead peer and initiate the disconnect ourselves.
const CONNECTION_PROGRESS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const OUTBOUND_PROGRESS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);

async fn read_exact_bounded(stream: &mut TcpStream, bytes: &mut [u8]) -> Result<()> {
    tokio::time::timeout(CONNECTION_PROGRESS_TIMEOUT, stream.read_exact(bytes))
        .await
        .context("connection made no framing progress before the operational deadline")??;
    Ok(())
}

async fn write_all_bounded(stream: &mut TcpStream, bytes: &[u8]) -> Result<()> {
    tokio::time::timeout(OUTBOUND_PROGRESS_TIMEOUT, stream.write_all(bytes))
        .await
        .context("connection made no outbound progress before the operational deadline")??;
    Ok(())
}

// Loaded from the controlled official compiler output
// `fixtures/byond-516/resource_probe_v5.rsc`, not guessed or derived.
const LIVE_RESOURCE_ID: u32 = 0xfc88_f994;
const LIVE_RESOURCE_NAME: &str = "probe-resource-v5.txt";
const LIVE_RESOURCE_CONTENT: &[u8] =
    b"RustyDream BYOND 516.1687 resource probe v5 RustyDream-only miss.\n";
const LIVE_LARGE_RESOURCE_ID: u32 = 0x7d2e_5167;
const LIVE_LARGE_TRANSFER_ID: u32 = 0x7d2e_a0a0;
const LIVE_LARGE_RESOURCE_NAME: &str = "extended-transport-probe.rsc";
const LIVE_LARGE_RESOURCE_CONTENT: &[u8] =
    include_bytes!("../../../fixtures/byond-516/extended_transport_probe.rsc");

#[derive(Debug, Clone, Copy)]
enum ResourceBody<'a> {
    Plain(&'a [u8]),
    /// Pre-compressed gzip stream and its decompressed bundle length.
    Compressed {
        gzip: &'a [u8],
        uncompressed_len: u32,
        transfer_id: u32,
    },
    /// A binary entry directly from the compiler `.rsc`. It is transformed,
    /// wrapped as a RAD/RSC bundle, and gzip-compressed exactly at the serving
    /// boundary so callers cannot accidentally send compiler bytes to a 516
    /// client.
    CompilerBinary {
        compiler_id: u32,
        compiler_type: u8,
        archive_timestamp: u32,
        original_timestamp: u32,
        data: &'a [u8],
        transfer_id: u32,
    },
}

/// One resource registered with the BYOND-compatible server.
///
/// Construction is deliberately restricted to the validated constructors so
/// a resource advertisement and its subsequent transfer cannot disagree.
#[derive(Debug, Clone, Copy)]
pub struct RegisteredResource<'a> {
    id: u32,
    resource_type: u8,
    name: &'a str,
    body: ResourceBody<'a>,
}

impl<'a> RegisteredResource<'a> {
    /// Register a resource served directly in the ordinary two-packet form.
    pub fn plain(id: u32, resource_type: u8, name: &'a str, content: &'a [u8]) -> Result<Self> {
        validate_resource_identity(id, resource_type, name)?;
        u32::try_from(content.len()).context("plain resource is larger than the wire length")?;
        Ok(Self {
            id,
            resource_type,
            name,
            body: ResourceBody::Plain(content),
        })
    }

    /// Register an already constructed gzip-compressed RAD/RSC bundle.
    pub fn compressed(
        id: u32,
        resource_type: u8,
        name: &'a str,
        gzip: &'a [u8],
        uncompressed_len: u32,
        transfer_id: u32,
    ) -> Result<Self> {
        validate_resource_identity(id, resource_type, name)?;
        validate_compressed_transfer(id, transfer_id, gzip, uncompressed_len)?;
        Ok(Self {
            id,
            resource_type,
            name,
            body: ResourceBody::Compressed {
                gzip,
                uncompressed_len,
                transfer_id,
            },
        })
    }

    /// Register a binary entry from a compiler `.rsc` archive.
    ///
    /// The server performs the BYOND 516.1687 transformation and bundle
    /// compression when it serves the entry. The advertised id and type stay
    /// those from the compiler; the transformed values exist only inside the
    /// transferred bundle, matching DreamDaemon.
    pub fn compiler_binary(resource: RscResource<'a>, transfer_id: u32) -> Result<Self> {
        validate_resource_identity(resource.unique_id, resource.resource_type, resource.name)?;
        anyhow::ensure!(
            resource.resource_type & 0x80 == 0,
            "compiler resource type is already transformed"
        );
        anyhow::ensure!(
            transfer_id != resource.unique_id,
            "transfer id must differ from the advertised resource id"
        );
        Ok(Self {
            id: resource.unique_id,
            resource_type: resource.resource_type,
            name: resource.name,
            body: ResourceBody::CompilerBinary {
                compiler_id: resource.unique_id,
                compiler_type: resource.resource_type,
                archive_timestamp: resource.archive_timestamp,
                original_timestamp: resource.original_timestamp,
                data: resource.data,
                transfer_id,
            },
        })
    }

    pub const fn id(&self) -> u32 {
        self.id
    }

    pub const fn resource_type(&self) -> u8 {
        self.resource_type
    }

    pub const fn name(&self) -> &str {
        self.name
    }

    pub const fn advertisement(&self) -> ResourceCacheAdvertisement {
        ResourceCacheAdvertisement {
            resource_id: self.id,
            resource_type: self.resource_type,
        }
    }

    const fn transfer_id(&self) -> Option<u32> {
        match self.body {
            ResourceBody::Plain(_) => None,
            ResourceBody::Compressed { transfer_id, .. }
            | ResourceBody::CompilerBinary { transfer_id, .. } => Some(transfer_id),
        }
    }
}

/// Per-connection binding between `0x003c` registration selection and
/// subsequent resource/part requests.
///
/// Selecting another registration abandons the prior transfer; requesting the
/// advertised id again restarts metadata; content parts must then be pulled
/// exactly once in increasing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceServeState {
    selected_registration: u32,
    active_transfer: Option<ActiveResourceTransfer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveResourceTransfer {
    registration: u32,
    transfer_id: u32,
    next_part: u16,
}

impl ResourceServeState {
    pub const fn new(selected_registration: u32) -> Self {
        Self {
            selected_registration,
            active_transfer: None,
        }
    }

    pub const fn select(&mut self, registration: u32) {
        self.selected_registration = registration;
        self.active_transfer = None;
    }

    /// Selecting a registration causes DreamDaemon to send its metadata.
    /// Dream Seeker then requests part 1 with 0x009f. For plain resources the
    /// transfer id equals the advertised id, so part index—not id equality—is
    /// what distinguishes metadata from content.
    pub fn encode_selection(
        &mut self,
        registration: u32,
        resource: RegisteredResource<'_>,
        key: u32,
    ) -> Result<Vec<u8>> {
        self.select(registration);
        let encoded = match resource.body {
            ResourceBody::Plain(content) => encode_typed_resource_exchange_frame(
                ResourceExchangePayload::PlainMetadata(ResourceMetadata {
                    resource_id: resource.id,
                    sentinel: u32::MAX,
                    part_index: 0,
                    part_count: 2,
                    metadata_kind: 1,
                    content_len: u32::try_from(content.len())?,
                    resource_type: 0,
                    filename: resource.name,
                    action: "##action=load_rsc",
                }),
                key,
            )?,
            _ => encode_resource_replies(resource, ResourceRequest::for_part(resource.id, 0), key)?,
        };
        self.active_transfer = Some(ActiveResourceTransfer {
            registration,
            transfer_id: resource.transfer_id().unwrap_or(resource.id),
            next_part: 1,
        });
        Ok(encoded)
    }

    pub fn complete(&mut self, registration: u32, resource_id: u32) -> Result<()> {
        let active = self
            .active_transfer
            .context("resource completion received without an active transfer")?;
        anyhow::ensure!(
            active.registration == registration && active.transfer_id == resource_id,
            "resource completion does not match the active transfer"
        );
        self.active_transfer = None;
        Ok(())
    }

    pub fn encode_request(
        &mut self,
        registration: u32,
        resource: RegisteredResource<'_>,
        request: ResourceRequest,
        key: u32,
    ) -> Result<Vec<u8>> {
        anyhow::ensure!(
            registration == self.selected_registration,
            "resource request is not bound to the latest registration"
        );
        request
            .validate_516_1687()
            .map_err(|error| anyhow::anyhow!(error))?;

        if request.resource_id == resource.id
            && (request.part_index == 0 || self.active_transfer.is_none())
        {
            return self.encode_selection(registration, resource, key);
        }

        let active = self
            .active_transfer
            .ok_or_else(|| anyhow::anyhow!("content requested before metadata"))?;
        anyhow::ensure!(
            active.registration == registration
                && active.transfer_id == request.resource_id
                && active.next_part == request.part_index,
            "duplicate, stale, or out-of-order resource part"
        );
        let encoded = match resource.body {
            ResourceBody::Plain(content) => encode_typed_resource_exchange_frame(
                ResourceExchangePayload::Content(ResourceContent {
                    resource_id: resource.id,
                    sentinel: u32::MAX,
                    part_index: u32::from(request.part_index),
                    part_count: 2,
                    opaque_word: 0,
                    content,
                }),
                key,
            )?,
            _ => encode_resource_replies(resource, request, key)?,
        };
        self.active_transfer = Some(ActiveResourceTransfer {
            next_part: active
                .next_part
                .checked_add(1)
                .context("resource part index overflow")?,
            ..active
        });
        Ok(encoded)
    }
}

/// Per-world resource table assigning the zero-based indices used by `0x00fe`
/// and icon-bearing `0x0026` appearances.
#[derive(Debug, Clone, Default)]
pub struct ResourceRegistrationTable<'a> {
    resources: Vec<RegisteredResource<'a>>,
}

/// Concurrent connection registry. Each key owns a distinct protocol-state
/// allocation; callers may lock different clients independently.
#[derive(Debug, Default)]
pub struct ClientProtocolRegistry<K> {
    clients: Mutex<HashMap<K, Arc<Mutex<ConnectionProtocolState>>>>,
}

impl<K: Eq + Hash> ClientProtocolRegistry<K> {
    pub fn new() -> Self {
        Self {
            clients: Mutex::new(HashMap::new()),
        }
    }

    pub fn insert(
        &self,
        key: K,
        state: ConnectionProtocolState,
    ) -> Result<Arc<Mutex<ConnectionProtocolState>>> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| anyhow::anyhow!("client registry poisoned"))?;
        anyhow::ensure!(
            !clients.contains_key(&key),
            "duplicate client connection key"
        );
        let state = Arc::new(Mutex::new(state));
        clients.insert(key, Arc::clone(&state));
        Ok(state)
    }

    pub fn get(&self, key: &K) -> Result<Option<Arc<Mutex<ConnectionProtocolState>>>> {
        let clients = self
            .clients
            .lock()
            .map_err(|_| anyhow::anyhow!("client registry poisoned"))?;
        Ok(clients.get(key).cloned())
    }

    /// Detach a terminated connection and release the registry's ownership of
    /// all of its protocol state.
    ///
    /// The removed state is deliberately not returned: handing its `Arc` to
    /// the cleanup caller would keep resource, UI, world, visual, and session
    /// trackers alive after termination. Existing in-flight handles may finish
    /// naturally, but a subsequent connection using the same key always gets
    /// a newly allocated state through [`Self::insert`].
    pub fn remove(&self, key: &K) -> Result<bool> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| anyhow::anyhow!("client registry poisoned"))?;
        Ok(clients.remove(key).is_some())
    }
}

impl<'a> ResourceRegistrationTable<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a resource in compiler/registration order and return its stable
    /// zero-based wire index.
    pub fn register(&mut self, resource: RegisteredResource<'a>) -> Result<u32> {
        anyhow::ensure!(
            !self
                .resources
                .iter()
                .any(|existing| existing.id == resource.id),
            "duplicate compiler resource id"
        );
        anyhow::ensure!(
            !self
                .resources
                .iter()
                .any(|existing| existing.name == resource.name),
            "duplicate resource filename"
        );
        let index = u32::try_from(self.resources.len()).context("too many registered resources")?;
        self.resources.push(resource);
        Ok(index)
    }

    pub fn get(&self, index: u32) -> Option<RegisteredResource<'a>> {
        self.resources.get(usize::try_from(index).ok()?).copied()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (u32, RegisteredResource<'a>)> + '_ {
        self.resources
            .iter()
            .copied()
            .enumerate()
            .map(|(index, resource)| {
                (
                    u32::try_from(index).expect("registration index bounded at insertion"),
                    resource,
                )
            })
    }
}

fn validate_resource_identity(_id: u32, resource_type: u8, name: &str) -> Result<()> {
    anyhow::ensure!(
        resource_type & 0x80 == 0,
        "advertised resource type is transformed"
    );
    anyhow::ensure!(!name.as_bytes().contains(&0), "resource name contains NUL");
    Ok(())
}

fn registered_runtime_resource<'a>(
    id: u32,
    resource_type: u8,
    name: &'a str,
    bytes: &'a [u8],
) -> Result<RegisteredResource<'a>> {
    if resource_type == 3 {
        let mut transfer_id = id.rotate_left(13) ^ 0xa5c3_71e9;
        if transfer_id == id {
            transfer_id = transfer_id.wrapping_add(1);
        }
        RegisteredResource::compiler_binary(
            RscResource {
                resource_type,
                unique_id: id,
                archive_timestamp: 0,
                original_timestamp: 0,
                name,
                data: bytes,
            },
            transfer_id,
        )
    } else {
        RegisteredResource::plain(id, resource_type, name, bytes)
    }
}

fn validate_compressed_transfer(
    id: u32,
    transfer_id: u32,
    gzip: &[u8],
    uncompressed_len: u32,
) -> Result<()> {
    anyhow::ensure!(
        transfer_id != id,
        "transfer id must differ from the advertised resource id"
    );
    u32::try_from(gzip.len()).context("compressed resource is larger than the wire length")?;
    let mut decoded = Vec::new();
    GzDecoder::new(gzip)
        .read_to_end(&mut decoded)
        .context("invalid compressed resource gzip")?;
    anyhow::ensure!(
        decoded.len() == uncompressed_len as usize,
        "compressed resource length does not match its bundle"
    );
    Ok(())
}

static LIVE_LARGE_COMPRESSED: LazyLock<(Vec<u8>, u32)> = LazyLock::new(|| {
    let transformed =
        byond_516_transform_resource(LIVE_LARGE_RESOURCE_ID, LIVE_LARGE_RESOURCE_CONTENT);
    let bundle = encode_rsc(&[RscRecord::Resource(RscResource {
        resource_type: 0x80,
        unique_id: byond_516_transformed_resource_id(LIVE_LARGE_RESOURCE_ID),
        archive_timestamp: 0,
        original_timestamp: 0,
        name: LIVE_LARGE_RESOURCE_NAME,
        data: &transformed,
    })])
    .expect("pinned large resource bundle");
    let uncompressed_len = u32::try_from(bundle.len()).expect("pinned bundle length");
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&bundle).expect("compress pinned bundle");
    (
        encoder.finish().expect("finish pinned bundle gzip"),
        uncompressed_len,
    )
});

static LIVE_RESOURCES: LazyLock<Vec<RegisteredResource<'static>>> = LazyLock::new(|| {
    vec![
        RegisteredResource {
            id: LIVE_RESOURCE_ID,
            resource_type: 0,
            name: LIVE_RESOURCE_NAME,
            body: ResourceBody::Plain(LIVE_RESOURCE_CONTENT),
        },
        RegisteredResource {
            id: LIVE_LARGE_RESOURCE_ID,
            resource_type: 0,
            name: LIVE_LARGE_RESOURCE_NAME,
            body: ResourceBody::Compressed {
                gzip: &LIVE_LARGE_COMPRESSED.0,
                uncompressed_len: LIVE_LARGE_COMPRESSED.1,
                transfer_id: LIVE_LARGE_TRANSFER_ID,
            },
        },
    ]
});

fn built_in_resources_for_connection(
    runtime_world: bool,
) -> &'static [RegisteredResource<'static>] {
    if runtime_world {
        &[]
    } else {
        LIVE_RESOURCES.as_slice()
    }
}

const fn include_bootstrap_fixture_packet(runtime_world: bool, kind: u16) -> bool {
    // Runtime worlds provide their own appearance table and topology.  The
    // remaining capture-backed packets describe resource_probe_v5's view
    // centre, atom table, login mob/map state, and stat viewport; replaying
    // those makes a real world open as the probe fixture.  Until the runtime
    // publishes those connection-specific states, send only the two packets
    // whose payloads are replaced below from RuntimeWorldLayout.
    !runtime_world || matches!(kind, 0x0061 | 0x0020)
}

static RUNTIME_PROCESS_NONCE: LazyLock<u64> = LazyLock::new(|| {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let nanos = elapsed.as_nanos() as u64;
    nanos ^ u64::from(std::process::id()).rotate_left(32)
});

/// Produce a process-scoped, non-probe instance discriminator for Dream
/// Seeker's per-world UI/resource cache. Controlled DreamDaemon captures show
/// that this value remains fixed for repeated connections to one process but
/// changes across independently launched worlds. A name-only discriminator
/// incorrectly preserves stale interface and resource state across restarts.
fn runtime_world_instance_word(world_name: &str) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for byte in world_name
        .as_bytes()
        .iter()
        .copied()
        .chain(RUNTIME_PROCESS_NONCE.to_le_bytes())
    {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let value = hash & 0x7fff_ffff;
    if value == 0 || value == 1 { 2 } else { value }
}

/// Exposes the published discriminator to the boot command's startup
/// diagnostics. It is not part of the protocol-facing API.
pub fn runtime_world_instance_word_for_diagnostics(world_name: &str) -> u32 {
    runtime_world_instance_word(world_name)
}

/// Run the protocol research endpoint.
///
/// The endpoint accepts connections and records the first bounded packet. A
/// protocol dispatcher is layered here as individual wire messages become
/// understood; unknown clients are closed instead of guessed at.
pub async fn serve(bind: SocketAddr) -> Result<()> {
    serve_with_metrics(bind, Arc::new(ServerConnectionMetrics::default())).await
}

#[derive(Debug, Default)]
pub struct ServerConnectionMetrics {
    active: AtomicUsize,
    started: AtomicUsize,
    completed: AtomicUsize,
}

impl ServerConnectionMetrics {
    pub fn snapshot(&self) -> (usize, usize, usize) {
        (
            self.active.load(Ordering::SeqCst),
            self.started.load(Ordering::SeqCst),
            self.completed.load(Ordering::SeqCst),
        )
    }

    pub(crate) fn connection_started(&self) {
        self.active.fetch_add(1, Ordering::SeqCst);
        self.started.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn connection_completed(&self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
        self.completed.fetch_add(1, Ordering::SeqCst);
    }
}

struct ConnectionTaskGuard(Arc<ServerConnectionMetrics>);

impl Drop for ConnectionTaskGuard {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
        self.0.completed.fetch_add(1, Ordering::SeqCst);
    }
}

pub async fn serve_with_metrics(
    bind: SocketAddr,
    metrics: Arc<ServerConnectionMetrics>,
) -> Result<()> {
    let listener = TcpListener::bind(bind).await?;
    tracing::info!(%bind, "RustyDream research endpoint listening");

    loop {
        let (stream, peer) = listener.accept().await?;
        metrics.active.fetch_add(1, Ordering::SeqCst);
        metrics.started.fetch_add(1, Ordering::SeqCst);
        let task_metrics = Arc::clone(&metrics);
        tokio::spawn(async move {
            let _guard = ConnectionTaskGuard(task_metrics);
            if let Err(error) = handle_connection(
                stream,
                peer,
                None,
                Arc::new(RuntimeResourceCatalog::default()),
                Arc::new(RuntimeWorldLayout::uniform([1, 1, 1]).expect("unit world")),
                runtime_listener::RuntimeListenerOptions::default(),
            )
            .await
            {
                tracing::warn!(%peer, %error, "connection failed");
            }
        });
    }
}

static SERVER_HANDSHAKE_NONCE: AtomicU64 = AtomicU64::new(1);

fn encode_fresh_516_1687_server_handshake(
    client_key: u32,
    client_sequence: u16,
) -> Result<(Vec<u8>, u32), DecodeError> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let nonce = SERVER_HANDSHAKE_NONCE.fetch_add(1, Ordering::Relaxed);
    let mut state = time
        ^ nonce.rotate_left(17)
        ^ u64::from(client_key).rotate_left(31)
        ^ u64::from(client_sequence);
    let mut next_word = || {
        // SplitMix64 gives every connection independent-looking protocol
        // padding without introducing a process-global RNG or a lock.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (value ^ (value >> 31)) as u32
    };
    let first_padding = generate_server_handshake_padding(
        std::iter::from_fn(|| Some(next_word())),
        4096,
        terminates_server_handshake_padding_one,
    )?;
    let key_contribution = next_word();
    let second_padding = generate_server_handshake_padding(
        std::iter::from_fn(|| Some(next_word())),
        4096,
        terminates_server_handshake_padding_two,
    )?;
    let reply = encode_interactive_server_handshake(
        client_key,
        516,
        490,
        1,
        1,
        1,
        &first_padding,
        key_contribution,
        &second_padding,
    )?;
    Ok((
        reply,
        add_server_key_contribution(client_key, key_contribution),
    ))
}

pub(crate) async fn handle_connection(
    mut stream: TcpStream,
    peer: SocketAddr,
    mut world_registration: Option<runtime_listener::ConnectionRegistration>,
    runtime_resources: Arc<RuntimeResourceCatalog>,
    world_layout: Arc<RuntimeWorldLayout>,
    options: runtime_listener::RuntimeListenerOptions,
) -> Result<()> {
    stream.set_nodelay(true)?;
    // Probe resources belong only to the standalone research endpoint. A
    // booted world starts its real resource registration table at zero.
    let runtime_world = world_registration.is_some();
    let built_in_resources = built_in_resources_for_connection(runtime_world);
    let mut header = [0_u8; 4];
    read_exact_bounded(&mut stream, &mut header).await?;
    let declared = u16::from_be_bytes([header[2], header[3]]) as usize;
    if declared > DEFAULT_MAX_FRAME_LEN {
        anyhow::bail!("declared packet length {declared} exceeds limit");
    }

    let mut packet = Vec::with_capacity(4 + declared);
    packet.extend_from_slice(&header);
    packet.resize(4 + declared, 0);
    read_exact_bounded(&mut stream, &mut packet[4..]).await?;

    if header[..2] == [0, 1] {
        let (handshake, _) = decode_interactive_client_handshake(&packet)?;
        tracing::info!(
            %peer,
            version = handshake.byond_version,
            build = handshake.byond_minor_version,
            minimum_version = handshake.minimum_version,
            first_sequence = handshake.first_sequence,
            extension = %hex_preview(handshake.extension),
            "captured Dream Seeker client handshake"
        );
        let initial_key = recover_interactive_key(
            handshake.encryption_key_modified,
            handshake.minimum_version,
            handshake.byond_version,
        );
        let (reply, session_key) =
            if options.pinned_handshake
                || std::env::var_os("RUSTYDREAM_PINNED_SERVER_HANDSHAKE").is_some()
            {
                (
                    encode_pinned_516_1687_server_handshake(initial_key)?,
                    pinned_516_1687_session_key(initial_key),
                )
            } else {
                encode_fresh_516_1687_server_handshake(initial_key, handshake.first_sequence)?
            };
        write_all_bounded(&mut stream, &reply).await?;

        let mut phase_header = [0_u8; 6];
        read_exact_bounded(&mut stream, &mut phase_header).await?;
        let phase_len = u16::from_be_bytes([phase_header[4], phase_header[5]]) as usize;
        if phase_len > DEFAULT_MAX_FRAME_LEN {
            anyhow::bail!("declared phase packet length {phase_len} exceeds limit");
        }
        let mut phase = Vec::with_capacity(6 + phase_len);
        phase.extend_from_slice(&phase_header);
        phase.resize(6 + phase_len, 0);
        read_exact_bounded(&mut stream, &mut phase[6..]).await?;
        let resource_count = built_in_resources
            .len()
            .checked_add(runtime_resources.len())
            .context("resource registration count overflow")?;
        let defer_initial_resources =
            std::env::var_os("RUSTYDREAM_DEFER_INITIAL_RESOURCES").is_some();
        let initial_resource_count = if defer_initial_resources {
            0
        } else {
            resource_count
        };
        let mut session = ConnectionState::new(
            handshake.first_sequence,
            u32::try_from(initial_resource_count).context("too many resource registrations")?,
        );
        let (sequence, kind, payload, tail) =
            match decode_client_frame(&phase, session_key) {
                Ok(decoded) => decoded,
                Err(DecodeError::InvalidInitializationPacket) => {
                    let rejection = encode_disconnect_frame(
                        session_key,
                        ServerDisconnectCode::InvalidInitialization,
                    )?;
                    write_all_bounded(&mut stream, &rejection).await?;
                    close_after_rejection(&mut stream).await?;
                    return Ok(());
                }
                Err(error) => return Err(error.into()),
            };
        anyhow::ensure!(tail.is_empty(), "trailing phase-one bytes");
        let phase_one = match session.accept_packet(InboundPacket {
            sequence,
            kind,
            payload: &payload,
        }) {
            Ok(SessionAction::ClientPhaseOne { payload }) => payload,
            Ok(_) => unreachable!("phase-one state returned a different action"),
            Err(error) => {
                apply_failure_disposition(
                    &mut stream,
                    session_key,
                    phase_one_failure_disposition(&error),
                )
                .await?;
                return Ok(());
            }
        };
        let phase_one_identity = decode_client_phase_one_form_516_1687(&phase_one)?;
        tracing::info!(
            %peer,
            sequence,
            plaintext = %hex_preview(&phase_one),
            "Dream Seeker accepted server handshake and advanced to phase 0x001a"
        );

        // Preserve the capture-backed unknown phase-two fields. The count at
        // bytes 8..12 is the number of unique compiler resource identities;
        // the following cache table can contain more registration records
        // because duplicate ids under distinct paths remain separate slots.
        let phase_two_resource_count = if defer_initial_resources {
            0
        } else {
            built_in_resources
                .len()
                .checked_add(runtime_resources.unique_id_count())
                .context("phase-two resource identity count overflow")?
        };
        tracing::info!(
            cache_registrations = initial_resource_count,
            phase_two_resource_count,
            interface_resource_id = ?runtime_resources.interface_resource_id(),
            "prepared initialization resource declarations"
        );
        let phase_two_payload = if let Ok(encoded) = std::env::var("RUSTYDREAM_PHASE_TWO_HEX") {
            let bytes = hex::decode(encoded.trim()).context("invalid RUSTYDREAM_PHASE_TWO_HEX")?;
            anyhow::ensure!(
                bytes.len() == 41,
                "RUSTYDREAM_PHASE_TWO_HEX must encode 41 bytes"
            );
            bytes
        } else if let Some(world) = options.world_phase_two {
            world_phase_two_payload(
                phase_two_resource_count,
                world,
                runtime_resources.first_dmi_registration().is_some(),
            )
        } else {
            phase_two_payload_for_resource_count(phase_two_resource_count)?.to_vec()
        };
        let world_hub = if options.world_hub.is_empty() {
            std::env::var("RUSTYDREAM_WORLD_HUB").unwrap_or_default()
        } else {
            options.world_hub.to_string()
        };
        let phase_three_payload = encode_server_phase_three_516_1687(
            runtime_resources
                .interface_resource_id()
                .map(|id| ServerPhaseThree5161687::custom_interface(id, &world_hub))
                .unwrap_or_else(ServerPhaseThree5161687::default_interface),
        )?;
        let initial_packets: &[(u16, &[u8])] = &[
            (SERVER_PHASE_TWO_TYPE, &phase_two_payload),
            (SERVER_PHASE_THREE_TYPE, &phase_three_payload),
        ];
        let mut outbound = OutboundServerBuilder::new();
        let mut initialization_frames = Vec::new();
        for (kind, payload) in initial_packets {
            initialization_frames.push((
                *kind,
                encode_validated_server_frame(&mut outbound, *kind, payload, session_key)?,
            ));
        }
        let advertisements: Vec<_> = built_in_resources
            .iter()
            .map(RegisteredResource::advertisement)
            .chain(runtime_resources.advertisements())
            .collect();
        // Official worlds send the complete initialization cache table as one
        // packed 0x000e frame. Dream Seeker treats a second 0x000e as an
        // invalid phase-two transition, so split only at the actual u16 frame
        // payload limit. CHOMP's table (currently 3,917 entries) remains one
        // frame, matching the captured wire shape.
        let initial_advertisements = if defer_initial_resources {
            &[][..]
        } else {
            advertisements.as_slice()
        };
        for advertisement_chunk in cache_advertisement_chunks(initial_advertisements) {
            initialization_frames.push((
                CACHE_LIST_TYPE,
                encode_validated_server_frame(
                    &mut outbound,
                    CACHE_LIST_TYPE,
                    &encode_resource_cache_advertisements(advertisement_chunk),
                    session_key,
                )?,
            ));
        }
        // A partial or total miss proceeds directly to the finalization
        // barrier. The client will request any bodies it does not have.
        // An empty table: DreamDaemon still sends the all-cached acknowledgement (`official-516.1687-login.json`, a world
        // with no resources). Only the world-login bootstrap follows it; the research endpoint keeps its pinned shape.
        let cache_outcome = if std::env::var_os("RUSTYDREAM_RESOURCE_CACHE_CAPTURE").is_some()
            || (options.world_login && initial_advertisements.is_empty())
        {
            ResourceCacheOutcome::AllAdvertisedResourcesCached
        } else {
            ResourceCacheOutcome::CacheMiss
        };
        if let Some(payload) = cache_outcome.acknowledgement_payload() {
            initialization_frames.push((
                0x006a,
                encode_validated_server_frame(&mut outbound, 0x006a, payload, session_key)?,
            ));
        }
        initialization_frames.push((
            0x00cd,
            encode_validated_server_frame(&mut outbound, 0x00cd, &[], session_key)?,
        ));
        for (kind, frame) in initialization_frames {
            write_all_bounded(&mut stream, &frame).await?;
            tracing::info!(%peer, packet_kind = format_args!("{kind:#06x}"), bytes = frame.len(), "sent initialization frame");
        }

        let mut ack_header = [0_u8; 6];
        read_exact_bounded(&mut stream, &mut ack_header).await?;
        let ack_len = u16::from_be_bytes([ack_header[4], ack_header[5]]) as usize;
        if ack_len > DEFAULT_MAX_FRAME_LEN {
            anyhow::bail!("phase acknowledgement too large");
        }
        let mut ack = Vec::from(ack_header);
        ack.resize(6 + ack_len, 0);
        read_exact_bounded(&mut stream, &mut ack[6..]).await?;
        let (ack_sequence, ack_kind, ack_payload, ack_tail) =
            decode_client_frame(&ack, session_key)?;
        if !ack_tail.is_empty() {
            apply_failure_disposition(
                &mut stream,
                session_key,
                FailureDisposition::Disconnect(ServerDisconnectCode::RejectedPacket),
            )
            .await?;
            return Ok(());
        }
        match session.accept_packet(InboundPacket {
            sequence: ack_sequence,
            kind: ack_kind,
            payload: &ack_payload,
        }) {
            Ok(SessionAction::ClientPhaseTwoAcknowledged { .. }) => {}
            Ok(_) => unreachable!("phase-two state returned a different action"),
            Err(error) => {
                apply_failure_disposition(
                    &mut stream,
                    session_key,
                    phase_two_failure_disposition(&error),
                )
                .await?;
                return Ok(());
            }
        }
        tracing::info!(%peer, sequence = ack_sequence, "Dream Seeker accepted capture-backed phase packets");

        let mut late_resources = Vec::<LoadedRuntimeResource>::new();
        // `output(file, control)` transfers the client has not completed (`OutputFileTransfer`).
        let mut output_files = Vec::<OutputFileTransfer>::new();
        // Runtime appearances occupy a high connection-local range so they
        // cannot collide with pinned bootstrap or map appearance ids.
        let mut next_runtime_appearance_id = 0x8000_u32;
        // The world-login bootstrap: the world creates the client here and the bootstrap carries what its login did.
        let mut login_outbound = None;
        let mut login_mob_appearance = None;
        let mut map_state = mapfeed::ClientMapState::default();
        let mut login_outbound_map: Option<Arc<mapfeed::MapFeed>> = None;
        match world_registration.as_mut().filter(|_| options.world_login) {
            Some(registration) => {
                registration.publish_login(phase_one_identity)?;
                let mut receiver = registration.take_outbound_receiver();
                let mut buffered = Vec::new();
                let login = loop {
                    match tokio::time::timeout(LOGIN_TIMEOUT, receiver.recv()).await {
                        Ok(Some(runtime_listener::RuntimeServerCommand::LoginComplete(login))) => break login,
                        Ok(Some(
                            runtime_listener::RuntimeServerCommand::LoginRefused
                            | runtime_listener::RuntimeServerCommand::Disconnect,
                        ))
                        | Ok(None) => {
                            tracing::info!(%peer, "world refused the login");
                            let rejection = encode_clean_disconnect_frame(session_key)?;
                            write_all_bounded(&mut stream, &rejection).await?;
                            close_after_rejection(&mut stream).await?;
                            return Ok(());
                        }
                        Ok(Some(command)) => buffered.push(command),
                        Err(_) => anyhow::bail!("the world did not log the client in within {LOGIN_TIMEOUT:?}"),
                    }
                };
                login_mob_appearance = login.mob.as_ref().map(|mob| mob.appearance.id);
                send_login_bootstrap(
                    &mut stream,
                    session_key,
                    &mut outbound,
                    &login,
                    &world_hub,
                    buffered,
                    &runtime_resources,
                    built_in_resources,
                    &mut session,
                    &mut late_resources,
                    &mut output_files,
                    &mut next_runtime_appearance_id,
                    &mut map_state,
                )
                .await?;
                login_outbound_map = Some(Arc::clone(&receiver.map));
                login_outbound = Some(receiver);
            }
            None => {
                send_world_bootstrap(
                    &mut stream,
                    session_key,
                    &mut outbound,
                    &world_layout,
                    &runtime_resources,
                    built_in_resources,
                    runtime_world,
                )
                .await?;
            }
        }
        loop {
            let frame = read_client_interactive_frame(&mut stream).await?;
            let (sequence, actual_kind, payload, tail) =
                decode_client_frame(&frame, session_key)?;
            anyhow::ensure!(tail.is_empty(), "trailing initialization response bytes");
            match session.accept_packet(InboundPacket {
                sequence,
                kind: actual_kind,
                payload: &payload,
            })? {
                SessionAction::InitializationSignal(
                    InitializationSignal::InitializationAcknowledged { .. },
                ) => break,
                SessionAction::InitializationSignal(_)
                | SessionAction::ActiveControl { .. }
                | SessionAction::InvokeVerb { .. }
                | SessionAction::Topic { .. } => continue,
                action => anyhow::bail!("unexpected initialization action {action:?}"),
            }
        }
        // DreamDaemon repeats the mob's appearance assignment before `0x0018` (every retained login).
        if let Some(appearance_id) = login_mob_appearance {
            stream
                .write_all(&encode_typed_server_frame(
                    &mut outbound,
                    &ServerPacket::AppearanceAssignment(AppearanceAssignment {
                        target: AppearanceAssignmentTarget::ClientMob,
                        appearance_id,
                        reserved: 0,
                    }),
                    session_key,
                )?)
                .await?;
        }
        stream
            .write_all(&encode_typed_server_frame(
                &mut outbound,
                &ServerPacket::InitializationComplete,
                session_key,
            )?)
            .await?;
        // A logged-in client may go straight to active traffic after `0x0018` (the interactive-matrix capture sends a
        // prompt reply next): its readiness, when it comes, is handled by the active loop.
        let registration = if login_outbound.is_some() {
            None
        } else {
            let readiness = read_client_interactive_frame(&mut stream).await?;
            let (sequence, kind, payload, tail) =
                decode_client_frame(&readiness, session_key)?;
            anyhow::ensure!(tail.is_empty(), "trailing resource readiness bytes");
            let registration = match session.accept_packet(InboundPacket {
                sequence,
                kind,
                payload: &payload,
            })? {
                SessionAction::CompleteInitialization { registration } => registration,
                action => anyhow::bail!("unexpected resource readiness action {action:?}"),
            };
            tracing::info!(%peer, sequence, ?registration, "client reported resource readiness");
            registration
        };
        tracing::info!(%peer, "Dream Seeker completed world initialization");
        if defer_initial_resources {
            anyhow::ensure!(
                session.extend_resource_registrations(
                    u32::try_from(resource_count).context("too many deferred resources")?
                ),
                "deferred resource registration count overflow"
            );
            // The compatibility handshake omits the cache table from phase
            // two. Recreate that same registration prefix once the client is
            // active, before DM can emit browse_rsc names that reference it.
            // Active Dream Seeker accepts 0x000e additions (the mechanism
            // used by official browse_rsc); merely extending our validator
            // left the client's table empty and made registration 4141 inert.
            for chunk in cache_advertisement_chunks(&advertisements) {
                stream
                    .write_all(&encode_typed_server_frame(
                        &mut outbound,
                        &ServerPacket::CacheList(chunk.to_vec()),
                        session_key,
                    )?)
                    .await?;
            }
            tracing::info!(
                %peer,
                registrations = advertisements.len(),
                "sent deferred resource cache registrations"
            );
        }
        if let Some(registration) = world_registration.as_mut() {
            registration.publish_ready(phase_one_identity)?;
        } else {
            // The standalone conformance world has no DM bridge to produce
            // post-login state. Publish one deterministic baseline at
            // readiness; later input-triggered transitions remain isolated to
            // the connection that caused them.
            send_pinned_post_ready_baseline(&mut stream, session_key, &mut outbound).await?;
        }
        let mut runtime_outbound = match login_outbound {
            Some(receiver) => Some(receiver),
            None => world_registration
                .as_mut()
                .map(runtime_listener::ConnectionRegistration::take_outbound_receiver),
        };
        let mut resource_serve = ResourceServeState::new(registration.unwrap_or(0));
        // A world-login client's selections are served as bundles (`BundleTransfer`); the one in flight.
        let mut bundle_transfer: Option<BundleTransfer> = None;
        let mut awaiting_browser_control = false;
        // The map stream (world-login connections): the newest frame is diffed and sent here, on this task.
        let map_feed = login_outbound_map.clone();
        let mut reader = ClientFrameReader::default();

        loop {
            let frame = if awaiting_browser_control {
                match reader.next(&mut stream).await {
                    Ok(frame) => frame,
                    Err(_) => break,
                }
            } else if let Some(receiver) = runtime_outbound.as_mut() {
                tokio::select! {
                    frame = async { map_feed.as_ref().expect("guarded").next().await }, if map_feed.is_some() => {
                        let update = map_state.update(&frame, false);
                        if !update.is_empty() {
                            let mut output = Vec::new();
                            encode_map_output(
                                &mut output,
                                &mut outbound,
                                update,
                                &runtime_resources,
                                built_in_resources.len(),
                                session_key,
                            )?;
                            write_all_bounded(&mut stream, &output).await?;
                        }
                        continue;
                    }
                    command = receiver.recv() => {
                        match command {
                            Some(runtime_listener::RuntimeServerCommand::Disconnect) => {
                                tracing::info!(%peer, "world closed the connection (del client)");
                                let frame = encode_clean_disconnect_frame(session_key)?;
                                let _ = write_all_bounded(&mut stream, &frame).await;
                                break;
                            }
                            Some(command) => {
                                awaiting_browser_control = send_runtime_server_command(
                                    &mut stream,
                                    session_key,
                                    &mut outbound,
                                    command,
                                    &runtime_resources,
                                    built_in_resources,
                                    &mut session,
                                    &mut late_resources,
                                    &mut output_files,
                                    &mut next_runtime_appearance_id,
                                ).await?;
                                continue;
                            }
                            None => {
                                runtime_outbound = None;
                                continue;
                            }
                        }
                    }
                    frame = reader.next(&mut stream) => {
                        match frame {
                            Ok(frame) => frame,
                            Err(_) => break,
                        }
                    }
                }
            } else {
                match reader.next(&mut stream).await {
                    Ok(frame) => frame,
                    Err(_) => break,
                }
            };
            let (sequence, kind, payload, tail) =
                match decode_client_frame(&frame, session_key) {
                    Ok(decoded) => decoded,
                    Err(DecodeError::RunsubChecksumMismatch { .. }) => {
                        let rejection = encode_disconnect_frame(
                            session_key,
                            ServerDisconnectCode::InvalidChecksum,
                        )?;
                        write_all_bounded(&mut stream, &rejection).await?;
                        close_after_rejection(&mut stream).await?;
                        return Ok(());
                    }
                    Err(error) => return Err(error.into()),
                };
            anyhow::ensure!(tail.is_empty(), "trailing post-initialization bytes");
            match session.accept_packet(InboundPacket {
                sequence,
                kind,
                payload: &payload,
            }) {
                Ok(SessionAction::ActiveControl { kind: 0x00a9, payload }) if world_registration.is_some() => {
                    // With a world: a winget answer: the text up to its NUL (then a zero u32).
                    let value = payload.split(|b| *b == 0).next().unwrap_or_default().to_vec();
                    if let Some(registration) = world_registration.as_mut() {
                        registration.publish_winget_reply(value)?;
                    }
                }
                Ok(SessionAction::ActiveControl {
                    kind: 0x00a9,
                    payload,
                }) => {
                    tracing::info!(%peer, response = %hex_preview(&payload), "received browser control response");
                    awaiting_browser_control = false;
                }
                Ok(SessionAction::CompleteInitialization { registration }) => {
                    tracing::info!(%peer, sequence, ?registration, "client reported resource readiness");
                    resource_serve = ResourceServeState::new(registration.unwrap_or(0));
                    // A world-login client's first selection: DreamDaemon sends the bundle's metadata at once.
                    if let (true, Some(registration)) = (options.world_login, registration) {
                        if let Some(bundle) = BundleTransfer::build(&[registration], built_in_resources, &runtime_resources, &late_resources)? {
                            write_all_bounded(&mut stream, &encode_compressed_metadata(&bundle.gzip, bundle.uncompressed_len, bundle.transfer_id, session_key)?).await?;
                            tracing::info!(%peer, sequence, registration, transfer_id = bundle.transfer_id, bytes = bundle.gzip.len(), "sent resource bundle metadata");
                            bundle_transfer = Some(bundle);
                        }
                    }
                }
                Ok(SessionAction::SelectResources { registrations }) => {
                    let Some(bundle) = BundleTransfer::build(&registrations, built_in_resources, &runtime_resources, &late_resources)? else {
                        anyhow::bail!("a selection of several registrations names a built-in resource");
                    };
                    write_all_bounded(&mut stream, &encode_compressed_metadata(&bundle.gzip, bundle.uncompressed_len, bundle.transfer_id, session_key)?).await?;
                    tracing::info!(%peer, sequence, ?registrations, transfer_id = bundle.transfer_id, bytes = bundle.gzip.len(), "sent resource bundle metadata");
                    bundle_transfer = Some(bundle);
                }
                Ok(SessionAction::SelectResource { registration })
                    if options.world_login
                        && usize::try_from(registration).is_ok_and(|index| index >= built_in_resources.len()) =>
                {
                    let bundle = BundleTransfer::build(&[registration], built_in_resources, &runtime_resources, &late_resources)?
                        .context("bundle of a runtime registration")?;
                    write_all_bounded(&mut stream, &encode_compressed_metadata(&bundle.gzip, bundle.uncompressed_len, bundle.transfer_id, session_key)?).await?;
                    tracing::info!(%peer, sequence, registration, transfer_id = bundle.transfer_id, bytes = bundle.gzip.len(), "sent resource bundle metadata");
                    bundle_transfer = Some(bundle);
                }
                Ok(SessionAction::RequestOutputFile { request }) => {
                    let transfer = output_files
                        .iter()
                        .find(|pending| pending.resource_id == request.resource_id)
                        .context("output(file) request for a transfer this connection did not send")?;
                    anyhow::ensure!(request.part_index == 1, "output(file) is one content part");
                    let reply = encode_typed_resource_exchange_frame(
                        ResourceExchangePayload::Content(ResourceContent {
                            resource_id: transfer.resource_id,
                            sentinel: u32::MAX,
                            part_index: 1,
                            part_count: 2,
                            opaque_word: 0,
                            content: &transfer.bytes,
                        }),
                        session_key,
                    )?;
                    write_all_bounded(&mut stream, &reply).await?;
                    tracing::info!(%peer, sequence, resource_id = transfer.resource_id, file = %transfer.filename, "served output(file) content");
                }
                Ok(SessionAction::OutputFileComplete { resource_id }) => {
                    output_files.retain(|pending| pending.resource_id != resource_id);
                    tracing::info!(%peer, sequence, resource_id, "client has the output(file) file");
                }
                Ok(SessionAction::RequestResource { request, .. })
                    if bundle_transfer.as_ref().is_some_and(|bundle| bundle.transfer_id == request.resource_id) =>
                {
                    let bundle = bundle_transfer.as_ref().expect("guarded");
                    let reply = if request.part_index == 0 {
                        encode_compressed_metadata(&bundle.gzip, bundle.uncompressed_len, bundle.transfer_id, session_key)?
                    } else {
                        encode_compressed_part(&bundle.gzip, bundle.transfer_id, request.part_index, session_key)?
                    };
                    write_all_bounded(&mut stream, &reply).await?;
                    tracing::info!(%peer, sequence, transfer_id = bundle.transfer_id, part = request.part_index, "served resource bundle part");
                }
                Ok(SessionAction::ResourceComplete { resource_id, .. })
                    if bundle_transfer.as_ref().is_some_and(|bundle| bundle.transfer_id == resource_id) =>
                {
                    bundle_transfer = None;
                    tracing::info!(%peer, sequence, resource_id, "client completed resource bundle");
                }
                Ok(SessionAction::Quit(_)) => {
                    tracing::info!(%peer, sequence, "client requested a clean disconnect");
                    let disconnect = encode_clean_disconnect_frame(session_key)?;
                    write_all_bounded(&mut stream, &disconnect).await?;
                    stream.shutdown().await?;
                    return Ok(());
                }
                Ok(SessionAction::SelectResource { registration }) => {
                    let index = usize::try_from(registration)
                        .expect("session validated registration against a usize-sized table");
                    let metadata = if let Some(resource) = built_in_resources.get(index).copied() {
                        resource_serve.encode_selection(registration, resource, session_key)?
                    } else if index < built_in_resources.len() + runtime_resources.len() {
                        let catalog_registration = index
                            .checked_sub(built_in_resources.len())
                            .context("runtime resource registration underflow")?;
                        let (id, resource_type, name, bytes) =
                            runtime_resources.load(u32::try_from(catalog_registration)?)?;
                        let resource =
                            registered_runtime_resource(id, resource_type, &name, &bytes)?;
                        resource_serve.encode_selection(registration, resource, session_key)?
                    } else {
                        let late_index = index
                            .checked_sub(built_in_resources.len() + runtime_resources.len())
                            .context("late resource registration underflow")?;
                        let resource = late_resources
                            .get(late_index)
                            .context("late resource registration is out of range")?;
                        let registered = RegisteredResource::plain(
                            resource.id,
                            0,
                            &resource.filename,
                            &resource.bytes,
                        )?;
                        resource_serve.encode_selection(registration, registered, session_key)?
                    };
                    write_all_bounded(&mut stream, &metadata).await?;
                    tracing::info!(%peer, sequence, registration, "client selected resource registration");
                }
                Ok(SessionAction::RequestResource {
                    registration,
                    request,
                }) => {
                    let index = usize::try_from(registration)
                        .expect("session validated registration against a usize-sized table");
                    let replies = if let Some(resource) = built_in_resources.get(index).copied() {
                        tracing::info!(%peer, sequence, registration, resource = resource.name, resource_id = resource.id, "serving built-in resource request");
                        resource_serve.encode_request(
                            registration,
                            resource,
                            request,
                            session_key,
                        )?
                    } else if index < built_in_resources.len() + runtime_resources.len() {
                        let catalog_registration = index
                            .checked_sub(built_in_resources.len())
                            .context("runtime resource registration underflow")?;
                        let (id, resource_type, name, bytes) =
                            runtime_resources.load(u32::try_from(catalog_registration)?)?;
                        let resource =
                            registered_runtime_resource(id, resource_type, &name, &bytes)?;
                        tracing::info!(%peer, sequence, registration, resource = %name, resource_id = id, "serving compiler resource request");
                        resource_serve.encode_request(
                            registration,
                            resource,
                            request,
                            session_key,
                        )?
                    } else {
                        let late_index = index
                            .checked_sub(built_in_resources.len() + runtime_resources.len())
                            .context("late resource registration underflow")?;
                        let resource = late_resources
                            .get(late_index)
                            .context("late resource registration is out of range")?;
                        let registered = RegisteredResource::plain(
                            resource.id,
                            0,
                            &resource.filename,
                            &resource.bytes,
                        )?;
                        tracing::info!(%peer, sequence, registration, resource = %resource.filename, resource_id = resource.id, "serving late resource request");
                        resource_serve.encode_request(
                            registration,
                            registered,
                            request,
                            session_key,
                        )?
                    };
                    write_all_bounded(&mut stream, &replies).await?;
                    tracing::info!(%peer, sequence, registration, "served requested resource");
                }
                Ok(SessionAction::ResourceComplete {
                    registration,
                    resource_id,
                }) => {
                    resource_serve.complete(registration, resource_id)?;
                    tracing::info!(%peer, sequence, registration, resource_id, "client completed resource transfer");
                }
                Ok(SessionAction::Topic { topic }) => {
                    if let Some(registration) = world_registration.as_mut() {
                        registration.publish_topic(topic.clone())?;
                    } else {
                        let reply = ServerPacket::TargetedOutput(TargetedOutput {
                            text: topic.as_slice(),
                            control: b"output",
                        });
                        stream
                            .write_all(&encode_typed_server_frame(
                                &mut outbound,
                                &reply,
                                session_key,
                            )?)
                            .await?;
                    }
                    tracing::info!(%peer, sequence, topic = %String::from_utf8_lossy(&topic), "dispatched browser Topic");
                }
                Ok(SessionAction::Movement { direction }) => {
                    if let Some(registration) = world_registration.as_mut() {
                        registration.publish_movement(direction.raw())?;
                    } else {
                        send_pinned_live_transition_batch(&mut stream, session_key, &mut outbound)
                            .await?;
                        send_action_acknowledgement(
                            &mut stream,
                            session_key,
                            &mut outbound,
                            b"movement",
                        )
                        .await?;
                    }
                    tracing::info!(%peer, sequence, ?direction, "dispatched movement command");
                }
                Ok(SessionAction::InvokeVerb {
                    verb_index,
                    arguments,
                }) => {
                    if let Some(registration) = world_registration.as_mut() {
                        registration.publish_invoke_verb(verb_index, arguments)?;
                    } else {
                        let acknowledgement = format!("verb:{verb_index}:{}", arguments.len());
                        send_action_acknowledgement(
                            &mut stream,
                            session_key,
                            &mut outbound,
                            acknowledgement.as_bytes(),
                        )
                        .await?;
                    }
                }
                Ok(SessionAction::Mouse {
                    operation,
                    target_reference_kind,
                    target_reference_payload,
                    values,
                    ..
                }) => {
                    if let Some(registration) = world_registration.as_mut() {
                        // References resolve here, against what this connection sent the client (`ClientMapState`).
                        let target = map_state.resolve_cid(target_reference_kind, target_reference_payload);
                        let values = values.into_iter().map(|v| mouse_value(&map_state, v)).collect();
                        registration.publish_mouse(u16::from(operation), target, values)?;
                    } else {
                        let acknowledgement = format!("mouse:{operation:?}:{}", values.len());
                        send_action_acknowledgement(
                            &mut stream,
                            session_key,
                            &mut outbound,
                            acknowledgement.as_bytes(),
                        )
                        .await?;
                    }
                }
                Ok(SessionAction::PromptReply { prompt_id, value }) => {
                    if let Some(registration) = world_registration.as_mut() {
                        registration.publish_prompt_reply(prompt_id, value)?;
                    } else {
                        let acknowledgement = format!("prompt:{prompt_id}");
                        send_action_acknowledgement(
                            &mut stream,
                            session_key,
                            &mut outbound,
                            acknowledgement.as_bytes(),
                        )
                        .await?;
                    }
                }
                Ok(SessionAction::AlertReply { prompt_id, button }) => {
                    if let Some(registration) = world_registration.as_mut() {
                        registration.publish_alert_reply(prompt_id, button)?;
                    } else {
                        let acknowledgement = format!("alert:{prompt_id}");
                        send_action_acknowledgement(
                            &mut stream,
                            session_key,
                            &mut outbound,
                            acknowledgement.as_bytes(),
                        )
                        .await?;
                    }
                }
                Ok(SessionAction::StatPanelSelection {
                    panel_index,
                    generation,
                    ..
                }) => {
                    let acknowledgement = format!("stat:{panel_index}:{generation}");
                    send_action_acknowledgement(
                        &mut stream,
                        session_key,
                        &mut outbound,
                        acknowledgement.as_bytes(),
                    )
                    .await?;
                }
                Ok(action) => {
                    tracing::info!(%peer, sequence, ?action, "received post-initialization action")
                }
                Err(error) => {
                    let disposition = active_session_failure_disposition(&error);
                    tracing::warn!(
                        %peer,
                        sequence,
                        kind = format_args!("0x{kind:04x}"),
                        payload = %hex_preview(&payload),
                        ?error,
                        ?disposition,
                        "rejecting active client packet"
                    );
                    match disposition {
                        FailureDisposition::SilentReset => stream.shutdown().await?,
                        FailureDisposition::Disconnect(code) => {
                            let rejection = encode_disconnect_frame(session_key, code)?;
                            write_all_bounded(&mut stream, &rejection).await?;
                            close_after_rejection(&mut stream).await?;
                        }
                        FailureDisposition::HandshakeRejection(_)
                        | FailureDisposition::DropAndContinue => {
                            unreachable!("active-session errors cannot use this disposition")
                        }
                    }
                    return Ok(());
                }
            }
        }
        return Ok(());
    }

    let (frame, _) = decode_frame(&packet, DEFAULT_MAX_FRAME_LEN)?;

    if frame.packet_id != TOPIC_PACKET_ID {
        tracing::info!(%peer, packet_id = frame.packet_id, packet = %hex_preview(&packet), "captured unsupported interactive packet");
        return Ok(());
    }

    let topic = decode_topic_request(frame)?;
    tracing::info!(%peer, %topic, "received Topic query");
    trace_packet("C->S", u16::from(TOPIC_PACKET_ID), topic.as_bytes());
    let response = match world_registration.as_ref() {
        // A booted world answers through world/Topic on its own thread.
        Some(registration) => {
            let mut answer = registration.query_topic(topic.as_bytes().to_vec())?;
            match tokio::time::timeout(TOPIC_QUERY_TIMEOUT, answer.recv()).await {
                Ok(Some(runtime_listener::TopicQueryReply::Text(text))) => {
                    Some(encode_topic_text_response(&String::from_utf8_lossy(&text))?)
                }
                Ok(Some(runtime_listener::TopicQueryReply::Number(number))) => {
                    Some(encode_topic_number_response(number)?)
                }
                Ok(Some(runtime_listener::TopicQueryReply::Null)) | Ok(None) => None,
                Err(_) => {
                    tracing::warn!(%peer, %topic, "world did not answer the Topic query in time");
                    None
                }
            }
        }
        // The standalone research endpoint has no world.
        None if topic == "?ping" => {
            // DreamDaemon's built-in ping result is one plus the player count.
            Some(encode_topic_number_response(1.0)?)
        }
        None => Some(encode_topic_text_response(
            "name=RustyDream&players=0&prototype=topic",
        )?),
    };
    if let Some(response) = response {
        trace_packet("S->C", u16::from(TOPIC_PACKET_ID), &response[4..]);
        write_all_bounded(&mut stream, &response).await?;
    }
    stream.shutdown().await?;
    Ok(())
}

/// How long a world-login bootstrap waits for the world to run `/client/New` (it does so at its next tick).
const LOGIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// How long a stateless query waits for the world thread (it answers at its next tick).
const TOPIC_QUERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// One line per decrypted frame of a connection `RUSTYDREAM_PACKET_TRACE` selects (`runtime_listener::PACKET_TRACE`).
fn trace_packet(direction: &str, kind: u16, payload: &[u8]) {
    if let Ok(Some(connection)) = runtime_listener::PACKET_TRACE.try_with(|c| *c) {
        eprintln!(
            "[packet c{connection}] {direction} {kind:#06x} len {} {}",
            payload.len(),
            hex::encode(payload)
        );
    }
}

/// [`decode_encrypted_client_frame`], traced.
fn decode_client_frame(
    frame: &[u8],
    key: u32,
) -> std::result::Result<(u16, u16, Vec<u8>, &[u8]), DecodeError> {
    let decoded = decode_encrypted_client_frame(frame, key, DEFAULT_MAX_FRAME_LEN)?;
    trace_packet("C->S", decoded.1, &decoded.2);
    Ok(decoded)
}

fn phase_two_payload_for_resource_count(resource_count: usize) -> Result<[u8; 41]> {
    let mut phase =
        rustydream_protocol::initialization::decode_server_phase_two_516_1687(&hex_literal::hex!(
            "01010101000000002d0f00000d25e2610402ea01010100436f6d6d616e647300ff9706000004020000"
        ))?;
    phase.initialization_resource_count =
        u32::try_from(resource_count).context("too many initialization resources")?;
    Ok(rustydream_protocol::initialization::encode_server_phase_two_516_1687(phase))
}

/// Phase two for a world-login listener: the default-client probe's body (`official-516.1687-login.json`), with the fields
/// the differential captures tie to the program set from it. Bytes the captures have not explained (1, 2, 14, 15, 21, 22;
/// set in the CHOMP template, clear in the probe) keep the probe's zeros.
fn world_phase_two_payload(
    resource_count: usize,
    world: runtime_listener::WorldPhaseTwo,
    icon_resource_present: bool,
) -> Vec<u8> {
    let mut phase = rustydream_protocol::initialization::decode_server_phase_two_516_1687(&hex_literal::hex!(
        "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000"
    ))
    .expect("capture-backed phase two");
    phase.initialization_resource_count = u32::try_from(resource_count).unwrap_or(u32::MAX);
    phase.custom_click_handler = world.custom_click;
    phase.icon_resource_present = icon_resource_present;
    let mut flags = phase.feature_flags
        & !(ServerPhaseTwo5161687::FEATURE_CUSTOM_INPUT_PROC
            | ServerPhaseTwo5161687::FEATURE_CUSTOM_CLICK_PROC
            | ServerPhaseTwo5161687::FEATURE_AUTHENTICATION_DISABLED);
    if world.custom_input || world.custom_click {
        flags |= ServerPhaseTwo5161687::FEATURE_CUSTOM_INPUT_PROC;
    }
    if world.custom_click {
        flags |= ServerPhaseTwo5161687::FEATURE_CUSTOM_CLICK_PROC;
    }
    if world.authentication_disabled {
        flags |= ServerPhaseTwo5161687::FEATURE_AUTHENTICATION_DISABLED;
    }
    // Byte 1 and feature bit 0x0008: a `DblClick()` override (one probe world per mouse proc, `docs/net-threads.md` "Mouse").
    phase.raw_payload[1] = u8::from(world.custom_dblclick);
    if world.custom_dblclick {
        flags |= ServerPhaseTwo5161687::FEATURE_CUSTOM_DBLCLICK_PROC;
    }
    phase.feature_flags = flags;
    phase.set_mouse_procs(world.mouse_procs & !ServerPhaseTwo5161687::MOUSE_EXTENSION);
    let extension = (world.mouse_extension != 0).then_some(world.mouse_extension);
    rustydream_protocol::initialization::encode_server_phase_two_with_extension_516_1687(phase, extension)
}

// The encrypted server frame stores `payload length + 1` in a u16. Each cache
// advertisement is exactly five bytes, so this is the largest lossless chunk.
const CACHE_ADVERTISEMENT_ENTRIES_PER_FRAME: usize = (u16::MAX as usize - 1) / 5;

fn cache_advertisement_chunks(
    advertisements: &[ResourceCacheAdvertisement],
) -> impl Iterator<Item = &[ResourceCacheAdvertisement]> {
    // Preserve the observed empty 0x000e packet for a resource-free world.
    advertisements
        .chunks(CACHE_ADVERTISEMENT_ENTRIES_PER_FRAME)
        .chain(advertisements.is_empty().then_some(advertisements))
}

/// The registration index of the resource at `logical_path` for this client: an advertised archive resource keeps its
/// registration, a file registered late before keeps its own, another file is loaded and advertised now (the frames returned
/// carry the advertisement). `browse_rsc` and sounds use it.
#[allow(clippy::too_many_arguments)]
fn register_runtime_resource(
    logical_path: &str,
    filename: &str,
    key: u32,
    outbound: &mut OutboundServerBuilder,
    runtime_resources: &RuntimeResourceCatalog,
    built_in_resources: &[RegisteredResource<'_>],
    session: &mut ConnectionState,
    late_resources: &mut Vec<LoadedRuntimeResource>,
) -> Result<(Vec<u8>, u32)> {
    let logical_path = logical_path.to_string();
    let filename = filename.to_string();
        let catalog_registration = runtime_resources.registration_for(&logical_path);
        let mut newly_registered_id = None;
        let registration = if let Some(position) = late_resources
            .iter()
            .position(|resource| resource.logical_path == logical_path)
        {
            u32::try_from(built_in_resources.len() + runtime_resources.len() + position)?
        } else if let Some(registration) = catalog_registration {
            // Archive-backed browse_rsc values already have an advertised
            // resource ID and registration. Reuse it: load_path() also
            // succeeds for these paths, and treating that as a late file
            // creates a second ID for the same filename. Dream Seeker can
            // then resolve a browser asset through the conflicting entry.
            registration
                .checked_add(u32::try_from(built_in_resources.len())?)
                .context("browse_rsc registration overflow")?
        } else if let Ok((mut id, normalized, bytes)) =
            runtime_resources.load_path(&logical_path)
        {
            while built_in_resources
                .iter()
                .any(|resource| resource.id() == id)
                || runtime_resources.contains_id(id)
                || late_resources.iter().any(|resource| resource.id == id)
            {
                id = id.wrapping_add(1);
            }
            let registration = u32::try_from(
                built_in_resources.len() + runtime_resources.len() + late_resources.len(),
            )?;
            anyhow::ensure!(
                session.extend_resource_registrations(1),
                "resource registration count overflow"
            );
            late_resources.push(LoadedRuntimeResource {
                id,
                logical_path: normalized,
                filename: filename.clone(),
                bytes,
            });
            newly_registered_id = Some(id);
            registration
        } else {
            // Re-run for its detailed path/containment error.
            runtime_resources.load_path(&logical_path)?;
            unreachable!("failed load_path returned success on retry")
        };
        let mut frames = Vec::new();
        if let Some(resource_id) = newly_registered_id {
            frames.extend_from_slice(&encode_typed_server_frame(
                outbound,
                &ServerPacket::CacheList(vec![ResourceCacheAdvertisement {
                    resource_id,
                    resource_type: 0,
                }]),
                key,
            )?);
        }
        Ok((frames, registration))
}

async fn send_runtime_server_command(
    stream: &mut TcpStream,
    key: u32,
    outbound: &mut OutboundServerBuilder,
    command: runtime_listener::RuntimeServerCommand,
    runtime_resources: &RuntimeResourceCatalog,
    built_in_resources: &[RegisteredResource<'_>],
    session: &mut ConnectionState,
    late_resources: &mut Vec<LoadedRuntimeResource>,
    output_files: &mut Vec<OutputFileTransfer>,
    next_runtime_appearance_id: &mut u32,
) -> Result<bool> {
    use runtime_listener::RuntimeServerCommand;
    let encoded = match command {
        RuntimeServerCommand::SetClientMobAppearance {
            mut appearance,
            verb_indices,
            bind_reference,
        } => {
            tracing::info!(
                bind_reference,
                appearance_name = %appearance.name,
                verb_count = verb_indices.len(),
                "sending client-mob appearance transaction"
            );
            let appearance_id = *next_runtime_appearance_id;
            *next_runtime_appearance_id = next_runtime_appearance_id
                .checked_add(1)
                .context("runtime appearance id overflow")?;
            appearance.id = appearance_id;
            let (core, icon_resource_index) = encode_runtime_appearance_with_verbs(
                &appearance,
                runtime_resources,
                built_in_resources.len(),
                &verb_indices,
            )?;
            let mut frames = encode_typed_server_frame(
                outbound,
                &ServerPacket::Appearance(AppearanceDescription {
                    appearance_id,
                    name: &appearance.name,
                    description: &appearance.description,
                    icon_resource_index,
                    icon_state: &appearance.icon_state,
                    core_data: &core,
                }),
                key,
            )?;
            frames.extend_from_slice(&encode_typed_server_frame(
                outbound,
                &ServerPacket::AppearanceAssignment(AppearanceAssignment {
                    target: AppearanceAssignmentTarget::ClientMob,
                    appearance_id,
                    reserved: 0,
                }),
                key,
            )?);
            frames.extend_from_slice(&encode_typed_server_frame(
                outbound,
                &ServerPacket::ViewCenterAppearance(ViewCenterAppearance {
                    appearance_reference: appearance_id,
                    pixel_bounds: Some([0; 4]),
                }),
                key,
            )?);
            if bind_reference {
                // 0x0071 commits the prepared appearance/view transaction.
                // Keep it last so subsequent login UI is associated with the
                // newly published client mob, matching DreamDaemon ordering.
                frames.extend_from_slice(&encode_typed_server_frame(
                    outbound,
                    &ServerPacket::ClientMobReference(ClientMobReference { reference: 21 }),
                    key,
                )?);
            }
            frames
        }
        RuntimeServerCommand::RegisterVerb {
            index,
            name,
            description,
            category,
            arguments,
            attributes,
        } => {
            let argument_descriptors = arguments
                .iter()
                .flat_map(|argument| {
                    let mut encoded = argument.input_flags.to_le_bytes().to_vec();
                    encoded.push(argument.descriptor_flags);
                    encoded.push(argument.source_metadata);
                    encoded
                })
                .collect::<Vec<_>>();
            let tail = if attributes & (1 << 6) != 0 {
                RegisteredVerbTail::Instant(InstantVerbTail {
                    sentinel: 0xff,
                    extended_flags: 0x284,
                    source_mode: 0,
                    argument_count: arguments.len() as u8,
                })
            } else {
                RegisteredVerbTail::Ordinary(OrdinaryVerbTail {
                    sentinel: 0xff,
                    flags: 4
                        | if attributes & (1 << 3) != 0 { 0x01 } else { 0 }
                        | if attributes & (1 << 4) != 0 { 0x40 } else { 0 },
                    argument_count: arguments.len() as u8,
                    argument_descriptors: &argument_descriptors,
                })
            };
            encode_typed_server_frame(
                outbound,
                &ServerPacket::RegisterVerb(RegisteredVerbDeclaration {
                    index,
                    name: &name,
                    description: &description,
                    category: &category,
                    tail,
                }),
                key,
            )?
        }
        RuntimeServerCommand::TargetedOutput { text, control } => {
            tracing::info!(control = %String::from_utf8_lossy(&control), bytes = text.len(), "sending DM targeted output");
            if tracing::enabled!(tracing::Level::DEBUG)
                && (control.ends_with(b":update") || control.ends_with(b".browser:update"))
            {
                let preview_len = text.len().min(4096);
                tracing::debug!(
                    control = %String::from_utf8_lossy(&control),
                    text = %String::from_utf8_lossy(&text[..preview_len]),
                    truncated = text.len() > preview_len,
                    "DM browser output payload"
                );
            }
            encode_typed_server_frame(
                outbound,
                &ServerPacket::TargetedOutput(TargetedOutput {
                    text: &text,
                    control: &control,
                }),
                key,
            )?
        }
        RuntimeServerCommand::Browse {
            html,
            options,
            operation,
        } => {
            if let Some(marker) = html
                .windows(b"id=\"tgui:storagecdn\"".len())
                .position(|window| window == b"id=\"tgui:storagecdn\"")
            {
                let tail = &html[marker..html.len().min(marker + 512)];
                let preview_end = tail
                    .iter()
                    .position(|byte| *byte == b'>')
                    .map_or(tail.len(), |index| index + 1);
                tracing::info!(
                    storage_meta = %String::from_utf8_lossy(&tail[..preview_end]),
                    "observed unmodified TGUI storage metadata"
                );
            }
            tracing::info!(options = %String::from_utf8_lossy(&options), bytes = html.len(), operation, "sending DM browse content");
            let frames = encode_typed_server_frame(
                outbound,
                &ServerPacket::BrowserContent(BrowserContent {
                    html: &html,
                    options: &options,
                    operation,
                }),
                key,
            )?;
            frames
        }
        RuntimeServerCommand::Winset {
            control,
            parameters,
        } => {
            tracing::info!(control = %String::from_utf8_lossy(&control), parameters = %String::from_utf8_lossy(&parameters), "sending DM winset");
            let mut frames = Vec::new();
            frames.extend_from_slice(&encode_typed_server_frame(
                outbound,
                &ServerPacket::Winset(WinsetCommand {
                    control: &control,
                    parameters: &parameters,
                }),
                key,
            )?);
            frames
        }
        RuntimeServerCommand::Winget { payload } => {
            let frames = encode_typed_server_frame(
                outbound,
                &ServerPacket::Unknown(rustydream_protocol::packet::RawPacket { kind: 0x00a9, payload: &payload }),
                key,
            )?;
            write_all_bounded(stream, &frames).await?;
            // Commands keep flowing: answers come in order and the world pairs them (not `awaiting_browser_control`).
            return Ok(false);
        }
        RuntimeServerCommand::InterfaceQuery { control } => {
            let mut payload = control;
            payload.extend_from_slice(&[0, 0, 0, 0, 0, 0, 1]);
            let frames = encode_typed_server_frame(
                outbound,
                &ServerPacket::Unknown(rustydream_protocol::packet::RawPacket {
                    kind: 0x00a9,
                    payload: &payload,
                }),
                key,
            )?;
            write_all_bounded(stream, &frames).await?;
            return Ok(true);
        }
        RuntimeServerCommand::OutputFile { logical_path, control } => {
            let transfer = OutputFileTransfer::load(&logical_path, runtime_resources)?;
            let action = format!("{RESOURCE_ACTION_OUTPUT_FILE}{control}");
            let frame = encode_typed_resource_exchange_frame(
                ResourceExchangePayload::PlainMetadata(ResourceMetadata {
                    resource_id: transfer.resource_id,
                    sentinel: u32::MAX,
                    part_index: 0,
                    part_count: 2,
                    metadata_kind: 1,
                    content_len: u32::try_from(transfer.bytes.len())?,
                    resource_type: transfer.resource_type,
                    filename: &transfer.filename,
                    action: &action,
                }),
                key,
            )?;
            tracing::info!(%logical_path, %control, resource_id = transfer.resource_id, bytes = transfer.bytes.len(), "sending output(file) metadata");
            session.expect_output_file(transfer.resource_id);
            output_files.retain(|pending| pending.resource_id != transfer.resource_id);
            output_files.push(transfer);
            frame
        }
        RuntimeServerCommand::BrowseResource {
            logical_path,
            filename,
        } => {
            tracing::info!(%logical_path, %filename, "sending DM browse_rsc registration");
            let (mut frames, registration) = register_runtime_resource(
                &logical_path,
                &filename,
                key,
                outbound,
                runtime_resources,
                built_in_resources,
                session,
                late_resources,
            )?;
            frames.extend_from_slice(&encode_typed_server_frame(
                outbound,
                &ServerPacket::ResourceName(ResourceName {
                    registration_index: registration,
                    filename: &filename,
                }),
                key,
            )?);
            frames
        }
        RuntimeServerCommand::Sound { file, mut command } => {
            let mut frames = Vec::new();
            if let Some(path) = file {
                // The sound's file is a resource the client has, or one registered now (as `browse_rsc` registers it); the
                // command names it by its registration index.
                let filename = path.rsplit('/').next().unwrap_or(&path).to_string();
                // A sound whose file cannot be served is dropped (logged), not a reason to close the connection.
                let registered = register_runtime_resource(
                    &path,
                    &filename,
                    key,
                    outbound,
                    runtime_resources,
                    built_in_resources,
                    session,
                    late_resources,
                );
                let index = registered.as_ref().ok().and_then(|(_, r)| u16::try_from(*r).ok()).filter(|r| *r != u16::MAX);
                let (Ok((registered, _)), Some(index)) = (registered, index) else {
                    tracing::warn!(%path, "sound dropped: its file is not a resource this client can get");
                    return Ok(false);
                };
                frames = registered;
                command.resource_index = index;
            }
            tracing::info!(resource = command.resource_index, channel = command.channel, volume = command.volume_wire, "sending DM sound");
            frames.extend_from_slice(&encode_typed_server_frame(outbound, &ServerPacket::Sound(command), key)?);
            frames
        }
        RuntimeServerCommand::Prompt {
            prompt_id,
            title,
            default_value,
            message,
            input_flags,
        } => encode_typed_server_frame(
            outbound,
            &ServerPacket::Prompt(PromptRequest {
                title: &title,
                default_value: &default_value,
                help: &message,
                input_flags,
                descriptor_flags: 0,
                prompt_id,
            }),
            key,
        )?,
        RuntimeServerCommand::Alert {
            prompt_id,
            title,
            message,
            buttons,
        } => encode_typed_server_frame(
            outbound,
            &ServerPacket::Alert(AlertRequest {
                prompt_id,
                help: &message,
                title: &title,
                buttons: buttons.iter().map(Vec::as_slice).collect(),
            }),
            key,
        )?,
        RuntimeServerCommand::Text { text } => encode_typed_server_frame(
            outbound,
            &ServerPacket::Text(IncomingText { bytes: &text }),
            key,
        )?,
        // A login answer belongs inside the bootstrap; one arriving afterwards has nothing left to do.
        // Handled by the connection loop before it gets here.
        RuntimeServerCommand::Disconnect => return Ok(false),
        RuntimeServerCommand::LoginComplete(_) | RuntimeServerCommand::LoginRefused => {
            tracing::warn!("login answer after the bootstrap ignored");
            return Ok(false);
        }
    };
    write_all_bounded(stream, &encoded).await?;
    Ok(false)
}

async fn send_action_acknowledgement(
    stream: &mut TcpStream,
    key: u32,
    outbound: &mut OutboundServerBuilder,
    text: &[u8],
) -> Result<()> {
    let packet = ServerPacket::TargetedOutput(TargetedOutput {
        text,
        control: b"output",
    });
    stream
        .write_all(&encode_typed_server_frame(outbound, &packet, key)?)
        .await?;
    Ok(())
}

async fn send_pinned_post_ready_baseline(
    stream: &mut TcpStream,
    key: u32,
    outbound: &mut OutboundServerBuilder,
) -> Result<()> {
    let packets = [
        ServerPacket::BrowserContent(BrowserContent {
            html: b"<b>RustyDream ready</b>",
            options: b"window=rustydream.conformance;size=360x220",
            operation: 0,
        }),
        ServerPacket::Winset(WinsetCommand {
            control: b"main",
            parameters: b"title=RustyDream conformance",
        }),
        ServerPacket::TargetedOutput(TargetedOutput {
            text: b"ready",
            control: b"output",
        }),
        ServerPacket::Sound(SoundCommand {
            resource_index: 0,
            flags: 0,
            channel: 1,
            volume_wire: 64,
            trailing: 0,
            extension: None,
            spatial_extension: None,
        }),
        ServerPacket::decode(0x0033, &hex_literal::hex!("000000000000000001000000000000"))?,
        ServerPacket::decode(0x0076, &hex_literal::hex!("020e000200000000020007000000"))?,
    ];
    let mut output = Vec::new();
    for packet in &packets {
        output.extend_from_slice(&encode_typed_server_frame(outbound, packet, key)?);
    }
    write_all_bounded(stream, &output).await?;
    Ok(())
}

async fn send_pinned_live_transition_batch(
    stream: &mut TcpStream,
    key: u32,
    outbound: &mut OutboundServerBuilder,
) -> Result<()> {
    let mut output = Vec::new();
    let stat_rows = b"Live transition\0\x06full refresh\0\0\0\0\0";
    let stat_refresh = ServerPacket::ViewportUpdate(ViewportUpdate::StatPanel(StatPanelUpdate {
        fixed_prefix: [0x0f, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        panels: vec![b"Status"],
        control: [0; 11],
        row_count: 1,
        rows: stat_rows,
    }));
    output.extend_from_slice(&encode_typed_server_frame(outbound, &stat_refresh, key)?);
    let packets = [
        ServerPacket::BrowserContent(BrowserContent {
            html: b"<b>RustyDream updated</b>",
            options: b"window=rustydream.conformance;size=360x220",
            operation: 0,
        }),
        ServerPacket::BrowserContent(BrowserContent {
            html: b"",
            options: b"window=rustydream.conformance",
            operation: 1,
        }),
        ServerPacket::Sound(SoundCommand {
            resource_index: 0,
            flags: 0,
            channel: 1,
            volume_wire: 64,
            trailing: 0,
            extension: None,
            spatial_extension: None,
        }),
        ServerPacket::Sound(SoundCommand {
            resource_index: u16::MAX,
            flags: 0,
            channel: 1,
            volume_wire: u8::MAX,
            trailing: 0,
            extension: None,
            spatial_extension: None,
        }),
    ];
    for packet in &packets {
        output.extend_from_slice(&encode_typed_server_frame(outbound, packet, key)?);
    }
    // Capture-backed inactive animation, stat delta, map detach, lifecycle
    // removal, and reference reuse/create records. Their dependency ordering
    // is checked transactionally by the same outbound state used in service.
    for (kind, payload) in [
        (
            0x00f0,
            hex_literal::hex!("0200000000020000000000000000").as_slice(),
        ),
        (
            0x006a,
            hex_literal::hex!("000201004e756d6265722041002a0000a84200000000").as_slice(),
        ),
        (
            0x0007,
            hex_literal::hex!("000000000000000000000000").as_slice(),
        ),
        (
            0x0007,
            hex_literal::hex!("670100020001000200000200000000304600000000000000000000000000004201000100000400000000010000000000000000000000000000").as_slice(),
        ),
        (
            0x0008,
            hex_literal::hex!("010100000000020000000000000000000000").as_slice(),
        ),
        (
            0x0008,
            hex_literal::hex!(
                "01000100000000020001000000000001000000000200ffff00000000000000000000"
            )
            .as_slice(),
        ),
    ] {
        let packet = ServerPacket::decode(kind, payload)?;
        output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
    }
    write_all_bounded(stream, &output).await?;
    Ok(())
}

fn active_session_failure_disposition(error: &SessionError) -> FailureDisposition {
    match error {
        SessionError::WrongSequence { .. } => {
            official_516_1687_failure_disposition(ProtocolFailure::WrongSequence)
        }
        SessionError::UnexpectedPacket {
            phase: SessionPhase::Active,
            ..
        } => official_516_1687_failure_disposition(ProtocolFailure::UnknownActivePacket),
        SessionError::ResourceRegistrationOutOfRange { .. }
        | SessionError::ResourceRequestBeforeSelection => {
            official_516_1687_failure_disposition(ProtocolFailure::InvalidResourceSelection)
        }
        SessionError::PhaseOneIdentityRejectedReasonSix => {
            FailureDisposition::Disconnect(ServerDisconnectCode::Unknown(6))
        }
        SessionError::Decode(_) | SessionError::UnexpectedPacket { .. } => {
            FailureDisposition::Disconnect(ServerDisconnectCode::RejectedPacket)
        }
    }
}

fn phase_one_failure_disposition(error: &SessionError) -> FailureDisposition {
    match error {
        SessionError::WrongSequence { .. } => {
            official_516_1687_failure_disposition(ProtocolFailure::WrongSequence)
        }
        SessionError::UnexpectedPacket {
            phase: SessionPhase::AwaitPhaseOne,
            ..
        } => official_516_1687_failure_disposition(ProtocolFailure::UnexpectedPhaseOnePacket),
        SessionError::Decode(_) => {
            official_516_1687_failure_disposition(ProtocolFailure::InvalidPhaseOnePayload)
        }
        SessionError::PhaseOneIdentityRejectedReasonSix => {
            FailureDisposition::Disconnect(ServerDisconnectCode::Unknown(6))
        }
        SessionError::UnexpectedPacket { .. }
        | SessionError::ResourceRegistrationOutOfRange { .. }
        | SessionError::ResourceRequestBeforeSelection => {
            FailureDisposition::Disconnect(ServerDisconnectCode::InvalidInitialization)
        }
    }
}

fn phase_two_failure_disposition(error: &SessionError) -> FailureDisposition {
    match error {
        SessionError::WrongSequence { .. } => {
            official_516_1687_failure_disposition(ProtocolFailure::WrongSequence)
        }
        SessionError::UnexpectedPacket {
            phase: SessionPhase::AwaitPhaseTwoAck,
            ..
        } => official_516_1687_failure_disposition(ProtocolFailure::UnexpectedPhaseTwoPacket),
        SessionError::Decode(_)
        | SessionError::PhaseOneIdentityRejectedReasonSix
        | SessionError::UnexpectedPacket { .. }
        | SessionError::ResourceRegistrationOutOfRange { .. }
        | SessionError::ResourceRequestBeforeSelection => {
            FailureDisposition::Disconnect(ServerDisconnectCode::RejectedPacket)
        }
    }
}

async fn apply_failure_disposition(
    stream: &mut TcpStream,
    key: u32,
    disposition: FailureDisposition,
) -> Result<()> {
    match disposition {
        FailureDisposition::SilentReset => stream.shutdown().await?,
        FailureDisposition::Disconnect(code) => {
            let rejection = encode_disconnect_frame(key, code)?;
            write_all_bounded(stream, &rejection).await?;
            close_after_rejection(stream).await?;
        }
        FailureDisposition::HandshakeRejection(_) | FailureDisposition::DropAndContinue => {
            unreachable!("encrypted session errors cannot use this disposition")
        }
    }
    Ok(())
}

/// One mouse value as the world takes it: tag 0 carries a client reference (kind byte, u32 payload; all zero is null),
/// resolved like the command's header target.
fn mouse_value(map: &mapfeed::ClientMapState, value: rustydream_protocol::typed_value::OwnedClientTypedValue) -> runtime_listener::MouseValue {
    use rustydream_protocol::typed_value::OwnedClientTypedValue;
    use runtime_listener::MouseValue;
    match value {
        OwnedClientTypedValue::TaggedZero { discriminator: 0, .. } => MouseValue::Null,
        OwnedClientTypedValue::TaggedZero { discriminator, scalar_bits } => {
            MouseValue::Target(map.resolve_cid(discriminator, scalar_bits))
        }
        OwnedClientTypedValue::NumberBits(bits) => MouseValue::Num(f32::from_bits(bits)),
        OwnedClientTypedValue::Text(t) | OwnedClientTypedValue::TaggedFour(t) => MouseValue::Text(t),
        OwnedClientTypedValue::TaggedThree { trailing, .. } => MouseValue::Text(trailing),
    }
}

/// Close a connection after sending it a disconnect frame. Shut down our side, then read and discard what the client still
/// sends until it closes (bounded): dropping a socket with unread received bytes makes Windows reset the connection, and the
/// reset discards the disconnect frame the client had not read yet (the client saw `os error 10053` instead of `0x0000`;
/// `rustydream_two_client_e2e` `deterministic_client_selector_mutations_follow_failure_policy` failed about half its runs).
async fn close_after_rejection(stream: &mut TcpStream) -> Result<()> {
    stream.shutdown().await?;
    let mut sink = [0_u8; 4096];
    let _ = tokio::time::timeout(REJECTION_DRAIN_TIMEOUT, async {
        loop {
            match stream.read(&mut sink).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    })
    .await;
    Ok(())
}

/// How long [`close_after_rejection`] waits for a rejected client to close.
const REJECTION_DRAIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

fn encode_clean_disconnect_frame(key: u32) -> Result<Vec<u8>> {
    encode_disconnect_frame(key, ServerDisconnectCode::Clean)
}

fn encode_disconnect_frame(key: u32, code: ServerDisconnectCode) -> Result<Vec<u8>> {
    Ok(encode_encrypted_server_frame(
        SERVER_DISCONNECT_TYPE,
        &encode_server_disconnect_payload(code),
        key,
    )?)
}

/// Decode, validate stateful outbound dependencies, and frame one server
/// packet. A single builder must be retained for the lifetime of a client
/// initialization so appearance/resource ordering cannot be bypassed.
fn encode_validated_server_frame(
    outbound: &mut OutboundServerBuilder,
    kind: u16,
    payload: &[u8],
    key: u32,
) -> Result<Vec<u8>> {
    let packet = ServerPacket::decode(kind, payload)?;
    let packet = outbound.encode(&packet)?;
    encode_outbound_frame(packet.kind, &packet.payload, key)
}

fn encode_typed_server_frame(
    outbound: &mut OutboundServerBuilder,
    packet: &ServerPacket<'_>,
    key: u32,
) -> Result<Vec<u8>> {
    let packet = outbound.encode(packet)?;
    encode_outbound_frame(packet.kind, &packet.payload, key)
}

fn encode_outbound_frame(kind: u16, payload: &[u8], key: u32) -> Result<Vec<u8>> {
    trace_packet("S->C", kind, payload);
    if payload.len() + 1 > usize::from(u16::MAX) {
        Ok(encode_large_server_frame(kind, payload, key)?)
    } else {
        Ok(encode_encrypted_server_frame(kind, payload, key)?)
    }
}

fn encode_typed_resource_exchange_frame(
    exchange: ResourceExchangePayload<'_>,
    key: u32,
) -> Result<Vec<u8>> {
    let packet = ServerPacket::ResourceExchange(exchange);
    let payload = packet.encode_payload()?;
    if payload.len() + 1 > usize::from(u16::MAX) {
        Ok(encode_large_server_frame(packet.kind(), &payload, key)?)
    } else {
        Ok(encode_encrypted_server_frame(packet.kind(), &payload, key)?)
    }
}

/// Encode the server response to one validated resource metadata or part
/// request. The selected registration remains authoritative; request ids are
/// checked against that registration and its transfer id.
pub fn encode_resource_replies(
    resource: RegisteredResource<'_>,
    request: ResourceRequest,
    key: u32,
) -> Result<Vec<u8>> {
    match resource.body {
        ResourceBody::Plain(content) => {
            anyhow::ensure!(request.resource_id == resource.id, "unexpected resource id");
            let mut replies = encode_typed_resource_exchange_frame(
                ResourceExchangePayload::PlainMetadata(ResourceMetadata {
                    resource_id: resource.id,
                    sentinel: u32::MAX,
                    part_index: 0,
                    part_count: 2,
                    metadata_kind: 1,
                    content_len: u32::try_from(content.len())?,
                    resource_type: 0,
                    filename: resource.name,
                    action: "##action=load_rsc",
                }),
                key,
            )?;
            replies.extend_from_slice(&encode_typed_resource_exchange_frame(
                ResourceExchangePayload::Content(ResourceContent {
                    resource_id: resource.id,
                    sentinel: u32::MAX,
                    part_index: 1,
                    part_count: 2,
                    opaque_word: 0,
                    content,
                }),
                key,
            )?);
            Ok(replies)
        }
        ResourceBody::Compressed {
            gzip,
            uncompressed_len,
            transfer_id,
        } => encode_compressed_resource_replies(
            resource.id,
            gzip,
            uncompressed_len,
            transfer_id,
            request,
            key,
        ),
        ResourceBody::CompilerBinary {
            compiler_id,
            compiler_type,
            archive_timestamp,
            original_timestamp,
            data,
            transfer_id,
        } => {
            anyhow::ensure!(resource.id == compiler_id, "compiler resource id mismatch");
            anyhow::ensure!(
                compiler_type & 0x80 == 0,
                "compiler resource type is already transformed"
            );
            let transformed = byond_516_transform_resource(compiler_id, data);
            let bundle = encode_rsc(&[RscRecord::Resource(RscResource {
                resource_type: compiler_type | 0x80,
                unique_id: byond_516_transformed_resource_id(compiler_id),
                archive_timestamp,
                original_timestamp,
                name: resource.name,
                data: &transformed,
            })])?;
            let uncompressed_len = u32::try_from(bundle.len())?;
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&bundle)?;
            let gzip = encoder.finish()?;
            encode_compressed_resource_replies(
                resource.id,
                &gzip,
                uncompressed_len,
                transfer_id,
                request,
                key,
            )
        }
    }
}

fn encode_compressed_resource_replies(
    resource_id: u32,
    gzip: &[u8],
    uncompressed_len: u32,
    transfer_id: u32,
    request: ResourceRequest,
    key: u32,
) -> Result<Vec<u8>> {
    if request.resource_id == resource_id {
        return encode_compressed_metadata(gzip, uncompressed_len, transfer_id, key);
    }
    anyhow::ensure!(request.resource_id == transfer_id, "unexpected transfer id");
    encode_compressed_part(gzip, transfer_id, request.part_index, key)
}

/// Part 0 of a compressed transfer: the `resources` bundle's metadata (`##action=load_rsc`).
fn encode_compressed_metadata(gzip: &[u8], uncompressed_len: u32, transfer_id: u32, key: u32) -> Result<Vec<u8>> {
    let part_count = u32::try_from(gzip.len().div_ceil(RESOURCE_COMPRESSED_CHUNK_MAX) + 1)?;
    encode_typed_resource_exchange_frame(
        ResourceExchangePayload::CompressedMetadata(CompressedResourceMetadata {
            header: ResourceTransferHeader {
                transfer_id,
                sentinel: u32::MAX,
                part_index: 0,
                part_count,
            },
            metadata_kind: 1,
            uncompressed_len,
            namespace: "resources",
            action: "##action=load_rsc",
            compression: 1,
            compressed_len: u32::try_from(gzip.len())?,
        }),
        key,
    )
}

/// Content part `part_index` (from 1) of a compressed transfer.
fn encode_compressed_part(gzip: &[u8], transfer_id: u32, part_index: u16, key: u32) -> Result<Vec<u8>> {
    let part_count = u32::try_from(gzip.len().div_ceil(RESOURCE_COMPRESSED_CHUNK_MAX) + 1)?;
    let index = usize::from(part_index)
        .checked_sub(1)
        .context("metadata part cannot be pulled as content")?;
    let chunk = gzip
        .chunks(RESOURCE_COMPRESSED_CHUNK_MAX)
        .nth(index)
        .context("resource part out of range")?;
    encode_typed_resource_exchange_frame(
        ResourceExchangePayload::Content(ResourceContent {
            resource_id: transfer_id,
            sentinel: u32::MAX,
            part_index: u32::from(part_index),
            part_count,
            opaque_word: 0,
            content: chunk,
        }),
        key,
    )
}

/// An `output(file, control)` transfer the client may still pull (`RuntimeServerCommand::OutputFile`): the file as the
/// client receives it (a DMI or PNG transformed, type with bit 7, as in a bundle; anything else as it is, type 0).
pub struct OutputFileTransfer {
    resource_id: u32,
    resource_type: u8,
    filename: String,
    bytes: Vec<u8>,
}

impl OutputFileTransfer {
    fn load(logical_path: &str, runtime_resources: &RuntimeResourceCatalog) -> Result<Self> {
        let (id, resource_type, path, bytes) = match runtime_resources.registration_for(logical_path) {
            Some(registration) => runtime_resources.load(registration)?,
            None => {
                let (id, path, bytes) = runtime_resources.load_path(logical_path)?;
                (id, 0, path, bytes)
            }
        };
        // DreamDaemon names the file by its last path segment (`html/typing_indicator.html` is `typing_indicator.html`).
        let filename = path.rsplit('/').next().unwrap_or(&path).to_string();
        Ok(if matches!(resource_type, 3 | 6) {
            Self {
                resource_id: byond_516_transformed_resource_id(id),
                resource_type: resource_type | 0x80,
                filename,
                bytes: byond_516_transform_resource(id, &bytes),
            }
        } else {
            Self { resource_id: id, resource_type, filename, bytes }
        })
    }
}

/// One selection served the way DreamDaemon serves a world-login client's `0x003c` (the FluffStation capture): every
/// selected registration in one gzipped `.rsc` bundle (`resources`, `##action=load_rsc`) under a transfer id of its own.
/// The client pulls the content parts by that id.
struct BundleTransfer {
    transfer_id: u32,
    gzip: Vec<u8>,
    uncompressed_len: u32,
}

impl BundleTransfer {
    /// Bundle the selected registrations. A DMI or PNG goes in DreamDaemon-transformed (type with bit 7, transformed id
    /// and bytes: the capture's `chat_32x10.png` is type `0x86`); any other file goes in as it is, named by its project
    /// path (the capture's `tgui/public/tgui-shared.bundle.js`, type 0, the advertised id). `None` when a registration
    /// is a built-in resource (the research endpoint's, served one at a time).
    fn build(
        registrations: &[u32],
        built_in_resources: &[RegisteredResource<'_>],
        runtime_resources: &RuntimeResourceCatalog,
        late_resources: &[LoadedRuntimeResource],
    ) -> Result<Option<Self>> {
        let mut entries: Vec<(u8, u32, String, Vec<u8>)> = Vec::with_capacity(registrations.len());
        for &registration in registrations {
            let index = usize::try_from(registration)?;
            if index < built_in_resources.len() {
                return Ok(None);
            }
            let index = index - built_in_resources.len();
            let (id, resource_type, name, bytes) = if index < runtime_resources.len() {
                runtime_resources.load(u32::try_from(index)?)?
            } else {
                let late = late_resources
                    .get(index - runtime_resources.len())
                    .context("late resource registration is out of range")?;
                (late.id, 0, late.logical_path.clone(), late.bytes.clone())
            };
            entries.push(if matches!(resource_type, 3 | 6) {
                (resource_type | 0x80, byond_516_transformed_resource_id(id), name, byond_516_transform_resource(id, &bytes))
            } else {
                (resource_type, id, name, bytes)
            });
        }
        let records: Vec<RscRecord<'_>> = entries
            .iter()
            .map(|(resource_type, unique_id, name, data)| {
                RscRecord::Resource(RscResource {
                    resource_type: *resource_type,
                    unique_id: *unique_id,
                    archive_timestamp: 0,
                    original_timestamp: 0,
                    name,
                    data,
                })
            })
            .collect();
        let bundle = encode_rsc(&records)?;
        let uncompressed_len = u32::try_from(bundle.len())?;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&bundle)?;
        let gzip = encoder.finish()?;
        // A transfer id no selected resource has (DreamDaemon's look random: `cb599104`, `f7535bb3`).
        let mut transfer_id = entries
            .iter()
            .fold(0x9e37_79b9_u32, |acc, (_, id, _, _)| acc.rotate_left(5) ^ id.rotate_left(13) ^ 0xa5c3_71e9);
        while entries.iter().any(|(_, id, _, _)| *id == transfer_id) {
            transfer_id = transfer_id.wrapping_add(1);
        }
        Ok(Some(Self { transfer_id, gzip, uncompressed_len }))
    }
}

async fn read_client_interactive_frame(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut header = [0_u8; 6];
    // An active connection may remain idle indefinitely. Once a byte of a new
    // frame arrives, however, the peer must finish that frame within the
    // operational progress deadline.
    stream.read_exact(&mut header[..1]).await?;
    read_exact_bounded(stream, &mut header[1..]).await?;
    let declared = u16::from_be_bytes([header[4], header[5]]) as usize;
    anyhow::ensure!(declared <= DEFAULT_MAX_FRAME_LEN, "client frame too large");
    let mut frame = Vec::from(header);
    frame.resize(6 + declared, 0);
    read_exact_bounded(stream, &mut frame[6..]).await?;
    Ok(frame)
}

/// Client frames of an active connection, cancellation-safe: the active loop `select!`s the read against the world's
/// commands and map frames, and a branch that loses drops the read future. `read_buf` keeps what it read in `buf`, so a
/// frame cut in two by a lost race is finished by the next call (with [`read_client_interactive_frame`] the bytes already
/// read were lost and the stream fell out of step: the server closed a flooding client the moment a map frame arrived).
#[derive(Default)]
struct ClientFrameReader {
    buf: Vec<u8>,
}

impl ClientFrameReader {
    async fn next(&mut self, stream: &mut TcpStream) -> Result<Vec<u8>> {
        loop {
            if self.buf.len() >= 6 {
                let declared = u16::from_be_bytes([self.buf[4], self.buf[5]]) as usize;
                anyhow::ensure!(declared <= DEFAULT_MAX_FRAME_LEN, "client frame too large");
                if self.buf.len() >= 6 + declared {
                    let rest = self.buf.split_off(6 + declared);
                    return Ok(std::mem::replace(&mut self.buf, rest));
                }
            }
            // An active connection may stay idle; once a frame has begun, the peer must finish it within the deadline.
            let read = if self.buf.is_empty() {
                stream.read_buf(&mut self.buf).await?
            } else {
                tokio::time::timeout(CONNECTION_PROGRESS_TIMEOUT, stream.read_buf(&mut self.buf))
                    .await
                    .context("connection made no framing progress before the operational deadline")??
            };
            anyhow::ensure!(read != 0, "connection closed");
        }
    }
}

/// Pinned 516.1687 probe-world fixture. Every entry passes through its
/// canonical typed protocol representation before outbound dependency checks
/// and transport framing.
async fn send_world_bootstrap(
    stream: &mut TcpStream,
    key: u32,
    outbound: &mut OutboundServerBuilder,
    world_layout: &RuntimeWorldLayout,
    runtime_resources: &RuntimeResourceCatalog,
    built_in_resources: &[RegisteredResource<'_>],
    runtime_world: bool,
) -> Result<()> {
    world_layout.validate()?;
    let [world_width, world_height, _world_levels] = world_layout.dimensions;
    let padded_span = [
        world_layout.view_size[0].saturating_add(4),
        world_layout.view_size[1].saturating_add(4),
    ];
    let view_layout = ViewLayout {
        world_width,
        world_height,
        outer_span: [
            padded_span[0].saturating_add(8),
            padded_span[1].saturating_add(8),
        ],
        padded_span,
        view_size: world_layout.view_size,
        overscan: ViewOverscan {
            leading: [2, 2],
            trailing: [2, 2],
        },
    };
    let information_payload = encode_pinned_default_server_information_516_1687(
        &world_layout.world_name,
        &world_layout.status,
        if runtime_world {
            runtime_world_instance_word(&world_layout.world_name)
        } else {
            1
        },
    )?;
    let information = ServerPacket::decode(0x0072, &information_payload)?;
    let prefix = [
        ServerPacket::TickInterval(TickInterval::duplicated(u32::from(
            world_layout.tick_interval_ms,
        ))),
        ServerPacket::IconDimensions(IconDimensions {
            width: world_layout.icon_dimensions[0],
            height: world_layout.icon_dimensions[1],
            control: IconDimensionControl(0),
        }),
        ServerPacket::ViewBounds(view_layout),
        ServerPacket::InitializationControlA,
        ServerPacket::Interface(InterfaceDefinition {
            definition: &world_layout.interface_definition,
            encoding: if world_layout.interface_definition.is_empty() {
                InterfaceDefinitionEncoding::Default
            } else {
                InterfaceDefinitionEncoding::LegacyBytes(&world_layout.interface_definition)
            },
            hub: "",
        }),
        information,
        ServerPacket::ClientMobReference(ClientMobReference { reference: 0 }),
    ];
    let world_packets: &[(u16, &[u8])] = &[
        (
            0x0026,
            &hex_literal::hex!(
                "05000000426967426164450000ffff00000070000020002000000000000246000000000001ffff0000000000000000000080400000"
            ),
        ),
        (0x0009, &hex_literal::hex!("000000000500000000")),
        (
            0x0026,
            &hex_literal::hex!(
                "02000000636c69656e740000ffff00000063000020002000000000000200000000000001ffff0000000000000000000000000000"
            ),
        ),
        (0x0038, &hex_literal::hex!("020000000000000000000000")),
        (
            0x0026,
            &hex_literal::hex!(
                "00000000747572660000ffff00000074000020002000000000000204000000000001ffff0000000000000000000000400000"
            ),
        ),
        (0x0061, &hex_literal::hex!("00000000000000000000")),
        (
            0x0026,
            &hex_literal::hex!(
                "01000000617265610000ffff0000006100002000200000000000020c000000000001ffff00000000000000000000803f000201"
            ),
        ),
        (0x0020, &hex_literal::hex!("0000000001000000000001000000")),
        (0x0008, &hex_literal::hex!("010000000000000000000000")),
        (
            0x0007,
            &hex_literal::hex!(
                "e70000000000000000013046000000000000000000000000000042000000000004000000000100000073020000000000000000000000000000000000ffffffff000100000000010000000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000"
            ),
        ),
        (
            0x006a,
            &hex_literal::hex!("0901030000000001000500000001000000000000000000000000"),
        ),
    ];
    let mut output = Vec::new();
    for packet in &prefix {
        output.extend_from_slice(&encode_typed_server_frame(outbound, packet, key)?);
    }
    for (index, resource) in built_in_resources.iter().enumerate() {
        let packet = ServerPacket::ResourceName(ResourceName {
            registration_index: u32::try_from(index)?,
            filename: resource.name,
        });
        output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
    }
    for (index, filename) in runtime_resources.names() {
        let packet = ServerPacket::ResourceName(ResourceName {
            registration_index: u32::try_from(built_in_resources.len())?
                .checked_add(index)
                .context("runtime resource registration overflow")?,
            filename,
        });
        output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
    }
    for appearance in &world_layout.appearances {
        let (core, icon_resource_index) = encode_runtime_appearance_with_base(
            appearance,
            runtime_resources,
            built_in_resources.len(),
        )?;
        let packet = ServerPacket::Appearance(AppearanceDescription {
            appearance_id: appearance.id,
            name: &appearance.name,
            description: &appearance.description,
            icon_resource_index,
            icon_state: &appearance.icon_state,
            core_data: &core,
        });
        output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
    }
    for &(kind, payload) in world_packets {
        // These descriptions and the assignment to appearance 5 are fixtures
        // from resource_probe_v5. Runtime worlds publish their own appearance
        // descriptions and bind the real login mob after Login() completes.
        if !include_bootstrap_fixture_packet(runtime_world, kind) {
            continue;
        }
        match kind {
            0x0061 => {
                let payload = encode_tile_appearances(&world_layout.turf_appearances)?;
                let packet = ServerPacket::decode(kind, &payload)?;
                output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
            }
            0x0020 => {
                let area = encode_area_instances(
                    &world_layout.area_instances,
                    &world_layout.area_appearances,
                )?;
                let packet = ServerPacket::AreaComposition(area);
                output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
            }
            _ => {
                let packet = ServerPacket::decode(kind, payload)?;
                output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
            }
        }
    }
    // Dream Seeker does not emit its three initialization acknowledgements
    // until it has received the initial 0x006a visibility envelope.  Probe
    // worlds get that envelope from the capture-backed packet above, while a
    // runtime world deliberately filters the probe's connection-specific
    // view state.  Publish a typed, world-owned initial index instead so a
    // cache-miss login cannot deadlock before ClientAuthenticated is raised.
    // Index zero is always valid for a validated non-empty RuntimeWorldLayout;
    // the live-world bridge replaces the eye/viewport after DM Login().
    if runtime_world {
        let packet = ServerPacket::ViewportUpdate(ViewportUpdate::InitialIndex(0));
        output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
    }
    write_all_bounded(stream, &output).await?;
    Ok(())
}

fn repeat_previous_operations(mut additional: usize) -> Vec<TileAppearanceOperation> {
    let mut operations = Vec::with_capacity(additional.div_ceil(256));
    while additional != 0 {
        let count = additional.min(256);
        operations.push(TileAppearanceOperation::RepeatPrevious {
            additional_minus_one: (count - 1) as u8,
        });
        additional -= count;
    }
    operations
}

#[cfg(test)]
fn encode_runtime_appearance(
    appearance: &RuntimeAppearance,
    resources: &RuntimeResourceCatalog,
) -> Result<(Vec<u8>, u32)> {
    encode_runtime_appearance_with_base(appearance, resources, 0)
}

fn encode_runtime_appearance_with_base(
    appearance: &RuntimeAppearance,
    resources: &RuntimeResourceCatalog,
    resource_registration_base: usize,
) -> Result<(Vec<u8>, u32)> {
    anyhow::ensure!(
        (0..=u8::MAX as i32).contains(&appearance.direction),
        "appearance direction is outside wire range"
    );
    let icon_resource_index = match &appearance.icon {
        None => 0xffff,
        Some(path) => u32::try_from(resource_registration_base)?
            .checked_add(
                resources
                    .registration_for(path)
                    .with_context(|| format!("appearance icon is not registered: {path}"))?,
            )
            .context("appearance resource index overflow")?,
    };
    // Capture-proven 32x32 icon core prefix. Only independently decoded
    // scalar fields are patched; optional fields use their typed encoder.
    let mut core =
        hex_literal::hex!("74000020002000000000000204000000000001ffff00000000000000000000004000")
            .to_vec();
    core[0] = appearance.text.unwrap_or(match appearance.kind {
        RuntimeAppearanceKind::Area => b'a',
        RuntimeAppearanceKind::Turf => b't',
        RuntimeAppearanceKind::Movable => b'm',
        RuntimeAppearanceKind::ViewCenter => b'c',
    });
    core[11] = appearance.direction as u8;
    core[12..16].copy_from_slice(&appearance.flag_word().to_le_bytes());
    let layer = f64::from_bits(appearance.layer_bits);
    anyhow::ensure!(
        layer.is_finite() && layer >= f32::MIN as f64 && layer <= f32::MAX as f64,
        "appearance layer is outside f32 wire range"
    );
    core[29..33].copy_from_slice(&(layer as f32).to_le_bytes());
    if let Some(loc) = appearance.screen_loc.as_deref().filter(|l| !l.is_empty()) {
        anyhow::ensure!(!loc.as_bytes().contains(&0), "screen_loc holds a NUL");
        core.splice(33..33, loc.bytes());
    }

    let mut mask = 0_u32;
    let mut owned = Vec::<(u32, Vec<u8>)>::new();
    if appearance.luminosity != 0 {
        mask |= AppearanceOptionalMask::LUMINOSITY;
        owned.push((
            AppearanceOptionalMask::LUMINOSITY,
            vec![appearance.luminosity],
        ));
    }
    if appearance.invisibility != 0 {
        mask |= AppearanceOptionalMask::INVISIBILITY;
        owned.push((
            AppearanceOptionalMask::INVISIBILITY,
            vec![appearance.invisibility],
        ));
    }
    if [
        appearance.pixel_x,
        appearance.pixel_y,
        appearance.pixel_w,
        appearance.pixel_z,
    ] != [0; 4]
    {
        mask |= AppearanceOptionalMask::PIXEL_POSITION;
        owned.push((
            AppearanceOptionalMask::PIXEL_POSITION,
            encode_pixel_position(
                appearance.pixel_x,
                appearance.pixel_y,
                appearance.pixel_w,
                appearance.pixel_z,
            )
            .to_vec(),
        ));
    }
    if appearance.color.is_some() || appearance.alpha != 255 {
        mask |= AppearanceOptionalMask::COLOR_ALPHA;
        let mut rgba = parse_dm_color(appearance.color.as_deref())?;
        rgba[3] = appearance.alpha;
        owned.push((AppearanceOptionalMask::COLOR_ALPHA, rgba.to_vec()));
    }
    if appearance.blend_mode != 0 {
        mask |= AppearanceOptionalMask::BLEND_MODE;
        owned.push((
            AppearanceOptionalMask::BLEND_MODE,
            vec![appearance.blend_mode],
        ));
    }
    if appearance.plane != 0 {
        mask |= AppearanceOptionalMask::PLANE;
        owned.push((
            AppearanceOptionalMask::PLANE,
            appearance.plane.to_le_bytes().to_vec(),
        ));
    }
    if appearance.appearance_flags != 0 {
        mask |= AppearanceOptionalMask::EXTENDED_APPEARANCE_FLAGS;
        owned.push((
            AppearanceOptionalMask::EXTENDED_APPEARANCE_FLAGS,
            appearance.appearance_flags.to_le_bytes().to_vec(),
        ));
    }
    if mask > 0x7f {
        mask |= AppearanceOptionalMask::EXTENDED_ENCODING;
    }
    let fields = owned
        .iter()
        .map(|(bit, encoded)| AppearanceOptionalField { bit: *bit, encoded })
        .collect::<Vec<_>>();
    core.extend_from_slice(&encode_appearance_optional_fields(
        AppearanceOptionalMask::from_raw(mask),
        &fields,
    )?);
    if !appearance.verbs.is_empty() {
        let marker = [1, 0xff, 0xff, 0, 0];
        let count_offset = core
            .windows(marker.len())
            .position(|window| window == marker)
            .map(|offset| offset + marker.len())
            .context("runtime appearance has no verb membership section")?;
        anyhow::ensure!(core[count_offset..].len() >= 2, "truncated verb membership section");
        core[count_offset..count_offset + 2]
            .copy_from_slice(&u16::try_from(appearance.verbs.len())?.to_le_bytes());
        let encoded_indices = appearance.verbs.iter().flat_map(|index| index.to_le_bytes()).collect::<Vec<_>>();
        core.splice(count_offset + 2..count_offset + 2, encoded_indices);
    }
    Ok((core, icon_resource_index))
}

/// An appearance with its verb membership section filled: the count and the verb indices (the login mob's
/// `0x0026` carries the client's verbs, `official-516.1687-login.json`: one verb, index 3).
fn encode_runtime_appearance_with_verbs(
    appearance: &RuntimeAppearance,
    resources: &RuntimeResourceCatalog,
    resource_registration_base: usize,
    verb_indices: &[u16],
) -> Result<(Vec<u8>, u32)> {
    let mut appearance = appearance.clone();
    appearance.verbs = verb_indices.to_vec();
    encode_runtime_appearance_with_base(&appearance, resources, resource_registration_base)
}

/// The view record (`0x003e`) for a layout with `overscan` tiles on every side. DreamDaemon sends it twice at login: with
/// overscan 1 before the client has a mob and with overscan 2 after (`official-516.1687-login.json`, a 3x3 world with
/// view 5: `[3,3,15,15,7,7,5,5,1,1,1,1]` then `[3,3,17,17,9,9,5,5,2,2,2,2]`). The outer span is the padded span plus 8,
/// which holds for that capture only: a 1x1 world gives other outer spans (`map-appearance-516.1687.md`).
fn runtime_view_layout(world_layout: &RuntimeWorldLayout, overscan: u16) -> ViewLayout {
    let [world_width, world_height, _] = world_layout.dimensions;
    let padded_span = [
        world_layout.view_size[0].saturating_add(2 * overscan),
        world_layout.view_size[1].saturating_add(2 * overscan),
    ];
    ViewLayout {
        world_width,
        world_height,
        outer_span: [
            padded_span[0].saturating_add(8),
            padded_span[1].saturating_add(8),
        ],
        padded_span,
        view_size: world_layout.view_size,
        overscan: ViewOverscan {
            leading: [overscan, overscan],
            trailing: [overscan, overscan],
        },
    }
}

/// The bootstrap of a world-login connection, in DreamDaemon's order (`official-516.1687-login-transcript.md`): the world
/// prefix (`0x0037`, `0x00c8`, `0x003e`, `0x008d`, `0x00af`, `0x0072`, `0x0071`), resource names, what the login itself
/// queued (its output and the client's verbs), the mob (`0x0026`, `0x0009`), the view center (`0x0026`, `0x0038`), the view
/// record again, then the turfs and areas (`0x0026` before `0x0061`, `0x0026` before `0x0020`). The atom table and map
/// body (`0x0008`, `0x0007`) are the map step's; a typed initial viewport index stands in for the capture's `0x006a`.
#[allow(clippy::too_many_arguments)]
async fn send_login_bootstrap(
    stream: &mut TcpStream,
    key: u32,
    outbound: &mut OutboundServerBuilder,
    login: &runtime_listener::RuntimeLogin,
    world_hub: &str,
    buffered: Vec<runtime_listener::RuntimeServerCommand>,
    runtime_resources: &RuntimeResourceCatalog,
    built_in_resources: &[RegisteredResource<'_>],
    session: &mut ConnectionState,
    late_resources: &mut Vec<LoadedRuntimeResource>,
    output_files: &mut Vec<OutputFileTransfer>,
    next_runtime_appearance_id: &mut u32,
    map_state: &mut mapfeed::ClientMapState,
) -> Result<()> {
    let world_layout = &*login.layout;
    world_layout.validate()?;
    // The pinned default remainder with the world's hub (the FluffStation capture differs from ours only there).
    let information_payload = encode_configured_server_information_516_1687(
        &world_layout.world_name,
        &world_layout.status,
        runtime_world_instance_word(&world_layout.world_name),
        &ServerInformationRemainder5161687 {
            format: 1,
            world_hub,
            reserved_zero: 0,
            interface_name: "default",
            marker: [4, 2],
            reserved_zeros: [0; 6],
            opaque_word: 1,
            token: PINNED_DEFAULT_INTERFACE_TOKEN_516_1687,
            token_bytes: PINNED_DEFAULT_INTERFACE_TOKEN_BYTES_516_1687,
            suffix: [4, 2, 0, 0],
        },
    )?;
    let information = ServerPacket::decode(0x0072, &information_payload)?;
    let prefix = [
        ServerPacket::TickInterval(TickInterval::duplicated(u32::from(
            world_layout.tick_interval_ms,
        ))),
        ServerPacket::IconDimensions(IconDimensions {
            width: world_layout.icon_dimensions[0],
            height: world_layout.icon_dimensions[1],
            control: IconDimensionControl(0),
        }),
        ServerPacket::ViewBounds(runtime_view_layout(world_layout, 1)),
        // DreamDaemon sends the world's client.script and its own interface here (`interface_probe.dm`, the FluffStation
        // login): a world whose browser windows are skin controls needs that skin before any browse().
        if world_layout.client_script.is_empty() {
            ServerPacket::InitializationControlA
        } else {
            ServerPacket::ClientScript(&world_layout.client_script)
        },
        ServerPacket::Interface(InterfaceDefinition {
            definition: &world_layout.interface_definition,
            encoding: if world_layout.interface_definition.is_empty() {
                InterfaceDefinitionEncoding::Default
            } else {
                InterfaceDefinitionEncoding::LegacyBytes(&world_layout.interface_definition)
            },
            hub: world_hub,
        }),
        information,
        ServerPacket::ClientMobReference(ClientMobReference { reference: 0 }),
    ];
    let mut output = Vec::new();
    for packet in &prefix {
        output.extend_from_slice(&encode_typed_server_frame(outbound, packet, key)?);
    }
    // No resource names here: DreamDaemon names a resource (`0x00fe`) only when a browser needs it by filename
    // (`browse_rsc`, a browsed file), and the client finds icons and sounds by registration alone. Naming all 3844 of the
    // game's at login sent the client fetching the first named file it lacked (the skin `.dmf`) before anything else
    // (docs/net-threads.md "Browser windows").
    write_all_bounded(stream, &output).await?;
    for command in buffered {
        send_runtime_server_command(
            stream,
            key,
            outbound,
            command,
            runtime_resources,
            built_in_resources,
            session,
            late_resources,
            output_files,
            next_runtime_appearance_id,
        )
        .await?;
    }
    let mut output = Vec::new();
    let appearance = |output: &mut Vec<u8>,
                          outbound: &mut OutboundServerBuilder,
                          appearance: &RuntimeAppearance,
                          verbs: Option<&[u16]>|
     -> Result<()> {
        let (core, icon_resource_index) = match verbs {
            Some(verbs) => encode_runtime_appearance_with_verbs(
                appearance,
                runtime_resources,
                built_in_resources.len(),
                verbs,
            )?,
            None => encode_runtime_appearance_with_base(
                appearance,
                runtime_resources,
                built_in_resources.len(),
            )?,
        };
        let packet = ServerPacket::Appearance(AppearanceDescription {
            appearance_id: appearance.id,
            name: &appearance.name,
            description: &appearance.description,
            icon_resource_index,
            icon_state: &appearance.icon_state,
            core_data: &core,
        });
        output.extend_from_slice(&encode_typed_server_frame(outbound, &packet, key)?);
        Ok(())
    };
    if let Some(mob) = &login.mob {
        map_state.describe_once(mob.appearance.id);
        appearance(&mut output, outbound, &mob.appearance, None)?;
        output.extend_from_slice(&encode_typed_server_frame(
            outbound,
            &ServerPacket::AppearanceAssignment(AppearanceAssignment {
                target: AppearanceAssignmentTarget::ClientMob,
                appearance_id: mob.appearance.id,
                reserved: 0,
            }),
            key,
        )?);
    }
    map_state.describe_once(login.view_center.id);
    appearance(&mut output, outbound, &login.view_center, None)?;
    output.extend_from_slice(&encode_typed_server_frame(
        outbound,
        &ServerPacket::ViewCenterAppearance(ViewCenterAppearance {
            appearance_reference: login.view_center.id,
            pixel_bounds: Some([0; 4]),
        }),
        key,
    )?);
    output.extend_from_slice(&encode_typed_server_frame(
        outbound,
        &ServerPacket::ViewBounds(runtime_view_layout(world_layout, 2)),
        key,
    )?);
    // Each appearance is described before the first stream that names it: turfs before `0x0061`, areas before `0x0020`.
    let by_id = world_layout
        .appearances
        .iter()
        .map(|a| (a.id, a))
        .collect::<BTreeMap<_, _>>();
    let mut describe = |output: &mut Vec<u8>,
                        outbound: &mut OutboundServerBuilder,
                        ids: &mut dyn Iterator<Item = u32>|
     -> Result<()> {
        for id in ids {
            if map_state.describe_once(id) {
                let record = by_id
                    .get(&id)
                    .with_context(|| format!("layout names undescribed appearance {id}"))?;
                appearance(output, outbound, record, None)?;
            }
        }
        Ok(())
    };
    describe(&mut output, outbound, &mut world_layout.turf_appearances.iter().copied())?;
    let tiles = encode_tile_appearances(&world_layout.turf_appearances)?;
    output.extend_from_slice(&encode_typed_server_frame(
        outbound,
        &ServerPacket::decode(0x0061, &tiles)?,
        key,
    )?);
    describe(&mut output, outbound, &mut world_layout.area_appearances.values().copied())?;
    let areas = encode_area_instances(&world_layout.area_instances, &world_layout.area_appearances)?;
    output.extend_from_slice(&encode_typed_server_frame(
        outbound,
        &ServerPacket::AreaComposition(areas),
        key,
    )?);
    // The map as the client first sees it: `0x0008`, `0x0007` and the mob's cell in `0x006a` (DreamDaemon's order). Dream
    // Seeker sends its initialization acknowledgements only after a `0x006a` (see `send_world_bootstrap`): without a map,
    // a typed initial index stands in.
    match &login.map {
        Some(frame) => {
            map_state.set_turfs(frame.snapshot.turfs.clone());
            let update = map_state.update(frame, true);
            let had_cell = update.mob_cell.is_some();
            encode_map_output(&mut output, outbound, update, runtime_resources, built_in_resources.len(), key)?;
            if !had_cell {
                output.extend_from_slice(&encode_typed_server_frame(
                    outbound,
                    &ServerPacket::ViewportUpdate(ViewportUpdate::InitialIndex(0)),
                    key,
                )?);
            }
        }
        None => {
            output.extend_from_slice(&encode_typed_server_frame(
                outbound,
                &ServerPacket::ViewportUpdate(ViewportUpdate::InitialIndex(0)),
                key,
            )?);
        }
    }
    write_all_bounded(stream, &output).await?;
    Ok(())
}

/// Frame one map update (`mapfeed.rs`) in sending order: descriptions, turf changes, `0x0008` and `0x0007` (in the order
/// the update says), `0x006a`.
fn encode_map_output(
    output: &mut Vec<u8>,
    outbound: &mut OutboundServerBuilder,
    update: mapfeed::MapOutput,
    runtime_resources: &RuntimeResourceCatalog,
    resource_base: usize,
    key: u32,
) -> Result<()> {
    for appearance in &update.describe {
        let (core, icon_resource_index) =
            encode_runtime_appearance_with_base(appearance, runtime_resources, resource_base)?;
        output.extend_from_slice(&encode_typed_server_frame(
            outbound,
            &ServerPacket::Appearance(AppearanceDescription {
                appearance_id: appearance.id,
                name: &appearance.name,
                description: &appearance.description,
                icon_resource_index,
                icon_state: &appearance.icon_state,
                core_data: &core,
            }),
            key,
        )?);
    }
    for payload in &update.turf_changes {
        output.extend_from_slice(&encode_outbound_frame(0x00f1, payload, key)?);
    }
    for payload in &update.screen {
        output.extend_from_slice(&encode_outbound_frame(0x0076, payload, key)?);
    }
    let objs = update.objs.as_ref().map(|p| (0x0008, p));
    let mobs = update.mobs.as_ref().map(|p| (0x0007, p));
    let order = if update.mobs_first { [mobs, objs] } else { [objs, mobs] };
    for (kind, payload) in order.into_iter().flatten() {
        output.extend_from_slice(&encode_outbound_frame(kind, payload, key)?);
    }
    if let Some((cell, initial)) = update.mob_cell {
        let packet = if initial { ViewportUpdate::InitialIndex(cell) } else { ViewportUpdate::DeltaCode(cell) };
        output.extend_from_slice(&encode_typed_server_frame(outbound, &ServerPacket::ViewportUpdate(packet), key)?);
    }
    Ok(())
}

fn parse_dm_color(color: Option<&str>) -> Result<[u8; 4]> {
    let Some(color) = color else {
        return Ok([255; 4]);
    };
    let hex = color.strip_prefix('#').unwrap_or(color);
    let pair = |offset: usize| u8::from_str_radix(&hex[offset..offset + 2], 16);
    Ok(match hex.len() {
        6 => [pair(0)?, pair(2)?, pair(4)?, 255],
        8 => [pair(0)?, pair(2)?, pair(4)?, pair(6)?],
        _ => anyhow::bail!("unsupported DM appearance color {color:?}"),
    })
}

#[cfg(test)]
fn encode_uniform_tile_appearances(cells: usize, appearance_id: u32) -> Vec<u8> {
    debug_assert!(cells != 0);
    encode_tile_appearances(&vec![appearance_id; cells]).expect("non-empty uniform tile stream")
}

fn encode_tile_appearances(appearances: &[u32]) -> Result<Vec<u8>> {
    let (&first_appearance, tail) = appearances
        .split_first()
        .context("world must contain at least one turf")?;
    let mut operations = Vec::new();
    let mut previous = first_appearance;
    let mut repeated = 0usize;
    for &appearance in tail {
        if appearance == previous {
            repeated += 1;
            continue;
        }
        operations.extend(repeat_previous_operations(repeated));
        repeated = 0;
        operations.push(TileAppearanceOperation::Appearance(appearance));
        previous = appearance;
    }
    operations.extend(repeat_previous_operations(repeated));
    Ok(
        rustydream_protocol::world::encode_tile_appearance_operations(
            &DecodedTileAppearanceOperations {
                first_appearance,
                header_tail: [0; 6],
                operations,
            },
        ),
    )
}

#[cfg(test)]
fn encode_uniform_area_composition(
    cells: usize,
    instance_id: u32,
    appearance_id: u32,
) -> AreaComposition {
    debug_assert!(cells != 0);
    encode_area_instances(
        &vec![instance_id; cells],
        &BTreeMap::from([(instance_id, appearance_id)]),
    )
    .expect("non-empty uniform area stream")
}

fn encode_area_instances(
    instances: &[u32],
    appearances: &BTreeMap<u32, u32>,
) -> Result<AreaComposition> {
    let (&first, tail) = instances
        .split_first()
        .context("world must contain at least one area cell")?;
    let mut instance_operations = vec![TileAppearanceOperation::Appearance(first)];
    let mut previous = first;
    let mut repeated = 0usize;
    for &instance in tail {
        if instance == previous {
            repeated += 1;
            continue;
        }
        instance_operations.extend(repeat_previous_operations(repeated));
        repeated = 0;
        instance_operations.push(TileAppearanceOperation::Appearance(instance));
        previous = instance;
    }
    instance_operations.extend(repeat_previous_operations(repeated));
    Ok(AreaComposition {
        instance_operations,
        mappings: appearances
            .iter()
            .map(|(&instance_id, &appearance_id)| AreaInstanceAppearance {
                instance_id,
                appearance_id,
            })
            .collect(),
    })
}

fn hex_preview(bytes: &[u8]) -> String {
    const LIMIT: usize = 64;
    let mut output = String::with_capacity(bytes.len().min(LIMIT) * 2 + 3);
    for byte in bytes.iter().take(LIMIT) {
        use std::fmt::Write;
        let _ = write!(output, "{byte:02x}");
    }
    if bytes.len() > LIMIT {
        output.push_str("...");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustydream_protocol::{
        initialization::{IconDimensionControl, IconDimensions, TickInterval},
        packet::{ConnectionProtocolError, IncomingText, ServerDecodeContext, ViewOverscan, kind},
        resources::{
            decode_client_resource_registration, decode_large_server_frame,
            decode_resource_content_payload, encode_client_resource_registration_payload,
            encode_resource_name_payload,
        },
        transport::{
            RunsubState, decode_encrypted_server_frame,
            decode_interactive_server_handshake_plaintext,
        },
        ui::{
            BrowserContent, PROMPT_REPLY_TEXT_TAG, PromptInputFlags, PromptReply, PromptRequest,
            SoundCommand, StatPanelUpdate, TargetedOutput, UiCorrelationError, WinsetCommand,
            encode_prompt_reply_payload,
        },
        world::{ViewLayout, ViewportUpdate, WorldStreamState},
    };
    use rustydream_resources::{RscRecord, decode_rsc};

    #[test]
    fn preview_is_bounded() {
        assert_eq!(hex_preview(&[0, 1, 254, 255]), "0001feff");
        assert!(hex_preview(&[0; 65]).ends_with("..."));
    }

    #[test]
    fn production_handshakes_use_fresh_valid_key_material() {
        let client_key = 0x1020_3040;
        let (first, first_session_key) =
            encode_fresh_516_1687_server_handshake(client_key, 100).unwrap();
        let (second, second_session_key) =
            encode_fresh_516_1687_server_handshake(client_key, 101).unwrap();
        assert_ne!(first, second);
        assert_ne!(first_session_key, second_session_key);

        for (frame, session_key) in [(first, first_session_key), (second, second_session_key)] {
            assert_eq!(&frame[..2], &[0, 1]);
            let mut runsub = RunsubState::new(client_key, 0);
            let plaintext = runsub.decrypt_message(&frame[4..]).unwrap();
            let decoded = decode_interactive_server_handshake_plaintext(&plaintext).unwrap();
            decoded.validate_516_1687().unwrap();
            assert_eq!(
                add_server_key_contribution(client_key, decoded.key_contribution),
                session_key
            );
        }
    }

    #[test]
    fn custom_interface_phase_three_references_the_advertised_dmf() {
        let catalog = RuntimeResourceCatalog {
            root: PathBuf::from("project"),
            entries: vec![
                RuntimeResourceEntry {
                    id: 0x1122_3344,
                    resource_type: 3,
                    logical_path: "icons/test.dmi".into(),
                    path: PathBuf::from("icons/test.dmi"),
                    archive_range: None,
                },
                RuntimeResourceEntry {
                    id: 0xaabb_ccdd,
                    resource_type: 0,
                    logical_path: "interface/skin.dmf".into(),
                    path: PathBuf::from("interface/skin.dmf"),
                    archive_range: None,
                },
            ],
            by_path: BTreeMap::new(),
            late_archive_by_path: BTreeMap::new(),
            phase_resource_count: 2,
        };
        let id = catalog.interface_resource_id().unwrap();
        let encoded =
            encode_server_phase_three_516_1687(ServerPhaseThree5161687::custom_interface(id, ""))
                .unwrap();
        let decoded =
            rustydream_protocol::initialization::decode_server_phase_three_516_1687(&encoded)
                .unwrap();
        assert_eq!(decoded.interface_resource_id, 0xaabb_ccdd);
        assert!(catalog.contains_id(decoded.interface_resource_id));
    }

    #[test]
    fn typed_bootstrap_framing_is_byte_identical_to_validated_fixture_framing() {
        let key = 0x5488_e1c8;
        let cases: &[(u16, &[u8])] = &[
            (
                kind::server::TICK_INTERVAL,
                &hex_literal::hex!("6400000064000000"),
            ),
            (
                kind::server::ICON_DIMENSIONS,
                &hex_literal::hex!("200020000000"),
            ),
            (
                kind::server::VIEW_BOUNDS,
                &hex_literal::hex!("010001000100010003000300010001000100010001000100"),
            ),
            (kind::server::INITIALIZATION_CONTROL_A, &[]),
            (kind::server::INTERFACE, &hex_literal::hex!("00000000")),
            (kind::server::SERVER_CONTROL, &hex_literal::hex!("00000000")),
        ];

        for &(packet_kind, payload) in cases {
            let packet = ServerPacket::decode(packet_kind, payload).unwrap();
            let typed =
                encode_typed_server_frame(&mut OutboundServerBuilder::new(), &packet, key).unwrap();
            let fixture = encode_validated_server_frame(
                &mut OutboundServerBuilder::new(),
                packet_kind,
                payload,
                key,
            )
            .unwrap();
            assert_eq!(typed, fixture, "packet {packet_kind:#06x}");
        }

        let resource = ServerPacket::ResourceName(ResourceName {
            registration_index: 0,
            filename: LIVE_RESOURCES[0].name,
        });
        let typed =
            encode_typed_server_frame(&mut OutboundServerBuilder::new(), &resource, key).unwrap();
        let payload =
            rustydream_protocol::resources::encode_resource_name_payload(0, LIVE_RESOURCES[0].name)
                .unwrap();
        let fixture = encode_validated_server_frame(
            &mut OutboundServerBuilder::new(),
            kind::server::RESOURCE_NAME,
            &payload,
            key,
        )
        .unwrap();
        assert_eq!(typed, fixture);
    }

    #[test]
    fn registration_index_selects_second_resource_and_large_parts_round_trip() {
        let gzip = vec![0x5a; RESOURCE_COMPRESSED_CHUNK_MAX + 7];
        let resources = [
            RegisteredResource {
                id: 10,
                resource_type: 0,
                name: "first.txt",
                body: ResourceBody::Plain(b"first"),
            },
            RegisteredResource {
                id: 20,
                resource_type: 3,
                name: "second.dmi",
                body: ResourceBody::Compressed {
                    gzip: &gzip,
                    uncompressed_len: 900_000,
                    transfer_id: 30,
                },
            },
        ];
        let selected =
            decode_client_resource_registration(&encode_client_resource_registration_payload(1))
                .unwrap() as usize;
        assert_eq!(resources[selected].id, 20);

        let metadata = encode_resource_replies(
            resources[selected],
            ResourceRequest {
                resource_id: 20,
                sentinel: u32::MAX,
                reserved_prefix: 0,
                part_index: 1,
                reserved_suffix: [0; 2],
            },
            0x5488_e1c8,
        )
        .unwrap();
        assert_eq!(
            u16::from_be_bytes(metadata[..2].try_into().unwrap()),
            0x009f
        );

        let first_part = encode_resource_replies(
            resources[selected],
            ResourceRequest {
                resource_id: 30,
                sentinel: u32::MAX,
                reserved_prefix: 0,
                part_index: 1,
                reserved_suffix: [0; 2],
            },
            0x5488_e1c8,
        )
        .unwrap();
        let (kind, plaintext, tail) =
            decode_large_server_frame(&first_part, 0x5488_e1c8, 1_000_000).unwrap();
        assert_eq!(kind, RESOURCE_EXCHANGE_TYPE);
        assert!(tail.is_empty());
        let content = decode_resource_content_payload(&plaintext).unwrap();
        assert_eq!(content.resource_id, 30);
        assert_eq!(content.part_index, 1);
        assert_eq!(content.part_count, 3);
        assert_eq!(content.content.len(), RESOURCE_COMPRESSED_CHUNK_MAX);
    }

    #[test]
    fn resource_serve_state_binds_selection_orders_parts_and_restarts_metadata() {
        let gzip = vec![0x5a; RESOURCE_COMPRESSED_CHUNK_MAX + 7];
        let first = RegisteredResource {
            id: 20,
            resource_type: 3,
            name: "first.dmi",
            body: ResourceBody::Compressed {
                gzip: &gzip,
                uncompressed_len: 900_000,
                transfer_id: 30,
            },
        };
        let second = RegisteredResource::plain(40, 0, "second.txt", b"second").unwrap();
        let key = 0x5488_e1c8;
        let mut state = ResourceServeState::new(0);

        assert!(
            state
                .encode_request(1, second, ResourceRequest::for_part(40, 1), key)
                .is_err()
        );
        assert!(
            state
                .encode_request(0, first, ResourceRequest::for_part(30, 1), key)
                .is_err()
        );

        state.encode_selection(0, first, key).unwrap();
        assert!(
            state
                .encode_request(0, first, ResourceRequest::for_part(30, 2), key)
                .is_err()
        );
        state
            .encode_request(0, first, ResourceRequest::for_part(30, 1), key)
            .unwrap();
        assert!(
            state
                .encode_request(0, first, ResourceRequest::for_part(30, 1), key)
                .is_err()
        );

        // Re-requesting the advertised id is the observed full restart and
        // makes part one valid again.
        state
            .encode_request(0, first, ResourceRequest::for_part(20, 0), key)
            .unwrap();
        state
            .encode_request(0, first, ResourceRequest::for_part(30, 1), key)
            .unwrap();

        state.encode_selection(1, second, key).unwrap();
        assert!(
            state
                .encode_request(1, first, ResourceRequest::for_part(30, 2), key)
                .is_err()
        );
        state
            .encode_request(1, second, ResourceRequest::for_part(40, 1), key)
            .unwrap();
    }

    #[test]
    fn compiler_binary_is_transformed_inside_served_bundle() {
        let compiler_archive =
            include_bytes!("../../../fixtures/byond-516/appearance_effects_probe.rsc");
        let records = decode_rsc(compiler_archive).unwrap();
        let compiler = records
            .iter()
            .find_map(|record| match record {
                RscRecord::Resource(resource) => Some(*resource),
                RscRecord::Invalid(_) => None,
            })
            .unwrap();
        let transfer_id = 0x1122_3344;
        let resource = RegisteredResource::compiler_binary(compiler, transfer_id).unwrap();
        let key = 0x5488_e1c8;

        let metadata_frame = encode_resource_replies(
            resource,
            ResourceRequest::for_part(compiler.unique_id, 1),
            key,
        )
        .unwrap();
        let (kind, metadata, tail) =
            decode_encrypted_server_frame(&metadata_frame, key, 64 * 1024).unwrap();
        assert_eq!(kind, RESOURCE_EXCHANGE_TYPE);
        assert!(tail.is_empty());
        let metadata =
            rustydream_protocol::resources::decode_compressed_resource_metadata_payload(&metadata)
                .unwrap();
        assert_eq!(metadata.header.transfer_id, transfer_id);
        assert_eq!(metadata.header.part_count, 2);

        let content_frame =
            encode_resource_replies(resource, ResourceRequest::for_part(transfer_id, 1), key)
                .unwrap();
        let (_, content, tail) =
            decode_encrypted_server_frame(&content_frame, key, 64 * 1024).unwrap();
        assert!(tail.is_empty());
        let content = decode_resource_content_payload(&content).unwrap();
        let mut bundle = Vec::new();
        GzDecoder::new(content.content)
            .read_to_end(&mut bundle)
            .unwrap();
        assert_eq!(bundle.len(), metadata.uncompressed_len as usize);

        let served_records = decode_rsc(&bundle).unwrap();
        let [RscRecord::Resource(served)] = served_records.as_slice() else {
            panic!("expected exactly one served resource")
        };
        assert_eq!(served.resource_type, compiler.resource_type | 0x80);
        assert_eq!(
            served.unique_id,
            byond_516_transformed_resource_id(compiler.unique_id)
        );
        assert_eq!(
            served.data,
            byond_516_transform_resource(compiler.unique_id, compiler.data)
        );
        assert_ne!(served.data, compiler.data);
    }

    #[test]
    fn public_registration_api_rejects_ambiguous_or_inconsistent_transfers() {
        assert!(RegisteredResource::plain(1, 0, "bad\0name", b"x").is_err());
        assert!(RegisteredResource::plain(1, 0x80, "already.dat", b"x").is_err());

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"bundle").unwrap();
        let gzip = encoder.finish().unwrap();
        assert!(RegisteredResource::compressed(1, 3, "icon.dmi", &gzip, 6, 1).is_err());
        assert!(RegisteredResource::compressed(1, 3, "icon.dmi", b"not gzip", 8, 2).is_err());
        assert!(RegisteredResource::compressed(1, 3, "icon.dmi", &gzip, 5, 2).is_err());

        let valid = RegisteredResource::compressed(1, 3, "icon.dmi", &gzip, 6, 2).unwrap();
        assert_eq!(valid.id(), 1);
        assert_eq!(valid.resource_type(), 3);
        assert_eq!(valid.name(), "icon.dmi");
        assert_eq!(
            valid.advertisement(),
            ResourceCacheAdvertisement {
                resource_id: 1,
                resource_type: 3,
            }
        );
    }

    #[test]
    fn production_outbound_path_enforces_registration_before_framing_appearance() {
        let key = 0x5488_e1c8;
        let mut appearance = 7_u32.to_le_bytes().to_vec();
        appearance.extend_from_slice(b"fixture\0examined\0");
        appearance.extend_from_slice(&3_u32.to_le_bytes());
        appearance.extend_from_slice(b"red\0");
        appearance.extend_from_slice(&[0; 36]);

        let mut outbound = OutboundServerBuilder::new();
        assert!(
            encode_validated_server_frame(
                &mut outbound,
                kind::server::APPEARANCE,
                &appearance,
                key,
            )
            .is_err()
        );
        assert!(!outbound.is_resource_registered(3));

        let resource = encode_resource_name_payload(3, "icon.dmi").unwrap();
        let resource_frame = encode_validated_server_frame(
            &mut outbound,
            kind::server::RESOURCE_NAME,
            &resource,
            key,
        )
        .unwrap();
        assert!(outbound.is_resource_registered(3));
        let (resource_kind, resource_payload, tail) =
            decode_encrypted_server_frame(&resource_frame, key, 1024).unwrap();
        assert_eq!(resource_kind, kind::server::RESOURCE_NAME);
        assert_eq!(resource_payload, resource);
        assert!(tail.is_empty());

        let appearance_frame = encode_validated_server_frame(
            &mut outbound,
            kind::server::APPEARANCE,
            &appearance,
            key,
        )
        .unwrap();
        let (appearance_kind, appearance_payload, tail) =
            decode_encrypted_server_frame(&appearance_frame, key, 1024).unwrap();
        assert_eq!(appearance_kind, kind::server::APPEARANCE);
        assert_eq!(appearance_payload, appearance);
        assert!(tail.is_empty());
    }

    #[test]
    fn distinct_dmi_table_serves_transformed_resources_and_enforces_appearance_order() {
        fn run(archive: &[u8], expected_names: [&str; 2], appearance_hex: [&str; 2]) {
            let decode_hex = |value: &str| {
                (0..value.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&value[at..at + 2], 16).unwrap())
                    .collect::<Vec<_>>()
            };
            let records = decode_rsc(archive).unwrap();
            let compiler: Vec<_> = records
                .iter()
                .filter_map(|record| match record {
                    RscRecord::Resource(resource) => Some(*resource),
                    RscRecord::Invalid(_) => None,
                })
                .collect();
            assert_eq!(compiler.len(), 2);

            let mut table = ResourceRegistrationTable::new();
            for (index, resource) in compiler.iter().copied().enumerate() {
                assert_eq!(resource.name, expected_names[index]);
                let registered = RegisteredResource::compiler_binary(
                    resource,
                    0xaabb_0000 + u32::try_from(index).unwrap(),
                )
                .unwrap();
                assert_eq!(table.register(registered).unwrap(), index as u32);
            }
            let duplicate = RegisteredResource::compiler_binary(compiler[0], 0xccdd_0000).unwrap();
            assert!(table.register(duplicate).is_err());
            assert!(table.get(2).is_none());

            let key = 0x5488_e1c8;
            let mut outbound = OutboundServerBuilder::new();
            let first_appearance_bytes = decode_hex(appearance_hex[0]);
            let first_appearance =
                ServerPacket::decode(kind::server::APPEARANCE, &first_appearance_bytes).unwrap();
            assert!(outbound.encode(&first_appearance).is_err());

            for (index, resource) in table.iter() {
                let registration_payload =
                    encode_resource_name_payload(index, resource.name()).unwrap();
                let registration =
                    ServerPacket::decode(kind::server::RESOURCE_NAME, &registration_payload)
                        .unwrap();
                outbound.encode(&registration).unwrap();

                let metadata = encode_resource_replies(
                    resource,
                    ResourceRequest::for_part(resource.id(), 1),
                    key,
                )
                .unwrap();
                let (_, metadata, _) =
                    decode_encrypted_server_frame(&metadata, key, 64 * 1024).unwrap();
                let metadata =
                    rustydream_protocol::resources::decode_compressed_resource_metadata_payload(
                        &metadata,
                    )
                    .unwrap();
                let content = encode_resource_replies(
                    resource,
                    ResourceRequest::for_part(metadata.header.transfer_id, 1),
                    key,
                )
                .unwrap();
                let (_, content, _) =
                    decode_encrypted_server_frame(&content, key, 64 * 1024).unwrap();
                let content = decode_resource_content_payload(&content).unwrap();
                let mut bundle = Vec::new();
                GzDecoder::new(content.content)
                    .read_to_end(&mut bundle)
                    .unwrap();
                let served_records = decode_rsc(&bundle).unwrap();
                let [RscRecord::Resource(served)] = served_records.as_slice() else {
                    panic!("expected one transformed served resource")
                };
                assert_eq!(served.resource_type, resource.resource_type() | 0x80);
                assert_eq!(
                    served.unique_id,
                    byond_516_transformed_resource_id(resource.id())
                );
                assert_ne!(served.data, compiler[usize::try_from(index).unwrap()].data);

                let appearance_bytes = decode_hex(appearance_hex[usize::try_from(index).unwrap()]);
                let appearance =
                    ServerPacket::decode(kind::server::APPEARANCE, &appearance_bytes).unwrap();
                outbound.encode(&appearance).unwrap();
            }
        }

        run(
            include_bytes!("../../../fixtures/byond-516/distinct_dmi_order_ab.rsc"),
            ["distinct-a.dmi", "distinct-b.dmi"],
            [
                "00000000610000000000000061000020002000000000000204000000000001ffff0000000000000000000000400000",
                "04000000620000010000000062000020002000000000000204000000000001ffff0000000000000000000040400000",
            ],
        );
        run(
            include_bytes!("../../../fixtures/byond-516/distinct_dmi_order_ba.rsc"),
            ["distinct-b.dmi", "distinct-a.dmi"],
            [
                "00000000620000000000000062000020002000000000000204000000000001ffff0000000000000000000000400000",
                "04000000610000010000000061000020002000000000000204000000000001ffff0000000000000000000040400000",
            ],
        );
    }

    #[test]
    fn concurrent_client_registry_isolates_resource_ui_and_world_state() {
        let registry = Arc::new(ClientProtocolRegistry::<u64>::new());
        let make_state = || {
            ConnectionProtocolState::new(
                WorldStreamState::new([1, 1, 1], 1).unwrap(),
                ServerDecodeContext::default(),
            )
        };
        let client_a = registry.insert(10, make_state()).unwrap();
        let client_b = registry.insert(20, make_state()).unwrap();
        assert!(registry.insert(10, make_state()).is_err());

        let resource_payload = encode_resource_name_payload(0, "distinct-a.dmi").unwrap();
        let resource =
            ServerPacket::decode(kind::server::RESOURCE_NAME, &resource_payload).unwrap();
        let appearance_bytes = {
            let value = "00000000610000000000000061000020002000000000000204000000000001ffff0000000000000000000000400000";
            (0..value.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&value[at..at + 2], 16).unwrap())
                .collect::<Vec<_>>()
        };
        let appearance = ServerPacket::decode(kind::server::APPEARANCE, &appearance_bytes).unwrap();
        let browser = BrowserContent {
            html: b"A",
            options: b"window=isolated",
            operation: 0,
        };
        let winset = WinsetCommand {
            control: b"main",
            parameters: b"title=A",
        };
        let output = TargetedOutput {
            text: b"only-a",
            control: b"chat",
        };
        let stat_rows = b"Label\0\x06A\0\0\0\0\0";
        let stat = StatPanelUpdate {
            fixed_prefix: [0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            panels: vec![b"Status"],
            control: [0; 11],
            row_count: 1,
            rows: stat_rows,
        };
        let layout = ViewLayout {
            world_width: 1,
            world_height: 1,
            outer_span: [9, 9],
            padded_span: [1, 1],
            view_size: [1, 1],
            overscan: ViewOverscan {
                leading: [0, 0],
                trailing: [0, 0],
            },
        };
        let animation_hex = "020000000002000000a0c0010200040000000900000000004041010000008000010000000000090000000a0000000000004101000000000400000000020000000000";
        let animation_bytes = (0..animation_hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&animation_hex[at..at + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let image_bytes = [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        let image = ServerPacket::decode(kind::server::IMAGE_ADD, &image_bytes).unwrap();
        let prompt = PromptRequest {
            title: b"answer",
            default_value: b"",
            help: b"",
            input_flags: PromptInputFlags::TEXT,
            descriptor_flags: 0,
            prompt_id: 77,
        };

        {
            let mut a = client_a.lock().unwrap();
            a.encode_and_apply_server(&resource).unwrap();
            a.encode_and_apply_server(&appearance).unwrap();
            a.encode_and_apply_server(&image).unwrap();
            a.encode_and_apply_server(&ServerPacket::Prompt(prompt))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::BrowserContent(browser))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::Winset(winset))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::ViewportUpdate(ViewportUpdate::StatPanel(
                stat.clone(),
            )))
            .unwrap();
            a.encode_and_apply_server(&ServerPacket::TargetedOutput(output))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::Text(IncomingText { bytes: b"only-a" }))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::Sound(SoundCommand {
                resource_index: 9,
                flags: 0,
                channel: 7,
                volume_wire: 255,
                trailing: 0,
                extension: None,
                spatial_extension: None,
            }))
            .unwrap();
            a.encode_and_apply_server(&ServerPacket::TickInterval(TickInterval::duplicated(100)))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::IconDimensions(IconDimensions {
                width: 32,
                height: 48,
                control: IconDimensionControl(0),
            }))
            .unwrap();
            a.encode_and_apply_server(&ServerPacket::ViewBounds(layout))
                .unwrap();
            a.encode_and_apply_server(&ServerPacket::ViewportUpdate(ViewportUpdate::InitialIndex(
                0,
            )))
            .unwrap();
            let animation =
                ServerPacket::decode(kind::server::ANIMATION, &animation_bytes).unwrap();
            a.encode_and_apply_server(&animation).unwrap();
        }
        {
            let mut b = client_b.lock().unwrap();
            assert!(b.outbound().encode(&appearance).is_err());
            b.encode_and_apply_server(&ServerPacket::Prompt(prompt))
                .unwrap();
            assert!(!b.world_decoder().world().has_appearance(0));
            assert!(b.visuals().image(0).is_none());
            assert!(b.browser().is_empty());
            assert!(b.winset().get(b"main", b"title").is_none());
            assert!(b.stat().rows().is_empty());
            assert!(b.targeted_output().is_empty());
            assert_eq!(b.incoming_text().message_count(), 0);
            assert_eq!(b.sound().resource_on_channel(7), None);
            assert_eq!(b.timing().effective_milliseconds(), None);
            assert_eq!(b.icon_dimensions(), None);
            assert_eq!(b.visibility().coordinates(), None);
            assert!(b.animations().active(2).is_none());
        }

        {
            let mut a = client_a.lock().unwrap();
            assert!(a.browser().window(b"isolated").is_some());
            assert!(a.visuals().image(0).is_some());
            assert_eq!(a.winset().get(b"main", b"title"), Some(b"A".as_slice()));
            assert_eq!(a.stat().rows().len(), 1);
            assert!(a.targeted_output().get(b"chat", None).is_some());
            assert_eq!(a.incoming_text().message_count(), 1);
            assert_eq!(a.sound().resource_on_channel(7), Some(9));
            assert_eq!(a.timing().effective_milliseconds(), Some(100));
            assert_eq!(a.icon_dimensions().unwrap().effective_height, 48);
            assert_eq!(a.visibility().coordinates(), Some([1, 1, 1]));
            assert!(a.animations().active(2).is_some());
        }

        let reply = PromptReply {
            value_tag: PROMPT_REPLY_TEXT_TAG,
            value: b"answer",
            prompt_id: 77,
        };
        let reply_payload = encode_prompt_reply_payload(77, reply.typed_value().unwrap()).unwrap();
        client_a
            .lock()
            .unwrap()
            .decode_and_apply_client(kind::client::PROMPT_REPLY, &reply_payload)
            .unwrap();
        assert_eq!(
            client_a
                .lock()
                .unwrap()
                .decode_and_apply_client(kind::client::PROMPT_REPLY, &reply_payload),
            Err(ConnectionProtocolError::Ui(
                UiCorrelationError::UnknownPromptId(77)
            ))
        );
        client_b
            .lock()
            .unwrap()
            .decode_and_apply_client(kind::client::PROMPT_REPLY, &reply_payload)
            .unwrap();

        let registry_for_thread = Arc::clone(&registry);
        std::thread::spawn(move || {
            let client = registry_for_thread.get(&20).unwrap().unwrap();
            assert!(!client.lock().unwrap().outbound().is_resource_registered(0));
        })
        .join()
        .unwrap();
        assert!(registry.remove(&10).unwrap());
        assert!(registry.get(&10).unwrap().is_none());
        assert!(registry.get(&20).unwrap().is_some());
    }

    #[test]
    fn registry_termination_drops_state_and_reconnect_is_fresh() {
        let registry = ClientProtocolRegistry::<u64>::new();
        let make_state = || {
            ConnectionProtocolState::new(
                WorldStreamState::new([1, 1, 1], 1).unwrap(),
                ServerDecodeContext::default(),
            )
        };

        let terminated = registry.insert(7, make_state()).unwrap();
        let weak = Arc::downgrade(&terminated);
        terminated
            .lock()
            .unwrap()
            .encode_and_apply_server(&ServerPacket::Text(IncomingText {
                bytes: b"old connection",
            }))
            .unwrap();
        assert_eq!(
            terminated.lock().unwrap().incoming_text().message_count(),
            1
        );

        assert!(registry.remove(&7).unwrap());
        assert!(!registry.remove(&7).unwrap());
        assert!(registry.get(&7).unwrap().is_none());
        drop(terminated);
        assert!(weak.upgrade().is_none(), "terminated state remained owned");

        let reconnected = registry.insert(7, make_state()).unwrap();
        let mut state = reconnected.lock().unwrap();
        assert_eq!(state.incoming_text().message_count(), 0);
        assert!(state.browser().is_empty());
        assert!(state.stat().rows().is_empty());
        assert_eq!(state.visibility().coordinates(), None);
        assert_eq!(state.world_decoder().world().dimensions(), [1, 1, 1]);
    }

    #[test]
    fn clean_quit_response_matches_official_disconnect() {
        let key = 0x5488_e1c8;
        for (code, expected) in [
            (ServerDisconnectCode::Clean, [0, 0]),
            (ServerDisconnectCode::RejectedPacket, [2, 0]),
            (ServerDisconnectCode::InvalidInitialization, [6, 0]),
            (ServerDisconnectCode::InvalidChecksum, [11, 0]),
        ] {
            let frame = encode_disconnect_frame(key, code).unwrap();
            let (kind, payload, tail) = decode_encrypted_server_frame(&frame, key, 64).unwrap();
            assert_eq!(kind, kind::server::DISCONNECT);
            assert_eq!(payload, expected);
            assert!(tail.is_empty());
        }
    }

    #[test]
    fn phase_one_failures_use_target_516_1687_dispositions() {
        assert_eq!(
            phase_one_failure_disposition(&SessionError::WrongSequence {
                expected: 4,
                received: 5,
            }),
            FailureDisposition::SilentReset
        );
        assert_eq!(
            phase_one_failure_disposition(&SessionError::UnexpectedPacket {
                phase: SessionPhase::AwaitPhaseOne,
                kind: 0xbeef,
            }),
            FailureDisposition::SilentReset
        );
        assert_eq!(
            phase_one_failure_disposition(&SessionError::Decode(
                DecodeError::InvalidInitializationPacket,
            )),
            FailureDisposition::Disconnect(ServerDisconnectCode::InvalidInitialization)
        );
    }

    #[test]
    fn phase_two_and_active_failures_use_target_516_1687_dispositions() {
        assert_eq!(
            phase_two_failure_disposition(&SessionError::WrongSequence {
                expected: 4,
                received: 5,
            }),
            FailureDisposition::SilentReset
        );
        assert_eq!(
            phase_two_failure_disposition(&SessionError::UnexpectedPacket {
                phase: SessionPhase::AwaitPhaseTwoAck,
                kind: 0xbeef,
            }),
            FailureDisposition::Disconnect(ServerDisconnectCode::RejectedPacket)
        );
        assert_eq!(
            active_session_failure_disposition(&SessionError::UnexpectedPacket {
                phase: SessionPhase::Active,
                kind: 0xbeef,
            }),
            FailureDisposition::SilentReset
        );
        assert_eq!(
            active_session_failure_disposition(&SessionError::ResourceRegistrationOutOfRange {
                registration: 2,
                count: 1,
            }),
            FailureDisposition::Disconnect(ServerDisconnectCode::RejectedPacket)
        );
    }

    #[test]
    fn uniform_world_streams_cover_full_chomp_sized_grid_compactly() {
        let cells = 256 * 256 * 6;
        let turf_payload = encode_uniform_tile_appearances(cells, 7);
        assert!(turf_payload.len() < 8_000);
        let turf =
            rustydream_protocol::world::decode_tile_appearance_operations(&turf_payload).unwrap();
        let expanded =
            rustydream_protocol::world::expand_tile_appearance_operations(&turf, cells).unwrap();
        assert_eq!(expanded.len(), cells);
        assert!(expanded.into_iter().all(|appearance| appearance == 7));

        let area = encode_uniform_area_composition(cells, 11, 13);
        rustydream_protocol::world::validate_area_composition_tiles(&area, cells).unwrap();
        let expanded =
            rustydream_protocol::world::expand_area_composition_instances(&area, cells).unwrap();
        assert_eq!(expanded.len(), cells);
        assert!(expanded.into_iter().all(|instance| instance == 11));
        assert_eq!(
            area.mappings,
            vec![AreaInstanceAppearance {
                instance_id: 11,
                appearance_id: 13,
            }]
        );
    }

    #[test]
    fn chomp_resource_cache_table_uses_one_official_shape_frame() {
        let advertisements = (0..3_937)
            .map(|resource_id| ResourceCacheAdvertisement {
                resource_id,
                resource_type: (resource_id % 4) as u8,
            })
            .collect::<Vec<_>>();
        let chunks = cache_advertisement_chunks(&advertisements).collect::<Vec<_>>();
        assert_eq!(
            chunks.iter().map(|chunk| chunk.len()).collect::<Vec<_>>(),
            [3_937]
        );
        assert!(
            chunks
                .iter()
                .all(|chunk| encode_resource_cache_advertisements(chunk).len() < u16::MAX.into())
        );
        assert_eq!(
            chunks.into_iter().flatten().copied().collect::<Vec<_>>(),
            advertisements
        );
        assert_eq!(
            cache_advertisement_chunks(&[]).collect::<Vec<_>>(),
            vec![&[][..]]
        );
    }

    #[test]
    fn phase_two_advertises_the_exact_initialization_resource_count() {
        for count in [0, 1, 3_937] {
            let payload = phase_two_payload_for_resource_count(count).unwrap();
            let decoded =
                rustydream_protocol::initialization::decode_server_phase_two_516_1687(&payload)
                    .unwrap();
            assert_eq!(decoded.initialization_resource_count, count as u32);
        }
    }

    #[test]
    fn real_area_topology_round_trips_distinct_instances_in_linear_order() {
        let layout =
            RuntimeWorldLayout::from_area_entities([4, 1, 1], &[100, 100, 200, 100]).unwrap();
        assert_eq!(layout.area_instances, vec![0, 0, 1, 0]);
        assert_eq!(layout.area_appearances, BTreeMap::from([(0, 1), (1, 1)]));
        let encoded =
            encode_area_instances(&layout.area_instances, &layout.area_appearances).unwrap();
        rustydream_protocol::world::validate_area_composition_tiles(&encoded, 4).unwrap();
        assert_eq!(
            rustydream_protocol::world::expand_area_composition_instances(&encoded, 4).unwrap(),
            layout.area_instances
        );

        let turf_ids = [0, 0, 7, 7, 0];
        let payload = encode_tile_appearances(&turf_ids).unwrap();
        let decoded =
            rustydream_protocol::world::decode_tile_appearance_operations(&payload).unwrap();
        assert_eq!(
            rustydream_protocol::world::expand_tile_appearance_operations(&decoded, 5).unwrap(),
            turf_ids
        );
    }

    #[test]
    fn runtime_area_appearance_uses_valid_typed_core() {
        let appearance = RuntimeAppearance {
            id: 6,
            kind: RuntimeAppearanceKind::Area,
            name: "test area".into(),
            description: String::new(),
            icon: None,
            icon_state: String::new(),
            direction: 2,
            opacity: false,
            density: false,
            luminosity: 1,
            layer_bits: 1.0_f64.to_bits(),
            plane: -2,
            invisibility: 3,
            pixel_x: 4,
            pixel_y: -5,
            pixel_w: 0,
            pixel_z: 0,
            alpha: 200,
            color: Some("#112233".into()),
            blend_mode: 1,
            appearance_flags: 1,
            text: None,
            client: false,
            verbs: Vec::new(),
            screen_loc: None,
        };
        let (core, resource) =
            encode_runtime_appearance(&appearance, &RuntimeResourceCatalog::default()).unwrap();
        assert_eq!(resource, 0xffff);
        let payload = rustydream_protocol::world::encode_appearance_description_payload(
            AppearanceDescription {
                appearance_id: appearance.id,
                name: &appearance.name,
                description: &appearance.description,
                icon_resource_index: resource,
                icon_state: &appearance.icon_state,
                core_data: &core,
            },
        )
        .unwrap();
        let decoded = rustydream_protocol::world::decode_appearance_description(&payload).unwrap();
        assert_eq!(decoded.appearance_id, 6);
        assert_eq!(decoded.core().unwrap().layer, 1.0, "core={core:02x?}");
    }

    #[test]
    fn booted_world_has_no_probe_prefix_or_probe_appearance_assignment() {
        assert!(built_in_resources_for_connection(true).is_empty());
        assert_eq!(built_in_resources_for_connection(false).len(), 2);
        assert_ne!(runtime_world_instance_word("Space Station 13"), 1);
        assert_eq!(
            runtime_world_instance_word("Space Station 13"),
            runtime_world_instance_word("Space Station 13")
        );
        assert!(!include_bootstrap_fixture_packet(true, 0x0026));
        assert!(!include_bootstrap_fixture_packet(true, 0x0009));
        assert!(!include_bootstrap_fixture_packet(true, 0x0007));
        assert!(!include_bootstrap_fixture_packet(true, 0x0038));
        assert!(!include_bootstrap_fixture_packet(true, 0x0008));
        assert!(!include_bootstrap_fixture_packet(true, 0x006a));
        assert!(include_bootstrap_fixture_packet(true, 0x0061));
        assert!(include_bootstrap_fixture_packet(true, 0x0020));

        let logical_path = "icons/runtime.dmi".to_owned();
        let resources = RuntimeResourceCatalog {
            root: PathBuf::new(),
            entries: vec![RuntimeResourceEntry {
                id: 0x1234_5678,
                resource_type: 3,
                logical_path: logical_path.clone(),
                path: PathBuf::from(&logical_path),
                archive_range: None,
            }],
            by_path: BTreeMap::from([(logical_path.clone(), 0)]),
            late_archive_by_path: BTreeMap::new(),
            phase_resource_count: 1,
        };
        assert_eq!(
            resources.first_dmi_registration(),
            Some((0, 0x1234_5678, logical_path.as_str()))
        );

        let appearance = RuntimeAppearance {
            id: 6,
            kind: RuntimeAppearanceKind::Turf,
            name: String::new(),
            description: String::new(),
            icon: Some(logical_path),
            icon_state: String::new(),
            direction: 2,
            opacity: false,
            density: false,
            luminosity: 0,
            layer_bits: 2.0_f64.to_bits(),
            plane: 0,
            invisibility: 0,
            pixel_x: 0,
            pixel_y: 0,
            pixel_w: 0,
            pixel_z: 0,
            alpha: 255,
            color: None,
            blend_mode: 0,
            appearance_flags: 0,
            text: None,
            client: false,
            verbs: Vec::new(),
            screen_loc: None,
        };
        let (_, registration) =
            encode_runtime_appearance_with_base(&appearance, &resources, 0).unwrap();
        assert_eq!(registration, 0);
    }

    #[test]
    fn rsc_catalog_advertises_unique_compiler_id_and_preserves_path_aliases() {
        let record = |id, resource_type, name: &str| {
            (
                id,
                resource_type,
                name.into(),
                PathBuf::from("test.rsc"),
                0,
                1,
            )
        };
        let catalog = canonicalize_rsc_catalog(vec![
            record(0x7777_8888, 3, "icons/old.dmi"),
            record(0x3333_4444, 0, "data/config.txt"),
            record(0x1111_2222, 3, "icons/main.dmi"),
            record(0x1111_2222, 3, "icons/alias.dmi"),
            record(0x5555_6666, 3, "icons/old.dmi"),
        ])
        .unwrap();

        // The old path generation is discarded. The two remaining paths for
        // 0x11112222 are aliases of one cache identity/registration.
        assert_eq!(catalog.len(), 3);
        assert_eq!(catalog[0].0, 0x3333_4444);
        assert_eq!(catalog[0].1, 0);
        assert_eq!(catalog[0].2, "data/config.txt");
        assert_eq!(catalog[1].0, 0x1111_2222);
        assert_eq!(catalog[1].2, "icons/main.dmi");
        assert_eq!(catalog[1].3, vec!["icons/alias.dmi"]);
        assert_eq!(catalog[2].0, 0x5555_6666);
    }

    #[test]
    fn rsc_catalog_rejects_conflicting_types_for_one_compiler_id() {
        let error = canonicalize_rsc_catalog(vec![
            (0x1111_2222, 0, "one.txt".into(), PathBuf::new(), 0, 1),
            (0x1111_2222, 3, "two.dmi".into(), PathBuf::new(), 1, 1),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("conflicting types"));
    }

    #[test]
    fn archive_catalog_loads_primary_records_and_initial_dynamic_batch() {
        fn record(id: u32, resource_type: u8, name: &str, body: &[u8]) -> Vec<u8> {
            let payload_len = 17 + name.len() + 1 + body.len();
            let mut bytes = Vec::new();
            bytes.extend_from_slice(&(payload_len as u32).to_le_bytes());
            bytes.push(1);
            bytes.push(resource_type);
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&[0; 12]);
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(body);
            bytes
        }

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("rustydream-rsc-load-{unique}"));
        std::fs::create_dir(&root).unwrap();
        let archive = root.join("world.rsc");
        let dynamic = root.join("world.dyn.rsc");
        let unnamed_body = b"unnamed generated bytes";
        std::fs::write(
            &archive,
            [
                record(0x1111_2222, 0, "", unnamed_body),
                record(0x3333_4444, 0, "data/generated.txt", b"old generation"),
            ]
            .concat(),
        )
        .unwrap();
        std::fs::write(
            &dynamic,
            record(
                0x5555_6666,
                0,
                "data/generated.txt",
                b"new named generation",
            ),
        )
        .unwrap();

        let catalog = RuntimeResourceCatalog::from_project_with_rsc(
            &root,
            std::iter::empty(),
            Some(&archive),
        )
        .unwrap();
        assert_eq!(catalog.len(), 3);
        assert_eq!(catalog.load(0).unwrap().3, unnamed_body);
        let named_registration = catalog.registration_for("data/generated.txt").unwrap();
        let loaded = catalog.load(named_registration).unwrap();
        assert_eq!(loaded.0, 0x5555_6666);
        assert_eq!(loaded.3, b"new named generation");

        std::fs::create_dir(root.join("data")).unwrap();
        std::fs::write(root.join("data/generated.txt"), b"live project bytes").unwrap();
        let archived = catalog.load(named_registration).unwrap();
        assert_eq!(archived.0, 0x5555_6666);
        assert_eq!(archived.3, b"new named generation");
        let (live_id, _, live_bytes) = catalog.load_path("data/generated.txt").unwrap();
        assert_eq!(live_id, 0x5555_6666);
        assert_eq!(live_bytes, b"new named generation");

        std::fs::remove_dir_all(root).unwrap();
    }
}

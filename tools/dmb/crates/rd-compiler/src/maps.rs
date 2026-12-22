//! Resolve DMM templates once. Materialize repeated cells as native grid runs.
use super::{lower::Function, schema::Schema, Result, Revision};
use dm_preprocess::regions::{relative_filesystem_path, NonTextKind, OrderedItem};
use dm_resources::{capture::*, ResourceRequest};
use dm_tree::maps::{CapturedMap, MapPlan};
use rustydream_image::*;
use std::collections::HashMap;
#[derive(Default)]
pub struct Inputs {
    pub(super) plans: Vec<MapPlan>,
    pub skins: Vec<ResourceRequest>,
    pub encoded: Vec<EncodedResourceInput>,
    pub literals: Vec<LiteralRequest>,
}
impl Inputs {
    pub fn capture(
        rev: &Revision,
        p: &impl CaptureProvider,
        policy: &CapturePolicy,
    ) -> Result<Self> {
        let mut inputs = Self::default();
        for event in &rev.plan.items {
            let OrderedItem::NonText { occurrence, kind } = *event else {
                continue;
            };
            let path = &rev.plan.occurrences[occurrence].path;
            let bytes = p
                .read_candidate(path)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("missing {}", path.display()))?;
            let source = dm_preprocess::decode_source_bytes(bytes.as_slice());
            match kind {
                NonTextKind::Map => {
                    let map = dm_tree::maps::plan(CapturedMap {
                        path: path.clone(),
                        source: source.into(),
                        include_occurrence: occurrence as u32,
                    })
                    .map_err(|e| format!("{}: {e:?}", path.display()))?;
                    for atom in map.template_origins.iter().flat_map(|t| t.atoms.iter()) {
                        for field in atom.assignments.iter() {
                            let span = field.value_span;
                            for mut r in discover_literals(&map.captured.source[span.range()])
                                .map_err(|e| format!("{e:?}"))?
                            {
                                r.span.start += span.start;
                                r.span.end += span.start;
                                inputs.literals.push(r);
                            }
                        }
                    }
                    inputs.plans.push(map);
                }
                NonTextKind::Skin => {
                    if !inputs.skins.is_empty() {
                        return Err("multiple interface files".into());
                    }
                    let rel = relative_filesystem_path(path, &rev.plan.project_dir)
                        .ok_or("interface outside project")?;
                    let request = ResourceRequest {
                        archive_name: rel.to_str().ok_or("invalid skin name")?.replace('\\', "/"),
                        disk_path: path.as_ref().clone(),
                    };
                    inputs.encoded.push(
                        dm_resources::encoding::encode_decoded_text(
                            request.clone(),
                            &source,
                            policy,
                        )
                        .map_err(|e| e.to_string())?,
                    );
                    inputs.skins.push(request);
                }
            }
        }
        Ok(inputs)
    }
    pub fn bind(&self, s: &mut Schema) -> Result<()> {
        if let Some(skin) = self.skins.first() {
            s.skin = Some(
                *s.aliases
                    .get(&skin.archive_name)
                    .ok_or("missing skin asset")?,
            )
        }
        if self.plans.is_empty() {
            return Ok(());
        }
        let mut cells = HashMap::new();
        let mut dimensions = [0u16; 3];
        let mut plain = HashMap::new();
        for plan in &self.plans {
            let base = dimensions[2] as usize;
            let mut templates = HashMap::new();
            let width = plan
                .model
                .key_width
                .filter(|w| *w > 0)
                .ok_or("invalid DMM key length")? as usize;
            for (template, origin) in plan
                .model
                .templates
                .iter()
                .zip(plan.template_origins.iter())
            {
                let mut run = GridRun {
                    area: None,
                    turf: None,
                    contents: None,
                    copies: 1,
                };
                let mut objects = Vec::new();
                for (atom, at) in template.atoms.iter().zip(origin.atoms.iter()) {
                    let path = plan
                        .symbols
                        .text(atom.type_path)
                        .ok_or("unknown map symbol")?;
                    let ty = *s
                        .paths
                        .get(path)
                        .ok_or_else(|| format!("map references unknown type {path}"))?;
                    let kind = match path.split('/').nth(1) {
                        Some("area") => 11,
                        Some("turf") => 10,
                        Some("obj") => 9,
                        Some("mob") => 8,
                        _ => return Err(format!("invalid map type {path}")),
                    };
                    let id = if let Some(&id) =
                        plain.get(&ty).filter(|_| atom.assignments.is_empty())
                    {
                        id
                    } else {
                        let id = InstId(
                            s.instances
                                .len()
                                .try_into()
                                .map_err(|_| "too many placements")?,
                        );
                        if atom.assignments.is_empty() {
                            plain.insert(ty, id);
                        } else {
                            let mut init = Function::default();
                            for (field, source) in
                                atom.assignments.iter().zip(at.assignments.iter())
                            {
                                let name = plan.symbols.text(field.name).ok_or("unknown field")?;
                                let key = s.strings.intern(name.as_bytes());
                                init.initialize(
                                    &plan.captured.source[source.value_span.range()],
                                    "",
                                    VarRef::SetCache(
                                        Box::new(VarRef::Src),
                                        Box::new(VarRef::Field(key)),
                                    ),
                                )?;
                            }
                            s.placements.push((id, init));
                        }
                        s.instances.push(Instance {
                            ty,
                            kind,
                            init: None,
                        });
                        id
                    };
                    match kind {
                        11 if run.area.is_none() => run.area = Some(id),
                        10 if run.turf.is_none() => run.turf = Some(id),
                        9 | 8 => objects.push(id),
                        _ => return Err("overlapping map turfs or areas".into()),
                    }
                }
                if !objects.is_empty() {
                    run.contents = Some(ContentsId(s.map.contents.len() as u32));
                    s.map.contents.push(objects);
                }
                if templates.insert(template.key.as_bytes(), run).is_some() {
                    return Err("duplicate map key".into());
                }
            }
            for block in plan.model.blocks.iter() {
                let [x, y, z] = block.origin;
                if x > 65535 || y > 65535 || z > 65535 {
                    return Err("map coordinate overflow".into());
                }
                for (dy, line) in block
                    .cells
                    .trim_matches(['\r', '\n'])
                    .lines()
                    .rev()
                    .enumerate()
                {
                    if line.len() % width != 0 {
                        return Err("truncated DMM row".into());
                    }
                    for (dx, key) in line.as_bytes().chunks_exact(width).enumerate() {
                        let mut coord = [0; 3];
                        for (i, n) in [x as usize + dx, y as usize + dy, z as usize + base]
                            .into_iter()
                            .enumerate()
                        {
                            coord[i] = u16::try_from(n).map_err(|_| "map extent overflow")?;
                            dimensions[i] = dimensions[i].max(coord[i]);
                        }
                        if cells
                            .insert(coord, *templates.get(key).ok_or("undefined template")?)
                            .is_some()
                        {
                            return Err("duplicate DMM coordinate".into());
                        }
                    }
                }
            }
        }
        s.map.dimensions = dimensions;
        let [w, h, d] = dimensions;
        if dimensions.contains(&0) {
            return Err("empty map".into());
        }
        let size = u32::from(w)
            .checked_mul(h.into())
            .and_then(|n| n.checked_mul(d.into()))
            .ok_or("grid exceeds native cell address space")?;
        let mut ordered: Vec<_> = cells
            .into_iter()
            .map(|([x, y, z], run)| {
                let index = ((u32::from(z) - 1) * u32::from(h) + u32::from(y) - 1) * u32::from(w)
                    + u32::from(x)
                    - 1;
                (index, run)
            })
            .collect();
        ordered.sort_unstable_by_key(|t| t.0);
        let empty = GridRun {
            turf: None,
            area: None,
            contents: None,
            copies: 1,
        };
        let mut cursor = 0;
        for (index, run) in ordered {
            append(&mut s.map.runs, empty, index - cursor);
            append(&mut s.map.runs, run, 1);
            cursor = index + 1;
        }
        append(&mut s.map.runs, empty, size - cursor);
        Ok(())
    }
}

fn append(runs: &mut Vec<GridRun>, cell: GridRun, mut len: u32) {
    if len == 0 {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if (GridRun { copies: 1, ..*last }) == cell {
            let n = len.min(u32::from(255 - last.copies));
            last.copies += n as u8;
            len -= n;
        }
    }
    while len != 0 {
        let n = len.min(255);
        runs.push(GridRun {
            copies: n as u8,
            ..cell
        });
        len -= n;
    }
}

//! Stage 3: the compiled map becomes objects.

use rustydream_image::{InstId, TypeId};

use crate::value::ObjId;
use crate::world::World;

#[derive(Debug, Default)]
pub struct MapReport {
    pub dimensions: [u16; 3],
    pub cells: usize,
    pub turfs_per_z: Vec<usize>,
    pub objects_per_z: Vec<usize>,
    pub mobs_per_z: Vec<usize>,
    /// Distinct area objects made.
    pub areas: usize,
    /// Map objects the image lists, per z, counted from the image alone.
    pub image_objects_per_z: Vec<usize>,
    pub placements_with_init: usize,
    pub placements_init_failed: usize,
    pub objects_total_after: usize,
}

impl World {
    /// Instantiate the map: a turf object per cell (area as its `loc`), then
    /// each listed map object on its cell. Instance overrides are applied.
    pub fn instantiate_map(&mut self) -> MapReport {
        let image = self.image.clone();
        let [dx, dy, dz] = image.map.dimensions;
        let layer = usize::from(dx) * usize::from(dy);
        let total = layer * usize::from(dz);
        let mut report = MapReport {
            dimensions: image.map.dimensions,
            cells: total,
            turfs_per_z: vec![0; usize::from(dz)],
            objects_per_z: vec![0; usize::from(dz)],
            mobs_per_z: vec![0; usize::from(dz)],
            image_objects_per_z: vec![0; usize::from(dz)],
            ..MapReport::default()
        };
        self.cells = vec![None; total];
        let mut area_objects: std::collections::HashMap<InstId, ObjId> = std::collections::HashMap::new();
        let mut cell = 0usize;
        for run in &image.map.runs {
            for _ in 0..run.copies {
                if cell >= total {
                    break;
                }
                let (x, y, z) = (cell % usize::from(dx), (cell / usize::from(dx)) % usize::from(dy), cell / layer);
                if let Some(turf_inst) = run.turf {
                    let rec = image.instances[turf_inst.index()];
                    let turf = self.create_from_instance(turf_inst);
                    if rec.init.is_some() {
                        report.placements_with_init += 1;
                    }
                    self.objects[turf.0 as usize].pos = [x as u16 + 1, y as u16 + 1, z as u16 + 1];
                    if let Some(area_inst) = run.area {
                        let area = match area_objects.get(&area_inst) {
                            Some(a) => *a,
                            None => {
                                let a = self.create_from_instance(area_inst);
                                area_objects.insert(area_inst, a);
                                a
                            }
                        };
                        self.objects[turf.0 as usize].loc = Some(area);
                        self.objects[area.0 as usize].contents.push(turf);
                    }
                    self.cells[cell] = Some(turf);
                    report.turfs_per_z[z] += 1;
                }
                cell += 1;
            }
        }
        report.areas = area_objects.len();
        // Map objects: each at a cell delta from the previous one.
        let mut at = 0usize;
        for mo in &image.map.objects {
            at += usize::from(mo.cell_delta);
            let z = if layer == 0 { 0 } else { at / layer };
            if z < report.image_objects_per_z.len() {
                report.image_objects_per_z[z] += 1;
            }
            let rec = image.instances[mo.instance.index()];
            let obj = self.create_from_instance(mo.instance);
            if rec.init.is_some() {
                report.placements_with_init += 1;
            }
            let Some(Some(turf)) = self.cells.get(at).copied() else {
                continue;
            };
            let pos = self.objects[turf.0 as usize].pos;
            self.objects[obj.0 as usize].pos = pos;
            self.objects[obj.0 as usize].loc = Some(turf);
            self.objects[turf.0 as usize].contents.push(obj);
            if self.types.info(rec.ty).is_mob {
                report.mobs_per_z[z] += 1;
            } else {
                report.objects_per_z[z] += 1;
            }
        }
        report.objects_total_after = self.objects.len();
        let _ = TypeId(0);
        report
    }
}

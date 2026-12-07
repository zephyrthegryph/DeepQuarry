//! Stage 3: the compiled map becomes objects.
//!
//! Each map atom is made the way `new` makes one: its type's constant defaults,
//! then the type's initializer procs root to leaf (the defaults built by code),
//! then the placement's override proc (`Instance.init`, bytecode run by the
//! interpreter).

use std::collections::HashMap;

use rustydream_bvm::{ObjId, Value, Vm};
use rustydream_image::InstId;

use crate::world::World;

#[derive(Debug, Default)]
pub struct MapReport {
    pub dimensions: [u16; 3],
    pub cells: usize,
    pub turfs_per_z: Vec<usize>,
    pub objects_per_z: Vec<usize>,
    pub mobs_per_z: Vec<usize>,
    /// Map objects the image lists, per z, counted from the image alone.
    pub image_objects_per_z: Vec<usize>,
    pub areas: usize,
    pub placements_with_init: usize,
    /// Procs (initializers, overrides) that failed.
    pub proc_errors: usize,
    pub first_error: Option<String>,
    pub objects_total_after: usize,
}

impl World {
    /// A new object for a placement record, initializers and overrides applied.
    fn make_placed(&mut self, vm: &mut Vm, inst: InstId, report: &mut MapReport) -> ObjId {
        let rec = self.image.instances[inst.index()];
        let obj = self.create_object(rec.ty);
        let mut chain = self.chain(rec.ty);
        chain.reverse();
        let image = self.image.clone();
        let mut procs = Vec::new();
        for t in chain {
            if let Some(init) = image.types[t.index()].initializer {
                procs.push(init);
            }
        }
        if let Some(init) = rec.init {
            report.placements_with_init += 1;
            procs.push(init);
        }
        for p in procs {
            if let Err(e) = vm.call_sync(self, p, Value::Obj(obj), Vec::new()) {
                report.proc_errors += 1;
                let text = format!("{} in {}", e.message, self.proc_label(p));
                self.gap(format!("map object proc failed: {}", e.message));
                report.first_error.get_or_insert(text);
            }
        }
        obj
    }

    /// Instantiate the map: a turf object per cell (area as its `loc`), then
    /// each listed map object on its cell.
    pub fn instantiate_map(&mut self, vm: &mut Vm) -> MapReport {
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
        self.dims = image.map.dimensions;
        self.cells = vec![None; total];
        let mut area_objects: HashMap<InstId, ObjId> = HashMap::new();
        let mut cell = 0usize;
        for run in &image.map.runs {
            for _ in 0..run.copies {
                if cell >= total {
                    break;
                }
                let (x, y, z) = (cell % usize::from(dx), (cell / usize::from(dx)) % usize::from(dy), cell / layer);
                if let Some(turf_inst) = run.turf {
                    let turf = self.make_placed(vm, turf_inst, &mut report);
                    self.obj_mut(turf).pos = [x as u16 + 1, y as u16 + 1, z as u16 + 1];
                    if let Some(area_inst) = run.area {
                        let area = match area_objects.get(&area_inst) {
                            Some(a) => *a,
                            None => {
                                let a = self.make_placed(vm, area_inst, &mut report);
                                area_objects.insert(area_inst, a);
                                a
                            }
                        };
                        self.obj_mut(turf).loc = Some(area);
                        self.obj_mut(area).contents.push(turf);
                        self.contents_fresh.remove(&area);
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
            let obj = self.make_placed(vm, mo.instance, &mut report);
            let Some(Some(turf)) = self.cells.get(at).copied() else { continue };
            self.relocate(obj, Some(turf));
            if z < report.mobs_per_z.len() {
                if self.types.info(rec.ty).is_mob {
                    report.mobs_per_z[z] += 1;
                } else {
                    report.objects_per_z[z] += 1;
                }
            }
        }
        report.objects_total_after = self.objects.len();
        report
    }
}

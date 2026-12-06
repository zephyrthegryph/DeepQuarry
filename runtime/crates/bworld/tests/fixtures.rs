//! Every fixture `.dmb` builds a world: the type tree resolves, the map
//! instantiates through the interpreter, and the object counts equal what the
//! image lists.

use std::sync::Arc;

use rustydream_bvm::Vm;
use rustydream_bworld::World;
use rustydream_image::from_dmb::from_dmb;

fn fixtures() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dmb") {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                // byond-dmb itself cannot read these two.
                if name != "area_pattern_aabb.dmb" && name != "area_pattern_abcd.dmb" {
                    out.push(path);
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn fixtures_build_a_world() {
    let mut checked = 0;
    let mut with_map = 0;
    for path in fixtures() {
        let image = Arc::new(from_dmb(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
        let mut world = World::from_image(image.clone());

        // Stage 1: every type resolved, parents and paths agree with the image.
        assert_eq!(world.types.types.len(), image.types.len());
        assert!(world.types.report.bad_parents.is_empty() && world.types.report.cycles.is_empty(), "{}", path.display());
        for (i, t) in image.types.iter().enumerate() {
            let id = rustydream_image::TypeId(i as u32);
            assert_eq!(world.types.info(id).parent, t.parent);
            let found = world.types.by_path(&image.text(t.path)).unwrap();
            assert!(world.types.is_a(id, found));
            if let Some(p) = t.parent {
                assert!(world.types.is_a(id, p));
                assert!(world.types.info(id).depth > world.types.info(p).depth);
            }
        }
        // Proc lookup by name finds each listed proc from its own type.
        for (i, t) in image.types.iter().enumerate() {
            for &p in t.procs.iter().take(3) {
                if let Some(name) = image.procs[p.index()].name {
                    let (found, on) = world.types.find_proc(rustydream_image::TypeId(i as u32), name).unwrap();
                    assert_eq!(on.index(), i);
                    assert_eq!(image.procs[found.index()].name, Some(name));
                }
            }
        }

        // Stage 3: the map, through the interpreter.
        let mut vm = Vm::new(image.clone());
        let report = world.instantiate_map(&mut vm);
        assert_eq!(report.proc_errors, 0, "{}: {:?}", path.display(), report.first_error);
        let cells: usize = image.map.runs.iter().map(|r| usize::from(r.copies)).sum();
        let turfs: usize = report.turfs_per_z.iter().sum();
        let with_turf: usize = image.map.runs.iter().filter(|r| r.turf.is_some()).map(|r| usize::from(r.copies)).sum();
        assert_eq!(turfs, with_turf, "{}", path.display());
        assert!(turfs <= cells.max(report.cells));
        for z in 0..report.image_objects_per_z.len() {
            let placed = report.objects_per_z[z] + report.mobs_per_z[z];
            assert_eq!(placed, report.image_objects_per_z[z], "{} z={}", path.display(), z + 1);
        }
        if report.cells > 0 {
            with_map += 1;
        }
        checked += 1;
    }
    assert!(checked > 50, "only {checked} fixtures checked");
    assert!(with_map > 0, "no fixture has a map");
}

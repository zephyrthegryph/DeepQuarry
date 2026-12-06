//! Every fixture `.dmb` loads with no decode error and re-links to its original code words.

use rustydream_image::from_dmb::{from_dmb_full, verify_round_trip};

#[test]
fn fixtures_load_and_round_trip() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut checked = 0;
    let mut stack = vec![dir];
    let mut failures = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dmb") {
                // byond-dmb itself cannot read these two (it reports a truncated file); not an image problem.
                let name = path.file_name().unwrap().to_string_lossy();
                if name == "area_pattern_aabb.dmb" || name == "area_pattern_abcd.dmb" {
                    continue;
                }
                match from_dmb_full(&path).and_then(|l| verify_round_trip(&l).map(|r| (l, r))) {
                    Ok((loaded, report)) => {
                        if !report.mismatches.is_empty() {
                            failures.push(format!("{}: {} mismatching procs", path.display(), report.mismatches.len()));
                        }
                        // Counts equal the byond-dmb tables (minus the reserved proc slot).
                        assert_eq!(loaded.image.types.len(), loaded.dmb.classes.len());
                        assert_eq!(loaded.image.instances.len(), loaded.dmb.instances.len());
                        assert_eq!(loaded.image.resources.len(), loaded.dmb.resources.len());
                        assert_eq!(loaded.image.map.objects.len(), loaded.dmb.map_objects.len());
                        let procs = (0..loaded.dmb.procs.len()).filter(|&i| !loaded.dmb.is_reserved_proc_slot(i)).count();
                        assert_eq!(loaded.image.procs.len(), procs);
                        // Saved bytes load back equal.
                        let bytes = loaded.image.to_bytes();
                        assert!(rustydream_image::ProgramImage::from_bytes(&bytes).unwrap() == loaded.image);
                        checked += 1;
                    }
                    Err(e) => failures.push(format!("{}: {e}", path.display())),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} failures of {}:\n{}", failures.len(), checked + failures.len(), failures.join("\n"));
    assert!(checked > 0);
}

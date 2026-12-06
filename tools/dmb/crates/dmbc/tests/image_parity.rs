//! The runtime's image built from the pre-link units (`dmbc compile --emit-image`) equals the image read from the
//! `.dmb` of the same compile (`rustydream_image::from_dmb`), on every fixture program that compiles.
//!
//! Each fixture is compiled once by the real binary (`--no-daemon --no-cache`, its own artifact directory under
//! the target tmp dir). Nothing is loosened here: the comparison is `rustydream_image::canon::diff` and any
//! difference in any category fails the fixture, naming the category counts and the first samples.
//! `DMB_IMAGE_PARITY_FILTER=substring` restricts the run to matching fixture paths (for debugging one fixture).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "dme") {
            out.push(path);
        }
    }
}

enum Outcome {
    Equal,
    /// The compiler refused the program (a diagnostics or invalid-input fixture): nothing to compare.
    Refused,
    Failed(String),
}

fn check(dme: &Path, work: &Path) -> Outcome {
    let _ = std::fs::remove_dir_all(work);
    let image = work.join("units.img");
    let output = Command::new(env!("CARGO_BIN_EXE_dmbc"))
        .args(["compile", "--no-daemon", "--no-cache", "--artifact-directory"])
        .arg(work)
        .arg("--emit-image")
        .arg(&image)
        .arg(dme)
        .output()
        .expect("dmbc runs");
    if !output.status.success() {
        return Outcome::Refused;
    }
    let dmb = work.join(dme.file_stem().unwrap()).with_extension("dmb");
    let from_dmb = match rustydream_image::from_dmb::from_dmb(&dmb) {
        Ok(image) => image,
        Err(e) => return Outcome::Failed(format!("from_dmb: {e}")),
    };
    let units = match std::fs::File::open(&image)
        .map_err(|e| e.to_string())
        .and_then(|f| rustydream_image::ProgramImage::load(std::io::BufReader::new(f)).map_err(|e| e.to_string()))
    {
        Ok(image) => image,
        Err(e) => return Outcome::Failed(format!("units image {}: {e}", image.display())),
    };
    let report = rustydream_image::canon::diff(&from_dmb, &units, 5);
    if report.total() == 0 {
        Outcome::Equal
    } else {
        Outcome::Failed(format!("{report}"))
    }
}

#[test]
fn units_image_equals_dmb_image_on_every_fixture() {
    let mut fixtures = Vec::new();
    collect(&fixtures_root(), &mut fixtures);
    if let Ok(filter) = std::env::var("DMB_IMAGE_PARITY_FILTER") {
        fixtures.retain(|p| p.to_string_lossy().replace('\\', "/").contains(&filter));
    }
    assert!(!fixtures.is_empty(), "no fixture programs found");
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join("image_parity");
    let next = AtomicUsize::new(0);
    let (equal, refused) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for worker in 0..4 {
            let (fixtures, scratch, next, equal, refused, failures) = (&fixtures, &scratch, &next, &equal, &refused, &failures);
            scope.spawn(move || loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(dme) = fixtures.get(n) else { break };
                match check(dme, &scratch.join(format!("w{worker}"))) {
                    Outcome::Equal => {
                        equal.fetch_add(1, Ordering::Relaxed);
                    }
                    Outcome::Refused => {
                        refused.fetch_add(1, Ordering::Relaxed);
                    }
                    Outcome::Failed(why) => failures.lock().unwrap().push(format!("{}:\n{why}", dme.display())),
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    eprintln!(
        "image parity: {} fixtures, {} equal, {} refused by the compiler, {} differ",
        fixtures.len(),
        equal.load(Ordering::Relaxed),
        refused.load(Ordering::Relaxed),
        failures.len()
    );
    assert!(failures.is_empty(), "{} fixtures differ:\n{}", failures.len(), failures.join("\n"));
    assert!(equal.load(Ordering::Relaxed) > 0, "no fixture compiled, so nothing was compared");
}

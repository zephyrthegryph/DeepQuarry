//! `aot-gen <image>... [--procs all|list:<file>] [--out <dir>] [--per-file N] [--sleep] [--infer <table>]`
//!
//! Reads each image (a `.dmb` or a saved image), writes the generated bodies of the selected procs into `--out` (default
//! `runtime/crates/game-aot/src/gen`), and prints what it wrote. `--sleep` also prints the may-sleep counts of each image.
//! `runtime/docs/aot.md`.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use rustydream_aot_gen::{Procs, generate, sleep};

fn main() {
    let mut images = Vec::new();
    let mut procs = Procs::All;
    let mut out = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../game-aot/src/gen"));
    let mut per_file = 100;
    let mut want_sleep = false;
    let mut infer: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--procs" => {
                let spec = args.next().unwrap_or_default();
                procs = if spec == "all" {
                    Procs::All
                } else if let Some(file) = spec.strip_prefix("list:") {
                    let text = std::fs::read_to_string(file).unwrap_or_else(|e| {
                        eprintln!("aot-gen: {file}: {e}");
                        std::process::exit(2)
                    });
                    Procs::Paths(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split_whitespace().next().unwrap_or(l).to_string()).collect::<BTreeSet<_>>())
                } else {
                    eprintln!("aot-gen: --procs all | list:<file> (one proc path a line)");
                    std::process::exit(2)
                };
            }
            "--out" => out = PathBuf::from(args.next().unwrap_or_default()),
            "--per-file" => per_file = args.next().and_then(|s| s.parse().ok()).unwrap_or(100),
            "--sleep" => want_sleep = true,
            // aot-5: the type inference table written for this image (`type-infer <image> --table`): field sites whose receiver
            // it proves read and write their slot directly (`runtime/docs/aot.md` "Fixed field positions").
            "--infer" => infer = args.next().map(PathBuf::from),
            _ => images.push(PathBuf::from(a)),
        }
    }
    if images.is_empty() {
        eprintln!("usage: aot-gen <image>... [--procs all|list:<file>] [--out <dir>] [--per-file N] [--sleep] [--infer <table>]");
        std::process::exit(2);
    }
    let t = Instant::now();
    let mut loaded = Vec::new();
    for p in &images {
        match rustydream_image::open::open(p) {
            Ok((img, _)) => loaded.push(Arc::new(img)),
            Err(e) => {
                eprintln!("aot-gen: {}: {e}", p.display());
                std::process::exit(1);
            }
        }
    }
    eprintln!("aot-gen: {} image(s) loaded in {:.1} s", loaded.len(), t.elapsed().as_secs_f64());
    if want_sleep {
        for (p, img) in images.iter().zip(&loaded) {
            let a = sleep::analyse(img);
            println!("{}: {}", p.display(), a.summary());
        }
    }
    let receivers = infer.map(|p| match rustydream_aot_gen::Receivers::read(&p) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("aot-gen: --infer {e}");
            std::process::exit(2)
        }
    });
    if receivers.is_some() && loaded.len() != 1 {
        eprintln!("aot-gen: --infer needs exactly one image (the table is written for one)");
        std::process::exit(2);
    }
    let t = Instant::now();
    match generate(&loaded, &procs, &out, per_file, receivers.as_ref()) {
        Ok(g) => println!(
            "aot-gen: {} procs selected, {} bodies ({} instructions) in {} files under {} ({:.1} s)",
            g.procs_seen,
            g.bodies,
            g.instructions,
            g.files,
            out.display(),
            t.elapsed().as_secs_f64()
        ),
        Err(e) => {
            eprintln!("aot-gen: writing {}: {e}", out.display());
            std::process::exit(1);
        }
    }
}

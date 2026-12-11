//! `aot-gen <image>... [--procs all|list:<file>] [--out <dir>] [--sleep] [--infer <table>] [--ops-out <file>] [--sleep-out <file>] [--field-sites-out <file>]`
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
    let mut want_sleep = false;
    let mut infer: Option<PathBuf> = None;
    let mut ops_out: Option<PathBuf> = None;
    let mut sleep_out: Option<PathBuf> = None;
    let mut field_sites_out: Option<PathBuf> = None;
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
            "--sleep" => want_sleep = true,
            // aot-5: the type inference table written for this image (`type-infer <image> --table`): field sites whose receiver
            // it proves read and write their slot directly (`runtime/docs/aot.md` "Fixed field positions").
            "--infer" => infer = args.next().map(PathBuf::from),
            // Every instruction the bodies run through the helper table, `shape pc tag opcode` a line (ranking what to write in
            // place against a profile's per-proc self time).
            "--ops-out" => ops_out = args.next().map(PathBuf::from),
            // With `--sleep`: each selected proc, `path<TAB>straight|may-sleep` a line.
            "--sleep-out" => sleep_out = args.next().map(PathBuf::from),
            // With `--infer`: every field site a body does not read or write directly, and why (`path proc pc field read|write
            // receiver reason`, tab-separated).
            "--field-sites-out" => field_sites_out = args.next().map(PathBuf::from),
            _ => images.push(PathBuf::from(a)),
        }
    }
    if images.is_empty() {
        eprintln!("usage: aot-gen <image>... [--procs all|list:<file>] [--out <dir>] [--sleep] [--infer <table>] [--ops-out <file>] [--sleep-out <file>]");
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
            // Of the procs selected for bodies: how many cannot sleep (the "straight" candidates, aot.md aot-8).
            let (mut sel, mut clear) = (0usize, 0usize);
            let mut listing = String::new();
            for (i, d) in img.procs.iter().enumerate() {
                if d.code.is_empty() {
                    continue;
                }
                let path = d.path.map(|s| String::from_utf8_lossy(img.string(s)).into_owned()).unwrap_or_default();
                if let Procs::Paths(set) = &procs {
                    if !set.contains(&path) {
                        continue;
                    }
                }
                sel += 1;
                let straight = a.cannot_sleep(rustydream_image::ProcId(i as u32));
                clear += straight as usize;
                listing.push_str(&format!("{path}\t{}\n", if straight { "straight" } else { "may-sleep" }));
            }
            println!("{}: selected procs {sel}, {clear} cannot sleep", p.display());
            if let Some(f) = &sleep_out {
                if let Err(e) = std::fs::write(f, &listing) {
                    eprintln!("aot-gen: --sleep-out {}: {e}", f.display());
                    std::process::exit(1);
                }
            }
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
    match generate(&loaded, &procs, &out, receivers.as_ref()) {
        Ok(g) => {
            println!(
                "aot-gen: {} procs selected, {} bodies ({} instructions) in {} files under {} ({:.1} s)",
                g.procs_seen,
                g.bodies,
                g.instructions,
                g.files,
                out.display(),
                t.elapsed().as_secs_f64()
            );
            println!("aot-gen: {} of {} bodies have an irreducible flow graph", g.irreducible.len(), g.bodies);
            for p in g.irreducible.iter().take(20) {
                println!("aot-gen:   irreducible {p}");
            }
            if let Some(p) = field_sites_out {
                let text: String = std::iter::once("path\tproc\tpc\tfield\taccess\treceiver\treason".to_string()).chain(g.nondirect.iter().cloned()).map(|l| l + "\n").collect();
                if let Err(e) = std::fs::write(&p, text) {
                    eprintln!("aot-gen: --field-sites-out {}: {e}", p.display());
                    std::process::exit(1);
                }
            }
            if let Some(p) = ops_out {
                let text: String = g.out_of_line.iter().map(|(s, pc, tag, op)| format!("{s:016x} {pc} {tag} {op:#x}\n")).collect();
                if let Err(e) = std::fs::write(&p, text) {
                    eprintln!("aot-gen: --ops-out {}: {e}", p.display());
                    std::process::exit(1);
                }
            }
        }
        Err(e) => {
            eprintln!("aot-gen: writing {}: {e}", out.display());
            std::process::exit(1);
        }
    }
}

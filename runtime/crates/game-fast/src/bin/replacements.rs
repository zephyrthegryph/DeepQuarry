//! `replacements <image|dmb>... [--check | --update]`: the hash lock of the game's replacement table
//! (`runtime/docs/replacements.md`). Give one image of each build (the unit-test `.dmb` and the production `.dmb`): a body that
//! `#ifdef UNIT_TESTS` code changes compiles differently in the two, and the lock holds each build's hash for it.
//! - no flag: print what installing against each image would do (installed, stale, refused);
//! - `--check`: the same, exit 1 when any entry is stale or refused in any image (a lane that edited DM; every production boot
//!   of bworld runs the same check and refuses to start on a stale entry);
//! - `--update`: rewrite `replacements.lock` and the body listings beside it from the images (both builds: an update from one
//!   build alone drops the other's hashes), printing the diff of every covered body it accepts. Run it only after re-reading
//!   the DM of both builds and bringing the Rust in line.
//! - `--listing=<proc>` (repeatable): print the canonical listing of any proc definition (`path` or `path#k`) in the first image,
//!   the text a replacement is written against, before it has a lock entry.

use std::sync::Arc;

use rustydream_bvm::replace;
use rustydream_game_fast::{BODIES_DIR, LOCK, LOCK_PATH, REPLACEMENTS};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if paths.is_empty() {
        eprintln!("usage: replacements <image|dmb>... [--check | --update | --listing=<proc>...]");
        std::process::exit(2);
    }
    let update = args.iter().any(|a| a == "--update");
    let check = args.iter().any(|a| a == "--check");
    let mut images = Vec::new();
    for path in &paths {
        match rustydream_image::open::open(std::path::Path::new(path.as_str())) {
            Ok((i, _)) => images.push(Arc::new(i)),
            Err(e) => {
                eprintln!("replacements: {path}: {e}");
                std::process::exit(2);
            }
        }
    }
    let image = images[0].clone();
    let listings: Vec<&str> = args.iter().filter_map(|a| a.strip_prefix("--listing=")).collect();
    if !listings.is_empty() {
        let index = replace::ProcIndex::new(&image);
        for spec in listings {
            match index.find(spec) {
                Some(p) => print!("{}", replace::listing(&image, &index, p)),
                None => println!("no proc {spec}"),
            }
        }
        return;
    }
    if update {
        let refs: Vec<&rustydream_image::ProgramImage> = images.iter().map(|i| i.as_ref()).collect();
        let mut builds: Vec<&str> = refs.iter().map(|i| replace::build_variant(i)).collect();
        builds.sort_unstable();
        if builds != ["production", "test"] {
            eprintln!("replacements: --update needs one image of each build (the unit-test .dmb and the production .dmb), got {builds:?}: the lock must hold on both");
            std::process::exit(2);
        }
        let (lock, listings) = match replace::render_lock(&refs, REPLACEMENTS) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("replacements: {e}");
                std::process::exit(1);
            }
        };
        let _ = std::fs::create_dir_all(BODIES_DIR);
        for (file, text) in &listings {
            let at = std::path::Path::new(BODIES_DIR).join(file);
            let old = std::fs::read_to_string(&at).unwrap_or_default();
            if old != *text {
                println!("== accepting {file}");
                print!("{}", replace::line_diff(&old, text));
            }
            if let Err(e) = std::fs::write(&at, text) {
                eprintln!("replacements: {}: {e}", at.display());
                std::process::exit(1);
            }
        }
        if let Err(e) = std::fs::write(LOCK_PATH, &lock) {
            eprintln!("replacements: {LOCK_PATH}: {e}");
            std::process::exit(1);
        }
        println!("wrote {LOCK_PATH} ({} replacements)", REPLACEMENTS.len());
        return;
    }
    let names: Vec<&str> = REPLACEMENTS.iter().map(|r| r.name).collect();
    let mut failed = false;
    for (path, image) in paths.iter().zip(images) {
        let build = replace::build_variant(&image);
        let mut vm = rustydream_bvm::Vm::new(image);
        let report = vm.install_replacements_named(REPLACEMENTS, LOCK, &names);
        for l in report.stale.iter().chain(report.refused.iter()) {
            println!("{l}");
        }
        println!("{path} ({build} build): {}", report.summary());
        failed |= !report.stale.is_empty() || !report.refused.is_empty();
    }
    if check && failed {
        std::process::exit(1);
    }
}

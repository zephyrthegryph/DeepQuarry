//! `replacements <image|dmb> [--check | --update]`: the hash lock of the game's replacement table
//! (`runtime/docs/replacements.md`).
//! - no flag: print what installing against the image would do (installed, stale, refused);
//! - `--check`: the same, exit 1 when any entry is stale or refused (CI, and a lane that edited DM);
//! - `--update`: rewrite `replacements.lock` and the body listings beside it from the image, printing the diff of every covered
//!   body it accepts. Run it only after re-reading the DM and bringing the Rust in line.
//! - `--listing=<proc>` (repeatable): print the canonical listing of any proc definition (`path` or `path#k`), the text a
//!   replacement is written against, before it has a lock entry.

use std::sync::Arc;

use rustydream_bvm::replace;
use rustydream_game_fast::{BODIES_DIR, LOCK, LOCK_PATH, REPLACEMENTS};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: replacements <image|dmb> [--check | --update | --listing=<proc>...]");
        std::process::exit(2);
    };
    let update = args.iter().any(|a| a == "--update");
    let check = args.iter().any(|a| a == "--check");
    let image = match rustydream_image::open::open(std::path::Path::new(path)) {
        Ok((i, _)) => Arc::new(i),
        Err(e) => {
            eprintln!("replacements: {e}");
            std::process::exit(2);
        }
    };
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
        let (lock, listings) = match replace::render_lock(&image, REPLACEMENTS) {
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
    let mut vm = rustydream_bvm::Vm::new(image);
    let names: Vec<&str> = REPLACEMENTS.iter().map(|r| r.name).collect();
    let report = vm.install_replacements_named(REPLACEMENTS, LOCK, &names);
    for l in report.stale.iter().chain(report.refused.iter()) {
        println!("{l}");
    }
    println!("{}", report.summary());
    if check && (!report.stale.is_empty() || !report.refused.is_empty()) {
        std::process::exit(1);
    }
}

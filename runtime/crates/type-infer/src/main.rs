//! `type-infer <image> [--table FILE] [--report FILE.md] [--profile STACKS_DIR] [--check-table FILE]`
//!
//! Infers the kinds of value every location of the program can hold (`runtime/docs/type_inference.md`), prints the summary,
//! and writes the table (`--table`, the sound "today" result) and the markdown report (`--report`). `--profile` weights the
//! report by a boot profile's sampled stacks (`BVM_PROFILE_STACKS`). `--check-table` reads a written table back.

use std::path::PathBuf;
use std::time::Instant;

use rustydream_type_infer::interp::Interp;
use rustydream_type_infer::model::{Mode, Model};
use rustydream_type_infer::{report, table};

fn record(m: &mut Model) -> Vec<(u32, u32, rustydream_type_infer::interp::Event)> {
    let mut it = Interp::new();
    let mut q = std::collections::VecDeque::new();
    for p in 0..m.image.procs.len() as u32 {
        it.run(m, p, &mut q, Some(()));
    }
    if !q.is_empty() {
        eprintln!("type-infer: warning: the recording pass grew {} locations' readers (the fixpoint was not reached)", q.len());
    }
    std::mem::take(&mut it.events)
}

fn main() {
    let mut image_path = None;
    let mut table_out = None;
    let mut report_out = None;
    let mut profile = None;
    let mut check = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--table" => table_out = args.next().map(PathBuf::from),
            "--report" => report_out = args.next().map(PathBuf::from),
            "--profile" => profile = args.next().map(PathBuf::from),
            "--check-table" => check = args.next().map(PathBuf::from),
            _ => image_path = Some(PathBuf::from(a)),
        }
    }
    if let Some(c) = check {
        let text = std::fs::read_to_string(&c).expect("read table");
        match table::Table::parse(&text) {
            Ok(t) => println!("table {}: {} fields, {} globals, {} proc paths", c.display(), t.fields.len(), t.globals.len(), t.procs.len()),
            Err(e) => {
                eprintln!("table {}: {e}", c.display());
                std::process::exit(1);
            }
        }
        return;
    }
    let Some(image_path) = image_path else {
        eprintln!("usage: type-infer <image> [--table FILE] [--report FILE.md] [--profile STACKS_DIR] | --check-table FILE");
        std::process::exit(2);
    };
    let t = Instant::now();
    let (image, _) = rustydream_image::open::open(&image_path).unwrap_or_else(|e| {
        eprintln!("type-infer: {}: {e}", image_path.display());
        std::process::exit(1)
    });
    eprintln!("type-infer: loaded in {:.1} s: {} procs, {} types, {} instructions", t.elapsed().as_secs_f64(), image.procs.len(), image.types.len(), image.instruction_count());

    let mut today = Model::new(&image, Mode::Today);
    today.solve();
    eprintln!(
        "type-infer: today: {} locations, fixpoint {:.1} s ({} proc analyses), vars lists escape: {}, global.vars escapes: {}, stack mismatches {}",
        today.locs.len(),
        today.elapsed,
        today.analyses,
        today.escaped_vars,
        today.escaped_gvars,
        today.stack_mismatch
    );
    let mut un: Vec<_> = today.unhandled.iter().map(|(k, v)| (k.clone(), *v)).collect();
    un.sort_by(|a, b| b.1.cmp(&a.1));
    if !un.is_empty() {
        eprintln!("type-infer: instructions with no rule: {un:?}");
    }
    let t = Instant::now();
    let events = record(&mut today);
    eprintln!("type-infer: recorded {} events in {:.1} s", events.len(), t.elapsed().as_secs_f64());

    let mut limited = Model::new(&image, Mode::Limited);
    limited.solve();
    eprintln!("type-infer: limited: fixpoint {:.1} s ({} proc analyses)", limited.elapsed, limited.analyses);
    let levents = record(&mut limited);

    let sleep = rustydream_aot_gen::sleep::analyse(&image);
    let prof = profile.as_ref().and_then(|d| match report::Profile::load(d, &image) {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("type-infer: profile {}: {e}", d.display());
            None
        }
    });
    let r = report::build(&today, &limited, &events, prof.as_ref(), &sleep, (today.elapsed, limited.elapsed), &levents);
    print!("{}", r.summary);
    if let Some(p) = report_out {
        std::fs::write(&p, &r.markdown).expect("write report");
        eprintln!("type-infer: report written to {}", p.display());
    }
    if let Some(p) = table_out {
        std::fs::write(&p, table::write(&today)).expect("write table");
        eprintln!("type-infer: table written to {}", p.display());
    }
}

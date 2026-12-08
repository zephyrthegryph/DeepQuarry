//! `type-infer <image> [--table FILE] [--report FILE.md] [--profile STACKS_DIR] [--source REPO_ROOT] [--dump PROC_PATH] [--check-table FILE]`
//!
//! Infers the kinds of value every location of the program can hold (`runtime/docs/type_inference.md`), prints the summary,
//! and writes the table (`--table`, the sound "today" result) and the markdown report (`--report`). `--profile` weights the
//! report by a boot profile's sampled stacks (`BVM_PROFILE_STACKS`). `--source` compares the declared var types of the DM
//! source with the inferred kinds. `--check-table` reads a written table back.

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
    let mut source = None;
    let mut dump = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--table" => table_out = args.next().map(PathBuf::from),
            "--report" => report_out = args.next().map(PathBuf::from),
            "--profile" => profile = args.next().map(PathBuf::from),
            "--dump" => dump = args.next(),
            "--source" => source = args.next().map(PathBuf::from),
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
        eprintln!("usage: type-infer <image> [--table FILE] [--report FILE.md] [--profile STACKS_DIR] [--source REPO_ROOT] | --check-table FILE");
        std::process::exit(2);
    };
    let t = Instant::now();
    let (image, _) = rustydream_image::open::open(&image_path).unwrap_or_else(|e| {
        eprintln!("type-infer: {}: {e}", image_path.display());
        std::process::exit(1)
    });
    eprintln!("type-infer: loaded in {:.1} s: {} procs, {} types, {} instructions", t.elapsed().as_secs_f64(), image.procs.len(), image.types.len(), image.instruction_count());

    if let Some(want) = dump {
        // `--dump PROC_PATH`: print the instructions of every proc with that path (debugging the analysis).
        for (i, d) in image.procs.iter().enumerate() {
            if rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(i as u32)) == want {
                println!("proc {i} {want} params {} locals {}", d.params.len(), d.locals.len());
                for (pc, insn) in d.code.iter().enumerate() {
                    println!("  {pc:4} {} {:?}", rustydream_bvm::ops::lookup(insn.opcode).map_or("?", |r| r.name), insn.operands);
                }
            }
        }
        return;
    }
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
    for &(p, pc, v) in today.vars_escapes.iter().take(20) {
        if p == u32::MAX {
            eprintln!("type-infer: vars list escapes into {}", today.loc_label(pc));
        } else {
            let op = image.procs[p as usize].code.get(pc as usize).map(|i| i.opcode).unwrap_or(0);
            eprintln!(
                "type-infer: vars list escapes at {} pc {pc} ({}): {}",
                rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p)),
                rustydream_bvm::ops::lookup(op).map_or("?", |r| r.name),
                today.hier.show(v, &image)
            );
        }
    }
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
    let mut r = report::build(&today, &limited, &events, prof.as_ref(), &sleep, (today.elapsed, limited.elapsed), &levents);
    if let Some(root) = source {
        let t = Instant::now();
        let decls = rustydream_type_infer::declared::scan(&root);
        eprintln!("type-infer: scanned {} declared vars in {:.1} s", decls.len(), t.elapsed().as_secs_f64());
        for (m, which) in [(&today, "today"), (&limited, "by-name sites limited")] {
            let (md, sum) = rustydream_type_infer::declared::compare(m, &decls, which);
            r.markdown.push_str(&md);
            r.summary.push_str(&sum);
        }
    }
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

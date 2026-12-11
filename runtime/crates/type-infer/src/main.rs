//! `type-infer <image> [--run today[,nolists]] [--stats-out FILE] [--table FILE] [--report FILE.md] [--profile STACKS_DIR] [--source REPO_ROOT] [--dump PROC_PATH] [--check-table FILE] [--typed SIDECAR | --typed-check SIDECAR]`
//!
//! Infers the kinds of value every location of the program can hold (`runtime/docs/type_inference.md`) and prints the summary
//! (`nolists`: list elements not followed). `--combine STATS --combine STATS ... --report OUT.md` builds the report over runs solved
//! one per process. A run writes the table (`--table`, the run with lists followed) and the markdown report (`--report`). `--profile` weights the
//! report by a boot profile's sampled stacks (`BVM_PROFILE_STACKS`). `--source` compares the declared var types of the DM
//! source with the inferred kinds. `--check-table` reads a written table back. `--typed` reads the typed-locations sidecar
//! (`analyze sem typed-locations --out FILE`, only proven declared types) and seeds the solve with it (each proven row caps its
//! location, `typed::seed`); `--typed-check` solves unseeded and checks each row against the inferred kinds (`typed.rs`).

use std::path::PathBuf;
use std::time::Instant;

use rustydream_type_infer::interp::Interp;
use rustydream_type_infer::model::Model;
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
    let mut typed: Option<PathBuf> = None;
    let mut seed_typed = false;
    let mut dump = None;
    let mut run = None;
    let mut stats_out: Option<PathBuf> = None;
    let mut combine: Vec<PathBuf> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--table" => table_out = args.next().map(PathBuf::from),
            "--report" => report_out = args.next().map(PathBuf::from),
            "--profile" => profile = args.next().map(PathBuf::from),
            "--dump" => dump = args.next(),
            "--source" => source = args.next().map(PathBuf::from),
            "--typed" => {
                typed = args.next().map(PathBuf::from);
                seed_typed = true;
            }
            "--typed-check" => typed = args.next().map(PathBuf::from),
            "--check-table" => check = args.next().map(PathBuf::from),
            "--run" => run = args.next(),
            "--stats-out" => stats_out = args.next().map(PathBuf::from),
            "--combine" => combine.extend(args.next().map(PathBuf::from)),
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
    if !combine.is_empty() {
        // `--combine STATS ... --report OUT.md`: the report over runs solved in separate processes.
        let runs: Vec<_> = combine
            .iter()
            .map(|p| {
                let t = std::fs::read_to_string(p).expect("read stats");
                report::RunStats::from_text(&t).unwrap_or_else(|| panic!("bad stats file {}", p.display()))
            })
            .collect();
        let r = report::build_runs(&runs);
        print!("{}", r.summary);
        if let Some(p) = report_out {
            std::fs::write(&p, &r.markdown).expect("write report");
            eprintln!("type-infer: report written to {}", p.display());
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
    if let Ok(q) = std::env::var("TYPE_INFER_QUICK") {
        // `TYPE_INFER_QUICK=today[,nolists]`: solve and print the counts (development); `TYPE_INFER_BYNAME=<file>` also lists the
        // by-name write sites (`report::byname_sites`).
        let mut m = Model::new_with(&image, !q.contains("nolists"));
        m.solve();
        eprintln!("type-infer: {q}: {} locations, fixpoint {:.1} s ({} analyses), vars escape {}, cells {}", m.locs.len(), m.elapsed, m.analyses, m.escaped_vars, m.cell_items.len());
        print!("{}", report::quick(&m));
        if let Ok(f) = std::env::var("TYPE_INFER_BYNAME") {
            std::fs::write(&f, report::byname_sites(&m)).expect("write by-name sites");
        }
        return;
    }
    // One run, with list elements followed or not (`--run today[,nolists]`, default `today`).
    let run = run.unwrap_or_else(|| "today".to_string());
    let lists = !run.contains("nolists");
    let label = format!("today{}", if lists { " +lists" } else { "" });
    let mut m = Model::new_with(&image, lists);
    let sidecar = typed.as_ref().map(|p| {
        let text = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
        rustydream_type_infer::typed::Typed::parse(&text).unwrap_or_else(|e| {
            eprintln!("type-infer: {}: {e}", p.display());
            std::process::exit(1)
        })
    });
    if let (true, Some(t)) = (seed_typed, &sidecar) {
        for (class, seeded, missing) in rustydream_type_infer::typed::seed(&mut m, t) {
            eprintln!("type-infer: typed-locations seed {class}: {seeded} rows cap their locations, {missing} not found");
        }
    }
    m.solve();
    eprintln!(
        "type-infer: {label}: {} locations, fixpoint {:.1} s ({} proc analyses), vars lists escape: {}, global.vars escapes: {}, any proc escapes: {}, stack mismatches {}, cells {}",
        m.locs.len(),
        m.elapsed,
        m.analyses,
        m.escaped_vars,
        m.escaped_gvars,
        m.escaped_anyproc,
        m.stack_mismatch,
        m.cell_items.len()
    );
    eprintln!("type-infer: arglist calls bound entry by entry {} of {} (analyses)", m.calls_bound, m.calls_bound + m.calls_packed);
    for (&(p, pc), k) in m.anyproc_sources.iter() {
        let op = image.procs[p as usize].code.get(pc as usize).map(|i| i.opcode).unwrap_or(0);
        eprintln!("type-infer: any-proc source {} pc {pc} op {op:#x}: argument {}", rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p)), m.hier.show(*k, &image));
    }
    for &(l, p, pc, prov) in m.anyproc_first.iter().take(20) {
        let at = if p == u32::MAX { String::from("(seed)") } else { format!("{} pc {pc}", rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p))) };
        let from = match m.prov_root(prov) {
            Some((c, rp, rpc)) if rp != u32::MAX => format!("{c:?} {}", rustydream_type_infer::report::site_text(&image, c, rp, rpc)),
            Some((c, _, _)) => format!("{c:?}"),
            None => format!("location {}", if prov < m.locs.len() as u32 { m.loc_label(prov) } else { String::from("?") }),
        };
        eprintln!("type-infer: {} takes a proc value that may be any proc at {at}, from {from}", m.loc_label(l));
    }
    for &(p, pc) in m.anyproc_escapes.iter().take(20) {
        if p == u32::MAX {
            eprintln!("type-infer: a proc value that may be any proc escapes into {}", m.loc_label(pc));
            continue;
        }
        eprintln!("type-infer: a proc value that may be any proc escapes at {} pc {pc}", rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p)));
    }
    for &(p, pc, k) in m.gvars_reads.iter().take(20) {
        eprintln!(
            "type-infer: global.vars read with a key that may be \"vars\" at {} pc {pc}: key {}",
            rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p)),
            m.hier.show(k, &image)
        );
    }
    for &(p, pc, v) in m.vars_escapes.iter().take(20) {
        if p == u32::MAX {
            eprintln!("type-infer: vars list escapes into {}", m.loc_label(pc));
        } else {
            let op = image.procs[p as usize].code.get(pc as usize).map(|i| i.opcode).unwrap_or(0);
            eprintln!(
                "type-infer: vars list escapes at {} pc {pc} ({}): {}",
                rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p)),
                rustydream_bvm::ops::lookup(op).map_or("?", |r| r.name),
                m.hier.show(v, &image)
            );
        }
    }
    // The calls through the guard of a call named at run time (`guard`): how many were bounded without it.
    let mut relies: Vec<(u32, u32)> = m.guarded_sites.iter().filter(|(_, b)| !**b).map(|(k, _)| *k).collect();
    relies.sort_unstable();
    eprintln!(
        "type-infer: guarded calls: {} sites through the guard, {} bounded without it, {} rely on it",
        m.guarded_sites.len(),
        m.guarded_sites.len() - relies.len(),
        relies.len()
    );
    // What an admin can pass arguments to (a proc the code takes as a value) against what runs only with none.
    let (mut type_args, mut type_none, mut glob_args, mut glob_none) = (0usize, 0usize, 0usize, 0usize);
    for (i, d) in image.procs.iter().enumerate() {
        let is_type = m.procs.owner[i].is_some();
        let by_name = is_type && d.name.is_some_and(|n| m.guard.names.contains_key(&rustydream_type_infer::hier::name_key(image.string(n))));
        let callable = by_name || m.guard.paths.contains_key(&(i as u32));
        match (is_type, callable) {
            (true, true) => type_args += 1,
            (true, false) => type_none += 1,
            (false, true) => glob_args += 1,
            (false, false) => glob_none += 1,
        }
    }
    eprintln!("type-infer: admin calls: type procs {type_args} take arguments, {type_none} only none; global procs {glob_args} take arguments, {glob_none} only none");
    for &(p, pc) in &relies {
        eprintln!("type-infer: guarded call relies on the guard at {} pc {pc}", rustydream_type_infer::hier::proc_label(&image, rustydream_image::ProcId(p)));
    }
    let mut un: Vec<_> = m.unhandled.iter().map(|(k, v)| (k.clone(), *v)).collect();
    un.sort_by(|a, b| b.1.cmp(&a.1));
    if !un.is_empty() {
        eprintln!("type-infer: instructions with no rule: {un:?}");
    }
    let prof = profile.as_ref().and_then(|d| match report::Profile::load(d, &image) {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("type-infer: profile {}: {e}", d.display());
            None
        }
    });
    let t = Instant::now();
    let events = if prof.is_some() || table_out.is_some() { record(&mut m) } else { Vec::new() };
    eprintln!("type-infer: recorded {} events in {:.1} s", events.len(), t.elapsed().as_secs_f64());
    let sleep = rustydream_aot_gen::sleep::analyse(&image);
    let decls = source.map(|root| {
        let t = Instant::now();
        let d = rustydream_type_infer::declared::scan(&root);
        eprintln!("type-infer: scanned {} declared vars and {} declared params in {:.1} s", d.vars.len(), d.params.len(), t.elapsed().as_secs_f64());
        d
    });
    if let Some(t) = &sidecar {
        // Seeded, every found row agrees (its cap holds); unseeded (`--typed-check`), this is the cross-check.
        let c = rustydream_type_infer::typed::check(&m, t);
        eprint!("{}", rustydream_type_infer::typed::report(&c));
    }
    let stats = report::run_stats(&label, &m, &events, prof.as_ref(), &sleep, decls.as_ref());
    if let Some(p) = &stats_out {
        std::fs::write(p, stats.to_text()).expect("write stats");
        eprintln!("type-infer: run stats written to {}", p.display());
    }
    if let Ok(f) = std::env::var("TYPE_INFER_BYNAME") {
        std::fs::write(&f, report::byname_sites(&m)).expect("write by-name sites");
    }
    let r = report::build_runs(std::slice::from_ref(&stats));
    print!("{}", r.summary);
    if let Some(p) = report_out {
        std::fs::write(&p, &r.markdown).expect("write report");
        eprintln!("type-infer: report written to {}", p.display());
    }
    if let Some(p) = table_out {
        if !lists {
            eprintln!("type-infer: the table is written only from the run with list elements followed");
            std::process::exit(2);
        }
        std::fs::write(&p, table::write(&m, &events)).expect("write table");
        eprintln!("type-infer: table written to {}", p.display());
    }
}

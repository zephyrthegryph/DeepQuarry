//! `dmbc steps <manifest|dme|mapping|validate|icons|pre> [--root DIR] ...`. Exit status: 0 done (or nothing to do), 1 a check failed, 2 a
//! spec error; `manifest` is `dme` then `mapping`; `icons` repacks what is stale (`--check`: exit 10 when there is work, nothing written; `--verify`: hash and validate every output). `pre` is `manifest` then `icons` in one process.

use crate::{dme, icons, mapping, py, store::Store, tree::Tree, validate};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn ms(t: Instant) -> u128 {
    t.elapsed().as_millis()
}

/// `gen_dme.main` (no flags) then `gen_mapping_dme.main`: writes what changed. Returns the exit status.
pub fn manifest(root: &Path, tree: &mut Tree, store: &mut Store) -> i32 {
    let t0 = Instant::now();
    let code = dme_step(root, tree, store);
    if code != 0 {
        return code;
    }
    let t1 = Instant::now();
    let code = mapping_step(root, tree, store);
    println!("steps manifest: {} ms (dme {} ms, mapping {} ms; {} files walked, {} read)", ms(t0), (t1 - t0).as_millis(), ms(t1), tree.walked, store.reads);
    code
}

/// `gen_dme.main` (no flags): fluffstation.dme and the test tree's include lists.
pub fn dme_step(root: &Path, tree: &mut Tree, store: &mut Store) -> i32 {
    let spec_text = match std::fs::read_to_string(root.join(dme::SPEC)) {
        Ok(t) => py::universal(t),
        Err(e) => {
            eprintln!("gen_dme: {}: {e}", dme::SPEC);
            return 2;
        }
    };
    let text = match dme::generate(root, tree, store, &spec_text, false) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("gen_dme: {e}");
            return 2;
        }
    };
    // The test tree's lists are written with the manifest (gen_dme.py runs gen_test_includes.main first).
    let mut tests_rc = 0;
    match std::fs::read_to_string(root.join(dme::TSPEC)).map(py::universal) {
        Err(e) => {
            eprintln!("gen_test_includes: {}: {e}", dme::TSPEC);
            tests_rc = 2;
        }
        Ok(tspec) => match { let t = Instant::now(); let r = dme::generate_tests(root, tree, &tspec); crate::trace("tests", t); r } {
            Err(e) => {
                eprintln!("gen_test_includes: {e}");
                tests_rc = 2;
            }
            Ok(texts) => {
                for (path, text) in texts {
                    match py::write_if_changed(&root.join(&path), &text) {
                        Ok(true) => println!(
                            "gen_test_includes: wrote {path} ({} includes)",
                            text.matches("\n#include").count() + usize::from(text.starts_with("#include"))
                        ),
                        Ok(false) => {}
                        Err(e) => {
                            eprintln!("gen_test_includes: {path}: {e}");
                            tests_rc = 1;
                        }
                    }
                }
            }
        },
    }
    match py::write_if_changed(&root.join(dme::DME), &text) {
        Ok(true) => println!("gen_dme: wrote {} ({} includes)", dme::DME, text.matches("\n#include").count()),
        Ok(false) => {}
        Err(e) => {
            eprintln!("gen_dme: {}: {e}", dme::DME);
            return 1;
        }
    }
    if tests_rc != 0 {
        return 1;
    }
    0
}

/// `gen_mapping_dme.main` (no flags): fluffstation.mapping.dme and the variant stubs.
pub fn mapping_step(root: &Path, tree: &mut Tree, store: &mut Store) -> i32 {
    let out = match mapping::build(root, tree, store) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("gen_mapping_dme: {e}");
            return 1;
        }
    };
    let wrote_stubs = py::write_if_changed(&root.join(mapping::STUBS), &out.stubs);
    let wrote_dme = py::write_if_changed(&root.join(mapping::MAPPING_DME), &out.mapping);
    match (wrote_stubs, wrote_dme) {
        (Ok(a), Ok(b)) => {
            if a || b {
                println!("wrote {} and {} ({} stub types)", mapping::STUBS, mapping::MAPPING_DME, out.count);
            }
        }
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("gen_mapping_dme: {e}");
            return 1;
        }
    }
    0
}

pub fn run_validate(root: &Path, tree: &mut Tree, store: &mut Store) -> i32 {
    let t0 = Instant::now();
    let verdict = match validate::validate(root, tree, store) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("validate-dme: {e}");
            return 1;
        }
    };
    let wip = std::env::var_os("WIP_TREE_OK").is_some_and(|v| !v.is_empty()) || std::env::var_os("ALLOW_UNREACHABLE_DM").is_some_and(|v| !v.is_empty());
    if !verdict.missing.is_empty() {
        let list: String = verdict.missing.iter().map(|f| format!("\n  {f}")).collect();
        if wip {
            println!("WIP_TREE_OK is set: ignoring {} .dm file(s) not reachable from {}:{list}", verdict.missing.len(), dme::DME);
            return 0;
        }
        eprintln!(
            "{} .dm file(s) under code/ are not reachable from {} via the #include graph (silently uncompiled):{list}\n\nAdd each file to fluffstation.dme (or an included aggregator), or delete it if unused.",
            verdict.missing.len(),
            dme::DME
        );
        return 1;
    }
    println!("validate-dme: all {} code/ .dm files are reachable from the DME ({} ms, {} read).", verdict.checked, ms(t0), store.reads);
    0
}

pub fn run_icons(root: &Path, output: &str, roots: &[String], opts: &icons::Options) -> i32 {
    let t0 = Instant::now();
    let (code, s) = icons::run(root, output, roots, opts);
    let secs = t0.elapsed().as_secs_f64();
    if opts.check_only {
        if code == 10 {
            println!("icon-repack: work to do ({} sources; checked in {} ms)", s.sources, ms(t0));
        } else if code == 0 {
            println!("icon-repack: up to date ({} sources checked natively in {} ms)", s.sources, ms(t0));
        }
    } else if s.regenerated + s.seeded + s.cached + s.pruned + s.rehashed + s.published == 0 && s.failures.is_empty() {
        println!("icon-repack: up to date ({} sources checked natively in {} ms{})", s.sources, ms(t0), if opts.verify { ", every output verified" } else { "" });
    } else {
        let reasons: Vec<String> = s.reasons.iter().map(|(why, n)| format!("{n} {why}")).collect();
        println!(
            "icon-repack: {} regenerated, {} from the output store, {} seeded{}, {} up to date ({} by stat, {} re-hashed), {} stale pruned, {} failed in {secs:.1}s{}{}",
            s.regenerated,
            s.cached,
            s.seeded,
            if s.seed_rejected > 0 { format!(" ({} seed copies rejected)", s.seed_rejected) } else { String::new() },
            s.by_stat + s.rehashed,
            s.by_stat,
            s.rehashed,
            s.pruned,
            s.failures.len(),
            if reasons.is_empty() { String::new() } else { format!(" [{}]", reasons.join(", ")) },
            if s.upgraded { " (new record format or generator: every output rebuilt once)" } else { "" },
        );
        if s.published > 0 {
            println!("icon-repack: {} verified outputs added to the output store", s.published);
        }
    }
    for (p, msg) in s.failures.iter().take(20) {
        println!("  FAIL {p}: {msg}");
    }
    if s.failures.len() > 20 {
        println!("  ... and {} more", s.failures.len() - 20);
    }
    code
}

/// `args` are the words after `steps`.
pub fn main(args: &[String]) -> i32 {
    let mut root = PathBuf::from(".");
    let mut output = "icons/gen".to_string();
    let mut rest: Vec<String> = Vec::new();
    let mut icon_opts = icons::Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--root" => root = PathBuf::from(it.next().cloned().unwrap_or_default()),
            "--output" => output = it.next().cloned().unwrap_or_default(),
            "--verify" => icon_opts.verify = true,
            "--check" => icon_opts.check_only = true,
            _ => rest.push(a.clone()),
        }
    }
    let Some((command, roots)) = rest.split_first() else {
        eprintln!("usage: dmbc steps <manifest|dme|mapping|validate|icons|pre> [--root DIR] [--output icons/gen] [--verify] [--check] [icon roots...]");
        return 2;
    };
    let icon_roots: Vec<String> = if roots.is_empty() { vec!["icons".into(), "maps".into()] } else { roots.to_vec() };
    if command == "icons" {
        // The icon step keeps its own record; the manifest store (a few MB of JSON) is not opened for it.
        let code = run_icons(&root, &output, &icon_roots, &icon_opts);
        let _ = std::io::Write::flush(&mut std::io::stdout());
        return code;
    }
    let mut tree = Tree::default();
    let t = Instant::now();
    let mut store = Store::open(&root);
    crate::trace("store open", t);
    let code = match command.as_str() {
        "manifest" => {
            let c = manifest(&root, &mut tree, &mut store);
            store.save(false);
            c
        }
        "dme" | "mapping" => {
            let t0 = Instant::now();
            let c = if command == "dme" { dme_step(&root, &mut tree, &mut store) } else { mapping_step(&root, &mut tree, &mut store) };
            let ts = Instant::now();
            let tree = std::cell::RefCell::new(&mut tree);
            store.save_with(true, |rel| tree.borrow_mut().present(rel));
            crate::trace("store save", ts);
            println!("steps {command}: {} ms ({} files walked, {} read)", ms(t0), tree.borrow().walked, store.reads);
            c
        }
        "validate" => {
            let c = run_validate(&root, &mut tree, &mut store);
            let tree = std::cell::RefCell::new(&mut tree);
            store.save_with(true, |rel| tree.borrow_mut().present(rel));
            c
        }
        "pre" => {
            let c = manifest(&root, &mut tree, &mut store);
            store.save(false);
            if c != 0 {
                return c;
            }
            run_icons(&root, &output, &icon_roots, &icon_opts)
        }
        other => {
            eprintln!("dmbc steps: unknown step {other}");
            2
        }
    };
    let _ = std::io::Write::flush(&mut std::io::stdout());
    code
}

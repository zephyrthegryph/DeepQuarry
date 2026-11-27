//! `dmbc slot-shuffle-check [dme] [seed]`: the guard that no reader takes a member slot number for declaration order.
//!
//! Builds the analysis front end of `dme` cold twice in this process, once with member slots numbered in declaration order and
//! once with them shuffled (`dm_tree::member_order::shuffle`), and compares what analysis reads from each: the object tree
//! dq-analyze's model view reads (`dq_analyze::model::Model`: types, members in order, sites, declarations, bodies) and DreamChecker's native input
//! (`dreamchecker_input::with_input`: types, declarations, values, body indexes and body statements). Every line must be equal;
//! the first differences are printed. The compile side is checked by compiling with `DMB_MEMBER_SLOT_SHUFFLE=<seed>` and
//! comparing the output with an ordinary compile.
use std::path::Path;

/// One line per type (and per body), in the order the conversion produced them.
struct Lines {
    analysis: Vec<String>,
    checker: Vec<String>,
}

fn lines(dme: &Path) -> Result<Lines, String> {
    let started = std::time::Instant::now();
    let front = crate::analysis_tree::front(dme)?;
    eprintln!("slot-shuffle-check: front end in {:.1?}", started.elapsed());
    let mut checker = Vec::new();
    crate::dreamchecker_input::with_input(&front, |input, registered, stats, _store| {
        for ty in &input.model.types {
            checker.push(format!(
                "type {} at {:?} parent {:?}/{:?} children {:?} vars {:?} procs {:?}",
                ty.path, ty.location, ty.parent_path, ty.parent_type, ty.children, ty.vars, ty.procs
            ));
        }
        // Every body a proc value names, in model order: its statements and its start.
        for ty in &input.model.types {
            for (name, proc) in &ty.procs {
                for value in &proc.values {
                    if let Some(body) = value.body {
                        let statements = input.bodies.statements(body);
                        checker.push(format!(
                            "body {} {name} {body} at {} {:x}",
                            ty.path,
                            input.bodies.start(body),
                            xxhash_rust::xxh3::xxh3_128(format!("{statements:?}").as_bytes())
                        ));
                    }
                }
            }
        }
        // The hints themselves are made from the declarations compared above.
        checker.push(format!("registered {} hints", registered.len()));
        checker.push(format!("stats {} bodies {} vars {} procs", stats.bodies, stats.vars, stats.procs));
    });
    // What dq-analyze reads: its model view over the same front end (types, each type's own members in its order, sites, declarations,
    // parameters, initializers and bodies).
    let model = dq_analyze::model::Model::new(front.frontend.clone(), &front.root);
    model.prewarm();
    let place = |site: Option<dq_analyze::model::Site>| site.and_then(|s| model.line_column(s));
    let digest = |text: String| xxhash_rust::xxh3::xxh3_128(text.as_bytes());
    let mut analysis = Vec::new();
    for ty in model.types() {
        analysis.push(format!(
            "type {} parent {:?} synthetic {} at {:?} explicit {:?}",
            ty.path(),
            ty.parent().map(|p| p.path()),
            ty.synthetic(),
            place(ty.site()),
            ty.explicit_parent().map(|(p, at)| (p.path(), place(at)))
        ));
        for member in ty.members() {
            analysis.push(format!(
                "  {:?} {} declares {} type {:?} flags {} at {:?} params {:?} value {:x} body {:x}",
                member.kind(),
                member.name(),
                member.declares(),
                member.declared_type(),
                member.flags(),
                place(member.site()),
                member.parameter_names(),
                digest(format!("{:?}", member.initializer())),
                digest(format!("{:?}", member.body()))
            ));
        }
    }
    eprintln!("slot-shuffle-check: model read in {:.1?}", started.elapsed());
    Ok(Lines { analysis, checker })
}

fn compare(what: &str, plain: &[String], shuffled: &[String]) -> usize {
    let mut differences = 0;
    for index in 0..plain.len().max(shuffled.len()) {
        let (a, b) = (plain.get(index), shuffled.get(index));
        if a != b {
            differences += 1;
            if differences <= 5 {
                let cut = |line: Option<&String>| line.map_or("<none>".to_string(), |l| l.chars().take(600).collect());
                eprintln!("slot-shuffle-check: {what} line {index} differs\n  plain:    {}\n  shuffled: {}", cut(a), cut(b));
            }
        }
    }
    println!("slot-shuffle-check: {what}: {} lines, {differences} differ", plain.len());
    differences
}

pub fn run(dme: &Path, seed: u64) -> Result<(), Box<dyn std::error::Error>> {
    dm_tree::member_order::shuffle::set_process_seed(0);
    let plain = lines(dme)?;
    dm_tree::member_order::shuffle::set_process_seed(seed);
    // The process keeps its last front end while the texts hold: the shuffled one must be built, not handed back.
    crate::analysis_frontend::forget_last();
    let shuffled = lines(dme)?;
    dm_tree::member_order::shuffle::set_process_seed(0);
    let differences = compare("analysis model", &plain.analysis, &shuffled.analysis)
        + compare("dreamchecker input", &plain.checker, &shuffled.checker);
    if differences != 0 {
        return Err(format!("{differences} lines depend on member slot numbers (seed {seed})").into());
    }
    println!("slot-shuffle-check: equal with member slots shuffled (seed {seed})");
    Ok(())
}

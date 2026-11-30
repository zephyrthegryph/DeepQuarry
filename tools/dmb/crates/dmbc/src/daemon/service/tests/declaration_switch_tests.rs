//! A compile root shared by two worktrees whose declarations differ: which switches patch. One hot session alternates
//! between lane A and lane B (each with its own body edit), and every output equals a fresh compile.
use super::*;

fn build(shared: &Arc<Shared>, roots: &Roots) -> (crate::publish::OutputPair, Vec<u8>, Vec<u8>) {
    let mut retained = request(roots, 0, false);
    retained.no_cache = false;
    let slot = shared.slot(retained.project.clone(), Some(&retained));
    let token = control::Cancellation::default();
    let _latest = LatestRequest::register(&slot, RequestKey::of(&retained, &retained.project), token.clone());
    let _binding = control::bind(token);
    let _serial = slot
        .lock_request_until(&admission_deadline::AdmissionDeadline::new(Instant::now()))
        .unwrap();
    let _permit = shared.acquire(1).unwrap();
    let mut host = slot.lock_host().unwrap();
    let destination = retained.artifact_directory.as_ref().unwrap().clone();
    published(crate::request_runner::run_build_with_host(retained, &mut host).unwrap(), &destination)
}

fn fresh(roots: &Roots) -> (crate::publish::OutputPair, Vec<u8>, Vec<u8>) {
    let request = request(roots, 0, true);
    let destination = request.artifact_directory.as_ref().unwrap().clone();
    let _oracle = control::bind(control::Cancellation::default());
    published(crate::request_runner::run_build(request).unwrap(), &destination)
}

const TREE: &str = "/proc/anchor()\n    return 0\n/datum/base\n    var/value = 7\n    proc/result()\n        return value\n/datum/base/child\n    value = 9\n/datum/other\n    var/n = 1\n/proc/first(a)\n    return a + 1\n/proc/spare()\n    return 4\n/proc/last(a)\n    var/datum/base/child/item = new\n    return item.result() + a\n";

/// Patches per switch, for lane B = `edit(TREE)`: the switches A -> B, B -> A, A -> B, B -> A after one whole compile of
/// each lane. Every output must equal a fresh compile.
fn switches(edit: impl Fn(&str) -> String) -> Vec<bool> {
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let body = |source: &str, value: usize| source.replace("return a + 1", &format!("return a + {value}"));
    let lane_b = edit(TREE);
    roots.edit(0, TREE);
    build(&shared, &roots);
    roots.edit(0, &lane_b);
    build(&shared, &roots);
    let mut patched = Vec::new();
    for (step, source) in [body(TREE, 2), body(&lane_b, 3), body(TREE, 4), body(&lane_b, 5)].iter().enumerate() {
        let start = applied();
        roots.edit(0, source);
        let built = build(&shared, &roots);
        patched.push(applied() == start + 1);
        let oracle = fresh(&roots);
        assert!(
            built.0 == oracle.0
                || dmb_equiv::compare_bytes(&built.1, Some(&built.2), &oracle.1, Some(&oracle.2), &dmb_equiv::Options::default())
                    .unwrap()
                    .equivalent(),
            "switch {step}: output differs from a fresh compile"
        );
    }
    patched
}

#[test]
fn switches_between_declaration_sets_patch_on_each_lanes_stored_base() {
    let cases: [(&str, Box<dyn Fn(&str) -> String>); 6] = [
        ("added global proc", Box::new(|tree: &str| format!("{tree}/proc/added()\n    return 9\n"))),
        ("added type", Box::new(|tree: &str| format!("{tree}/datum/added\n    var/k = 2\n"))),
        ("added type proc", Box::new(|tree: &str| tree.replace("/datum/other\n", "/datum/other\n    proc/more()\n        return 3\n"))),
        ("changed parent", Box::new(|tree: &str| tree.replace("/datum/other\n    var/n = 1\n", "/datum/other\n    parent_type = /datum/base\n    var/n = 1\n"))),
        ("removed proc", Box::new(|tree: &str| tree.replace("/proc/spare()\n    return 4\n", ""))),
        ("edited default", Box::new(|tree: &str| tree.replace("value = 9", "value = 11"))),
    ];
    let mut report = Vec::new();
    for (name, edit) in cases {
        report.push(format!("{name}: {:?}", switches(edit)));
    }
    let report = report.join("\n");
    eprintln!("declaration switches (A->B, B->A, A->B, B->A patched):\n{report}");
    for line in report.lines() {
        assert!(line.ends_with("[true, true, true, true]"), "a switch compiled whole:\n{report}");
    }
}

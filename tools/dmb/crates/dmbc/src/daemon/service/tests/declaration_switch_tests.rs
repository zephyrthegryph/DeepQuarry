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

fn one_shot(roots: &Roots) -> (crate::publish::OutputPair, Vec<u8>, Vec<u8>) {
    let mut request = request(roots, 0, false);
    request.no_cache = false;
    let destination = request.artifact_directory.as_ref().unwrap().clone();
    let _binding = control::bind(control::Cancellation::default());
    published(crate::request_runner::run_build_keeping_patch_base(request).unwrap(), &destination)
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

fn equals_fresh(built: &(crate::publish::OutputPair, Vec<u8>, Vec<u8>), roots: &Roots, context: &str) {
    let oracle = fresh(roots);
    assert!(
        built.0 == oracle.0
            || dmb_equiv::compare_bytes(&built.1, Some(&built.2), &oracle.1, Some(&oracle.2), &dmb_equiv::Options::default())
                .unwrap()
                .equivalent(),
        "{context}: output differs from a fresh compile"
    );
}

/// The previous daemon process has ended: its request's cache batch, published by a background flush after the reply, is on
/// disk. Flights are per process (`cache_flush`), so a real new process never sees one in flight; these tests run both
/// "processes" in one, where the first one's flight is still visible. A reader that never waits for a flight
/// (`LazyDisk::snapshot_without_waiting`: the stored predecessor tree, `frontend_tree_disk`) then found no tree while the
/// flush ran, and the body edit compiled whole: 2 failures in about 20 runs under machine load. A daemon's exit waits for
/// the same flushes (`SpillOnExit`).
fn previous_process_ended() {
    crate::cache_flush::wait_all();
}

/// Lane A builds whole in one process; a new process (a new daemon, then a one-shot compile) builds lane B = `edit(TREE)`
/// with a body edit, with no stored base or tree of lane B's own text. Returns whether each patched; every output must equal
/// a fresh compile.
fn first_build_of_another_set(edit: &dyn Fn(&str) -> String) -> [bool; 2] {
    let body = |source: &str, value: usize| source.replace("return a + 1", &format!("return a + {value}"));
    let lane_b = edit(TREE);
    let mut patched = [false; 2];
    {
        let roots = Roots::new();
        let applied = || crate::retained_output::applied(&roots.manifest(0));
        let mut first = shared();
        Arc::get_mut(&mut first).unwrap().max_workers = 2;
        roots.edit(0, &body(TREE, 2));
        build(&first, &roots);
        {
            // What the daemon does after its reply to a whole compile: the base is stored.
            let mut retained = request(&roots, 0, false);
            retained.no_cache = false;
            let slot = first.slot(retained.project.clone(), Some(&retained));
            let host = slot.lock_host().unwrap();
            host.spill_patch_base_after_whole_compile(None);
        }
        drop(first);
        previous_process_ended();
        let mut second = shared();
        Arc::get_mut(&mut second).unwrap().max_workers = 2;
        roots.edit(0, &body(&lane_b, 3));
        let start = applied();
        let built = build(&second, &roots);
        patched[0] = applied() == start + 1;
        equals_fresh(&built, &roots, "new daemon");
        // The next switch back and forth keeps patching.
        roots.edit(0, &body(TREE, 4));
        let built = build(&second, &roots);
        equals_fresh(&built, &roots, "new daemon, back to lane A");
    }
    {
        let roots = Roots::new();
        let applied = || crate::retained_output::applied(&roots.manifest(0));
        roots.edit(0, &body(TREE, 2));
        one_shot(&roots);
        roots.edit(0, &body(&lane_b, 3));
        let start = applied();
        let built = one_shot(&roots);
        patched[1] = applied() == start + 1;
        equals_fresh(&built, &roots, "one-shot");
    }
    patched
}

#[test]
fn a_new_process_patches_another_declaration_sets_stored_base() {
    let cases: [(&str, bool, Box<dyn Fn(&str) -> String>); 6] = [
        ("added global proc", true, Box::new(|tree: &str| format!("{tree}/proc/added()\n    return 9\n"))),
        ("added type proc", true, Box::new(|tree: &str| tree.replace("/datum/other\n", "/datum/other\n    proc/more()\n        return 3\n"))),
        ("added type", false, Box::new(|tree: &str| format!("{tree}/datum/added\n    var/k = 2\n"))),
        ("changed parent", false, Box::new(|tree: &str| tree.replace("/datum/other\n    var/n = 1\n", "/datum/other\n    parent_type = /datum/base\n    var/n = 1\n"))),
        ("removed proc", false, Box::new(|tree: &str| tree.replace("/proc/spare()\n    return 4\n", ""))),
        ("edited default", false, Box::new(|tree: &str| tree.replace("value = 9", "value = 11"))),
    ];
    let mut report = Vec::new();
    let mut missed = Vec::new();
    for (name, must_patch, edit) in cases {
        let patched = first_build_of_another_set(&*edit);
        report.push(format!("{name}: new daemon, one-shot patched {patched:?}"));
        if must_patch && patched != [true, true] {
            missed.push(name);
        }
    }
    let report = report.join("\n");
    eprintln!("first build of another declaration set in a new process:\n{report}");
    assert!(missed.is_empty(), "compiled whole: {missed:?}\n{report}");
}

/// What the daemon does after its reply to a whole compile: the base of that compile is stored to the file of its text.
fn store_whole_compile_base(shared: &Arc<Shared>, roots: &Roots) {
    let mut retained = request(roots, 0, false);
    retained.no_cache = false;
    let slot = shared.slot(retained.project.clone(), Some(&retained));
    let host = slot.lock_host().unwrap();
    host.spill_patch_base_after_whole_compile(None);
}

/// The test server's restarts (2026-12-02): each restart is a new session (the last one was evicted for idleness or the
/// memory budget, or the daemon restarted), and each brings a declaration edit. A session derives the tree of its edit from
/// the tree it held, and the base it stores names that derived tree; before derived trees were stored, the next new session
/// found no tree of the newest base ("no alias"), restored an older predecessor, and the edit against that older tree (here
/// an added type) compiled whole. Now the newest set's tree is the predecessor and the next declaration edit (an appended
/// proc, with a body edit) patches; its output equals a fresh compile.
#[test]
fn a_new_session_after_an_eviction_patches_from_the_declaration_set_the_evicted_session_derived() {
    let body = |source: &str, value: usize| source.replace("return a + 1", &format!("return a + {value}"));
    let added_type = format!("{TREE}/datum/added\n    var/k = 2\n");
    let appended = format!("{added_type}/proc/appended()\n    return 9\n");
    let roots = Roots::new();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    {
        // The evicted session: lane A whole, then an added type (a whole compile from the tree the session held).
        let mut first = shared();
        Arc::get_mut(&mut first).unwrap().max_workers = 2;
        roots.edit(0, &body(TREE, 2));
        build(&first, &roots);
        store_whole_compile_base(&first, &roots);
        roots.edit(0, &body(&added_type, 3));
        let built = build(&first, &roots);
        store_whole_compile_base(&first, &roots);
        equals_fresh(&built, &roots, "the evicted session's added type");
    }
    previous_process_ended();
    // The new session: an appended proc and a body edit on top of the set the evicted session derived.
    let mut second = shared();
    Arc::get_mut(&mut second).unwrap().max_workers = 2;
    roots.edit(0, &body(&appended, 4));
    let start = applied();
    let built = build(&second, &roots);
    assert_eq!(applied(), start + 1, "the new session compiled whole instead of patching the evicted session's base");
    equals_fresh(&built, &roots, "the new session's appended proc");
    // And a body edit after it, in the same session, patches as well.
    roots.edit(0, &body(&appended, 5));
    let start = applied();
    let built = build(&second, &roots);
    assert_eq!(applied(), start + 1, "the body edit after the restore compiled whole");
    equals_fresh(&built, &roots, "the body edit after the restore");
}

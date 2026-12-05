//! Edit, revert, edit through the stored-record path (`no_cache` off).
//!
//! A revert is answered from a stored record when its inputs match an earlier build. The session's patch base used to stay on
//! the edited build, so the next edit was compared with the wrong image and fell off the patch path (full compile). The revert
//! must now be applied as a patch (so the base moves to the reverted image) and the edit after it must patch too.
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

#[test]
fn a_revert_answered_from_the_stored_record_rebases_the_patch_base() {
    let tree = "/proc/anchor()\n    return 0\n/proc/first(a)\n    return a + 1\n/datum/holder\n    var/list/items = list(1, 2)\n    proc/count()\n        return items.len\n";
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    roots.edit(0, tree);
    let initial = build(&shared, &roots);
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let start = applied();

    roots.edit(0, &tree.replace("return a + 1", "return a + 2"));
    let edited = build(&shared, &roots);
    assert_ne!(initial.0, edited.0, "the edit must publish a new image");
    assert_eq!(applied(), start + 1, "the first edit patches");

    roots.edit(0, tree);
    let reverted = build(&shared, &roots);
    assert_equivalent_outputs(&reverted, &initial, "revert vs the initial build");
    assert_eq!(applied(), start + 2, "the revert is applied from the patch base, not answered from a record that leaves a stale base");

    let again = tree.replace("return a + 1", "return a + 3");
    roots.edit(0, &again);
    let second = build(&shared, &roots);
    assert_eq!(applied(), start + 3, "the edit after a revert stays on the patch path");
    let fresh_request = request(&roots, 0, true);
    let destination = fresh_request.artifact_directory.as_ref().unwrap().clone();
    let _oracle = control::bind(control::Cancellation::default());
    let fresh = published(crate::request_runner::run_build(fresh_request).unwrap(), &destination);
    assert_equivalent_outputs(&second, &fresh, "edit after a revert vs a fresh compile");
}

/// A retained session must survive a bulk edit, the edit back, and a bulk edit that also touches declarations: every build
/// publishes, none reports a consumed body, and each equals a fresh compile of the same tree.
#[test]
fn a_bulk_edit_and_the_edit_back_never_corrupt_the_retained_session() {
    let procs = |tag: &str, count: usize| -> String {
        let mut text = String::from("/proc/anchor()\n    return 0\n/datum/holder\n    var/list/items = list(1, 2)\n    proc/count()\n        return items.len\n");
        for index in 0..count {
            text.push_str(&format!("/proc/site_{index}(a)\n    var/x = a + {index}\n    if(x)\n        return \"{tag}{index}\"\n    return x\n"));
        }
        text
    };
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    let base = procs("a", 600);
    roots.edit(0, &base);
    let initial = build(&shared, &roots);

    // Rule-style edit: every body now references more of the program (calls, types, strings), changing link footprints.
    let bulk = procs("b", 600)
        .replace("    var/x = a + ", "    anchor()
    var/datum/holder/h = new /datum/holder()
    h.count()
    var/x = a + ");
    roots.edit(0, &bulk);
    let edited = build(&shared, &roots);
    assert_ne!(initial.0, edited.0, "the bulk edit must publish a new image");

    roots.edit(0, &base);
    let back = build(&shared, &roots);
    assert_equivalent_outputs(&back, &initial, "edit back vs the initial build");

    // Declarations move too (procs added and removed), then the session must still answer.
    let reshaped = format!("{}/proc/extra(a)\n    return a\n", procs("c", 550));
    roots.edit(0, &reshaped);
    let reshaped_build = build(&shared, &roots);
    let fresh_request = request(&roots, 0, true);
    let destination = fresh_request.artifact_directory.as_ref().unwrap().clone();
    let _oracle = control::bind(control::Cancellation::default());
    let fresh = published(crate::request_runner::run_build(fresh_request).unwrap(), &destination);
    assert_equivalent_outputs(&reshaped_build, &fresh, "reshaped tree vs a fresh compile");
}

/// A session with a patch base serves only a stored record of the base's image, so a record of another image is ruled out
/// from its pair manifest before its inputs are proven: the revert proves only the edited build's record (the base's image),
/// not the initial one, and is still patched from the base and equal to a fresh compile.
#[test]
fn records_of_another_image_than_the_patch_base_are_not_proven() {
    let tree = "/proc/anchor()\n    return 0\n/proc/first(a)\n    return a + 1\n";
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    roots.edit(0, tree);
    build(&shared, &roots);
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    roots.edit(0, &tree.replace("return a + 1", "return a + 2"));
    build(&shared, &roots);
    let start = applied();
    roots.edit(0, tree);
    let proven = crate::session::RECORDS_PROVEN.with(|proven| proven.get());
    let reverted = build(&shared, &roots);
    let proven = crate::session::RECORDS_PROVEN.with(|counted| counted.get()) - proven;
    assert_eq!(proven, 1, "only the record of the patch base's image is proven");
    assert_eq!(applied(), start + 1, "the revert is applied from the patch base");
    let fresh_request = request(&roots, 0, true);
    let destination = fresh_request.artifact_directory.as_ref().unwrap().clone();
    let _oracle = control::bind(control::Cancellation::default());
    let fresh = published(crate::request_runner::run_build(fresh_request).unwrap(), &destination);
    assert_equivalent_outputs(&reverted, &fresh, "revert vs a fresh compile");
}

/// A worktree switch on one shared root: the session's patch base is the other worktree's image, and this request's inputs
/// are those of a stored record of another image. More than one file changed against the newest record, so the record is
/// proven and answered (a hit, no compile); a hot edit of one file still leaves records of other images unproven (above).
#[test]
fn a_switch_back_to_a_stored_state_is_answered_from_its_record() {
    let first = "/proc/anchor()\n    return 0\n/proc/first(a)\n    return a + 1\n";
    let second = "/proc/second(a)\n    return a * 2\n";
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    let dme = roots.manifest(0);
    std::fs::write(&dme, "#include \"probe.dm\"\n#include \"extra.dm\"\n").unwrap();
    let extra = dme.with_file_name("extra.dm");
    roots.edit(0, first);
    std::fs::write(&extra, second).unwrap();
    let state_a = build(&shared, &roots);
    // The other worktree: both files differ.
    roots.edit(0, &first.replace("return a + 1", "return a + 3"));
    std::fs::write(&extra, second.replace("a * 2", "a * 5")).unwrap();
    let state_b = build(&shared, &roots);
    assert_ne!(state_a.0, state_b.0);
    // Back to the first worktree's files.
    roots.edit(0, first);
    std::fs::write(&extra, second).unwrap();
    crate::compile_stats::begin();
    let back = build(&shared, &roots);
    assert_eq!(crate::compile_stats::taken_path(), Some(crate::compile_stats::PathTaken::Hit), "the stored record answers");
    assert_eq!(back.0, state_a.0, "the stored output of that state");
}

/// The procedure table order is runtime-observable (`typesof(/T/proc)`; `callHook` runs a hook type's procs in that order),
/// so an appended proc or verb takes the index a fresh build gives it, not the next free one: each append below is patched
/// (not compiled whole) and its output equals a fresh compile's without any procedure-table order difference, then a body
/// edit after it and a revert do too.
#[test]
fn appended_procs_take_their_fresh_procedure_table_index() {
    let tree = "/hook\n/hook/startup\n/hook/startup/proc/first_hook()\n    return 1\n/hook/startup/proc/last_hook()\n    return 1\n/datum/base\n    var/value = 7\n    proc/result()\n        return value\n    proc/helper()\n        return 1\n/datum/base/child\n    var/own = 2\n/mob\n    verb/wave()\n        return 1\n/proc/anchor()\n    return 0\n/proc/probe()\n    var/datum/base/child/item = new\n    return item.result() + item.helper()\n/proc/other()\n    return 3\n";
    let cases: [(&str, String); 6] = [
        ("added type proc", tree.replace("    proc/helper()\n", "    proc/middle_probe()\n        return 5\n    proc/helper()\n")),
        ("added /hook proc", tree.replace("/hook/startup/proc/last_hook()", "/hook/startup/proc/middle_hook()\n    return 1\n/hook/startup/proc/last_hook()")),
        ("added global proc", tree.replace("/proc/probe()", "/proc/added_global()\n    return 4\n/proc/probe()")),
        ("added verb", tree.replace("    verb/wave()\n", "    verb/bow()\n        return 2\n    verb/wave()\n")),
        ("added override", tree.replace("/datum/base/child\n    var/own = 2\n", "/datum/base/child\n    var/own = 2\n/datum/base/child/helper()\n    return 9\n")),
        ("added proc at the end", format!("{tree}/datum/base/proc/tail_probe()\n    return 6\n")),
    ];
    let fresh = |roots: &Roots| {
        let request = request(roots, 0, true);
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _oracle = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build(request).unwrap(), &destination)
    };
    let in_fresh_order = |label: &str, retained: &(crate::publish::OutputPair, Vec<u8>, Vec<u8>), roots: &Roots| {
        let oracle = fresh(roots);
        if retained.0 == oracle.0 {
            return;
        }
        let report = dmb_equiv::compare_bytes(&retained.1, Some(&retained.2), &oracle.1, Some(&oracle.2), &dmb_equiv::Options::default())
            .unwrap_or_else(|error| panic!("{label}: decode failed: {error}"));
        assert!(
            report.equivalent() || report.categories.keys().all(|name| name == "order.var_name_strings"),
            "{label}: the patched output differs from a fresh compile beyond string order\n{}",
            report.render_text()
        );
    };
    for (label, edited) in cases {
        let roots = Roots::new();
        let mut shared = shared();
        Arc::get_mut(&mut shared).unwrap().max_workers = 2;
        roots.edit(0, tree);
        build(&shared, &roots);
        let applied = || crate::retained_output::applied(&roots.manifest(0));
        let start = applied();
        roots.edit(0, &edited);
        let added = build(&shared, &roots);
        assert_eq!(applied(), start + 1, "{label}: the append is patched");
        in_fresh_order(label, &added, &roots);
        roots.edit(0, &edited.replace("return 3\n", "return 8\n"));
        let after = build(&shared, &roots);
        in_fresh_order(&format!("{label}, body edit after it"), &after, &roots);
        roots.edit(0, tree);
        let reverted = build(&shared, &roots);
        in_fresh_order(&format!("{label}, revert"), &reverted, &roots);
    }
}

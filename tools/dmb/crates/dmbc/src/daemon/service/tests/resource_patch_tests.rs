//! A changed resource file (an icon, a sound) whose path set and alias roster are unchanged patches the retained output:
//! the renamed resource keys take their fresh table indexes, every resource reference is renumbered, and the output is
//! byte-identical to a fresh compile (`retained_output::resource_rename`). What cannot be expressed as a rename still
//! compiles whole, and correctly.
use super::*;

fn build(shared: &Arc<Shared>, roots: &Roots) -> (crate::publish::OutputPair, Vec<u8>, Vec<u8>) {
    let mut retained = request(roots, 0, false);
    retained.no_cache = false;
    retained.progress_enabled = std::env::var_os("C1_PROGRESS").is_some();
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

fn release_session(shared: &Arc<Shared>, roots: &Roots) {
    let mut retained = request(roots, 0, false);
    retained.no_cache = false;
    let slot = shared.slot(retained.project.clone(), Some(&retained));
    let mut host = slot.lock_host().unwrap();
    host.spill_patch_bases();
    shared.reset_host(&mut host);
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

/// Resources referenced from a class default (the class icon), a var default, code, a list initializer of a datum and
/// a proc's switch, so every place a resource index is written is renumbered.
const TREE: &str = "/obj/thing\n    icon = 'a.dmi'\n    var/sound_file = 'b.ogg'\n/obj/other\n    icon = 'c.dmi'\n/proc/anchor()\n    return 0\n/proc/pick_sound(a)\n    if (a)\n        return 'b.ogg'\n    return 'd.ogg'\n/proc/pick_icon()\n    return list('a.dmi', 'c.dmi', 'e.dmi')\n/proc/first(a)\n    return a + 1\n";

const FILES: [&str; 5] = ["a.dmi", "b.ogg", "c.dmi", "d.ogg", "e.dmi"];

fn write_resource(roots: &Roots, name: &str, bytes: &[u8]) {
    std::fs::write(roots.0.join("root-0").join(name), bytes).unwrap();
}

fn started() -> (Roots, Arc<Shared>) {
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    roots.edit(0, TREE);
    for (index, name) in FILES.iter().enumerate() {
        write_resource(&roots, name, format!("resource {index} {name}").as_bytes());
    }
    (roots, shared)
}

fn assert_bytes(built: &(crate::publish::OutputPair, Vec<u8>, Vec<u8>), roots: &Roots, context: &str) {
    let oracle = fresh(roots);
    if (&built.1, &built.2) != (&oracle.1, &oracle.2) {
        let report = dmb_equiv::compare_bytes(&built.1, Some(&built.2), &oracle.1, Some(&oracle.2), &dmb_equiv::Options::default())
            .map(|report| report.render_text())
            .unwrap_or_else(|error| format!("decode failed: {error}"));
        panic!("{context}: not byte-identical to a fresh compile (.dmb {} / .rsc {})\n{report}", built.1 == oracle.1, built.2 == oracle.2);
    }
}

#[test]
fn a_changed_icon_or_sound_patches_and_equals_a_fresh_compile() {
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    build(&shared, &roots);
    // Content keys are hashes: a changed file moves its resource across the others in the sorted table, so several
    // edits exercise both directions.
    let steps: [(&str, &str, Option<&[u8]>); 7] = [
        ("icon change", "a.dmi", Some(b"another icon".as_slice())),
        ("body edit after it", "", None),
        ("sound change", "b.ogg", Some(b"another sound, longer than before".as_slice())),
        ("second icon change", "e.dmi", Some(b"e changed".as_slice())),
        ("icon revert", "a.dmi", Some(b"resource 0 a.dmi".as_slice())),
        ("icon change with a body edit", "c.dmi", Some(b"c changed with a body".as_slice())),
        ("sound revert", "b.ogg", Some(b"resource 1 b.ogg".as_slice())),
    ];
    for (step, (context, name, bytes)) in steps.into_iter().enumerate() {
        match bytes {
            Some(bytes) => write_resource(&roots, name, bytes),
            None => roots.edit(0, &TREE.replace("return a + 1", &format!("return a + {}", step + 2))),
        }
        if context.ends_with("with a body edit") {
            roots.edit(0, &TREE.replace("return a + 1", &format!("return a + {}", step + 2)));
        }
        let start = applied();
        let built = build(&shared, &roots);
        assert_eq!(applied(), start + 1, "{context}: compiled the whole program");
        assert_bytes(&built, &roots, context);
    }
}

#[test]
fn a_changed_icon_patches_a_restored_base_and_a_one_shot_base() {
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    build(&shared, &roots);
    release_session(&shared, &roots);
    write_resource(&roots, "c.dmi", b"c after the release");
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start + 1, "an icon change after a release patches the restored base");
    assert_bytes(&built, &roots, "icon change on a restored base");
    roots.edit(0, &TREE.replace("return a + 1", "return a + 7"));
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start + 1, "the body edit after it patches");
    assert_bytes(&built, &roots, "body edit after a restored icon change");

    let roots = Roots::new();
    roots.edit(0, TREE);
    for (index, name) in FILES.iter().enumerate() {
        write_resource(&roots, name, format!("resource {index} {name}").as_bytes());
    }
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    one_shot(&roots);
    for (context, name, bytes) in [
        ("one-shot icon change", "a.dmi", b"one-shot icon".as_slice()),
        ("one-shot sound change", "d.ogg", b"one-shot sound".as_slice()),
        ("one-shot revert", "a.dmi", b"resource 0 a.dmi".as_slice()),
    ] {
        write_resource(&roots, name, bytes);
        let start = applied();
        let built = one_shot(&roots);
        assert_eq!(applied(), start + 1, "{context}: compiled the whole program");
        assert_bytes(&built, &roots, context);
    }
}

#[test]
fn resource_changes_that_are_not_a_rename_compile_whole_and_correctly() {
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    // Two aliases with one content share one resource row; changing one of them splits it, which no renumbering of the
    // retained table can express.
    write_resource(&roots, "e.dmi", b"resource 0 a.dmi");
    build(&shared, &roots);
    write_resource(&roots, "e.dmi", b"e is its own icon again");
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start, "a split shared resource compiles whole");
    assert_bytes(&built, &roots, "split shared resource");
    // The reverse: two contents become one (rows merge).
    write_resource(&roots, "e.dmi", b"resource 0 a.dmi");
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start, "merged resources compile whole");
    assert_bytes(&built, &roots, "merged resources");
    // A body edit still patches afterwards.
    roots.edit(0, &TREE.replace("return a + 1", "return a + 9"));
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start + 1, "a body edit after a whole compile patches");
    assert_bytes(&built, &roots, "body edit after the merge");

}

#[test]
fn a_changed_resource_that_a_retained_initializer_links_compiles_whole() {
    // Its symbolic code names the old key, so the rename declines. (A session of its own: a whole compile after a
    // declaration edit in the same session keeps the session's stable numbering, equivalent to a fresh compile but not
    // byte-identical, and every patch after it builds on that.)
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    roots.edit(0, &format!("{TREE}/datum/holder\n    var/list/icons = list('c.dmi', 'a.dmi')\n"));
    let built = build(&shared, &roots);
    assert_bytes(&built, &roots, "whole compile with the initializer");
    write_resource(&roots, "c.dmi", b"c read by an initializer");
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start, "a changed resource an initializer links compiles whole");
    assert_bytes(&built, &roots, "resource linked by an initializer");
    // A resource no initializer links still patches on the same tree.
    write_resource(&roots, "d.ogg", b"d is not in an initializer");
    let start = applied();
    let built = build(&shared, &roots);
    assert_eq!(applied(), start + 1, "a resource no initializer links patches");
    assert_bytes(&built, &roots, "resource beside an initializer");
}

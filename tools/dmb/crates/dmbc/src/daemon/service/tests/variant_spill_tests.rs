//! A variant's patch base survives the session that built it: stored before the host is released, restored at the next edit.
//!
//! Each test builds and edits through the stored-record path (`no_cache` off, as the daemon does), releases the session the way
//! the idle tiers do (store the patch base, then replace the host), and edits again. The edit after the release must be applied
//! as a patch against the restored base (not a whole-program compile) and equal a fresh compile of the same tree.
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

/// What the idle tiers do to a session that goes: store its patch bases, then drop everything else.
fn release_session(shared: &Arc<Shared>, roots: &Roots) {
    let mut retained = request(roots, 0, false);
    retained.no_cache = false;
    let slot = shared.slot(retained.project.clone(), Some(&retained));
    let mut host = slot.lock_host().unwrap();
    host.spill_patch_bases();
    shared.reset_host(&mut host);
}

fn fresh(roots: &Roots) -> (crate::publish::OutputPair, Vec<u8>, Vec<u8>) {
    let request = request(roots, 0, true);
    let destination = request.artifact_directory.as_ref().unwrap().clone();
    let _oracle = control::bind(control::Cancellation::default());
    published(crate::request_runner::run_build(request).unwrap(), &destination)
}

fn spill_files(roots: &Roots) -> Vec<PathBuf> {
    stored_files(roots, "spill")
}

fn stored_files(roots: &Roots, kind: &str) -> Vec<PathBuf> {
    let directory = crate::variant_spill::directory(&roots.0.join("cache-0"));
    std::fs::read_dir(directory)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == kind))
                .collect()
        })
        .unwrap_or_default()
}

const TREE: &str = "/proc/anchor()\n    return 0\n/proc/first(a)\n    return a + 1\n/proc/second(a)\n    var/x = a * 2\n    return \"two\" + \"[x]\"\n/datum/holder\n    var/list/items = list(1, 2)\n    proc/count()\n        return items.len\n";

fn started() -> (Roots, Arc<Shared>) {
    let roots = Roots::new();
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    roots.edit(0, TREE);
    (roots, shared)
}

#[test]
fn an_edit_after_the_session_is_released_patches_the_restored_base() {
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let initial = build(&shared, &roots);
    let start = applied();
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    let edited = build(&shared, &roots);
    assert_ne!(initial.0, edited.0, "the edit must publish a new image");
    assert_eq!(applied(), start + 1, "the edit before the release patches in memory");

    release_session(&shared, &roots);
    assert_eq!(spill_files(&roots).len(), 1, "the released session stored its patch base");
    assert_eq!(
        stored_files(&roots, crate::link_session_store::EXTENSION).len(),
        1,
        "the released session stored its link session"
    );

    let again = TREE.replace("return a + 1", "return a + 3");
    roots.edit(0, &again);
    let patched = build(&shared, &roots);
    assert_ne!(edited.0, patched.0, "the edit must publish a new image");
    assert_eq!(applied(), start + 2, "the edit after the release patches the restored base, not a whole-program compile");
    assert_equivalent_outputs(&patched, &fresh(&roots), "edit after a release vs a fresh compile");

    // The restored base keeps working: the next edit patches in memory, and the second release stores the new image.
    roots.edit(0, &TREE.replace("return a + 1", "return a + 4"));
    let next = build(&shared, &roots);
    assert_eq!(applied(), start + 3, "the edit after a restored patch patches in memory");
    release_session(&shared, &roots);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 5"));
    let last = build(&shared, &roots);
    assert_eq!(applied(), start + 4, "a second release and restore patch too");
    assert_ne!(next.0, last.0);
    assert_equivalent_outputs(&last, &fresh(&roots), "edit after a second release vs a fresh compile");
}

#[test]
fn edits_that_move_lines_or_change_strings_patch_the_restored_base() {
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    build(&shared, &roots);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    build(&shared, &roots);
    release_session(&shared, &roots);
    let start = applied();

    // A comment line added inside a body moves every later line (the line map), and a new literal needs the string
    // table's retained model, which is decoded from the restored image.
    let edited = TREE
        .replace("    var/x = a * 2\n", "    // a comment moves every later line\n    var/x = a * 2\n")
        .replace("\"two\"", "\"fresh literal\"");
    roots.edit(0, &edited);
    let patched = build(&shared, &roots);
    assert_eq!(applied(), start + 1, "moved lines and a new string patch the restored base");
    assert_equivalent_outputs(&patched, &fresh(&roots), "line and string edit after a release vs a fresh compile");
}

#[test]
fn lanes_with_different_declarations_build_on_their_own_stored_base() {
    // A compile root alternating between two lanes whose declarations differ: the full build of one lane replaces the
    // other's base, which is stored by its program text, and the other lane's next edit builds on it again.
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let lane_b = format!("{TREE}/datum/added\n    var/n = 3\n    proc/n2()\n        return n * 2\n");
    let body = |source: &str, value: &str| source.replace("return a + 1", &format!("return a + {value}"));
    build(&shared, &roots);
    roots.edit(0, &lane_b);
    build(&shared, &roots);
    for (step, source) in [body(TREE, "2"), body(&lane_b, "3"), body(TREE, "4"), lane_b.clone()].iter().enumerate() {
        let start = applied();
        roots.edit(0, source);
        let built = build(&shared, &roots);
        assert_eq!(applied(), start + 1, "lane switch {step} compiled the whole program");
        assert_equivalent_outputs(&built, &fresh(&roots), "lane switch vs a fresh compile");
    }
}

#[test]
fn a_declaration_edit_after_the_release_compiles_whole_and_is_correct() {
    let (roots, shared) = started();
    build(&shared, &roots);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    build(&shared, &roots);
    release_session(&shared, &roots);

    let edited = format!("{TREE}/datum/added\n    var/n = 3\n    proc/n2()\n        return n * 2\n");
    roots.edit(0, &edited);
    let built = build(&shared, &roots);
    assert_equivalent_outputs(&built, &fresh(&roots), "declaration edit after a release vs a fresh compile");
}

#[test]
fn a_damaged_or_foreign_spill_file_is_ignored() {
    let (roots, shared) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    build(&shared, &roots);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    build(&shared, &roots);
    release_session(&shared, &roots);
    let files = spill_files(&roots);
    assert_eq!(files.len(), 1);

    // One flipped byte in the image: the frame checks and the image digest refuse it, and the compile is whole and correct.
    let mut bytes = std::fs::read(&files[0]).unwrap();
    let last = bytes.len() - 100;
    bytes[last] ^= 0xff;
    std::fs::write(&files[0], &bytes).unwrap();
    let start = applied();
    roots.edit(0, &TREE.replace("return a + 1", "return a + 3"));
    let built = build(&shared, &roots);
    assert_eq!(applied(), start, "a damaged file never patches");
    assert_equivalent_outputs(&built, &fresh(&roots), "damaged spill vs a fresh compile");

    // Truncated and empty files are ignored the same way.
    release_session(&shared, &roots);
    for keep in [bytes.len() / 2, 0] {
        let files = spill_files(&roots);
        let whole = std::fs::read(&files[0]).unwrap();
        std::fs::write(&files[0], &whole[..keep.min(whole.len())]).unwrap();
        release_session(&shared, &roots);
        roots.edit(0, &TREE.replace("return a + 1", &format!("return a + {}", 10 + keep % 7)));
        let built = build(&shared, &roots);
        assert_equivalent_outputs(&built, &fresh(&roots), "truncated spill vs a fresh compile");
    }
}

#[test]
fn another_variants_file_is_not_this_variants_base() {
    let (roots, shared) = started();
    build(&shared, &roots);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    build(&shared, &roots);
    release_session(&shared, &roots);
    let files = spill_files(&roots);
    assert_eq!(files.len(), 1);
    let key = u128::from_str_radix(files[0].file_stem().unwrap().to_str().unwrap(), 16).unwrap();
    let directory = crate::variant_spill::directory(&roots.0.join("cache-0"));
    assert_eq!(crate::variant_spill::peek(&directory, key).map(|header| header.key), Some(key));
    // The same bytes under another variant's name are refused by the header's key.
    let other = key ^ 1;
    std::fs::copy(&files[0], directory.join(format!("{other:032x}.spill"))).unwrap();
    assert!(crate::variant_spill::peek(&directory, other).is_none());
    assert!(crate::variant_spill::read(&directory, other).is_err());
}

#[test]
fn a_retiring_daemon_and_the_idle_housekeeping_pass_store_the_base_before_they_drop_it() {
    let (roots, retiring) = started();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    build(&retiring, &roots);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    build(&retiring, &roots);
    // Retirement releases every idle session.
    assert!(retiring.release_for_retire());
    assert_eq!(spill_files(&roots).len(), 1, "a retiring daemon stores its patch base");
    // A real replacement has a new slot roster and cannot inherit an in-memory base.
    drop(retiring);
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().max_workers = 2;
    let start = applied();
    roots.edit(0, &TREE.replace("return a + 1", "return a + 3"));
    build(&shared, &roots);
    assert_eq!(applied(), start + 1, "the next daemon patches the stored base");

    // The idle pass: a session idle past the session limit is released whole (hard pressure, so the newest is not shielded).
    let mut retained = request(&roots, 0, false);
    retained.no_cache = false;
    let slot = shared.slot(retained.project.clone(), Some(&retained));
    *slot.last.lock().unwrap() = Instant::now() - Duration::from_secs(4000);
    drop(slot);
    std::fs::remove_dir_all(crate::variant_spill::directory(&roots.0.join("cache-0"))).unwrap();
    shared.housekeep(Instant::now(), true, true);
    assert_eq!(spill_files(&roots).len(), 1, "the idle pass stores the patch base of the session it releases");
}

/// A one-shot compile (`run_build`, what `--no-daemon` runs) with the disk cache: no daemon and no session survive it, yet the
/// next one-shot edit patches the base the earlier process stored, and its output is byte-identical to a fresh compile. A
/// declaration edit falls back to a whole compile (the stored base's program text differs).
#[test]
fn a_one_shot_edit_patches_the_base_an_earlier_one_shot_stored() {
    let roots = Roots::new();
    roots.edit(0, TREE);
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let one_shot = |roots: &Roots| {
        let mut request = request(roots, 0, false);
        request.no_cache = false;
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _binding = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build_keeping_patch_base(request).unwrap(), &destination)
    };
    let initial = one_shot(&roots);
    assert_eq!(spill_files(&roots).len(), 1, "the one-shot whole compile stored its patch base");
    let start = applied();

    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    let patched = one_shot(&roots);
    assert_ne!(initial.0, patched.0, "the edit must publish a new image");
    assert_eq!(applied(), start + 1, "a one-shot body edit patches the stored base, not a whole-program compile");
    let oracle = fresh(&roots);
    assert_eq!((&patched.1, &patched.2), (&oracle.1, &oracle.2), "one-shot patch vs a fresh compile: byte-identical");

    roots.edit(0, &TREE.replace("return a + 1", "return a + 3"));
    let again = one_shot(&roots);
    assert_eq!(applied(), start + 2, "the next one-shot patches the base the previous one-shot stored");
    let oracle = fresh(&roots);
    assert_eq!((&again.1, &again.2), (&oracle.1, &oracle.2), "second one-shot patch vs a fresh compile: byte-identical");

    // An added type (an appended proc would patch on the stored base's tree, `declaration_switch`).
    roots.edit(0, &format!("{}/datum/added_type\n    var/k = 2\n", TREE.replace("return a + 1", "return a + 3")));
    let whole = one_shot(&roots);
    assert_eq!(applied(), start + 2, "a declaration edit compiles whole");
    let oracle = fresh(&roots);
    assert_eq!((&whole.1, &whole.2), (&oracle.1, &oracle.2), "declaration edit vs a fresh compile: byte-identical");
    assert_eq!(spill_files(&roots).len(), 2, "the new program text's base is stored beside the first");

    // Back to the first declaration set with another body: the base stored for that text is restored and patched.
    roots.edit(0, &TREE.replace("return a + 1", "return a + 4"));
    let reverted = one_shot(&roots);
    assert_eq!(applied(), start + 3, "a revert to an earlier program text patches that text's stored base");
    let oracle = fresh(&roots);
    assert_eq!((&reverted.1, &reverted.2), (&oracle.1, &oracle.2), "revert vs a fresh compile: byte-identical");
}

/// A one-shot compile takes the patch-capable host by default: it stores its base and the next one-shot body edit patches
/// on it. `DMB_ONE_SHOT_PATCH_BASE=0` (and only `0`) takes the plain one-shot host.
#[test]
fn a_one_shot_compile_stores_and_patches_a_base_unless_opted_out() {
    use std::ffi::OsStr;
    assert!(crate::request_runner::one_shot_patch_base_enabled(None), "unset: on");
    assert!(crate::request_runner::one_shot_patch_base_enabled(Some(OsStr::new("1"))));
    assert!(!crate::request_runner::one_shot_patch_base_enabled(Some(OsStr::new("0"))), "0: the plain host");
    if std::env::var_os("DMB_ONE_SHOT_PATCH_BASE").is_some() {
        return; // the environment chose; the rest checks the default
    }
    let roots = Roots::new();
    roots.edit(0, TREE);
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let one_shot = |roots: &Roots| {
        let mut request = request(roots, 0, false);
        request.no_cache = false;
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _binding = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build(request).unwrap(), &destination)
    };
    one_shot(&roots);
    assert_eq!(spill_files(&roots).len(), 1, "the default one-shot compile stored its patch base");
    let start = applied();
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    let patched = one_shot(&roots);
    assert_eq!(applied(), start + 1, "the default one-shot body edit restored and patched the stored base");
    let oracle = fresh(&roots);
    assert_eq!((&patched.1, &patched.2), (&oracle.1, &oracle.2), "default one-shot patch vs a fresh compile");

    let plain = Roots::new();
    plain.edit(0, TREE);
    let mut request = request(&plain, 0, false);
    request.no_cache = false;
    let _binding = control::bind(control::Cancellation::default());
    crate::request_runner::run_build_plain_one_shot(request).unwrap();
    assert!(spill_files(&plain).is_empty(), "DMB_ONE_SHOT_PATCH_BASE=0 is the plain host: no patch base stored");
}

/// A renamed procedure that nothing calls, body unchanged: the program-text key (`SourceShape::text_key`) does not see the
/// name (the header line is in the body's span), so every base selection by that key matches. The output must still be the
/// fresh compile's, in a hot session, after a release (restored base) and in an opted-in one-shot compile.
#[test]
fn a_renamed_uncalled_procedure_never_reuses_the_old_name() {
    let (roots, shared) = started();
    let renamed = TREE.replace("/proc/second(a)", "/proc/second_renamed(a)");
    build(&shared, &roots);
    roots.edit(0, &renamed);
    let hot = build(&shared, &roots);
    assert_equivalent_bytes(&hot, &fresh(&roots), "hot session, renamed procedure");

    roots.edit(0, TREE);
    build(&shared, &roots);
    release_session(&shared, &roots);
    roots.edit(0, &renamed);
    let restored = build(&shared, &roots);
    assert_equivalent_bytes(&restored, &fresh(&roots), "restored base, renamed procedure");

    roots.edit(0, TREE);
    let one_shot = |roots: &Roots| {
        let mut request = request(roots, 0, false);
        request.no_cache = false;
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _binding = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build_keeping_patch_base(request).unwrap(), &destination)
    };
    one_shot(&roots);
    roots.edit(0, &TREE.replace("/proc/second(a)", "/proc/second_other(a)"));
    let shot = one_shot(&roots);
    assert_equivalent_bytes(&shot, &fresh(&roots), "one-shot, renamed procedure");
}

fn assert_equivalent_bytes(
    got: &(crate::publish::OutputPair, Vec<u8>, Vec<u8>),
    fresh: &(crate::publish::OutputPair, Vec<u8>, Vec<u8>),
    context: &str,
) {
    if got.1 != fresh.1 || got.2 != fresh.2 {
        assert_equivalent_outputs(got, fresh, context);
    }
}

/// A patched request publishes its startup capture: a session that began from a restored base (it never compiled the whole
/// program) recaptured every static-bearing body on each edit before, since only a whole compile published the startup store.
#[test]
fn a_session_on_a_restored_base_reuses_its_startup_capture_after_the_first_patch() {
    let (roots, shared) = started();
    let tree = format!("{TREE}/proc/counter()\n    var/static/calls = 0\n    calls += 1\n    return calls\n");
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let hits = || {
        let probe = request(&roots, 0, false);
        shared.slot(probe.project.clone(), Some(&probe)).lock_host().unwrap().startup_hits()
    };
    roots.edit(0, &tree);
    build(&shared, &roots);
    roots.edit(0, &tree.replace("return a + 1", "return a + 2"));
    build(&shared, &roots);
    release_session(&shared, &roots);
    let start = applied();
    // The first edit on the restored base captures every static-bearing body (the released session's store is gone).
    roots.edit(0, &tree.replace("return a + 1", "return a + 3"));
    let first = build(&shared, &roots);
    assert_eq!(applied(), start + 1, "the edit after the release patches the restored base");
    assert_equivalent_outputs(&first, &fresh(&roots), "first edit on the restored base vs a fresh compile");
    let before = hits();
    // The next edit finds the capture the patched request published.
    roots.edit(0, &tree.replace("return a + 1", "return a + 4"));
    let second = build(&shared, &roots);
    assert_eq!(applied(), start + 2, "the second edit patches in memory");
    assert!(hits() > before, "the second patch reuses the startup capture the first one published");
    assert_equivalent_outputs(&second, &fresh(&roots), "second edit on the restored base vs a fresh compile");
    // A changed startup input (the static's initial value) is captured again and still equals a fresh compile.
    roots.edit(0, &tree.replace("var/static/calls = 0", "var/static/calls = 5"));
    let restarted = build(&shared, &roots);
    assert_equivalent_outputs(&restarted, &fresh(&roots), "a changed static vs a fresh compile");
}

/// Two declaration sets that share a program-text key (a renamed procedure; the key leaves names out) each keep a stored base
/// of their own (`variant_spill::text_key` takes the declaration identity), so one-shot body edits of either patch. With one
/// file per text key, each set's whole compile overwrote the other's base, and the next edit of the other set restored that
/// base, decoded it, declined it ("the declarations differ") and compiled whole while holding it.
#[test]
fn declaration_sets_that_share_a_text_key_keep_a_stored_base_each() {
    let roots = Roots::new();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let one_shot = |roots: &Roots| {
        let mut request = request(roots, 0, false);
        request.no_cache = false;
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _binding = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build_keeping_patch_base(request).unwrap(), &destination)
    };
    let renamed = TREE.replace("/proc/second(a)", "/proc/second_renamed(a)");
    roots.edit(0, TREE);
    one_shot(&roots);
    roots.edit(0, &renamed);
    let start = applied();
    one_shot(&roots);
    assert_eq!(applied(), start, "the renamed set has no base of its own yet: a whole compile");
    assert_eq!(spill_files(&roots).len(), 2, "each declaration set's base has a file of its own");

    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    let original = one_shot(&roots);
    assert_eq!(applied(), start + 1, "a body edit of the first set patches its own stored base");
    let oracle = fresh(&roots);
    assert_eq!((&original.1, &original.2), (&oracle.1, &oracle.2), "first set's patch vs a fresh compile");

    roots.edit(0, &renamed.replace("return a + 1", "return a + 5"));
    let other = one_shot(&roots);
    assert_eq!(applied(), start + 2, "a body edit of the renamed set patches its own stored base");
    let oracle = fresh(&roots);
    assert_eq!((&other.1, &other.2), (&oracle.1, &oracle.2), "renamed set's patch vs a fresh compile");

    roots.edit(0, &TREE.replace("/proc/second(a)", "/proc/second_third(a)"));
    let third = one_shot(&roots);
    assert_eq!(applied(), start + 2, "a third declaration set with the same text key compiles whole");
    let oracle = fresh(&roots);
    assert_eq!((&third.1, &third.2), (&oracle.1, &oracle.2), "third set vs a fresh compile");
    assert_eq!(spill_files(&roots).len(), 3, "and stores its base beside the other two");
}

/// A stored base restored for a request whose admission then declines it (here a resource the base read changed) is
/// dropped before the whole compile runs instead of being held through it; the whole compile is still the fresh one, and
/// the base it stores serves the next body edit.
#[test]
fn a_restored_base_whose_admission_declines_is_released_and_the_next_edit_patches() {
    let roots = Roots::new();
    let applied = || crate::retained_output::applied(&roots.manifest(0));
    let one_shot = |roots: &Roots| {
        let mut request = request(roots, 0, false);
        request.no_cache = false;
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _binding = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build_keeping_patch_base(request).unwrap(), &destination)
    };
    // Two aliases with one content share one resource row: changing one of them is not a resource rename (the rows split),
    // so the restored base declines (`retained_output_resources.rs`).
    let asset = roots.0.join("root-0/asset.txt");
    let tree = format!("{TREE}/datum/holder/var/asset = 'asset.txt'\n/datum/holder/var/twin = 'twin.txt'\n");
    std::fs::write(&asset, "first").unwrap();
    std::fs::write(roots.0.join("root-0/twin.txt"), "first").unwrap();
    roots.edit(0, &tree);
    one_shot(&roots);
    let start = applied();
    let released = crate::composition::RetainedGeneration::released_declined_bases();

    std::fs::write(&asset, "second, longer").unwrap();
    roots.edit(0, &tree.replace("return a + 1", "return a + 2"));
    let whole = one_shot(&roots);
    assert_eq!(applied(), start, "a split shared resource declines the restored base: a whole compile");
    assert!(
        crate::composition::RetainedGeneration::released_declined_bases() > released,
        "the declined restored base was released before the whole compile"
    );
    let oracle = fresh(&roots);
    assert_eq!((&whole.1, &whole.2), (&oracle.1, &oracle.2), "whole compile after the release vs a fresh compile");

    roots.edit(0, &tree.replace("return a + 1", "return a + 3"));
    let patched = one_shot(&roots);
    assert_eq!(applied(), start + 1, "the next body edit patches the base the whole compile stored");
    let oracle = fresh(&roots);
    assert_eq!((&patched.1, &patched.2), (&oracle.1, &oracle.2), "patch after the release vs a fresh compile");
}

/// A CRLF checkout compiles to the bytes of its LF twin. Its untouched file holds a string initializer continued with a
/// backslash at the end of a line (which keeps the line break in the token); the edit adds an unrelated proc to another
/// file, so the second compile is a whole compile from the warm disk cache the first one left (stored prepared inputs,
/// tree, records). Before canonical line endings reached every stored text, that compile failed initializer classification
/// ("captured scalar expression failed parsing") when the stored text was CRLF.
#[test]
fn a_crlf_checkout_with_a_continued_string_initializer_compiles_to_its_lf_twin() {
    const UNTOUCHED: &str = "/datum/blob\n\tvar/name = \"fulminant\"\n\tvar/effect_desc = \"spores when \\\n\tit spreads onto a tile\"\n/proc/describe()\n\tvar/datum/blob/b = new\n\treturn b.effect_desc\n";
    let setup = |crlf: bool| {
        let roots = Roots::new();
        let root = roots.0.join("root-0");
        let line_ends = move |text: &str| if crlf { text.replace('\n', "\r\n") } else { text.to_owned() };
        std::fs::write(root.join("probe.dme"), line_ends("#include \"blob.dm\"\n#include \"probe.dm\"\n")).unwrap();
        std::fs::write(root.join("blob.dm"), line_ends(UNTOUCHED)).unwrap();
        roots.edit(0, &line_ends(TREE));
        (roots, line_ends)
    };
    let one_shot = |roots: &Roots| {
        let mut request = request(roots, 0, false);
        request.no_cache = false;
        let destination = request.artifact_directory.as_ref().unwrap().clone();
        let _binding = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build(request).unwrap(), &destination)
    };
    let (lf, lf_ends) = setup(false);
    let (crlf, crlf_ends) = setup(true);
    // An added type compiles whole (an appended proc would patch on the stored base's tree, `declaration_switch`).
    let added = format!("{TREE}/datum/added_type\n    var/k = 2\n");
    let mut images = Vec::new();
    for (roots, line_ends) in [(&lf, &lf_ends), (&crlf, &crlf_ends)] {
        let first = one_shot(roots);
        roots.edit(0, &line_ends(&added));
        let second = one_shot(roots);
        let oracle = fresh(roots);
        assert_eq!((&second.1, &second.2), (&oracle.1, &oracle.2), "whole compile from the warm cache vs a fresh compile");
        images.push((first.1, first.2, second.1, second.2));
    }
    assert!(images[0] == images[1], "the CRLF checkout's .dmb and .rsc differ from its LF twin's");
}

/// `build` for root `index` of `roots`, with root 0's cache (one cache root shared by every compile root, as on a machine).
fn build_root(shared: &Arc<Shared>, roots: &Roots, index: usize) -> (crate::publish::OutputPair, Vec<u8>, Vec<u8>) {
    let mut retained = request(roots, index, false);
    retained.no_cache = false;
    retained.cache_root = Some(roots.0.join("cache-0"));
    // Outputs inside the root and one pair store for the machine, as compile roots have them (a generated output is compared
    // relative to the project, or as it is outside it).
    retained.artifact_directory = Some(retained.project.parent().unwrap().to_path_buf());
    retained.output_store = Some(roots.0.join("store-shared"));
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
fn a_second_compile_roots_first_build_patches_the_base_another_root_stored() {
    // Several compile roots of one project (one per concurrent compile, tools/build/lib/compile_root.ts): a variant's stored base
    // is keyed by the manifest's name, not its directory, so a root's first build restores and patches the base another root
    // stored instead of compiling the whole program. Its output equals a fresh compile of that root.
    let (roots, shared) = started();
    roots.edit(1, TREE);
    // A project may include another `.dme` below its manifest (the game includes code/genesis_call.dme): the project directory
    // is the shallowest manifest's.
    for index in 0..2 {
        let directory = roots.manifest(index).parent().unwrap().to_path_buf();
        std::fs::create_dir_all(directory.join("sub")).unwrap();
        std::fs::write(directory.join("sub/inner.dme"), "/proc/inner()\n    return 1\n").unwrap();
        std::fs::write(directory.join("probe.dme"), "#include \"probe.dm\"\n#include \"sub/inner.dme\"\n").unwrap();
    }
    build_root(&shared, &roots, 0);
    roots.edit(0, &TREE.replace("return a + 1", "return a + 2"));
    build_root(&shared, &roots, 0);
    {
        let mut first = request(&roots, 0, false);
        first.no_cache = false;
        let slot = shared.slot(first.project.clone(), Some(&first));
        slot.lock_host().unwrap().spill_patch_bases();
    }
    assert_eq!(spill_files(&roots).len(), 1, "root 0 stored its patch base");
    let applied = || crate::retained_output::applied(&roots.manifest(1));
    let start = applied();
    roots.edit(1, &TREE.replace("return a + 1", "return a + 2").replace("var/x = a * 2", "var/x = a * 3"));
    let patched = build_root(&shared, &roots, 1);
    assert_eq!(applied(), start + 1, "root 1's first build patches root 0's stored base, not a whole-program compile");
    let oracle = request(&roots, 1, true);
    let destination = oracle.artifact_directory.as_ref().unwrap().clone();
    let fresh = {
        let _oracle = control::bind(control::Cancellation::default());
        published(crate::request_runner::run_build(oracle).unwrap(), &destination)
    };
    assert_equivalent_outputs(&patched, &fresh, "root 1 patched on root 0's base vs a fresh compile of root 1");
    // Root 0 is unaffected: its next edit still patches its own live base.
    let own = crate::retained_output::applied(&roots.manifest(0));
    roots.edit(0, &TREE.replace("return a + 1", "return a + 3"));
    build_root(&shared, &roots, 0);
    assert_eq!(crate::retained_output::applied(&roots.manifest(0)), own + 1);
}

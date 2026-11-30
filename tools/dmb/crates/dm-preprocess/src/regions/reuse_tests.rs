use super::*;
use std::sync::Mutex;

struct Prepared {
    files: BTreeMap<PathBuf, Arc<prepared_source::PreparedSource>>,
    revision: u64,
    /// Every revision's changed files, as a query database keeps them.
    log: Arc<Vec<(u64, BTreeSet<PathBuf>)>>,
    report: bool,
}
impl Prepared {
    /// Unchanged text keeps the previous request's preparation, as a retaining provider does.
    fn new(files: &[(&str, &str)], previous: Option<&Prepared>) -> Self {
        let files: BTreeMap<_, _> = files
            .iter()
            .map(|(path, text)| {
                let path = PathBuf::from(path);
                let kept = previous
                    .and_then(|previous| previous.files.get(&path))
                    .filter(|kept| kept.original().as_str() == *text)
                    .cloned();
                let prepared = kept.unwrap_or_else(|| {
                    Arc::new(prepared_source::PreparedSource::from_text(
                        crate::SourceText::from(*text),
                    ))
                });
                (path, prepared)
            })
            .collect();
        let (revision, log) = match previous {
            None => (1, Arc::new(Vec::new())),
            Some(previous) => {
                let mut changed = BTreeSet::new();
                for (path, now) in &files {
                    let same = previous
                        .files
                        .get(path)
                        .is_some_and(|before| Arc::ptr_eq(before, now));
                    if !same {
                        changed.insert(path.clone());
                    }
                }
                for path in previous.files.keys() {
                    if !files.contains_key(path) {
                        changed.insert(path.clone());
                    }
                }
                let mut log = previous.log.as_ref().clone();
                log.push((previous.revision + 1, changed));
                (previous.revision + 1, Arc::new(log))
            }
        };
        Self {
            files,
            revision,
            log,
            report: true,
        }
    }
    /// The same inputs, but a provider that cannot say what changed.
    fn silent(&self) -> Self {
        Self {
            files: self.files.clone(),
            revision: self.revision,
            log: Arc::clone(&self.log),
            report: false,
        }
    }
}
impl SourceProvider for Prepared {
    fn read(&self, path: &Path) -> Result<String, String> {
        self.files
            .get(path)
            .map(|prepared| prepared.original().as_str().to_string())
            .ok_or_else(|| "missing".into())
    }
    fn prepared_source(&self, path: &Path) -> Option<Arc<prepared_source::PreparedSource>> {
        self.files.get(path).cloned()
    }
    fn revision(&self) -> Option<u64> {
        self.report.then_some(self.revision)
    }
    fn changes_since(&self, revision: u64) -> Option<Arc<BTreeSet<PathBuf>>> {
        if !self.report {
            return None;
        }
        let mut changed = BTreeSet::new();
        for (at, paths) in self.log.iter() {
            if *at > revision {
                changed.extend(paths.iter().cloned());
            }
        }
        Some(Arc::new(changed))
    }
}
#[derive(Default)]
struct Memo {
    inputs: ExpansionInputs,
    records: Mutex<BTreeMap<u128, Vec<Arc<ExpansionRecord>>>>,
}
impl ExpansionMemo for Memo {
    fn input_admissions(&self) -> Option<&ExpansionInputs> {
        Some(&self.inputs)
    }
    fn candidates(&self, key: u128) -> Vec<Arc<ExpansionRecord>> {
        self.records.lock().unwrap().get(&key).cloned().unwrap_or_default()
    }
    fn insert(&self, record: Arc<ExpansionRecord>) {
        self.records.lock().unwrap().entry(record.key()).or_default().push(record);
    }
}

const MANIFEST: &str =
    "#define N 3\n#include \"a.dm\"\n#include \"dir/b.dm\"\n#include \"c.dm\"\n#include \"tail.dm\"\n";
const A: &str = "/proc/a()\n    return N\n";
const B: &str = "#define LOCAL 5\n/proc/b()\n    return LOCAL\n#include \"b_child.dm\"\n/proc/b_after()\n    return N\n#undef LOCAL\n";
const B_CHILD: &str = "/proc/b_child()\n    return LOCAL\n";
const C: &str = "#ifdef N\n/proc/c()\n    return 1\n#else\n/proc/c()\n    return 2\n#endif\n";
const TAIL: &str = "/proc/tail()\n    return N + 1\n/datum/tail_type\n    var/v = N\n";

fn world<'a>(
    manifest: &'a str,
    a: &'a str,
    b: &'a str,
    b_child: &'a str,
    c: &'a str,
    tail: &'a str,
) -> Vec<(&'static str, &'a str)> {
    vec![
        ("project.dme", manifest),
        ("a.dm", a),
        ("dir/b.dm", b),
        ("dir/b_child.dm", b_child),
        ("c.dm", c),
        ("tail.dm", tail),
        ("d.dm", "/proc/d()\n    return N * 2\n"),
        ("r.dm", "#pragma multiple\n/proc/r()\n    return N\n"),
    ]
}
fn defaults<'a>() -> Vec<(&'static str, &'a str)> {
    world(MANIFEST, A, B, B_CHILD, C, TAIL)
}
fn full(provider: &Prepared, memo: &Memo) -> (DirectivePlan, ExpandedRegions) {
    let plan = plan_regions_with_memo(Path::new("project.dme"), provider, &BTreeMap::new(), memo);
    assert!(plan.diagnostics.is_empty(), "{:?}", plan.diagnostics);
    let expanded = expand_regions_text_with_memo(&plan, 2, memo);
    (plan, expanded)
}
struct Step {
    plan: DirectivePlan,
    expanded: ExpandedRegions,
    provider: Prepared,
    reuse: PlanReuse,
    /// What the ordered pass alone reused (it runs when nothing says what changed).
    walked: PlanReuse,
    expansion: Option<ExpansionReuse>,
}
/// One request: the incremental plan and expansion against the previous step, each proven equal
/// to a full pass over the same files.
fn request(previous: &Step, files: &[(&str, &str)], memo: &Memo) -> Step {
    let provider = Prepared::new(files, Some(&previous.provider));
    let (full_plan, full_expanded) = full(&provider, memo);
    // The ordered pass alone (a provider that cannot say what changed), then the patch.
    let silent = provider.silent();
    let (walked, walked_reuse) = plan_regions_incremental(
        Path::new("project.dme"),
        &silent,
        &BTreeMap::new(),
        Some(memo),
        Some(&previous.plan),
    );
    plans_equal(&walked, &full_plan).unwrap_or_else(|why| panic!("walked plan {why}"));
    assert_eq!(walked_reuse.replanned, 0);
    let (plan, reuse) = plan_regions_incremental(
        Path::new("project.dme"),
        &provider,
        &BTreeMap::new(),
        Some(memo),
        Some(&previous.plan),
    );
    plans_equal(&plan, &full_plan).unwrap_or_else(|why| panic!("plan {why}"));
    let executor = dm_exec::BuildExecutor::new(2).unwrap();
    let reusing =
        expand_regions_reusing(&previous.expanded, &plan, &reuse, memo, &executor);
    let expansion = reusing.as_ref().map(|(_, stats)| *stats);
    let expanded = match reusing {
        Some((expanded, _)) => {
            expansions_equal(&expanded, &full_expanded)
                .unwrap_or_else(|why| panic!("expansion {why}"));
            assert_carried(&expanded, &previous.expanded);
            expanded
        }
        None => full_expanded,
    };
    Step {
        plan,
        expanded,
        provider,
        reuse,
        walked: walked_reuse,
        expansion,
    }
}
/// The reusing expansion's claim (`ExpandedRegions::carried`) holds: each run's bytes are the previous text's bytes, and its
/// receipts are the previous receipts (same records, spans shifted by the run's move); runs are ascending and disjoint.
fn assert_carried(expanded: &ExpandedRegions, previous: &ExpandedRegions) {
    let carried = expanded.carried.as_deref().expect("a reusing expansion says what it carried");
    assert!(carried.describes(&expanded.text, &previous.text.downgrade()));
    let mut end = 0;
    for run in &carried.runs {
        assert!(run.start >= end, "runs are ascending and disjoint");
        end = run.start + run.len;
        assert_eq!(
            &expanded.text[run.start..run.start + run.len],
            &previous.text[run.previous_start..run.previous_start + run.len]
        );
        for (offset, index) in (run.receipts.0..run.receipts.1).enumerate() {
            let (now, was) = (&expanded.receipts[index], &previous.receipts[run.previous_receipt + offset]);
            assert!(Arc::ptr_eq(now.record(), was.record()));
            assert_eq!(now.output_span().start - run.start, was.output_span().start - run.previous_start);
            assert_eq!(now.output_span().end - now.output_span().start, was.output_span().end - was.output_span().start);
            assert!(now.output_span().end <= run.start + run.len);
        }
        assert_eq!(CarriedText::previous_offset(run, run.start), run.previous_start);
        if run.len > 0 {
            assert_eq!(carried.run_holding(run.start, run.len), Some(run));
        }
    }
    // A claim about other storage does not describe this text.
    let copy = crate::SourceText::from(expanded.text.as_str().to_owned());
    assert!(!carried.describes(&copy, &previous.text.downgrade()));
}
fn first(files: &[(&str, &str)], memo: &Memo) -> Step {
    let provider = Prepared::new(files, None);
    let (plan, expanded) = full(&provider, memo);
    let (again, reuse) = plan_regions_incremental(
        Path::new("project.dme"),
        &provider,
        &BTreeMap::new(),
        Some(memo),
        None,
    );
    plans_equal(&again, &plan).unwrap();
    assert_eq!(reuse.subtrees, 0);
    Step {
        plan,
        expanded,
        provider,
        reuse,
        walked: PlanReuse::default(),
        expansion: None,
    }
}

#[test]
fn leaf_edit_adopts_every_other_subtree_and_equals_the_full_pass() {
    let memo = Memo::default();
    let zero = first(&defaults(), &memo);
    let one = request(
        &zero,
        &world(MANIFEST, "/proc/a()\n    return N + 9\n", B, B_CHILD, C, TAIL),
        &memo,
    );
    // The ordered pass adopts the other three children of the manifest whole; only a.dm ran again.
    assert_eq!(one.walked.subtrees, 3, "{:?}", one.walked);
    // With the change log only a.dm is planned again: the rest of the plan is the previous one.
    assert_eq!(one.reuse.replanned, 1, "{:?}", one.reuse);
    assert!(one.reuse.copied_regions >= 7, "{:?}", one.reuse);
    // The manifest's own regions, between its includes, equal the previous plan's.
    assert!(one.walked.matched_regions >= 5, "{:?}", one.walked);
    let stats = one.expansion.expect("expansion reuses the copied regions");
    // Only the edited file's region is expanded again.
    assert_eq!(stats.expanded, 1, "{stats:?}");
    // The same edit again: the subtree is a record of the previous request now.
    let two = request(
        &one,
        &world(MANIFEST, "/proc/a()\n    return N + 10\n", B, B_CHILD, C, TAIL),
        &memo,
    );
    assert_eq!(two.walked.subtrees, 3);
    assert_eq!(two.reuse.replanned, 1);
}

#[test]
fn edits_inside_files_with_directives_and_nested_includes_stay_equal() {
    let memo = Memo::default();
    let mut step = first(&defaults(), &memo);
    let edits: Vec<(&str, Vec<(&str, &str)>)> = vec![
        ("nested child", world(MANIFEST, A, B, "/proc/b_child()\n    return LOCAL + 1\n", C, TAIL)),
        (
            "parent text after its define",
            world(
                MANIFEST,
                A,
                "#define LOCAL 5\n/proc/b()\n    return LOCAL * 2\n#include \"b_child.dm\"\n/proc/b_after()\n    return N\n#undef LOCAL\n",
                "/proc/b_child()\n    return LOCAL + 1\n",
                C,
                TAIL,
            ),
        ),
        (
            "a line above the define moves its definition site",
            world(
                MANIFEST,
                A,
                "// moved\n#define LOCAL 5\n/proc/b()\n    return LOCAL * 2\n#include \"b_child.dm\"\n/proc/b_after()\n    return N\n#undef LOCAL\n",
                "/proc/b_child()\n    return LOCAL + 1\n",
                C,
                TAIL,
            ),
        ),
        (
            "conditional flips",
            world(
                MANIFEST,
                A,
                "// moved\n#define LOCAL 5\n/proc/b()\n    return LOCAL * 2\n#include \"b_child.dm\"\n/proc/b_after()\n    return N\n#undef LOCAL\n",
                "/proc/b_child()\n    return LOCAL + 1\n",
                "#ifndef N\n/proc/c()\n    return 1\n#else\n/proc/c()\n    return 2\n#endif\n",
                TAIL,
            ),
        ),
    ];
    for (label, files) in edits {
        step = request(&step, &files, &memo);
        assert!(
            step.walked.subtrees > 0 || step.reuse.replanned > 0,
            "{label}: {:?} {:?}",
            step.walked,
            step.reuse
        );
    }
}

#[test]
fn manifest_changes_renumber_adopted_subtrees_or_decline_them() {
    let memo = Memo::default();
    let zero = first(&defaults(), &memo);
    // A define in the manifest changes the state every later subtree starts from.
    let redefined = request(
        &zero,
        &world(
            "#define N 4\n#include \"a.dm\"\n#include \"dir/b.dm\"\n#include \"c.dm\"\n#include \"tail.dm\"\n",
            A,
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
    // Only c.dm reads N in a directive; the other subtrees are adopted with the new binding carried into them.
    assert_eq!(redefined.walked.subtrees, 3, "{:?}", redefined.walked);
    assert_eq!(redefined.walked.rebased_subtrees, 3, "{:?}", redefined.walked);
    assert_eq!(redefined.reuse.replanned, 0, "the manifest changed: no patch");
    // A new include in the middle moves every later subtree; they are adopted renumbered.
    let inserted = request(
        &zero,
        &world(
            "#define N 3\n#include \"a.dm\"\n#include \"d.dm\"\n#include \"dir/b.dm\"\n#include \"c.dm\"\n#include \"tail.dm\"\n",
            A,
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
    assert!(inserted.walked.subtrees >= 3, "{:?}", inserted.walked);
    assert!(
        inserted
            .walked
            .regions
            .iter()
            .enumerate()
            .any(|(now, was)| was.is_some_and(|was| was != now)),
        "some copied region moved to another index"
    );
    // Removing it again, reordering, and a repeated include of a `#pragma multiple` file.
    let removed = request(&inserted, &defaults(), &memo);
    assert!(removed.walked.subtrees >= 3);
    let reordered = request(
        &removed,
        &world(
            "#define N 3\n#include \"c.dm\"\n#include \"a.dm\"\n#include \"dir/b.dm\"\n#include \"tail.dm\"\n",
            A,
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
    let repeated = request(
        &reordered,
        &world(
            "#define N 3\n#include \"c.dm\"\n#include \"r.dm\"\n#include \"a.dm\"\n#include \"r.dm\"\n#include \"dir/b.dm\"\n#include \"tail.dm\"\n",
            A,
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
    let _ = request(
        &repeated,
        &world(
            "#define N 3\n#include \"c.dm\"\n#include \"r.dm\"\n#include \"a.dm\"\n#include \"r.dm\"\n#include \"dir/b.dm\"\n#include \"tail.dm\"\n",
            "/proc/a()\n    return N + 5\n",
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
}

#[test]
fn a_file_included_twice_is_include_once_and_follows_the_first_visit() {
    let memo = Memo::default();
    let twice = |a: &'static str| {
        world(
            "#define N 3\n#include \"a.dm\"\n#include \"c.dm\"\n#include \"a.dm\"\n#include \"tail.dm\"\n",
            a,
            B,
            B_CHILD,
            C,
            TAIL,
        )
    };
    let zero = first(&twice(A), &memo);
    let edited = request(&zero, &twice("/proc/a()\n    return N + 2\n"), &memo);
    assert!(edited.walked.subtrees >= 2 || edited.reuse.replanned > 0);
    // Dropping the first include moves the real visit to the second one.
    let moved = request(
        &edited,
        &world(
            "#define N 3\n#include \"c.dm\"\n#include \"a.dm\"\n#include \"tail.dm\"\n",
            "/proc/a()\n    return N + 2\n",
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
    let _ = moved;
}

#[test]
fn a_changed_manifest_line_before_an_adopted_subtree_keeps_the_cursors_exact() {
    // Include-return and end-of-file cursors carry absolute ordered-item positions: they must be
    // renumbered with the subtree, which `plans_equal` checks through the occurrence dump.
    let memo = Memo::default();
    let zero = first(&defaults(), &memo);
    let shifted = request(
        &zero,
        &world(
            "#define N 3\n/* a comment line */\n#include \"a.dm\"\n#include \"d.dm\"\n#include \"dir/b.dm\"\n#include \"c.dm\"\n#include \"tail.dm\"\n",
            A,
            B,
            B_CHILD,
            C,
            TAIL,
        ),
        &memo,
    );
    assert!(shifted.walked.subtrees >= 3);
    assert!(shifted.expansion.is_some());
}

#[test]
fn a_define_edit_reruns_only_the_subtrees_whose_directives_read_it() {
    let memo = Memo::default();
    // The nested child reads N in a directive: its parent b.dm must run again with it; a.dm and tail.dm only use N in
    // text and are adopted with the new binding (their expansion proves it by the macros it reads).
    let child = "#if N > 3\n/proc/b_child()\n    return LOCAL\n#else\n/proc/b_child()\n    return 0\n#endif\n";
    let zero = first(&world(MANIFEST, A, B, child, C, TAIL), &memo);
    let edited = request(
        &zero,
        &world(&MANIFEST.replace("#define N 3", "#define N 4"), A, B, child, C, TAIL),
        &memo,
    );
    assert_eq!(edited.walked.subtrees, 2, "{:?}", edited.walked);
    assert_eq!(edited.walked.rebased_subtrees, 2, "{:?}", edited.walked);
    // An edit back, and an unrelated define added after the includes: equal to a full pass every time.
    let back = request(&edited, &world(MANIFEST, A, B, child, C, TAIL), &memo);
    assert_eq!(back.walked.subtrees, 2, "{:?}", back.walked);
    // A define above N moves N's definition site, which the subtrees reading N see: they run again.
    let added = request(&back, &world(&format!("#define UNUSED 1\n{MANIFEST}"), A, B, child, C, TAIL), &memo);
    assert_eq!(added.walked.subtrees, 2, "{:?}", added.walked);
}

#[test]
fn a_new_macro_used_in_adopted_text_expands_that_text_again() {
    let memo = Memo::default();
    // a.dm names LATE in code; the manifest then defines it. a.dm's directives never read LATE, so the subtree is adopted
    // under the new binding, but its expansion read LATE (absent) and must be expanded again; c.dm's need not be.
    let a = "/proc/a()\n    return LATE\n";
    let zero = first(&world(MANIFEST, a, B, B_CHILD, C, TAIL), &memo);
    let defined = request(&zero, &world(&format!("#define LATE 7\n{MANIFEST}"), a, B, B_CHILD, C, TAIL), &memo);
    assert!(defined.walked.rebased_subtrees >= 1, "{:?}", defined.walked);
    let stats = defined.expansion.expect("expansion reuses what it can");
    assert!(stats.expanded >= 1, "{stats:?}");
}

#[test]
fn a_plan_of_other_defines_is_a_base_for_the_ordered_pass_and_never_for_the_patch() {
    let memo = Memo::default();
    let zero = first(&defaults(), &memo);
    // Same files, one more define (a unit-test world beside the game world): only c.dm reads N in a directive, and the
    // new define is read by nothing, so every subtree but the manifest's own lines is adopted.
    let provider = Prepared::new(&defaults(), Some(&zero.provider));
    let defines: BTreeMap<String, String> = [("UNIT_TESTS".to_string(), "1".to_string())].into();
    let full = plan_regions_with_memo(Path::new("project.dme"), &provider, &defines, &memo);
    let (plan, reuse) =
        plan_regions_incremental(Path::new("project.dme"), &provider, &defines, Some(&memo), Some(&zero.plan));
    plans_equal(&plan, &full).unwrap_or_else(|why| panic!("plan {why}"));
    assert_eq!(reuse.replanned, 0, "no changed file, but other defines: never the patch");
    assert_eq!(reuse.subtrees, 4, "{reuse:?}");
    assert_eq!(reuse.rebased_subtrees, 4, "{reuse:?}");
    assert_eq!(plan.defines, defines);
}

/// A stored plan (`plan_codec`) is the previous plan of a new process: other preparations of the same texts restore it whole,
/// the ordered pass adopts its subtrees and equals a full pass, a changed file is left out and planned again, and bytes that do
/// not decode are declined.
#[test]
fn a_stored_plan_restores_as_the_previous_plan_of_a_new_process() {
    let project = Path::new("project.dme");
    let memo = Memo::default();
    let first = Prepared::new(&defaults(), None);
    let (plan, _) = full(&first, &memo);
    let bytes = encode_plan(&plan, 7).unwrap();
    assert_eq!(stored_plan_header(&bytes), Some((7, plan_digest(&plan))));
    // A new process: its own preparations of the same texts, and nothing says what changed.
    let fresh = Prepared::new(&defaults(), None).silent();
    let RestoredPlan { plan: restored, changed, stats } = restore_plan(&bytes, &fresh).unwrap();
    assert_eq!((stats.files, stats.stale_files, stats.stale_regions), (plan.source_texts.len(), 0, 0));
    assert!(changed.is_empty());
    plans_equal(&restored, &plan).unwrap();
    assert_eq!(plan_digest(&restored), plan_digest(&plan));
    assert_eq!(encode_plan(&restored, 7).unwrap(), bytes, "a restored plan encodes to the same bytes");
    let (walked, reuse) = plan_regions_incremental(project, &fresh, &BTreeMap::new(), Some(&memo), Some(&restored));
    plans_equal(&walked, &full(&fresh, &memo).0).unwrap();
    assert!(reuse.subtrees >= 4, "{reuse:?}");
    assert_eq!(reuse.declined.files, 0, "{reuse:?}");
    // Nothing changed: the patch is the restored plan itself.
    let (patched, reuse) = plan_regions_after(project, &fresh, &BTreeMap::new(), Some(&memo), &restored, &changed);
    plans_equal(&patched, &plan).unwrap();
    assert_eq!(reuse.copied_regions, plan.regions.len(), "{reuse:?}");
    // A body edit in one file: that file is stale, its subtree is planned again, the result is the full plan.
    let edited_tail = "/proc/tail()\n    return N + 2\n/datum/tail_type\n    var/v = N\n";
    let edited = Prepared::new(&world(MANIFEST, A, B, B_CHILD, C, edited_tail), None).silent();
    let RestoredPlan { plan: restored, changed, stats } = restore_plan(&bytes, &edited).unwrap();
    assert_eq!(stats.stale_files, 1);
    assert!(stats.stale_regions >= 1);
    assert_eq!(changed, BTreeSet::from([PathBuf::from("tail.dm")]));
    assert!(!restored.source_texts.contains_key(Path::new("tail.dm")));
    let edited_full = full(&edited, &memo).0;
    let (walked, reuse) = plan_regions_incremental(project, &edited, &BTreeMap::new(), Some(&memo), Some(&restored));
    plans_equal(&walked, &edited_full).unwrap();
    assert_eq!(reuse.declined.files, 1, "{reuse:?}");
    assert!(reuse.subtrees >= 3, "{reuse:?}");
    // The patch plans the changed file's subtree again and keeps the rest.
    let (patched, reuse) = plan_regions_after(project, &edited, &BTreeMap::new(), Some(&memo), &restored, &changed);
    plans_equal(&patched, &edited_full).unwrap();
    assert_eq!(reuse.replanned, 1, "{reuse:?}");
    // A define changed in a nested file: the subtrees after it see another state, and the result is still the full plan.
    let edited_b = B.replace("#define LOCAL 5", "#define LOCAL 6");
    let edited = Prepared::new(&world(MANIFEST, A, &edited_b, B_CHILD, C, TAIL), None).silent();
    let RestoredPlan { plan: restored, changed, .. } = restore_plan(&bytes, &edited).unwrap();
    let edited_full = full(&edited, &memo).0;
    let (walked, _) = plan_regions_incremental(project, &edited, &BTreeMap::new(), Some(&memo), Some(&restored));
    plans_equal(&walked, &edited_full).unwrap();
    let (patched, _) = plan_regions_after(project, &edited, &BTreeMap::new(), Some(&memo), &restored, &changed);
    plans_equal(&patched, &edited_full).unwrap();
    // The manifest changed: no patch (the changed file is the root); the ordered pass gives the full plan.
    let manifest = MANIFEST.replace("#define N 3", "#define N 4");
    let edited = Prepared::new(&world(&manifest, A, B, B_CHILD, C, TAIL), None).silent();
    let RestoredPlan { plan: restored, changed, .. } = restore_plan(&bytes, &edited).unwrap();
    let (patched, reuse) = plan_regions_after(project, &edited, &BTreeMap::new(), Some(&memo), &restored, &changed);
    plans_equal(&patched, &full(&edited, &memo).0).unwrap();
    assert_eq!(reuse.replanned, 0, "{reuse:?}");
    // Bytes that are not a whole stored plan are declined.
    assert!(restore_plan(&bytes[..bytes.len() / 2], &fresh).is_err());
    assert!(restore_plan(b"not a plan", &fresh).is_err());
    assert_eq!(stored_plan_header(b"short"), None);
    // The key names the project and the defines.
    let defines = BTreeMap::from([("X".to_string(), "1".to_string())]);
    assert_ne!(stored_plan_key(project, &BTreeMap::new()), stored_plan_key(project, &defines));
    assert_ne!(stored_plan_key(project, &BTreeMap::new()), stored_plan_key(Path::new("other.dme"), &BTreeMap::new()));
}

/// A provider that prepares every file but one, which it only reads (a file outside the request's prepared inputs).
struct Partly<'a>(&'a Prepared, &'a str);
impl SourceProvider for Partly<'_> {
    fn read(&self, path: &Path) -> Result<String, String> {
        self.0.read(path)
    }
    fn prepared_source(&self, path: &Path) -> Option<Arc<prepared_source::PreparedSource>> {
        (path != Path::new(self.1)).then(|| self.0.prepared_source(path)).flatten()
    }
}

/// A file the provider only reads (no prepared source) counts as changed: its subtree is planned again from its text.
#[test]
fn a_stored_plan_patches_a_file_the_provider_only_reads() {
    let project = Path::new("project.dme");
    let memo = Memo::default();
    let first = Prepared::new(&defaults(), None);
    let (plan, _) = full(&first, &memo);
    let bytes = encode_plan(&plan, 1).unwrap();
    for unprepared in ["dir/b_child.dm", "dir/b.dm", "tail.dm", "project.dme"] {
        let fresh = Prepared::new(&defaults(), None).silent();
        let partly = Partly(&fresh, unprepared);
        let RestoredPlan { plan: restored, changed, .. } = restore_plan(&bytes, &partly).unwrap();
        assert_eq!(changed, BTreeSet::from([PathBuf::from(unprepared)]));
        let full_plan = plan_regions_with_memo(project, &partly, &BTreeMap::new(), &memo);
        let (patched, _) = plan_regions_after(project, &partly, &BTreeMap::new(), Some(&memo), &restored, &changed);
        plans_equal(&patched, &full_plan).unwrap_or_else(|why| panic!("{unprepared}: {why}"));
    }
}

//! The change-set splice must produce exactly the fresh constructor's tree for
//! added, removed and changed member rows, including inherited chains, typed
//! arrays, parent_type parents and chained edits; other edits must decline.
use crate::frontend::{build_with_executor_and_semantic_state, FrontendConfig, RetainedSemanticTree};
use std::{collections::BTreeMap, path::Path};

struct Source(String);
impl dm_preprocess::SourceProvider for Source {
    fn read(&self, _: &Path) -> Result<String, String> {
        Ok(self.0.clone())
    }
}
fn frontend(state: &mut RetainedSemanticTree, source: &str) -> crate::frontend::ColdFrontend {
    let executor = dm_exec::BuildExecutor::new(1).unwrap();
    build_with_executor_and_semantic_state(
        Path::new("splice.dme"),
        &Source(source.to_string()),
        &BTreeMap::new(),
        FrontendConfig {
            workers: 1,
            engine: None,
            observer: None,
        },
        None,
        &executor,
        Some(state),
    )
    .unwrap()
}
fn same_as_fresh(spliced: &crate::SemanticTree, source: &str) {
    let fresh = frontend(&mut RetainedSemanticTree::new(), source);
    let fresh = &fresh.snapshot.tree;
    assert_eq!(spliced.identity(), fresh.identity(), "identity for {source}");
    // Declaration order, members, owner rosters, selectors and targets, by declaration position (slots may differ).
    assert_eq!(
        crate::metadata_update::splice::first_difference(spliced, fresh),
        None
    );
}

const BASE: &str = "/datum/item_a\n/datum/item_b\n/datum/base\n    var/value = 7\n    var/datum/item_a/typed = null\n    var/list/datum/item_a/values[2]\n    proc/result()\n        return value\n    proc/helper()\n        return 1\n/datum/base/child\n    var/own = 2\n    value = 3\n    result()\n        return own\n/datum/other\n    parent_type = /datum/base\n    values = list(1)\n/proc/probe()\n    return 1\n";

#[test]
fn splice_matches_fresh_for_each_member_edit_and_revert() {
    let edits: Vec<(&str, String)> = vec![
        ("new var", BASE.replace("    var/own = 2\n", "    var/extra = 5\n    var/own = 2\n")),
        ("new inherited proc", format!("{BASE}/datum/base/proc/added()\n    return 3\n")),
        ("new override", format!("{BASE}/datum/base/child/helper()\n    return own\n")),
        ("override in parent_type child", format!("{BASE}/datum/other/result()\n    return 9\n")),
        ("removed proc", BASE.replace("    proc/helper()\n        return 1\n", "")),
        ("removed var", BASE.replace("    var/own = 2\n", "").replace("        return own\n", "        return 2\n")),
        ("removed override", BASE.replace("    result()\n        return own\n", "")),
        ("typed array change", BASE.replace("var/list/datum/item_a/values[2]", "var/list/datum/item_b/values[4]")),
        ("default", BASE.replace("var/value = 7", "var/value = 8")),
    ];
    for (label, edited) in edits {
        let mut state = RetainedSemanticTree::new();
        frontend(&mut state, BASE);
        let changed = frontend(&mut state, &edited);
        same_as_fresh(&changed.snapshot.tree, &edited);
        let reverted = frontend(&mut state, BASE);
        same_as_fresh(&reverted.snapshot.tree, BASE);
        if !matches!(label, "default" | "typed array change") {
            assert!(state.splices() >= 1, "{label} must take the splice");
        }
    }
}

#[test]
fn chained_splices_match_fresh() {
    let mut state = RetainedSemanticTree::new();
    frontend(&mut state, BASE);
    let mut source = BASE.to_string();
    for (before, after) in [
        ("    var/own = 2\n", "    var/extra = 5\n    var/own = 2\n"),
        ("/proc/probe()", "/datum/base/child/helper()\n    return extra\n/proc/probe()"),
        ("    proc/helper()\n        return 1\n", "    proc/helper()\n        return 1\n    proc/more()\n        return 4\n"),
        ("/datum/base/child/helper()\n    return extra\n", ""),
    ] {
        source = source.replacen(before, after, 1);
        let changed = frontend(&mut state, &source);
        same_as_fresh(&changed.snapshot.tree, &source);
    }
    assert!(state.splices() >= 3);
}

#[test]
fn new_and_removed_types_splice_and_match_fresh() {
    let edits = [
        format!("{BASE}/datum/fresh_type
    var/x = 1
"),
        BASE.replace("/datum/other
", "/datum/inserted
    var/y = 2
/datum/other
"),
        format!("{BASE}/datum/base/child/grand/proc/deep()
    return 1
"),
        format!("{BASE}/datum/explicit
    parent_type = /datum/base/child
    own = 9
"),
        BASE.replace("/datum/item_b
", ""),
    ];
    for edited in edits {
        let mut state = RetainedSemanticTree::new();
        frontend(&mut state, BASE);
        let before = state.splices();
        let changed = frontend(&mut state, &edited);
        same_as_fresh(&changed.snapshot.tree, &edited);
        assert!(state.splices() > before, "type edit must splice: {edited}");
        let reverted = frontend(&mut state, BASE);
        same_as_fresh(&reverted.snapshot.tree, BASE);
    }
}

#[test]
fn reparenting_an_existing_type_declines_to_the_full_constructor() {
    let edited = BASE.replace(
        "/datum/other
    parent_type = /datum/base",
        "/datum/other
    parent_type = /datum/base/child",
    );
    let mut state = RetainedSemanticTree::new();
    frontend(&mut state, BASE);
    let before = state.splices();
    let changed = frontend(&mut state, &edited);
    same_as_fresh(&changed.snapshot.tree, &edited);
    assert_eq!(state.splices(), before);
}

#[test]
fn numeric_default_edit_is_reported_relative_to_the_previous_tree() {
    let mut state = RetainedSemanticTree::new();
    let first = frontend(&mut state, BASE);
    let edited = BASE.replace("var/value = 7", "var/value = 9");
    let changed = frontend(&mut state, &edited);
    let edits = changed.snapshot.tree.default_edits().expect("pure numeric default edit");
    assert_eq!(edits.from_identity, first.snapshot.tree.identity());
    assert_eq!(edits.edits.len(), 1);
    assert_eq!(edits.edits[0].new, crate::DefaultLiteral::Number(9f32.to_bits()));
    assert_eq!(edits.edits[0].old, crate::DefaultLiteral::Number(7f32.to_bits()));
    let typed = frontend(&mut state, &edited.replace("var/value = 9", "var/value = \"x\""));
    let edits = typed.snapshot.tree.default_edits().expect("a plain string default is an edit too");
    assert!(matches!(edits.edits[0].new, crate::DefaultLiteral::Text(_)));
    assert_eq!(edits.edits[0].old, crate::DefaultLiteral::Number(9f32.to_bits()));
    // An escape or an interpolation is not a plain literal, and an expression is no literal at all.
    for source in ["\"a\\nb\"", "\"a[1]\"", "1 + 2", "list()"] {
        let other = frontend(&mut state, &edited.replace("var/value = 9", &format!("var/value = {source}")));
        assert!(other.snapshot.tree.default_edits().is_none(), "{source}");
    }
}

/// Added members keep every retained slot: the new ones take slots past the
/// end of the arena while the order array places them where they are declared.
#[test]
fn added_members_take_new_slots_and_keep_retained_ones() {
    let mut state = RetainedSemanticTree::new();
    let base = frontend(&mut state, BASE);
    let base_tree = &base.snapshot.tree;
    let mut source = BASE.to_string();
    for (before, after) in [
        ("    var/own = 2\n", "    var/extra = 5\n    var/own = 2\n"),
        ("    proc/helper()\n        return 1\n", "    proc/helper()\n        return 1\n    proc/more()\n        return 4\n"),
        ("/proc/probe()", "/datum/base/child/helper()\n    return extra\n/proc/probe()"),
    ] {
        source = source.replacen(before, after, 1);
        let changed = frontend(&mut state, &source);
        let tree = &changed.snapshot.tree;
        same_as_fresh(tree, &source);
        // Every retained slot still holds the member it held in the base tree.
        for (slot, node) in base_tree.members().iter().enumerate() {
            let now = tree.member(crate::MemberId(slot as u32)).unwrap();
            assert_eq!((now.owner, now.name, now.kind), (node.owner, node.name, node.kind));
        }
        assert!(tree.member_order().iter().enumerate().any(|(position, id)| position != id.index()));
    }
    assert_eq!(state.splices(), 3);
}

/// A source with enough members that a few freed slots stay under the
/// renumbering budget (one freed slot in 16).
fn wide_base() -> String {
    let mut source = BASE.to_string();
    source.push_str("/datum/wide\n");
    for index in 0..48 {
        source.push_str(&format!("    var/w{index} = {index}\n"));
    }
    source.push_str("/datum/wide/child\n    w3 = 30\n    proc/use()\n        return w3\n");
    source
}
fn retained_slots_hold_their_members(base: &crate::SemanticTree, tree: &crate::SemanticTree, freed: &[crate::MemberId]) {
    for (slot, node) in base.members().iter().enumerate() {
        let id = crate::MemberId(slot as u32);
        let now = tree.member(id).unwrap();
        assert_eq!((now.owner, now.name, now.kind), (node.owner, node.name, node.kind), "slot {slot}");
        assert_eq!(tree.member_order().position_of(id).is_none(), freed.contains(&id), "slot {slot}");
    }
}

/// Removed members free their slots: every other retained slot keeps its
/// member, the freed one leaves the order array, owner roster and selectors,
/// and the tree is the fresh constructor's by declaration position. Chained
/// removals and additions keep slots too.
#[test]
fn removed_members_free_their_slots_and_keep_retained_ones() {
    let base_source = wide_base();
    let edits: Vec<(&str, String)> = vec![
        ("removed var", base_source.replace("    var/w5 = 5\n", "")),
        ("removed inherited var with an override", base_source.replace("    var/w3 = 3\n", "").replace("    w3 = 30\n", "").replace("        return w3\n", "        return 3\n")),
        ("removed proc", base_source.replace("    proc/helper()\n        return 1\n", "")),
        ("removed override", base_source.replace("    result()\n        return own\n", "")),
        ("removed formal under an override", base_source.replace("    var/own = 2\n", "").replace("        return own\n", "        return 2\n")),
    ];
    for (label, edited) in edits {
        let mut state = RetainedSemanticTree::new();
        let base = frontend(&mut state, &base_source);
        let changed = frontend(&mut state, &edited);
        let tree = &changed.snapshot.tree;
        same_as_fresh(tree, &edited);
        assert_eq!(state.splices(), 1, "{label} must take the splice");
        assert_eq!(tree.members().len(), base.snapshot.tree.members().len(), "{label}: no slot issued");
        let freed: Vec<_> = (0..tree.members().len())
            .map(|slot| crate::MemberId(slot as u32))
            .filter(|id| tree.member_order().position_of(*id).is_none())
            .collect();
        assert!(!freed.is_empty(), "{label}: a slot is freed");
        retained_slots_hold_their_members(&base.snapshot.tree, tree, &freed);
        for node in tree.types() {
            assert!(node.members.iter().all(|id| !freed.contains(id)), "{label}: a freed slot in an owner roster");
        }
        // The next edits splice from the tree with a freed slot: an addition, then the revert.
        let added = frontend(&mut state, &edited.replace("    var/w9 = 9\n", "    var/w9 = 9\n    var/later = 1\n"));
        same_as_fresh(&added.snapshot.tree, &edited.replace("    var/w9 = 9\n", "    var/w9 = 9\n    var/later = 1\n"));
        let reverted = frontend(&mut state, &base_source);
        same_as_fresh(&reverted.snapshot.tree, &base_source);
        assert_eq!(state.splices(), 3, "{label}: every step splices");
    }
}

/// Past one freed slot in 16 the splice renumbers (compacts) the arena.
#[test]
fn removals_past_the_freed_budget_renumber_the_arena() {
    let base_source = wide_base();
    let mut edited = base_source.clone();
    for index in 10..20 {
        edited = edited.replace(&format!("    var/w{index} = {index}\n"), "");
    }
    let mut state = RetainedSemanticTree::new();
    frontend(&mut state, &base_source);
    let changed = frontend(&mut state, &edited);
    same_as_fresh(&changed.snapshot.tree, &edited);
    assert_eq!(state.splices(), 1);
    assert_eq!(changed.snapshot.tree.members().len(), changed.snapshot.tree.member_count(), "compacted");
}

/// A type row added for (or removed from) a type that exists, with no parent
/// clause, keeps every slot: a second `/datum/base` block declaring a member,
/// before and after other blocks of the same type (its occurrence shifts the
/// later type rows), then removed again.
#[test]
fn type_rows_of_existing_types_keep_slots() {
    // A second `/datum/base` block at the end: a block inserted before it shifts its type row's occurrence.
    let base_source = format!("{}/datum/base\n    var/tail = 2\n", wide_base());
    let blocks = [
        format!("{base_source}/datum/base\n    var/late = 1\n"),
        base_source.replace("/datum/wide\n", "/datum/base\n    var/mid = 1\n/datum/wide\n"),
        base_source.replace("/datum/other\n", "/datum/base/child\n    value = 4\n/datum/other\n"),
    ];
    for edited in blocks {
        let mut state = RetainedSemanticTree::new();
        let base = frontend(&mut state, &base_source);
        let changed = frontend(&mut state, &edited);
        same_as_fresh(&changed.snapshot.tree, &edited);
        assert_eq!(state.splices(), 1, "{edited}");
        retained_slots_hold_their_members(&base.snapshot.tree, &changed.snapshot.tree, &[]);
        let reverted = frontend(&mut state, &base_source);
        same_as_fresh(&reverted.snapshot.tree, &base_source);
        assert_eq!(state.splices(), 2, "{edited}");
        assert!(reverted.snapshot.tree.members().len() > reverted.snapshot.tree.member_count(), "the revert frees the added slot");
    }
}

/// A retained member moved to another place in the declaration order cannot
/// keep its slot: the splice renumbers, and the tree is still the fresh one.
#[test]
fn a_moved_member_renumbers_and_matches_fresh() {
    let base_source = wide_base();
    let edited = base_source
        .replace("    var/w2 = 2\n", "")
        .replace("    var/w40 = 40\n", "    var/w40 = 40\n    var/w2 = 2\n");
    let mut state = RetainedSemanticTree::new();
    frontend(&mut state, &base_source);
    let changed = frontend(&mut state, &edited);
    same_as_fresh(&changed.snapshot.tree, &edited);
    assert_eq!(changed.snapshot.tree.members().len(), changed.snapshot.tree.member_count(), "renumbered");
}

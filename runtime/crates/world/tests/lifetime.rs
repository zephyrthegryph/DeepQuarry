use rustydream_world::{
    BeginDel, DmReferenceValue, ReferenceState, ReferenceTable, World, WorldDelta,
};

#[test]
fn slot_reuse_changes_generation_and_stale_references_are_null_like() {
    let mut table = ReferenceTable::default();
    let old = table.allocate("old").unwrap();
    let token = match table.begin_del(old).unwrap() {
        BeginDel::Started(token) => token,
        other => panic!("unexpected Del result {other:?}"),
    };
    assert!(table.is_truthy(DmReferenceValue::Reference(old)));
    table.finish_del(token).unwrap();
    assert_eq!(table.state(old), ReferenceState::LogicallyDeleted);
    assert!(!table.is_truthy(DmReferenceValue::Reference(old)));
    assert!(table.dm_equal(DmReferenceValue::Reference(old), DmReferenceValue::Null));
    assert_eq!(table.reclaim_next().unwrap().value, "old");

    let replacement = table.allocate("new").unwrap();
    assert_eq!(replacement.slot(), old.slot());
    assert_ne!(replacement.generation(), old.generation());
    assert_eq!(table.state(old), ReferenceState::Stale);
    assert_eq!(table.resolve(old), None);
    assert_eq!(table.resolve(replacement), Some(&"new"));
    assert!(!table.dm_equal(
        DmReferenceValue::Reference(old),
        DmReferenceValue::Reference(replacement)
    ));
}

#[test]
fn del_is_reentrancy_guarded_and_cleanup_is_fifo() {
    let mut table = ReferenceTable::default();
    let first = table.allocate(10).unwrap();
    let second = table.allocate(20).unwrap();
    let first_token = match table.begin_del(first).unwrap() {
        BeginDel::Started(token) => token,
        other => panic!("unexpected Del result {other:?}"),
    };
    assert_eq!(table.begin_del(first).unwrap(), BeginDel::Reentrant);
    let second_token = match table.begin_del(second).unwrap() {
        BeginDel::Started(token) => token,
        other => panic!("unexpected Del result {other:?}"),
    };
    table.finish_del(first_token).unwrap();
    table.finish_del(second_token).unwrap();
    assert_eq!(table.pending_cleanup(), 2);
    assert_eq!(table.reclaim_next().unwrap().value, 10);
    assert_eq!(table.reclaim_next().unwrap().value, 20);
}

#[test]
fn weak_references_do_not_keep_logically_deleted_values_alive() {
    let mut table = ReferenceTable::default();
    let reference = table.allocate(7).unwrap();
    let weak = rustydream_world::WeakDmReference::new(reference);
    assert_eq!(table.upgrade(weak), Some(reference));
    let token = match table.begin_del(reference).unwrap() {
        BeginDel::Started(token) => token,
        other => panic!("unexpected Del result {other:?}"),
    };
    table.finish_del(token).unwrap();
    assert_eq!(table.upgrade(weak), None);
    assert_eq!(table.reclaim_next().unwrap().value, 7);
    assert_eq!(table.upgrade(weak), None);
}

#[test]
fn world_logical_deletion_precedes_ordered_session_and_atom_cleanup() {
    let mut world = World::default();
    let atom = world.spawn_atom("/mob/player", None);
    let session = world.join("alice");
    world.set_session_mob(session, Some(atom)).unwrap();
    let reference = world.atom_reference(atom).unwrap();
    let weak = world.downgrade_reference(reference);
    world.drain_deltas().for_each(drop);

    let token = match world.begin_atom_del(atom).unwrap() {
        BeginDel::Started(token) => token,
        other => panic!("unexpected Del result {other:?}"),
    };
    assert_eq!(world.begin_atom_del(atom).unwrap(), BeginDel::Reentrant);
    assert!(world.atom(atom).is_some());
    world.finish_atom_del(token).unwrap();

    assert_eq!(
        world.reference_state(reference),
        ReferenceState::LogicallyDeleted
    );
    assert!(world.atom(atom).is_none());
    assert_eq!(world.atom_for_reference(reference), None);
    assert_eq!(world.upgrade_reference(weak), None);
    assert!(!world.reference_truthy(DmReferenceValue::Reference(reference)));
    assert!(world.references_equal(
        DmReferenceValue::Reference(reference),
        DmReferenceValue::Null
    ));
    // Physical retained state survives only until the cleanup boundary.
    assert_eq!(world.session(session).unwrap().mob, Some(atom));
    assert_eq!(world.pending_deletions(), 1);

    let removed = world.collect_deferred_deletions(1);
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].id, atom);
    assert_eq!(world.session(session).unwrap().mob, None);
    assert_eq!(world.pending_deletions(), 0);
    assert!(matches!(
        world.drain_deltas().collect::<Vec<_>>().as_slice(),
        [
            WorldDelta::AtomDeletionStarted { atom: started, .. },
            WorldDelta::AtomLogicallyDeleted { atom: deleted, .. },
            WorldDelta::AtomRemoved(removed),
        ] if *started == atom && *deleted == atom && *removed == atom
    ));
}

#[test]
fn legacy_remove_atom_runs_the_same_lifetime_pipeline() {
    let mut world = World::default();
    let atom = world.spawn_atom("/obj", None);
    let reference = world.atom_reference(atom).unwrap();
    world.drain_deltas().for_each(drop);
    assert_eq!(world.remove_atom(atom).unwrap().id, atom);
    assert_eq!(world.reference_state(reference), ReferenceState::Stale);
    assert!(matches!(
        world.drain_deltas().collect::<Vec<_>>().as_slice(),
        [
            WorldDelta::AtomDeletionStarted { .. },
            WorldDelta::AtomLogicallyDeleted { .. },
            WorldDelta::AtomRemoved(_)
        ]
    ));
}

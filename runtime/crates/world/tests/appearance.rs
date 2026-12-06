use rustydream_world::{
    Appearance, AppearanceDirty, AppearanceStore, AtomId, Position, ResourceDependency, VisualRef,
    World, WorldDelta,
};

#[test]
fn identical_values_share_world_local_identity() {
    let mut store = AppearanceStore::default();
    let first = store.intern(Appearance::default());
    let second = store.intern(Appearance::default());
    assert_eq!(first, second);
    assert_eq!(store.get(first), Some(&Appearance::default()));
}

#[test]
fn mutation_is_copy_on_write_and_reports_precise_dirty_fields() {
    let mut world = World::default();
    let first = world.spawn_atom("/obj/a", Some(Position::new(1, 1, 1)));
    let second = world.spawn_atom("/obj/b", Some(Position::new(1, 1, 1)));
    let original = world.atom(first).unwrap().appearance;
    assert_eq!(world.atom(second).unwrap().appearance, original);
    world.drain_deltas().for_each(drop);

    let changed = world
        .update_appearance(first, None, |appearance| {
            appearance.icon = Some("icons/obj.dmi".into());
            appearance.icon_state = Some("active".into());
            appearance.alpha = 128;
        })
        .unwrap();

    assert_ne!(changed, original);
    assert_eq!(world.atom(second).unwrap().appearance, original);
    let deltas = world.drain_deltas().collect::<Vec<_>>();
    let [WorldDelta::AppearanceChanged(delta)] = deltas.as_slice() else {
        panic!("expected one appearance delta")
    };
    assert!(delta.dirty.contains(AppearanceDirty::ICON));
    assert!(delta.dirty.contains(AppearanceDirty::ICON_STATE));
    assert!(delta.dirty.contains(AppearanceDirty::ALPHA));
    assert!(delta.dirty.contains(AppearanceDirty::RESOURCES));
    assert!(!delta.dirty.contains(AppearanceDirty::OFFSET));
    assert!(delta
        .dependencies
        .resources
        .contains(&ResourceDependency::icon("icons/obj.dmi")));
}

#[test]
fn snapshot_and_live_atom_visual_references_have_distinct_dependencies() {
    let mut store = AppearanceStore::default();
    let mut nested = Appearance {
        icon: Some("icons/nested.dmi".into()),
        ..Default::default()
    };
    nested
        .declared_resources
        .insert(ResourceDependency::icon("icons/filter.dmi"));
    let nested = store.intern(nested);
    let root = store.intern(Appearance {
        overlays: vec![VisualRef::Snapshot(nested), VisualRef::Atom(AtomId(42))],
        ..Default::default()
    });

    let dependencies = store.dependencies(root).unwrap();
    assert!(dependencies.snapshots.contains(&nested));
    assert!(dependencies.live_atoms.contains(&AtomId(42)));
    assert!(dependencies
        .resources
        .contains(&ResourceDependency::icon("icons/nested.dmi")));
    assert!(dependencies
        .resources
        .contains(&ResourceDependency::icon("icons/filter.dmi")));
}

#[test]
fn session_override_is_targeted_and_can_reveal_changed_shared_state() {
    let mut world = World::default();
    let atom = world.spawn_atom("/mob", None);
    let alice = world.join("alice");
    let bob = world.join("bob");
    world.drain_deltas().for_each(drop);

    let alice_id = world
        .update_appearance(atom, Some(alice), |a| a.color = Some("red".into()))
        .unwrap();
    let shared_id = world
        .update_appearance(atom, None, |a| a.color = Some("blue".into()))
        .unwrap();
    assert_eq!(
        world.effective_appearance(atom, Some(alice)),
        Some(alice_id)
    );
    assert_eq!(world.effective_appearance(atom, Some(bob)), Some(shared_id));

    world.clear_session_appearance(alice, atom).unwrap();
    assert_eq!(
        world.effective_appearance(atom, Some(alice)),
        Some(shared_id)
    );
    let deltas = world.drain_deltas().collect::<Vec<_>>();
    assert!(matches!(&deltas[0], WorldDelta::AppearanceChanged(d) if d.session == Some(alice)));
    assert!(matches!(&deltas[1], WorldDelta::AppearanceChanged(d) if d.session.is_none()));
    assert!(
        matches!(&deltas[2], WorldDelta::AppearanceChanged(d) if d.session == Some(alice) && d.to == shared_id)
    );
}

#[test]
fn no_op_assignment_does_not_emit_a_delta() {
    let mut world = World::default();
    let atom = world.spawn_atom("/obj", None);
    world.drain_deltas().for_each(drop);
    world
        .set_appearance(atom, None, Appearance::default())
        .unwrap();
    assert_eq!(world.drain_deltas().count(), 0);
}

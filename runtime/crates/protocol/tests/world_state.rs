mod common;

use rustydream_protocol::world::{
    AppearanceAssignment, AppearanceAssignmentTarget, AreaComposition, AreaInstanceAppearance,
    AtomLifecycle, TileAppearanceOperation, WorldStateError, WorldStreamState,
    decode_atom_creation_batch, encode_area_composition, encode_atom_creation_batch_payload,
};

fn appearance(id: u32) -> Vec<u8> {
    let mut payload = vec![
        0, 0, 0, 0, b'o', b'b', b'j', b'e', b'c', b't', 0, 0, 0xff, 0xff, 0, 0, 0, b'p', 0, 0, 32,
        0, 32, 0, 0, 0, 0, 0, 2, 0x46, 0, 0, 0, 0, 0, 1, 0xff, 0xff, 0, 0, 1, 0, 3, 0, 0, 0, 0, 0,
        0, 0, 0x80, 0x40, 0, 0,
    ];
    payload[..4].copy_from_slice(&id.to_le_bytes());
    payload
}

fn creation(reference: u16, appearance_id: u32, x0: u16, y0: u16) -> Vec<u8> {
    let mut record = [0u8; 53];
    for at in [4, 17, 28, 36, 47] {
        record[at..at + 2].copy_from_slice(&reference.to_le_bytes());
    }
    record[6..8].copy_from_slice(&x0.to_le_bytes());
    record[8..10].copy_from_slice(&y0.to_le_bytes());
    record[30] = 2;
    record[38..42].copy_from_slice(&appearance_id.to_le_bytes());
    let mut payload = vec![1, 0, 1];
    payload.extend_from_slice(&record);
    payload.extend_from_slice(&[0; 9]);
    payload
}

#[test]
fn dimensions_bound_area_grammar_and_linear_indices() {
    assert!(matches!(
        WorldStreamState::new([0, 1, 1], 10),
        Err(WorldStateError::InvalidDimensions)
    ));
    assert!(matches!(
        WorldStreamState::new([10, 10, 2], 199),
        Err(WorldStateError::WorldTooLarge {
            cells: 200,
            maximum: 199
        })
    ));
    let state = WorldStreamState::new([3, 2, 2], 12).unwrap();
    assert_eq!(state.coordinates_for_index(0), Some([1, 1, 1]));
    assert_eq!(state.coordinates_for_index(11), Some([3, 2, 2]));
    assert_eq!(state.coordinates_for_index(12), None);

    let area = AreaComposition {
        instance_operations: vec![
            TileAppearanceOperation::Appearance(4),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: 10,
            },
        ],
        mappings: vec![AreaInstanceAppearance {
            instance_id: 4,
            appearance_id: 9,
        }],
    };
    let encoded = encode_area_composition(&area).unwrap();
    assert_eq!(state.decode_area(&encoded).unwrap(), area);
    assert!(
        WorldStreamState::new([3, 2, 1], 6)
            .unwrap()
            .decode_area(&encoded)
            .is_err()
    );
}

#[test]
fn turf_and_area_run_streams_apply_transactionally() {
    let mut state = WorldStreamState::new([2, 2, 1], 4).unwrap();
    let turf = common::hex("09000000000000000000ffffffff02");
    assert_eq!(state.apply_turf_stream(&turf).unwrap(), vec![9, 9, 9, 9]);
    assert_eq!(state.turf_appearances(), &[9, 9, 9, 9]);
    assert!(
        state
            .apply_turf_stream(&common::hex("09000000000000000000ffffffff03"))
            .is_err()
    );
    assert_eq!(state.turf_appearances(), &[9, 9, 9, 9]);

    let area = AreaComposition {
        instance_operations: vec![
            TileAppearanceOperation::Appearance(3),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: 2,
            },
        ],
        mappings: vec![AreaInstanceAppearance {
            instance_id: 3,
            appearance_id: 12,
        }],
    };
    assert_eq!(state.apply_area(&area).unwrap(), vec![3, 3, 3, 3]);
    assert_eq!(state.area_instances(), &[3, 3, 3, 3]);
    let missing_mapping = AreaComposition {
        mappings: vec![],
        ..area.clone()
    };
    assert!(state.apply_area(&missing_mapping).is_err());
    assert_eq!(state.area_instances(), &[3, 3, 3, 3]);
    let duplicate_mapping = AreaComposition {
        mappings: vec![area.mappings[0], area.mappings[0]],
        ..area
    };
    assert!(state.apply_area(&duplicate_mapping).is_err());
}

#[test]
fn appearance_assignment_updates_receiver_atom_table_targets() {
    let mut state = WorldStreamState::new([1, 1, 1], 1).unwrap();
    state.register_appearance(&appearance(5)).unwrap();
    assert_eq!(
        state
            .apply_appearance_assignment(AppearanceAssignment {
                target: AppearanceAssignmentTarget::ClientMob,
                appearance_id: 5,
                reserved: 0,
            })
            .unwrap(),
        rustydream_protocol::world::AppearanceAssignmentOutcome::Applied { target_index: 0 }
    );
    assert_eq!(state.client_mob_appearance(), Some(5));

    assert_eq!(
        state
            .apply_appearance_assignment(AppearanceAssignment {
                target: AppearanceAssignmentTarget::AtomTableIndex(9),
                appearance_id: 0x1_0005,
                reserved: 1,
            })
            .unwrap(),
        rustydream_protocol::world::AppearanceAssignmentOutcome::Applied { target_index: 9 }
    );
    assert_eq!(state.client_mob_appearance(), Some(5));
    assert_eq!(state.assigned_atom_appearance(9), Some(5));
    assert_eq!(
        state.apply_appearance_assignment(AppearanceAssignment {
            target: AppearanceAssignmentTarget::ClientMob,
            appearance_id: 99,
            reserved: 0,
        }),
        Err(WorldStateError::UnknownAppearance(99))
    );
    assert_eq!(state.client_mob_appearance(), Some(5));
}

#[test]
fn lifecycle_is_ordered_and_appearance_aware() {
    let mut state = WorldStreamState::new([3, 3, 1], 9).unwrap();
    assert_eq!(
        state.apply_atom_lifecycle(&creation(2, 7, 1, 0)),
        Err(WorldStateError::UnknownAppearance(7))
    );
    state.register_appearance(&appearance(7)).unwrap();
    assert!(matches!(
        state.apply_atom_lifecycle(&creation(2, 7, 1, 0)).unwrap(),
        AtomLifecycle::Created(ref atoms) if atoms[0].x == 2 && atoms[0].y == 1
    ));
    assert_eq!(state.atom(2).unwrap().appearance_id, 7);

    let mut removal = vec![1, 1];
    removal.extend_from_slice(&0u32.to_le_bytes());
    removal.extend_from_slice(&2u16.to_le_bytes());
    removal.extend_from_slice(&[0; 10]);
    assert!(matches!(
        state.apply_atom_lifecycle(&removal).unwrap(),
        AtomLifecycle::Removed(_)
    ));
    assert!(state.atom(2).is_none());
    assert_eq!(
        state.apply_atom_lifecycle(&removal),
        Err(WorldStateError::UnknownAtom(2))
    );
}

#[test]
fn failed_lifecycle_updates_are_transactional() {
    let mut state = WorldStreamState::new([2, 2, 1], 4).unwrap();
    state.register_appearance(&appearance(1)).unwrap();
    state.apply_atom_lifecycle(&creation(5, 1, 0, 0)).unwrap();
    assert_eq!(
        state.apply_atom_lifecycle(&creation(5, 1, 1, 1)),
        Err(WorldStateError::DuplicateAtom(5))
    );
    assert_eq!((state.atom(5).unwrap().x, state.atom(5).unwrap().y), (1, 1));

    let mut bounds_state = WorldStreamState::new([2, 2, 1], 4).unwrap();
    bounds_state.register_appearance(&appearance(1)).unwrap();
    assert_eq!(
        bounds_state.apply_atom_lifecycle(&creation(6, 1, 2, 0)),
        Err(WorldStateError::CoordinateOverflow)
    );
    assert!(!bounds_state.has_atom(6));
    assert_eq!((state.atom(5).unwrap().x, state.atom(5).unwrap().y), (1, 1));
}

#[test]
fn removal_validates_slot_and_reference_once_then_allows_reuse() {
    let mut state = WorldStreamState::new([2, 2, 1], 4).unwrap();
    state.register_appearance(&appearance(1)).unwrap();
    state.apply_atom_lifecycle(&creation(5, 1, 0, 0)).unwrap();
    assert_eq!(state.atom(5).unwrap().slot, 0);

    let mut wrong_slot = vec![1, 1];
    wrong_slot.extend_from_slice(&9_u32.to_le_bytes());
    wrong_slot.extend_from_slice(&5_u16.to_le_bytes());
    wrong_slot.extend_from_slice(&[0; 10]);
    assert_eq!(
        state.apply_atom_lifecycle(&wrong_slot),
        Err(WorldStateError::AtomSlotMismatch {
            reference: 5,
            expected: 0,
            actual: 9,
        })
    );
    assert!(state.has_atom(5));

    let mut duplicate = vec![1, 1];
    for _ in 0..2 {
        duplicate.extend_from_slice(&0_u32.to_le_bytes());
        duplicate.extend_from_slice(&5_u16.to_le_bytes());
    }
    duplicate.extend_from_slice(&[0; 10]);
    assert_eq!(
        state.apply_atom_lifecycle(&duplicate),
        Err(WorldStateError::DuplicateAtom(5))
    );
    assert!(state.has_atom(5));

    let mut removal = vec![1, 1];
    removal.extend_from_slice(&0_u32.to_le_bytes());
    removal.extend_from_slice(&5_u16.to_le_bytes());
    removal.extend_from_slice(&[0; 10]);
    state.apply_atom_lifecycle(&removal).unwrap();
    assert!(!state.has_atom(5));

    // References are live-set identities, not tombstones: after the paired
    // slot/reference removal, a later creation may introduce the same pair.
    state.apply_atom_lifecycle(&creation(5, 1, 1, 1)).unwrap();
    assert_eq!((state.atom(5).unwrap().x, state.atom(5).unwrap().y), (2, 2));
}

#[test]
fn initial_lifecycle_forms_are_bounded_lossless_and_establish_references() {
    let empty = hex::decode("010000000000000000000000").unwrap();
    let mut state = WorldStreamState::new([5, 5, 1], 25).unwrap();
    assert_eq!(
        state.apply_atom_lifecycle(&empty).unwrap(),
        AtomLifecycle::Initialized(Vec::new())
    );

    let captured = hex::decode(
        "01000200000000020001000200000001000000030003000200000002000000000200ffff0000010000000300ffff000002000000000200020100000003000202000000000200040000000100000003000400000002000000000200000000000000000001000000030000000000000000000000000000",
    )
    .unwrap();
    let decoded_batch = decode_atom_creation_batch(&captured).unwrap();
    assert_eq!(
        encode_atom_creation_batch_payload(decoded_batch).unwrap(),
        captured
    );
    assert_eq!(
        state.apply_atom_lifecycle(&captured).unwrap(),
        AtomLifecycle::Initialized(vec![2, 3])
    );
    assert!(state.has_atom(2));
    assert!(state.has_atom(3));
    assert!(
        state.atom(2).is_none(),
        "opaque bootstrap state is not invented"
    );

    let mut malformed = captured.clone();
    malformed[3] = 9;
    assert_eq!(
        WorldStreamState::new([5, 5, 1], 25)
            .unwrap()
            .apply_atom_lifecycle(&malformed),
        Err(WorldStateError::InvalidInitialAtomRecord { index: 0 })
    );
}

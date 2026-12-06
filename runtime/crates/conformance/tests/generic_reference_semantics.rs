use rustydream_protocol::typed_value::{
    ClientChoiceSelection, ClientReferenceClassMask, ClientReferenceKey,
    ClientReferenceObjectClass, ClientReferenceProducerShape, ClientReferenceRegistry,
    ClientReferenceValue, ClientTypedValue, OwnedClientTypedValue,
};

#[test]
fn stock_reference_projection_and_receiver_choice_labels_stay_separate() {
    let projected = ClientReferenceValue::from_packed_client_identifier(0x2a_abc_345, b"mob");
    assert_eq!((projected.kind, projected.index), (0x2a, 0x345));
    assert_eq!(
        projected.producer_shape(),
        ClientReferenceProducerShape::PackedSubtype11
    );

    let queued = OwnedClientTypedValue::from(ClientTypedValue::Text(b"engineering"));
    assert_eq!(
        queued.choice_selection(),
        Some(ClientChoiceSelection::TextLabel(b"engineering"))
    );
    assert_eq!(
        OwnedClientTypedValue::from(ClientTypedValue::packed_reference(0x2a_abc_345, b"mob",))
            .choice_selection(),
        None
    );
}

#[test]
fn connection_local_registry_never_aliases_lifecycle_refs_implicitly() {
    let mut registry = ClientReferenceRegistry::default();
    registry
        .register(
            ClientReferenceKey { kind: 3, index: 9 },
            ClientReferenceObjectClass::Mob,
            0xfeed_u64,
        )
        .unwrap();
    let reference = ClientReferenceValue {
        kind: 3,
        index: 9,
        label: b"mob",
    };
    assert_eq!(
        registry.resolve(reference, ClientReferenceClassMask::MOB),
        Some(&0xfeed)
    );
    assert_eq!(
        registry.resolve(reference, ClientReferenceClassMask::OBJ),
        None
    );

    // A same-number lifecycle reference has no registration path here.
    let unregistered_lifecycle_lookalike = ClientReferenceValue {
        kind: 0,
        index: 9,
        label: b"mob",
    };
    assert_eq!(
        registry.resolve(
            unregistered_lifecycle_lookalike,
            ClientReferenceClassMask::ALL_ATOMS,
        ),
        None
    );
}

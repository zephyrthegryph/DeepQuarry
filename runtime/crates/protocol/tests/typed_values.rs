use rustydream_protocol::codec::{WireDecode, WireEncode};
use rustydream_protocol::typed_value::{
    CLIENT_CHOICE_PRODUCER_EVIDENCE_516_1687, CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687,
    ClientChoiceProducerEvidence, ClientChoiceSelection, ClientChoiceValueEvidence,
    ClientCidNamespace, ClientCidNamespaceState, ClientReferenceClassMask, ClientReferenceKey,
    ClientReferenceNamespaceEvidence, ClientReferenceObjectClass, ClientReferenceProducerShape,
    ClientReferenceRegistry, ClientReferenceRegistryError, ClientReferenceValue,
    ClientTagFourEvidence, ClientTypedValue, ClientTypedValueSemantic, ClientValueCidSource,
    OwnedClientTypedValue, decode_client_typed_values,
};

#[test]
fn owned_values_preserve_every_wire_variant_for_session_queues() {
    let cases = [
        (
            ClientTypedValue::TaggedZero {
                discriminator: 7,
                scalar_bits: 0x4433_2211,
            },
            OwnedClientTypedValue::TaggedZero {
                discriminator: 7,
                scalar_bits: 0x4433_2211,
            },
        ),
        (
            ClientTypedValue::NumberBits(1.5f32.to_bits()),
            OwnedClientTypedValue::NumberBits(1.5f32.to_bits()),
        ),
        (
            ClientTypedValue::Text(b"text"),
            OwnedClientTypedValue::Text(b"text".to_vec()),
        ),
        (
            ClientTypedValue::TaggedThree {
                first: 2,
                second: 0xffff,
                trailing: b"label",
            },
            OwnedClientTypedValue::TaggedThree {
                first: 2,
                second: 0xffff,
                trailing: b"label".to_vec(),
            },
        ),
        (
            ClientTypedValue::TaggedFour(b"opaque"),
            OwnedClientTypedValue::TaggedFour(b"opaque".to_vec()),
        ),
    ];

    for (borrowed, owned) in cases {
        assert_eq!(OwnedClientTypedValue::from(borrowed), owned);
    }
}

#[test]
fn every_static_serializer_branch_round_trips() {
    let vectors = [
        (
            ClientTypedValue::TaggedZero {
                discriminator: 7,
                scalar_bits: 0x4433_2211,
            },
            vec![0, 7, 0x11, 0x22, 0x33, 0x44],
        ),
        (
            ClientTypedValue::NumberBits(123.0f32.to_bits()),
            vec![1, 0, 0, 0xf6, 0x42],
        ),
        (ClientTypedValue::Text(b"hello"), b"\x02hello\0".to_vec()),
        (
            ClientTypedValue::TaggedThree {
                first: 0x1234,
                second: 0xabcd,
                trailing: b"ref",
            },
            b"\x03\x34\x12\xcd\xabref\0".to_vec(),
        ),
        (
            ClientTypedValue::TaggedFour(b"path"),
            b"\x04path\0".to_vec(),
        ),
    ];
    for (value, bytes) in vectors {
        assert_eq!(value.encode_to_vec().unwrap(), bytes);
        assert_eq!(ClientTypedValue::decode_exact(&bytes).unwrap(), value);
    }
}

#[test]
fn owned_values_retain_the_shared_semantic_view() {
    let owned = OwnedClientTypedValue::TaggedThree {
        first: 0x11,
        second: 7,
        trailing: b"mob".to_vec(),
    };
    assert_eq!(
        owned.semantic(),
        ClientTypedValueSemantic::Reference(ClientReferenceValue {
            kind: 0x11,
            index: 7,
            label: b"mob",
        })
    );
    assert_eq!(OwnedClientTypedValue::from(owned.as_borrowed()), owned);

    let queued_choice = OwnedClientTypedValue::Text(b"engineering".to_vec());
    assert_eq!(
        queued_choice.choice_selection(),
        Some(ClientChoiceSelection::TextLabel(b"engineering"))
    );
}

#[test]
fn semantic_view_names_only_statically_proven_meanings() {
    assert_eq!(
        ClientTypedValue::null().semantic(),
        ClientTypedValueSemantic::Null
    );
    assert_eq!(
        ClientTypedValue::reference(0x11, 7, b"mob").semantic(),
        ClientTypedValueSemantic::Reference(ClientReferenceValue {
            kind: 0x11,
            index: 7,
            label: b"mob",
        })
    );
    let unresolved = ClientReferenceValue {
        kind: 4,
        index: u16::MAX,
        label: b"choice",
    };
    assert_eq!(unresolved.resolved_index(), None);
    assert!(unresolved.is_unresolved());
    assert_eq!(
        ClientReferenceValue {
            index: 9,
            ..unresolved
        }
        .resolved_index(),
        Some(9)
    );
    assert_eq!(
        ClientTypedValue::unresolved_reference(4, b"choice"),
        ClientTypedValue::TaggedThree {
            first: 4,
            second: u16::MAX,
            trailing: b"choice",
        }
    );
    assert_eq!(
        ClientTypedValue::alternate_text(b"path").semantic(),
        ClientTypedValueSemantic::AlternateText(b"path")
    );
}

#[test]
fn choice_context_exposes_receiver_proven_string_labels() {
    assert_eq!(
        ClientTypedValue::null().choice_evidence(),
        ClientChoiceValueEvidence::EmptyOrNull
    );
    assert_eq!(
        ClientTypedValue::Text(b"red").choice_evidence(),
        ClientChoiceValueEvidence::ReceiverTextLabel
    );
    assert_eq!(
        ClientTypedValue::alternate_text(b"red").choice_evidence(),
        ClientChoiceValueEvidence::ReceiverAlternateTextLabel
    );
    assert_eq!(
        ClientTypedValue::Text(b"red").choice_selection(),
        Some(ClientChoiceSelection::TextLabel(b"red"))
    );
    assert_eq!(
        ClientTypedValue::alternate_text(b"red").choice_selection(),
        Some(ClientChoiceSelection::AlternateTextLabel(b"red"))
    );
    assert_eq!(
        ClientTypedValue::null().choice_selection(),
        Some(ClientChoiceSelection::EmptyOrNull)
    );
    for value in [
        ClientTypedValue::TaggedZero {
            discriminator: 1,
            scalar_bits: 0,
        },
        ClientTypedValue::unresolved_reference(0, b"red"),
    ] {
        assert_eq!(
            value.choice_evidence(),
            ClientChoiceValueEvidence::UnprovenNonNull
        );
        assert_eq!(value.choice_selection(), None);
    }
}

#[test]
fn choice_sender_has_no_choice_specific_wire_conversion() {
    assert_eq!(
        CLIENT_CHOICE_PRODUCER_EVIDENCE_516_1687,
        ClientChoiceProducerEvidence::ContextFreeSelectedValueSerialization
    );
}

#[test]
fn reference_and_tag_four_provenance_stop_at_the_static_boundary() {
    let reference = ClientReferenceValue {
        kind: 4,
        index: 7,
        label: b"target",
    };
    assert_eq!(
        reference.namespace_evidence(),
        ClientReferenceNamespaceEvidence::PackedClientIdentifierWorldMappingUnproven
    );
    assert_eq!(
        ClientTypedValue::TaggedFour(b"path").tag_four_evidence(),
        Some(ClientTagFourEvidence::ReceiverConvertsToDmText)
    );
    assert_eq!(ClientTypedValue::Text(b"path").tag_four_evidence(), None);
}

#[test]
fn packed_reference_matches_the_pinned_subtype_11_projection() {
    let reference = ClientReferenceValue::from_packed_client_identifier(0xab_cde_789, b"mob");
    assert_eq!(reference.kind, 0xab);
    assert_eq!(reference.index, 0x789);
    assert_eq!(reference.label, b"mob");
    assert_eq!(
        reference.producer_shape(),
        ClientReferenceProducerShape::PackedSubtype11
    );
    assert_eq!(
        ClientTypedValue::packed_reference(0xab_cde_789, b"mob"),
        ClientTypedValue::reference(0xab, 0x789, b"mob")
    );

    // The stock helper ignores the middle twelve bits.
    assert_eq!(
        ClientTypedValue::packed_reference(0xab_000_789, b"mob"),
        ClientTypedValue::packed_reference(0xab_fff_789, b"mob")
    );
    assert_eq!(
        ClientReferenceValue {
            kind: 1,
            index: u16::MAX,
            label: b"mob",
        }
        .producer_shape(),
        ClientReferenceProducerShape::Unresolved
    );
    assert_eq!(
        ClientReferenceValue {
            kind: 0x100,
            index: 1,
            label: b"mob",
        }
        .producer_shape(),
        ClientReferenceProducerShape::OtherLossless
    );
}

#[test]
fn caller_owned_reference_registry_resolves_dm_atom_classes_strictly() {
    let mut registry = ClientReferenceRegistry::default();
    for (index, class, value) in [
        (1, ClientReferenceObjectClass::Mob, "mob"),
        (2, ClientReferenceObjectClass::Obj, "obj"),
        (3, ClientReferenceObjectClass::Turf, "turf"),
        (4, ClientReferenceObjectClass::Area, "area"),
    ] {
        registry
            .register(ClientReferenceKey { kind: 7, index }, class, value)
            .unwrap();
    }
    assert_eq!(
        registry.register(
            ClientReferenceKey { kind: 7, index: 1 },
            ClientReferenceObjectClass::Mob,
            "duplicate",
        ),
        Err(ClientReferenceRegistryError::Duplicate(
            ClientReferenceKey { kind: 7, index: 1 }
        ))
    );

    let reference = |index| ClientReferenceValue {
        kind: 7,
        index,
        label: b"label",
    };
    assert_eq!(
        registry.resolve(reference(1), ClientReferenceClassMask::MOB),
        Some(&"mob")
    );
    assert_eq!(
        registry.resolve(reference(2), ClientReferenceClassMask::MOB),
        None
    );
    assert_eq!(
        registry.resolve(reference(2), ClientReferenceClassMask::ALL_ATOMS),
        Some(&"obj")
    );
    assert_eq!(
        registry.resolve(
            reference(3),
            ClientReferenceClassMask::TURF.union(ClientReferenceClassMask::AREA),
        ),
        Some(&"turf")
    );
    assert_eq!(
        registry.resolve(reference(4), ClientReferenceClassMask::AREA),
        Some(&"area")
    );
    assert_eq!(
        registry.resolve_key(
            ClientReferenceKey { kind: 7, index: 2 },
            ClientReferenceClassMask::OBJ,
        ),
        Some(&"obj")
    );
    assert_eq!(
        registry.resolve_key(
            ClientReferenceKey { kind: 7, index: 2 },
            ClientReferenceClassMask::MOB,
        ),
        None
    );
    assert_eq!(
        registry.remove(ClientReferenceKey { kind: 7, index: 1 }),
        Some("mob")
    );
    assert_eq!(
        registry.resolve(reference(1), ClientReferenceClassMask::ALL_ATOMS),
        None
    );
    assert_eq!(
        registry.resolve(
            ClientReferenceValue {
                kind: 0x100,
                index: 2,
                label: b"obj",
            },
            ClientReferenceClassMask::ALL_ATOMS,
        ),
        None
    );
}

#[test]
fn lifecycle_reference_link_has_no_guessed_tag3_allocator_bridge() {
    assert_eq!(
        (
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.producer_projection_va,
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.producer_direct_callers,
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.server_receiver_calls_producer_projection,
        ),
        (0x1006_4a50, [0x1004_19af, 0x1004_bb4d], false)
    );
    assert_eq!(
        (
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.producer_kind_bits,
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.producer_index_bits,
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.lifecycle_link_width_bits,
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.lifecycle_link_field_offset,
        ),
        (8, 12, 16, 0x64)
    );
    assert_eq!(
        (
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.shared_registration_edge_proven,
            CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687.shared_free_edge_proven,
        ),
        (false, false)
    );
}

#[test]
fn value_to_cid_preserves_the_four_proven_client_namespaces() {
    assert_eq!(
        ClientValueCidSource::DirectTypeOne { index: 9 }.resolve(),
        Some(ClientReferenceKey {
            kind: ClientCidNamespace::DirectTypeOne as u8,
            index: 9,
        })
    );
    assert_eq!(
        ClientValueCidSource::DirectTypeTwo { index: 0xabc0_000a }.resolve(),
        Some(ClientReferenceKey {
            kind: ClientCidNamespace::DirectTypeTwo as u8,
            index: 10,
        })
    );
    assert_eq!(
        ClientValueCidSource::TableA {
            index: 11,
            requested_generation: 4,
            stored_generation: Some(4),
        }
        .resolve(),
        Some(ClientReferenceKey {
            kind: ClientCidNamespace::TableA as u8,
            index: 11,
        })
    );
    assert_eq!(
        ClientValueCidSource::TableB {
            index: 12,
            requested_generation: 5,
            stored_generation: Some(5),
        }
        .resolve(),
        Some(ClientReferenceKey {
            kind: ClientCidNamespace::TableB as u8,
            index: 12,
        })
    );
}

#[test]
fn value_to_cid_rejects_missing_or_stale_table_entries() {
    assert_eq!(
        ClientValueCidSource::TableA {
            index: 7,
            requested_generation: 2,
            stored_generation: None,
        }
        .resolve(),
        None
    );
    assert_eq!(
        ClientValueCidSource::TableB {
            index: 7,
            requested_generation: 2,
            stored_generation: Some(3),
        }
        .resolve(),
        None
    );
    for (requested_generation, stored_generation) in [(0, 3), (2, 0), (0, 0)] {
        assert!(
            ClientValueCidSource::TableA {
                index: 7,
                requested_generation,
                stored_generation: Some(stored_generation),
            }
            .resolve()
            .is_some()
        );
    }
}

#[test]
fn client_cid_state_replaces_lifecycle_table_transactionally() {
    let mut state = ClientCidNamespaceState::default();
    state.assign_table_a(7);
    state.replace_table_b([(3, 11), (4, 12)]);
    assert!(state.contains(ClientReferenceKey { kind: 1, index: 7 }));
    assert!(state.contains(ClientReferenceKey { kind: 2, index: 3 }));
    assert_eq!(state.table_b_generation(3), Some(11));
    assert_eq!(
        state.resolve_mouse_target(rustydream_protocol::input::MouseTargetReference {
            kind: 1,
            payload: 7,
        }),
        Some(rustydream_protocol::typed_value::ClientCidTarget::TableA { index: 7 })
    );
    // Matching numeric kind 2 does not make this the generic tag-3 table-B
    // namespace; official receiver probes reject live lifecycle slot IDs.
    assert_eq!(
        state.resolve_mouse_target(rustydream_protocol::input::MouseTargetReference {
            kind: 2,
            payload: 3,
        }),
        None
    );

    // A committed removal and slot reuse replace the complete table-B view.
    state.replace_table_b([(4, 12), (3, 13)]);
    assert_eq!(state.table_b_generation(3), Some(13));
    state.replace_table_b([(4, 12)]);
    assert!(!state.contains(ClientReferenceKey { kind: 2, index: 3 }));
    assert!(state.contains(ClientReferenceKey { kind: 1, index: 7 }));
}

#[test]
fn arrays_have_strict_count_and_boundaries() {
    let encoded = b"\x01\0\0\xf6\x42\x02text\0\x04path\0";
    assert_eq!(decode_client_typed_values(encoded, 3).unwrap().len(), 3);
    assert!(decode_client_typed_values(encoded, 2).is_err());
    assert!(decode_client_typed_values(encoded, 4).is_err());
    for end in 0..encoded.len() {
        assert!(decode_client_typed_values(&encoded[..end], 3).is_err());
    }
}

#[test]
fn unknown_tags_and_interior_nuls_are_rejected() {
    assert!(ClientTypedValue::decode_exact(&[5]).is_err());
    assert!(ClientTypedValue::Text(b"a\0b").encode_to_vec().is_err());
}

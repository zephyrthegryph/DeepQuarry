mod common;

use rustydream_protocol::{
    codec::{WireDecode, WireEncode, WireError, WireWriter},
    initialization::{
        IconDimensions, decode_icon_dimensions, decode_tick_interval,
        encode_icon_dimensions_payload, encode_tick_interval_payload,
    },
    packet::{ClientPacket, kind},
    ui::{
        AlertRequest, BrowserOperation, BrowserOptionField, BrowserStateError, BrowserStateTracker,
        DM_SOUND_STATUS_MUTE, DM_SOUND_STATUS_PAUSED, DM_SOUND_STATUS_STREAM,
        DM_SOUND_STATUS_UPDATE, DmSoundSpatialAxis, DmSoundStatus, OwnedStatValue, PromptRequest,
        SOUND_FLAG_REPEAT, SOUND_FLAG_WAIT, SoundChannelTracker, SoundChannelTransition,
        SoundCommand, SoundEnvironment, SoundExtension, SoundFrequency, SoundOperation,
        SoundSpatialWireMapping, SoundStatusWireMapping, SoundVolume, StatPanelDelta,
        StatPanelSelection, StatPanelState, StatPanelStateError, StatRow, StatValue,
        TargetedOutputDestination, TargetedOutputState, TargetedOutputValue, WinsetParseError,
        WinsetState, WinsetStateError, decode_browser_content, decode_interface_definition,
        decode_sound_command, decode_stat_panel_delta, decode_stat_panel_update, decode_stat_rows,
        decode_targeted_output, decode_winset_command, encode_browser_close_payload,
        encode_browser_content_payload, encode_browser_install_or_update_payload,
        encode_interface_definition_payload, encode_sound_command_payload,
        encode_stat_panel_delta_payload, encode_stat_panel_update_payload,
        encode_stat_rows_payload, encode_targeted_output_payload,
        encode_typed_stat_panel_update_payload, encode_validated_sound_command_payload,
        encode_winset_command_payload, parse_browser_options,
    },
    world::{
        AnimationEasing, AnimationEasingMode, AnimationExtendedControl,
        AnimationExtendedControlWireMapping, AnimationFlagProjectionError, AnimationFlags,
        AnimationStateError, AnimationStateTracker, AppearanceAssignment, ClientImageAdd,
        ClientImageLocationSelector, ClientImageLocationTarget, ClientVisualStateError,
        ClientVisualStateTracker, DM_ANIMATION_CONTINUE, DM_ANIMATION_RELATIVE,
        SerialAnimationContinuation, ViewLayoutPhase, ViewportUpdate, VisibilityIndexPhase,
        VisibilityState, VisibilityStateError, decode_animation_update,
        decode_appearance_assignment, decode_client_image_add,
        decode_parallel_animation_continuation, decode_screen_updates, decode_view_bounds,
        decode_viewport_update, encode_animation_update_payload,
        encode_appearance_assignment_payload, encode_parallel_animation_payload,
        encode_view_bounds_payload, encode_viewport_update_payload,
    },
};

#[test]
fn image_and_screen_update_encoders_round_trip() {
    use rustydream_protocol::world::{
        ClientImageAdd, ScreenUpdate, decode_client_image_add, decode_screen_updates,
        encode_client_image_add_payload, encode_client_image_remove_payload,
        encode_screen_updates_payload,
    };

    let image = ClientImageAdd {
        image_handle: 7,
        appearance_id: 11,
        data: &[9, 2, 3, 0, 0, 0, 0],
    };
    let encoded = encode_client_image_add_payload(image);
    assert_eq!(decode_client_image_add(&encoded).unwrap(), image);
    assert_eq!(encode_client_image_remove_payload(7), 7u32.to_le_bytes());

    let updates = [
        ScreenUpdate {
            operation: 1,
            data: &[9],
        },
        ScreenUpdate {
            operation: 2,
            data: &[8, 7],
        },
    ];
    let encoded = encode_screen_updates_payload(&updates).unwrap();
    assert_eq!(decode_screen_updates(&encoded).unwrap(), updates);
    assert!(
        encode_screen_updates_payload(&[ScreenUpdate {
            operation: 1,
            data: &[],
        }])
        .is_err()
    );
}

#[test]
fn stat_0601_refresh_is_typed_and_transactional() {
    let refresh = rustydream_protocol::ui::StatPanelRefresh {
        generation: 1,
        panels: vec![b"Renamed", b"Debug"],
        selected_panel: 0,
        additions: vec![StatRow {
            label: b"Label",
            value: StatValue::Text(b"value"),
            row_id: 0,
        }],
        deletions: vec![],
    };
    let payload = rustydream_protocol::ui::encode_stat_panel_refresh_payload(&refresh).unwrap();
    assert_eq!(&payload[..4], &[6, 1, 2, 0]);
    let decoded = rustydream_protocol::ui::decode_stat_panel_refresh(&payload).unwrap();
    assert_eq!(decoded, refresh);
    assert_eq!(
        decode_viewport_update(&payload).unwrap(),
        ViewportUpdate::StatPanelRefresh(refresh.clone())
    );
    assert_eq!(
        encode_viewport_update_payload(&ViewportUpdate::StatPanelRefresh(refresh.clone())).unwrap(),
        payload
    );
    for end in 0..payload.len() {
        assert!(rustydream_protocol::ui::decode_stat_panel_refresh(&payload[..end]).is_err());
    }
    let mut state = StatPanelState::default();
    state.apply_refresh(&refresh).unwrap();
    assert_eq!(state.panels(), &[b"Renamed".to_vec(), b"Debug".to_vec()]);
    assert_eq!(state.selected_panel(), Some(0));
    assert_eq!(state.rows()[0].label, b"Label");
    let stale = rustydream_protocol::ui::StatPanelRefresh {
        generation: 2,
        panels: vec![b"Leaked"],
        selected_panel: 9,
        additions: vec![],
        deletions: vec![],
    };
    assert!(state.apply_refresh(&stale).is_err());
    assert_eq!(state.panels(), &[b"Renamed".to_vec(), b"Debug".to_vec()]);
    assert_eq!(state.selected_panel(), Some(0));
}

#[test]
fn browser_options_and_window_state_are_typed_and_lossless() {
    let options = b"window=docs;size=320x200;can_close=0;cache=1;file=help.html;future=a=b;bare";
    let fields = parse_browser_options(options);
    assert_eq!(fields[0], BrowserOptionField::Window(b"docs"));
    assert_eq!(
        fields[1],
        BrowserOptionField::Size {
            width: 320,
            height: 200
        }
    );
    assert_eq!(fields[2], BrowserOptionField::CanClose(false));
    assert_eq!(fields[3], BrowserOptionField::Cache(true));
    assert_eq!(fields[4], BrowserOptionField::File(b"help.html"));
    assert!(matches!(
        fields[5],
        BrowserOptionField::Unknown {
            key: b"future",
            value: Some(b"a=b")
        }
    ));
    assert!(matches!(
        fields[6],
        BrowserOptionField::Unknown {
            key: b"bare",
            value: None
        }
    ));

    let payload = encode_browser_install_or_update_payload(&[0xff, b'x'], options).unwrap();
    let content = decode_browser_content(&payload).unwrap();
    let mut state = BrowserStateTracker::default();
    state.apply(&content).unwrap();
    let window = state.window(b"docs").unwrap();
    assert_eq!(window.html, [0xff, b'x']);
    assert_eq!(window.raw_options, options);
    assert_eq!(window.size, Some((320, 200)));
    assert_eq!(window.can_close, Some(false));
    assert_eq!(window.cache, Some(true));
    assert_eq!(window.file.as_deref(), Some(&b"help.html"[..]));

    let unknown = decode_browser_content(b"x\0window=docs\0\x7f").unwrap();
    assert_eq!(
        state.apply(&unknown),
        Err(BrowserStateError::UnknownOperation(0x7f))
    );
    assert!(state.window(b"docs").is_some());
    let malformed_close = decode_browser_content(b"not-empty\0window=docs\0\x01").unwrap();
    assert_eq!(
        malformed_close.operation_kind(),
        BrowserOperation::CloseWithContent
    );
    assert_eq!(
        state.apply(&malformed_close),
        Err(BrowserStateError::CloseWithContent)
    );
    assert!(state.window(b"docs").is_some());
    let close_payload = encode_browser_close_payload(b"window=docs").unwrap();
    let close = decode_browser_content(&close_payload).unwrap();
    state.apply(&close).unwrap();
    assert!(state.is_empty());
}

#[test]
fn targeted_output_classifies_bytes_destinations_and_latest_state() {
    let text_payload = encode_targeted_output_payload(b"hello", b"chat.output:text").unwrap();
    let text = decode_targeted_output(&text_payload).unwrap();
    assert_eq!(text.value_kind(), TargetedOutputValue::Text("hello"));
    assert_eq!(
        text.destination(),
        TargetedOutputDestination::ControlProperty {
            control: b"chat.output",
            property: b"text",
        }
    );

    let binary_payload = encode_targeted_output_payload(&[0xff, b'x'], b"").unwrap();
    let binary = decode_targeted_output(&binary_payload).unwrap();
    assert_eq!(
        binary.value_kind(),
        TargetedOutputValue::LegacyBytes(&[0xff, b'x'])
    );
    assert_eq!(binary.destination(), TargetedOutputDestination::Default);

    let mut state = TargetedOutputState::default();
    assert_eq!(state.apply(&text).update_count, 1);
    let replacement_payload =
        encode_targeted_output_payload(b"world", b"chat.output:text").unwrap();
    let replacement = decode_targeted_output(&replacement_payload).unwrap();
    assert_eq!(state.apply(&replacement).update_count, 2);
    let entry = state.get(b"chat.output", Some(b"text")).unwrap();
    assert_eq!(entry.value, b"world");
    assert_eq!(state.len(), 1);

    let alternate = decode_targeted_output(b"x\0control:\0").unwrap();
    assert_eq!(
        alternate.destination(),
        TargetedOutputDestination::Control(b"control:")
    );
}

#[test]
fn winset_parser_handles_quotes_escapes_selectors_and_resets() {
    let payload = encode_winset_command_payload(
        b"main.output",
        br##"text="alpha;beta";title="say \"hi\"";is-visible=true;color="#a;b";reset="##,
    )
    .unwrap();
    let command = decode_winset_command(&payload).unwrap();
    let assignments = command.assignments().unwrap();
    assert_eq!(assignments.len(), 5);
    assert_eq!(assignments[0].value, b"alpha;beta");
    assert_eq!(assignments[1].value, br#"say "hi""#);
    assert_eq!(assignments[3].value, b"#a;b");
    assert!(assignments[4].value.is_empty());

    let mut state = WinsetState::default();
    state.apply(&command).unwrap();
    assert_eq!(state.get(b"main.output", b"text"), Some(&b"alpha;beta"[..]));
    assert_eq!(state.get(b"main.output", b"reset"), Some(&b""[..]));

    let qualified_payload =
        encode_winset_command_payload(b"", b"main.output.text=qualified").unwrap();
    let qualified = decode_winset_command(&qualified_payload).unwrap();
    state.apply(&qualified).unwrap();
    assert_eq!(state.get(b"main.output", b"text"), Some(&b"qualified"[..]));

    let bad_quote = decode_winset_command(b"control\0text=\"bad\0").unwrap();
    assert!(matches!(
        bad_quote.assignments(),
        Err(WinsetParseError::UnterminatedQuote { .. })
    ));
    assert_eq!(
        state.apply(&decode_winset_command(b"\0unqualified=value\0").unwrap()),
        Err(WinsetStateError::MissingQualifiedControl(
            b"unqualified".to_vec()
        ))
    );
    assert_eq!(state.get(b"main.output", b"text"), Some(&b"qualified"[..]));
}

#[test]
fn client_visual_tracker_enforces_batch_and_handle_lifecycle() {
    let mut tracker = ClientVisualStateTracker::new(25);
    for appearance_id in [4, 6, 7] {
        tracker.register_appearance(appearance_id);
    }
    for reference in [2, 3] {
        tracker.register_atom_reference(reference);
    }
    let additions = common::hex("020e000200000000020004000000021c000201000000030006000000");
    let updates = decode_screen_updates(&additions).unwrap();
    tracker.apply_screen_updates(&updates).unwrap();
    assert_eq!(tracker.screen(0).unwrap().reference, 2);
    assert_eq!(tracker.screen(1).unwrap().appearance_id, 6);
    assert_eq!(
        tracker.apply_screen_updates(&updates),
        Err(ClientVisualStateError::DuplicateScreenIndex(0))
    );

    let removals = common::hex("010900000000000100");
    let decoded_removals = decode_screen_updates(&removals).unwrap();
    assert_eq!(
        decoded_removals[0].operation_kind(),
        rustydream_protocol::world::ScreenOperation::Remove
    );
    tracker.apply_screen_updates(&decoded_removals).unwrap();
    assert_eq!(tracker.screen(0), None);
    assert!(tracker.screen(1).is_some());
    let bad_trailer = common::hex("010901000000000101");
    assert_eq!(
        tracker.apply_screen_updates(&decode_screen_updates(&bad_trailer).unwrap()),
        Err(ClientVisualStateError::InvalidScreenRecord)
    );
    assert!(tracker.screen(1).is_some());

    let mut unowned = ClientVisualStateTracker::new(25);
    assert_eq!(
        unowned.apply_screen_updates(&updates),
        Err(ClientVisualStateError::UnknownAtomReference(2))
    );
    assert_eq!(unowned.screen(0), None);
    unowned.register_atom_reference(2);
    unowned.register_atom_reference(3);
    assert_eq!(
        unowned.apply_screen_updates(&updates),
        Err(ClientVisualStateError::UnknownAppearance(4))
    );
    assert_eq!(unowned.screen(0), None);

    let image_bytes = common::hex("0000000007000000070d0000000000");
    let image = decode_client_image_add(&image_bytes).unwrap();
    tracker.add_image(image).unwrap();
    assert_eq!(
        tracker.image(0).unwrap().1.typed_selector(),
        ClientImageLocationSelector::Turf
    );
    assert_eq!(
        tracker.image(0).unwrap().1.target().unwrap(),
        ClientImageLocationTarget::TurfIndex(13)
    );
    assert_eq!(
        tracker.add_image(image),
        Err(ClientVisualStateError::DuplicateImageHandle(0))
    );
    tracker.remove_image(0).unwrap();
    assert_eq!(
        tracker.remove_image(0),
        Err(ClientVisualStateError::UnknownImageHandle(0))
    );

    let out_of_bounds = ClientImageAdd {
        data: &[7, 25, 0, 0, 0, 0, 0],
        ..image
    };
    assert_eq!(
        tracker.add_image(out_of_bounds),
        Err(ClientVisualStateError::InvalidImageLocation)
    );
    let unknown_appearance = ClientImageAdd {
        appearance_id: 99,
        ..image
    };
    assert_eq!(
        tracker.add_image(unknown_appearance),
        Err(ClientVisualStateError::UnknownAppearance(99))
    );
    assert_eq!(tracker.image(0), None);

    for (selector, target) in [
        (1, ClientImageLocationTarget::ImplicitObject),
        (2, ClientImageLocationTarget::ImplicitMob),
    ] {
        let image = ClientImageAdd {
            image_handle: u32::from(selector),
            appearance_id: 7,
            data: &[selector, 0, 0, 0, 0, 0, 0],
        };
        tracker.add_image(image).unwrap();
        assert_eq!(
            tracker
                .image(u32::from(selector))
                .unwrap()
                .1
                .target()
                .unwrap(),
            target
        );
    }

    for data in [
        &[1, 1, 0, 0, 0, 0, 0][..],
        &[2, 1, 0, 0, 0, 0, 0][..],
        &[1, 0, 0, 0, 0, 1, 0][..],
    ] {
        let invalid = ClientImageAdd {
            image_handle: 10,
            appearance_id: 7,
            data,
        };
        assert_eq!(
            tracker.add_image(invalid),
            Err(ClientVisualStateError::InvalidImageLocation)
        );
        assert_eq!(tracker.image(10), None);
    }
}

#[test]
fn viewport_and_stat_forms_round_trip_losslessly() {
    let forms = [
        vec![4, 0, 0, 0, 0, 0, 0, 0],
        vec![8, 1, 1, 13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        vec![
            9, 1, 3, 0, 0, 0, 0, 1, 0, 5, 0, 0, 0, 1, 24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
    ];
    for bytes in forms {
        let decoded = decode_viewport_update(&bytes).unwrap();
        assert_eq!(encode_viewport_update_payload(&decoded).unwrap(), bytes);
    }

    let stat = rustydream_protocol::ui::StatPanelUpdate {
        fixed_prefix: [0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        panels: vec![&b"Status"[..], &b"Debug"[..]],
        control: [0; 11],
        row_count: 1,
        rows: b"Label\0\x06Value\0\x01\0\0\0",
    };
    let encoded = encode_stat_panel_update_payload(&stat).unwrap();
    let decoded = decode_stat_panel_update(&encoded).unwrap();
    let flags = decoded.update_flags();
    assert!(flags.clears_rows());
    assert!(flags.replaces_panels());
    assert!(flags.selects_panel());
    assert!(flags.sets_location());
    assert_eq!(flags.unknown_bits(), 0);
    assert_eq!(decoded.generation(), 1);
    let rows = decode_stat_rows(&decoded).unwrap();
    assert_eq!(
        encode_stat_rows_payload(&rows, [0; 2]).unwrap(),
        decoded.rows
    );
    let mut state = StatPanelState::default();
    state.apply(&decoded).unwrap();
    assert_eq!(state.panels(), &[b"Status".to_vec(), b"Debug".to_vec()]);
    assert!(state.has_row(1));
    let duplicates = [
        StatRow {
            label: b"A",
            value: StatValue::Null,
            row_id: 3,
        },
        StatRow {
            label: b"B",
            value: StatValue::Null,
            row_id: 3,
        },
    ];
    let duplicate_bytes = encode_stat_rows_payload(&duplicates, [0; 2]).unwrap();
    let duplicate_update = rustydream_protocol::ui::StatPanelUpdate {
        row_count: 2,
        rows: &duplicate_bytes,
        ..stat
    };
    assert_eq!(
        state.apply(&duplicate_update),
        Err(StatPanelStateError::DuplicateRowId(3))
    );
    assert_eq!(
        encode_viewport_update_payload(&ViewportUpdate::StatPanel(decoded)).unwrap(),
        encoded
    );
}

#[test]
fn stat_full_snapshots_replace_remove_clear_and_reorder_rows_transactionally() {
    let base = rustydream_protocol::ui::StatPanelUpdate {
        fixed_prefix: [0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        panels: vec![&b"Status"[..], &b"Debug"[..]],
        control: [0; 11],
        row_count: 2,
        rows: &[],
    };
    let initial_rows = [
        StatRow {
            label: b"First",
            value: StatValue::Text(b"one"),
            row_id: 10,
        },
        StatRow {
            label: b"Second",
            value: StatValue::NumberBits(2.0f32.to_bits()),
            row_id: 11,
        },
    ];
    let initial_bytes = encode_stat_rows_payload(&initial_rows, [0, 0]).unwrap();
    let initial = rustydream_protocol::ui::StatPanelUpdate {
        rows: &initial_bytes,
        ..base.clone()
    };
    let mut state = StatPanelState::default();
    state.apply(&initial).unwrap();
    assert_eq!(state.generation(), 1);
    assert_eq!(state.rows()[0].row_id, 10);
    assert_eq!(
        state.rows()[1].value,
        OwnedStatValue::NumberBits(2.0f32.to_bits())
    );

    let reordered_rows = [StatRow {
        label: b"Second renamed",
        value: StatValue::Null,
        row_id: 11,
    }];
    let reordered_bytes = encode_stat_rows_payload(&reordered_rows, [0, 0]).unwrap();
    let reordered = rustydream_protocol::ui::StatPanelUpdate {
        panels: vec![&b"Debug"[..], &b"Status renamed"[..]],
        row_count: 1,
        rows: &reordered_bytes,
        ..base.clone()
    };
    state.apply(&reordered).unwrap();
    assert_eq!(
        state.panels(),
        &[b"Debug".to_vec(), b"Status renamed".to_vec()]
    );
    assert_eq!(state.rows().len(), 1);
    assert_eq!(state.rows()[0].row_id, 11);
    assert!(!state.has_row(10));

    let empty_bytes = encode_stat_rows_payload(&[], [0, 0]).unwrap();
    let empty = rustydream_protocol::ui::StatPanelUpdate {
        panels: vec![],
        row_count: 0,
        rows: &empty_bytes,
        ..base
    };
    state.apply(&empty).unwrap();
    assert!(state.panels().is_empty());
    assert!(state.rows().is_empty());
}

#[test]
fn typed_stat_snapshot_encoder_covers_all_proven_tags_and_checks_count() {
    let rows = [
        StatRow {
            label: b"null",
            value: StatValue::Null,
            row_id: 0,
        },
        StatRow {
            label: b"text",
            value: StatValue::Text(b"value"),
            row_id: 1,
        },
        StatRow {
            label: b"number",
            value: StatValue::NumberBits(1.5f32.to_bits()),
            row_id: 2,
        },
        StatRow {
            label: b"ref1",
            value: StatValue::ReferenceType1(&[1; 8]),
            row_id: 3,
        },
        StatRow {
            label: b"ref3",
            value: StatValue::ReferenceType3(&[3; 10]),
            row_id: 4,
        },
    ];
    let update = rustydream_protocol::ui::StatPanelUpdate {
        fixed_prefix: [0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        panels: vec![b"Status"],
        control: [0; 11],
        row_count: rows.len() as u16,
        rows: &[],
    };
    let encoded = encode_typed_stat_panel_update_payload(&update, &rows).unwrap();
    let decoded = decode_stat_panel_update(&encoded).unwrap();
    assert_eq!(decode_stat_rows(&decoded).unwrap(), rows);
    assert_eq!(&decoded.rows[decoded.rows.len() - 2..], &[0, 0]);

    let mismatched = rustydream_protocol::ui::StatPanelUpdate {
        row_count: 4,
        ..update.clone()
    };
    assert!(encode_typed_stat_panel_update_payload(&mismatched, &rows).is_err());
    let wrong_profile = rustydream_protocol::ui::StatPanelUpdate {
        fixed_prefix: [0x06, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        ..update
    };
    assert!(encode_typed_stat_panel_update_payload(&wrong_profile, &rows).is_err());
}

#[test]
fn stat_delta_golden_updates_deletes_and_rejects_stale_generation_transactionally() {
    let golden = common::hex("000101004e756d6265722041002a0000a84200000000");
    let delta = decode_stat_panel_delta(&golden).unwrap();
    assert_eq!(delta.generation, 1);
    assert_eq!(delta.additions.len(), 1);
    assert_eq!(delta.additions[0].label, b"Number A");
    assert_eq!(delta.additions[0].row_id, 0);
    assert!(delta.deletions.is_empty());
    assert_eq!(encode_stat_panel_delta_payload(&delta).unwrap(), golden);
    for end in 0..golden.len() {
        assert!(decode_stat_panel_delta(&golden[..end]).is_err());
    }
    let mut trailing = golden.clone();
    trailing.push(0);
    assert!(decode_stat_panel_delta(&trailing).is_err());
    assert_eq!(
        decode_viewport_update(&golden).unwrap(),
        ViewportUpdate::StatPanelDelta(delta.clone())
    );

    let initial_rows = [
        StatRow {
            label: b"A",
            value: StatValue::Null,
            row_id: 0,
        },
        StatRow {
            label: b"B",
            value: StatValue::Null,
            row_id: 1,
        },
    ];
    let initial_bytes = encode_stat_rows_payload(&initial_rows, [0; 2]).unwrap();
    let initial = rustydream_protocol::ui::StatPanelUpdate {
        fixed_prefix: [0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        panels: vec![b"Status"],
        control: [0; 11],
        row_count: 2,
        rows: &initial_bytes,
    };
    let mut state = StatPanelState::default();
    state.apply(&initial).unwrap();
    state.apply_delta(&delta).unwrap();
    assert_eq!(state.rows()[0].label, b"Number A");

    let deleting = StatPanelDelta {
        generation: 1,
        additions: vec![],
        deletions: vec![0],
    };
    state.apply_delta(&deleting).unwrap();
    assert_eq!(state.rows().len(), 1);
    assert_eq!(state.rows()[0].label, b"B");
    assert_eq!(state.rows()[0].row_id, 0);

    let before = state.rows().to_vec();
    let stale = StatPanelDelta {
        generation: 2,
        ..deleting
    };
    assert_eq!(
        state.apply_delta(&stale),
        Err(StatPanelStateError::StaleGeneration {
            expected: 1,
            received: 2
        })
    );
    assert_eq!(state.rows(), before);
}

#[test]
fn stat_panel_selection_matches_the_static_006b_builder() {
    let golden = [2, 0, 7, b'D', b'e', b'b', b'u', b'g', 0];
    let selection = StatPanelSelection::decode_exact(&golden).unwrap();
    assert_eq!(selection.panel_index, 2);
    assert_eq!(selection.generation, 7);
    assert_eq!(selection.panel_name, b"Debug");
    assert_eq!(selection.encode_to_vec().unwrap(), golden);
    assert_eq!(
        ClientPacket::decode(kind::client::STAT_PANEL_SELECTION, &golden).unwrap(),
        ClientPacket::StatPanelSelection(selection)
    );
    for end in 0..golden.len() {
        assert!(StatPanelSelection::decode_exact(&golden[..end]).is_err());
    }

    let mut state = StatPanelState::default();
    state
        .apply_refresh(&rustydream_protocol::ui::StatPanelRefresh {
            generation: 7,
            panels: vec![b"Status", b"Admin", b"Debug"],
            selected_panel: 0,
            additions: vec![],
            deletions: vec![],
        })
        .unwrap();
    state.accept_selection(selection).unwrap();
    assert_eq!(state.selected_panel(), Some(2));

    let before = state.selected_panel();
    assert_eq!(
        state.accept_selection(StatPanelSelection {
            panel_name: b"Wrong",
            ..selection
        }),
        Err(StatPanelStateError::PanelNameMismatch { index: 2 })
    );
    assert_eq!(state.selected_panel(), before);
    assert_eq!(
        state.accept_selection(StatPanelSelection {
            generation: 6,
            ..selection
        }),
        Err(StatPanelStateError::StaleGeneration {
            expected: 7,
            received: 6
        })
    );
    assert_eq!(
        state.accept_selection(StatPanelSelection {
            panel_index: 3,
            panel_name: b"Missing",
            ..selection
        }),
        Err(StatPanelStateError::InvalidPanelIndex(3))
    );
}

#[test]
fn view_layout_and_visibility_index_follow_captured_differentials() {
    let before = rustydream_protocol::initialization::decode_view_layout(&common::hex(
        "030003000f000f0007000700050005000100010001000100",
    ))
    .unwrap();
    assert_eq!(before.phase(), ViewLayoutPhase::BeforeClientSetup);
    assert!(before.spans_match_phase());

    let ready = rustydream_protocol::initialization::decode_view_layout(&common::hex(
        "030003001100110009000900050005000200020002000200",
    ))
    .unwrap();
    assert_eq!(ready.phase(), ViewLayoutPhase::Ready);
    assert!(ready.spans_match_phase());
    let mut state = VisibilityState::new(2);
    state.apply_layout(ready).unwrap();
    assert_eq!(state.layout_revision(), 1);
    assert_eq!(state.last_layout_delta(), None);
    let update = ViewportUpdate::DeltaCode(13);
    let typed_index = update.visibility_index().unwrap();
    assert_eq!(typed_index.phase, VisibilityIndexPhase::Delta);
    assert_eq!(typed_index.control_profile(), [8, 1, 1]);
    state.apply_update(&update).unwrap();
    assert_eq!(state.index_phase(), Some(VisibilityIndexPhase::Delta));
    assert_eq!(state.view_size(), Some([5, 5]));
    assert_eq!(state.coordinates(), Some([2, 2, 2]));
    assert_eq!(
        state.apply_update(&ViewportUpdate::DeltaCode(18)),
        Err(VisibilityStateError::TurfIndexOutOfRange {
            index: 18,
            cells: 18,
        })
    );
    assert_eq!(state.index_phase(), Some(VisibilityIndexPhase::Delta));

    let initial = ViewportUpdate::InitialIndex(8);
    assert_eq!(
        initial.visibility_index().unwrap().control_profile(),
        [9, 1, 3]
    );
    state.apply_update(&initial).unwrap();
    assert_eq!(state.index_phase(), Some(VisibilityIndexPhase::Initial));
    assert_eq!(state.coordinates(), Some([3, 3, 1]));

    let rectangular = rustydream_protocol::initialization::decode_view_layout(&common::hex(
        "0300030011000f0009000700050003000200020002000200",
    ))
    .unwrap();
    state.apply_layout(rectangular).unwrap();
    let delta = state.last_layout_delta().unwrap();
    assert!(!delta.world_dimensions_changed);
    assert!(delta.view_size_changed);
    assert!(delta.derived_layout_changed);
    assert_eq!(state.layout_revision(), 2);
    state.apply_layout(rectangular).unwrap();
    assert!(state.last_layout_delta().unwrap().is_unchanged());
    assert_eq!(state.layout_revision(), 2);
}

#[test]
fn view_layout_preserves_asymmetric_axis_overscan_order() {
    use rustydream_protocol::initialization::{
        ViewLayout, ViewOverscan, encode_view_layout_payload,
    };

    let layout = ViewLayout {
        world_width: 31,
        world_height: 17,
        outer_span: [22, 20],
        padded_span: [14, 12],
        view_size: [9, 5],
        overscan: ViewOverscan {
            leading: [1, 3],
            trailing: [4, 4],
        },
    };
    assert!(layout.spans_match_phase());
    assert_eq!(layout.horizontal().world_size, 31);
    assert_eq!(layout.horizontal().padded_center(), Some(5));
    assert_eq!(layout.horizontal().outer_extra(), Some(8));
    assert_eq!(layout.vertical().world_size, 17);
    assert_eq!(layout.vertical().padded_center(), Some(5));
    assert_eq!(layout.vertical().outer_extra(), Some(8));
    let encoded = encode_view_layout_payload(layout);
    assert_eq!(
        rustydream_protocol::initialization::decode_view_layout(&encoded).unwrap(),
        layout
    );

    let mut state = VisibilityState::new(1);
    state.apply_layout(layout).unwrap();
    assert_eq!(state.layout(), Some(layout));

    state.apply_update(&ViewportUpdate::DeltaCode(500)).unwrap();
    let smaller_world = ViewLayout {
        world_width: 1,
        world_height: 1,
        ..layout
    };
    assert_eq!(
        state.apply_layout(smaller_world),
        Err(VisibilityStateError::TurfIndexOutOfRange {
            index: 500,
            cells: 1,
        })
    );
    assert_eq!(state.layout(), Some(layout));

    let invalid = ViewLayout {
        outer_span: [23, 20],
        ..layout
    };
    assert_eq!(
        state.apply_layout(invalid),
        Err(VisibilityStateError::InvalidLayout)
    );
    assert_eq!(state.layout(), Some(layout));
}

#[test]
fn viewport_selector_transitions_and_unknowns_are_lossless() {
    let mut state = VisibilityState::new(1);
    state
        .apply_update(&ViewportUpdate::CacheHitAcknowledgement)
        .unwrap();
    assert!(state.cache_confirmed());

    let stat = rustydream_protocol::ui::StatPanelUpdate {
        fixed_prefix: [0x0f, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        panels: vec![&b"Status"[..]],
        control: [0; 11],
        row_count: 0,
        rows: &[],
    };
    state
        .apply_update(&ViewportUpdate::StatPanel(stat))
        .unwrap();
    assert_eq!(state.stat_update_count(), 1);

    let raw = [0x44, 1, 2, 3];
    let unknown = decode_viewport_update(&raw).unwrap();
    assert!(matches!(
        unknown,
        ViewportUpdate::Unknown { selector: 0x44, .. }
    ));
    assert_eq!(encode_viewport_update_payload(&unknown).unwrap(), raw);
    state.apply_update(&unknown).unwrap();
    assert_eq!(state.last_unknown_selector(), Some(0x44));

    assert!(decode_viewport_update(&[8, 1, 1]).is_err());
    assert!(decode_viewport_update(&[9, 1, 3]).is_err());
    assert!(decode_viewport_update(&[15, 1]).is_err());
}

#[test]
fn animation_forms_round_trip_losslessly() {
    let start =
        common::hex("02020000000400000000000101000a0000000b00000000007041010000004000020000000000");
    let decoded = decode_animation_update(&start).unwrap();
    assert_eq!(encode_animation_update_payload(decoded).unwrap(), start);

    let parallel = common::hex(
        "020000000002000000a0c0010200040000000900000000004041010000008000010000000000090000000a0000000000004101000000000400000000020000000000",
    );
    let base = decode_animation_update(&parallel[..38]).unwrap();
    let continuation = decode_parallel_animation_continuation(&parallel).unwrap();
    assert!(continuation.is_valid());
    assert_eq!(
        encode_parallel_animation_payload(base, continuation).unwrap(),
        parallel
    );
    let lossless = decode_animation_update(&parallel).unwrap();
    assert_eq!(encode_animation_update_payload(lossless).unwrap(), parallel);

    for invalid in [
        rustydream_protocol::world::ParallelAnimationContinuation {
            flags: 0,
            ..continuation
        },
        rustydream_protocol::world::ParallelAnimationContinuation {
            chain_index: 0,
            ..continuation
        },
        rustydream_protocol::world::ParallelAnimationContinuation {
            reserved: 1,
            ..continuation
        },
        rustydream_protocol::world::ParallelAnimationContinuation {
            duration: f32::NAN,
            ..continuation
        },
    ] {
        assert!(encode_parallel_animation_payload(base, invalid).is_err());
    }
}

#[test]
fn animation_tracker_validates_parallel_sequence_and_interruption() {
    assert!(AnimationEasing(0x40).ease_in());
    assert!(!AnimationEasing(0x40).ease_out());
    assert!(AnimationEasing(0xc0).ease_in() && AnimationEasing(0xc0).ease_out());
    assert_eq!(AnimationEasing(0xc5).base_mode(), 5);
    assert_eq!(AnimationEasing(0).mode(), AnimationEasingMode::Linear);
    assert_eq!(AnimationEasing(0x41).mode(), AnimationEasingMode::Sine);
    assert_eq!(AnimationEasing(8).mode(), AnimationEasingMode::Jump);
    assert_eq!(AnimationEasing(63).mode(), AnimationEasingMode::Unknown(63));
    assert!(AnimationFlags(4).parallel());
    let all_known = AnimationFlags(0x1f);
    assert!(all_known.end_now());
    assert!(all_known.linear_transform());
    assert!(all_known.parallel());
    assert!(all_known.slice());
    assert!(all_known.end_loop());
    assert_eq!(all_known.unknown_bits(), 0);
    assert_eq!(AnimationFlags(0x24).unknown_bits(), 0x20);
    assert_eq!(DM_ANIMATION_RELATIVE, 0x0100);
    assert_eq!(DM_ANIMATION_CONTINUE, 0x0200);
    for control in [
        AnimationExtendedControl::Relative,
        AnimationExtendedControl::Continue,
    ] {
        assert!(control.dm_value() > u16::from(u8::MAX));
        assert_eq!(
            control.wire_mapping(),
            AnimationExtendedControlWireMapping::SerialContinuationTopology
        );
    }

    let parallel = common::hex(
        "020000000002000000a0c0010200040000000900000000004041010000008000010000000000090000000a0000000000004101000000000400000000020000000000",
    );
    let update = decode_animation_update(&parallel).unwrap();
    let mut tracker = AnimationStateTracker::default();
    tracker.apply(&update).unwrap();
    assert_eq!(tracker.active(2).unwrap().step_count, 2);

    let mut stale = update;
    stale.sequence = Some(0);
    assert!(matches!(
        tracker.apply(&stale),
        Err(AnimationStateError::StaleSequence { .. })
    ));
    assert_eq!(tracker.active(2).unwrap().sequence, 1);

    let mut malformed = update;
    let mut step = malformed.parallel_continuation.unwrap();
    step[26] = 1;
    malformed.parallel_continuation = Some(step);
    assert_eq!(
        tracker.apply(&malformed),
        Err(AnimationStateError::InvalidParallelContinuation)
    );

    let completion = decode_animation_update(&[2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    tracker.apply(&completion).unwrap();
    assert_eq!(tracker.active(2), None);
    assert_eq!(
        tracker.apply(&completion),
        Err(AnimationStateError::UnknownCompletion(2))
    );
}

#[test]
fn basic_world_settings_round_trip() {
    assert_eq!(
        decode_tick_interval(&encode_tick_interval_payload(
            rustydream_protocol::initialization::TickInterval::duplicated(100),
        ))
        .unwrap(),
        rustydream_protocol::initialization::TickInterval::duplicated(100)
    );
    let dimensions = IconDimensions {
        width: 32,
        height: 48,
        control: rustydream_protocol::initialization::IconDimensionControl(0),
    };
    assert_eq!(
        decode_icon_dimensions(&encode_icon_dimensions_payload(dimensions)).unwrap(),
        dimensions
    );
    let bounds = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    assert_eq!(
        decode_view_bounds(&encode_view_bounds_payload(bounds)).unwrap(),
        bounds
    );
}

#[test]
fn icon_dimension_state_matches_receiver_normalization_and_modes() {
    use rustydream_protocol::initialization::{
        IconDimensionControl, IconDimensionState, IconDimensions, IconLayoutMode, NativeIconMode,
    };

    let zero = IconDimensionState::from_wire(IconDimensions {
        width: 0,
        height: 0,
        control: IconDimensionControl(0),
    });
    assert_eq!([zero.effective_width, zero.effective_height], [32, 32]);
    assert!(zero.native_icons());
    assert_eq!(zero.layout, IconLayoutMode::HeightStride);
    assert_eq!(zero.native_icon_mode, NativeIconMode::Enabled);

    let rectangular = IconDimensionState::from_wire(IconDimensions {
        width: 24,
        height: 48,
        control: IconDimensionControl(0),
    });
    assert_eq!(rectangular.render_stride, 48);
    assert_eq!(rectangular.maximum_extent, 48);

    let special_large = IconDimensionState::from_wire(IconDimensions {
        width: u16::MAX,
        height: 7,
        control: IconDimensionControl(0x8002),
    });
    assert_eq!(special_large.render_stride, u16::MAX);
    assert_eq!(special_large.maximum_extent, u16::MAX);
    assert!(!special_large.native_icons());
    assert_eq!(special_large.layout, IconLayoutMode::WidthStrideMode2);
    assert_eq!(special_large.native_icon_mode, NativeIconMode::Disabled);
    let mode_one = IconDimensionState::from_wire(IconDimensions {
        width: 24,
        height: 48,
        control: IconDimensionControl::from_parts(
            IconLayoutMode::WidthStrideMode1,
            NativeIconMode::Enabled,
        )
        .unwrap(),
    });
    assert_eq!([mode_one.render_stride, mode_one.maximum_extent], [24, 24]);
    let unknown = IconDimensionState::from_wire(IconDimensions {
        width: 24,
        height: 48,
        control: IconDimensionControl::from_parts(
            IconLayoutMode::Unknown(3),
            NativeIconMode::Disabled,
        )
        .unwrap(),
    });
    assert_eq!(unknown.layout, IconLayoutMode::Unknown(3));
    assert_eq!([unknown.render_stride, unknown.maximum_extent], [48, 48]);
    assert!(
        IconDimensionControl::from_parts(IconLayoutMode::Unknown(0), NativeIconMode::Enabled)
            .is_none()
    );
    assert!(
        IconDimensionControl::from_parts(IconLayoutMode::Unknown(0x8000), NativeIconMode::Enabled)
            .is_none()
    );
    let encoded = encode_icon_dimensions_payload(special_large.wire);
    assert_eq!(
        decode_icon_dimensions(&encoded).unwrap(),
        special_large.wire
    );
}

#[test]
fn tick_timing_state_applies_runtime_override_and_zero_fallback() {
    use rustydream_protocol::initialization::{TickInterval, TickTimingState};

    let mut state = TickTimingState::default();
    assert_eq!(state.effective_milliseconds(), None);
    state.apply(TickInterval {
        base_milliseconds: 100,
        runtime_milliseconds: Some(50),
    });
    assert_eq!(state.effective_milliseconds(), Some(50));
    state.apply(TickInterval {
        base_milliseconds: 200,
        runtime_milliseconds: Some(0),
    });
    assert_eq!(state.effective_milliseconds(), Some(200));
}

#[test]
fn sound_semantics_preserve_base_and_extended_variants() {
    let command = SoundCommand {
        resource_index: 0,
        flags: SOUND_FLAG_REPEAT,
        channel: 7,
        volume_wire: 107,
        trailing: 0,
        extension: Some(SoundExtension {
            marker: 1,
            pan_wire: 0x41,
            reserved: 0,
            frequency_bits: 16_000.0_f32.to_bits(),
            priority: 200,
            status: 0,
            environment: 5,
        }),
        spatial_extension: None,
    };
    assert_eq!(command.operation(), SoundOperation::PlayOrUpdate);
    assert_eq!(
        command.wait(),
        Some(rustydream_protocol::ui::SoundWait::Immediate)
    );
    assert!(command.repeats());
    assert_eq!(command.sound_flags().unknown_bits(), 0);
    assert_eq!(
        command.sound_flags().status_mapping(),
        SoundStatusWireMapping::NotInFlags
    );
    assert_eq!(
        command.spatial_mapping(),
        SoundSpatialWireMapping::MarkerTwoFloatVector
    );
    // Language-level constants do not establish positions in this wire word.
    for unproven_dm_status in [
        DM_SOUND_STATUS_MUTE,
        DM_SOUND_STATUS_PAUSED,
        DM_SOUND_STATUS_STREAM,
        DM_SOUND_STATUS_UPDATE,
    ] {
        assert_eq!(
            rustydream_protocol::ui::SoundFlags::from_raw(unproven_dm_status).unknown_bits(),
            unproven_dm_status
        );
    }
    assert!((command.volume_percent_approx() - 41.96).abs() < 0.01);
    assert_eq!(command.extension.unwrap().frequency(), 16_000.0);
    assert_eq!(
        command.extension.unwrap().frequency_kind(),
        SoundFrequency::Hertz(16_000.0)
    );
    assert_eq!(
        command.extension.unwrap().environment_kind(),
        SoundEnvironment::Preset(5)
    );
    assert_eq!(
        command.extension.unwrap().pan_kind(),
        rustydream_protocol::ui::SoundPan::Encoded(0x41)
    );
    assert!((command.extension.unwrap().pan_kind().dm_approx() + 49.61).abs() < 0.02);
    assert_eq!(command.extension.unwrap().priority(), 200);
    assert_eq!(
        decode_sound_command(&encode_sound_command_payload(command)).unwrap(),
        command
    );

    let stop = SoundCommand {
        resource_index: u16::MAX,
        flags: 0,
        channel: 7,
        volume_wire: u8::MAX,
        trailing: 0,
        extension: None,
        spatial_extension: None,
    };
    assert_eq!(stop.operation(), SoundOperation::Stop);
    assert!(!stop.repeats());
    assert_eq!(
        encode_validated_sound_command_payload(stop).unwrap().len(),
        9
    );
    assert_eq!(SoundVolume::from_dm(42).unwrap().wire(), 107);
    assert_eq!(SoundVolume::from_dm(10).unwrap().wire(), 26);
    assert!(SoundVolume::from_dm(101).is_err());
}

#[test]
fn validated_sound_encoder_rejects_capture_invariant_violations() {
    let base = SoundCommand {
        resource_index: 0,
        flags: 0x8000_0000,
        channel: 4,
        volume_wire: 128,
        trailing: 0,
        extension: Some(SoundExtension {
            marker: 1,
            pan_wire: 128,
            reserved: 0,
            frequency_bits: 0,
            priority: 0,
            status: 0,
            environment: u8::MAX,
        }),
        spatial_extension: None,
    };
    assert_eq!(base.sound_flags().unknown_bits(), 0x8000_0000);
    assert_eq!(
        base.extension.unwrap().frequency_kind(),
        SoundFrequency::Default
    );
    assert_eq!(
        base.extension.unwrap().environment_kind(),
        SoundEnvironment::Default
    );
    assert_eq!(
        base.extension.unwrap().pan_kind(),
        rustydream_protocol::ui::SoundPan::Centered
    );
    let bytes = encode_validated_sound_command_payload(base).unwrap();
    assert_eq!(decode_sound_command(&bytes).unwrap(), base);

    let waiting = SoundCommand {
        flags: SOUND_FLAG_WAIT,
        ..base
    };
    assert_eq!(
        waiting.wait(),
        Some(rustydream_protocol::ui::SoundWait::WaitForChannel)
    );
    assert!(encode_validated_sound_command_payload(waiting).is_ok());
    let invalid_wait = SoundCommand {
        trailing: 2,
        ..base
    };
    assert_eq!(invalid_wait.wait(), None);
    assert!(encode_validated_sound_command_payload(invalid_wait).is_err());
    assert!(
        encode_validated_sound_command_payload(SoundCommand {
            extension: Some(SoundExtension {
                marker: 2,
                ..base.extension.unwrap()
            }),
            ..base
        })
        .is_err()
    );
    assert!(
        encode_validated_sound_command_payload(SoundCommand {
            extension: Some(SoundExtension {
                reserved: 1,
                ..base.extension.unwrap()
            }),
            ..base
        })
        .is_err()
    );
}

#[test]
fn sound_channel_tracker_distinguishes_vacancy_collision_and_stop() {
    let command = |resource_index, channel| SoundCommand {
        resource_index,
        flags: 0,
        channel,
        volume_wire: 128,
        trailing: 0,
        extension: None,
        spatial_extension: None,
    };
    let mut channels = SoundChannelTracker::new();
    assert_eq!(
        channels.apply(command(4, 7)),
        SoundChannelTransition::Started {
            channel: 7,
            resource_index: 4,
        }
    );
    assert_eq!(
        channels.apply(command(9, 7)),
        SoundChannelTransition::Occupied {
            channel: 7,
            previous_resource_index: 4,
            resource_index: 9,
        }
    );
    assert_eq!(channels.resource_on_channel(7), Some(9));
    let unknown_status = SoundCommand {
        flags: 0x10,
        ..command(12, 7)
    };
    assert_eq!(
        channels.apply(unknown_status),
        SoundChannelTransition::UnclassifiedFlags {
            channel: 7,
            flags: 0x10,
        }
    );
    assert_eq!(channels.resource_on_channel(7), Some(9));
    let stop = SoundCommand {
        resource_index: u16::MAX,
        volume_wire: u8::MAX,
        ..command(0, 7)
    };
    assert_eq!(
        channels.apply(stop),
        SoundChannelTransition::Stopped {
            channel: 7,
            previous_resource_index: 9,
        }
    );
    assert_eq!(
        channels.apply(stop),
        SoundChannelTransition::StopOnVacantChannel { channel: 7 }
    );
}

#[test]
fn prompt_request_matches_516_capture_and_round_trips() {
    let request = PromptRequest {
        title: b"Title",
        default_value: b"Default",
        help: b"Help",
        input_flags: 0x84,
        descriptor_flags: 0,
        prompt_id: 7,
    };
    let encoded = request.encode_to_vec().unwrap();
    assert_eq!(encoded, b"Title\0Default\0Help\0\x84\0\0\0\0\0\x07\0\0\0");
    assert_eq!(PromptRequest::decode_exact(&encoded).unwrap(), request);
    common::every_truncation(&encoded, |bytes| {
        assert!(PromptRequest::decode_exact(bytes).is_err());
    });
}

#[test]
fn prompt_flags_share_verb_input_classes_and_choice_source_semantics() {
    use rustydream_protocol::typed_value::{
        ClientReferenceKey, ClientReferenceObjectClass, ClientReferenceRegistry, ClientTypedValue,
    };
    use rustydream_protocol::ui::{PromptChoiceSource, PromptInputFlags};

    let choice = PromptRequest {
        title: b"choice",
        default_value: b"",
        help: b"",
        input_flags: 0,
        descriptor_flags: 0x4000,
        prompt_id: 9,
    };
    assert_eq!(choice.choice_source(), PromptChoiceSource::ExternalList);
    for tag in 0..=4 {
        assert!(choice.accepts_value_tag(tag));
    }

    let reference = PromptRequest {
        input_flags: PromptInputFlags::MOB | PromptInputFlags::OBJ,
        descriptor_flags: 0,
        ..choice
    };
    assert!(reference.input().reference_only());
    assert!(reference.accepts_value_tag(3));
    assert!(!reference.accepts_value_tag(1));
    assert!(reference.accepts_value_tag(2));
    assert!(!reference.accepts_value_tag(4));
    let mut registry = ClientReferenceRegistry::default();
    registry
        .register(
            ClientReferenceKey { kind: 5, index: 7 },
            ClientReferenceObjectClass::Mob,
            "captain",
        )
        .unwrap();
    registry
        .register(
            ClientReferenceKey { kind: 5, index: 8 },
            ClientReferenceObjectClass::Turf,
            "bridge turf",
        )
        .unwrap();
    assert_eq!(
        reference.resolve_reference_reply(ClientTypedValue::reference(5, 7, b"captain"), &registry),
        Some(&"captain")
    );
    assert_eq!(
        reference
            .resolve_reference_reply(ClientTypedValue::reference(5, 8, b"bridge turf"), &registry,),
        None
    );

    let nullable_reference = PromptRequest {
        input_flags: PromptInputFlags::TURF | PromptInputFlags::NULLABLE,
        ..reference
    };
    assert!(nullable_reference.accepts_value_tag(0));
    assert!(nullable_reference.accepts_value_tag(3));

    let file = PromptRequest {
        input_flags: PromptInputFlags::FILE | PromptInputFlags::NULLABLE,
        descriptor_flags: 0,
        ..choice
    };
    assert!(file.input().contains(PromptInputFlags::FILE));
    assert!(file.input().nullable());
    // Static analysis proves file/resource conversion is external to 0x0062,
    // so non-null shared-value tags remain intentionally unconstrained.
    assert!(file.accepts_value_tag(2));
    assert!(file.accepts_value_tag(4));

    let number = PromptRequest {
        input_flags: PromptInputFlags::NUMBER,
        descriptor_flags: 0,
        ..choice
    };
    assert!(number.accepts_value_tag(1));
    assert!(!number.accepts_value_tag(2));
    assert!(!number.accepts_value_tag(0));
}

#[test]
fn animation_high_dm_flags_are_never_truncated_into_the_wire_byte() {
    assert_eq!(
        AnimationFlags::try_from_dm_flags(DM_ANIMATION_RELATIVE),
        Err(AnimationFlagProjectionError::RequiresSerialContinuationContext(DM_ANIMATION_RELATIVE))
    );
    assert_eq!(
        AnimationFlags::try_from_dm_flags(DM_ANIMATION_CONTINUE),
        Err(AnimationFlagProjectionError::RequiresSerialContinuationContext(DM_ANIMATION_CONTINUE))
    );
    let flags = AnimationFlags::try_from_dm_flags(0x04 | 0x08 | 0x80).unwrap();
    let evidence = flags.evidence();
    assert_eq!(evidence.capture_proven, 0x04);
    assert_eq!(evidence.language_named, 0x08);
    assert_eq!(evidence.unknown, 0x80);
}

#[test]
fn headless_relative_continue_animation_chains_are_exact_and_typed() {
    for (hex, expected_steps) in [
        (
            "020000000002000000a0c001020004000000060000000000a04001000000000001000000000006000000070000000000a0400100000000002f70",
            1,
        ),
        (
            "02000000000200000020c101030004000000060000000000a04001000000000001000000000006000000070000000000a0400100000000002f7007000000070000000000a0400100000000000000",
            2,
        ),
    ] {
        let bytes = common::hex(hex);
        let update = decode_animation_update(&bytes).unwrap();
        assert_eq!(encode_animation_update_payload(update).unwrap(), bytes);
        let serial = update.serial_continuation.expect("captured serial chain");
        assert_eq!(serial.step_count(), expected_steps);
        assert!(
            serial
                .steps()
                .iter()
                .all(|step| step.duration == 5.0 && step.loop_count == 1)
        );
        assert!(matches!(
            (serial, expected_steps),
            (SerialAnimationContinuation::One(_), 1) | (SerialAnimationContinuation::Two(_), 2)
        ));
        assert_eq!(
            SerialAnimationContinuation::try_from_steps(&serial.steps()).unwrap(),
            serial
        );
    }
    assert!(SerialAnimationContinuation::try_from_steps(&[]).is_err());
    assert!(
        SerialAnimationContinuation::try_from_steps(&[
            rustydream_protocol::world::SerialAnimationStep {
                from_appearance: 1,
                to_appearance: 2,
                duration: f32::NAN,
                loop_count: 1,
                trailer: [0; 4],
            },
        ])
        .is_err()
    );
}

#[test]
fn dm_sound_status_and_spatial_axes_have_capture_backed_wire_locations() {
    assert_eq!(DmSoundStatus::Mute.value(), DM_SOUND_STATUS_MUTE);
    assert_eq!(DmSoundStatus::Paused.value(), DM_SOUND_STATUS_PAUSED);
    assert_eq!(DmSoundStatus::Stream.value(), DM_SOUND_STATUS_STREAM);
    assert_eq!(DmSoundStatus::Update.value(), DM_SOUND_STATUS_UPDATE);
    for status in [
        DmSoundStatus::Mute,
        DmSoundStatus::Paused,
        DmSoundStatus::Stream,
        DmSoundStatus::Update,
    ] {
        assert_eq!(
            status.wire_mapping(),
            SoundStatusWireMapping::PropertiesStatusByte(status.value() as u8)
        );
    }
    for axis in [
        DmSoundSpatialAxis::X,
        DmSoundSpatialAxis::Y,
        DmSoundSpatialAxis::Z,
    ] {
        assert_eq!(
            axis.wire_mapping(),
            SoundSpatialWireMapping::MarkerTwoFloatVector
        );
    }
}

#[test]
fn official_full_sound_differential_maps_wait_status_and_spatial_families() {
    let wait = decode_sound_command(&sound_hex("000000000001036600")).unwrap();
    assert_eq!(wait.flags, SOUND_FLAG_WAIT);
    assert_eq!(
        wait.wait(),
        Some(rustydream_protocol::ui::SoundWait::WaitForChannel)
    );

    for (status, hex) in [
        (1, "000000000000096600018000000000000001ff"),
        (2, "0000000000000a6600018000000000000002ff"),
        (4, "0000000000000b6600018000000000000004ff"),
        (16, "0000000000000c6600018000000000000010ff"),
    ] {
        let command = decode_sound_command(&sound_hex(hex)).unwrap();
        let extension = command.extension.unwrap();
        assert_eq!(extension.priority(), 0);
        assert_eq!(extension.status(), status);
        assert_eq!(encode_sound_command_payload(command), sound_hex(hex));
        let mut tracker = SoundChannelTracker::new();
        assert_eq!(
            tracker.apply(command),
            SoundChannelTransition::Status {
                channel: command.channel,
                status,
                occupied_resource_index: None,
            }
        );
        assert_eq!(tracker.resource_on_channel(command.channel), None);
    }

    let spatial_hex = "000000000000086600020000803f000000c0000040400000803f";
    let spatial = decode_sound_command(&sound_hex(spatial_hex)).unwrap();
    let extension = spatial.spatial_extension.unwrap();
    assert_eq!(extension.marker, 2);
    assert_eq!(
        (
            extension.x(),
            extension.y(),
            extension.z(),
            extension.falloff()
        ),
        (1.0, -2.0, 3.0, 1.0)
    );
    assert_eq!(
        encode_sound_command_payload(spatial),
        sound_hex(spatial_hex)
    );
}

#[test]
fn official_sound_followup_proves_falloff_and_composable_bits() {
    for (expected, hex) in [
        (1.0, "0000000000000d6600020000803f00000000000000000000803f"),
        (0.25, "0000000000000e6600020000803f00000000000000000000803e"),
        (2.5, "0000000000000f6600020000803f000000000000000000002040"),
    ] {
        let command = decode_sound_command(&sound_hex(hex)).unwrap();
        assert_eq!(command.spatial_extension.unwrap().falloff(), expected);
        assert_eq!(encode_sound_command_payload(command), sound_hex(hex));
    }

    let combined_flags = decode_sound_command(&sound_hex("000000000101106600")).unwrap();
    assert_eq!(combined_flags.flags, SOUND_FLAG_REPEAT | SOUND_FLAG_WAIT);
    assert!(combined_flags.repeats());
    assert_eq!(
        combined_flags.wait(),
        Some(rustydream_protocol::ui::SoundWait::WaitForChannel)
    );

    let combined_status =
        decode_sound_command(&sound_hex("000000000000116600018000000000000011ff")).unwrap();
    let combined_extension = combined_status.extension.unwrap();
    assert_eq!(combined_extension.status(), 0x11);
    assert!(combined_extension.status_flags().mute());
    assert!(combined_extension.status_flags().update());
    assert!(!combined_extension.status_flags().paused());
    assert!(!combined_extension.status_flags().stream());
    assert_eq!(combined_extension.status_flags().unknown_bits(), 0);
    assert!(encode_validated_sound_command_payload(combined_status).is_ok());
}

fn sound_hex(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn alert_request_matches_516_capture_and_round_trips() {
    let request = AlertRequest {
        prompt_id: 7,
        help: b"Help",
        title: b"Title",
        buttons: vec![&b"OK"[..], &b"Cancel"[..]],
    };
    let encoded = request.encode_to_vec().unwrap();
    assert_eq!(encoded, b"\x07\0\0\0Help\0Title\0\x02\0OK\0Cancel\0");
    assert_eq!(AlertRequest::decode_exact(&encoded).unwrap(), request);
    common::every_truncation(&encoded, |bytes| {
        assert!(AlertRequest::decode_exact(bytes).is_err());
    });
}

#[test]
fn alert_supports_zero_through_three_buttons_and_stock_ok_fallback() {
    for count in 0..=3 {
        let labels = [&b"One"[..], &b"Two"[..], &b"Three"[..]];
        let request = AlertRequest {
            prompt_id: count as u32,
            help: b"help",
            title: b"title",
            buttons: labels[..count].to_vec(),
        };
        let encoded = request.encode_to_vec().unwrap();
        assert_eq!(AlertRequest::decode_exact(&encoded).unwrap(), request);
    }

    let no_buttons = AlertRequest {
        prompt_id: 9,
        help: b"",
        title: b"notice",
        buttons: vec![],
    };
    assert!(no_buttons.uses_synthesized_ok());
    assert_eq!(no_buttons.default_button(), b"OK");

    let trailing_empty = AlertRequest {
        buttons: vec![&b"Yes"[..], &b""[..], &b""[..]],
        ..no_buttons
    };
    assert_eq!(trailing_empty.effective_button_count(), 1);
    assert_eq!(trailing_empty.default_button(), b"Yes");

    let too_many = AlertRequest {
        buttons: vec![&b"1"[..], &b"2"[..], &b"3"[..], &b"4"[..]],
        ..no_buttons
    };
    assert!(too_many.encode_to_vec().is_err());
}

#[test]
fn ui_request_encoders_reject_invalid_values_without_partial_write() {
    let invalid = PromptRequest {
        title: b"bad\0title",
        default_value: b"",
        help: b"",
        input_flags: 4,
        descriptor_flags: 0,
        prompt_id: 0,
    };
    let mut writer = WireWriter::new();
    writer.write_u8(0xaa);
    assert_eq!(
        invalid.encode(&mut writer),
        Err(WireError::InteriorNul { offset: 3 })
    );
    assert_eq!(writer.as_slice(), &[0xaa]);

    let impossible = [0, 0, 0, 0, 0, 0, 3, 0, b'A', 0];
    assert!(AlertRequest::decode_exact(&impossible).is_err());
}

#[test]
fn appearance_and_ui_commands_round_trip() {
    let assignment = AppearanceAssignment {
        target: rustydream_protocol::world::AppearanceAssignmentTarget::AtomTableIndex(42),
        appearance_id: 7,
        reserved: 0xa5,
    };
    assert_eq!(
        decode_appearance_assignment(&encode_appearance_assignment_payload(assignment)).unwrap(),
        assignment
    );

    let browser = encode_browser_content_payload(b"<b>hello</b>", b"window", 0).unwrap();
    let decoded = decode_browser_content(&browser).unwrap();
    assert_eq!(decoded.options, b"window");
    assert_eq!(decoded.html, b"<b>hello</b>");
    assert_eq!(decoded.operation_kind(), BrowserOperation::InstallOrUpdate);

    let binary = encode_browser_content_payload(&[0xff, b'x'], b"window=legacy", 0).unwrap();
    assert_eq!(decode_browser_content(&binary).unwrap().html, &[0xff, b'x']);
    let close = encode_browser_close_payload(b"window=legacy").unwrap();
    assert_eq!(
        decode_browser_content(&close).unwrap().operation_kind(),
        BrowserOperation::Close
    );
    let update =
        encode_browser_install_or_update_payload(b"<b>updated</b>", b"window=legacy").unwrap();
    assert_eq!(
        decode_browser_content(&update).unwrap().operation_kind(),
        BrowserOperation::InstallOrUpdate
    );

    let interface = encode_interface_definition_payload(b"menu \"main\"\n");
    assert_eq!(
        decode_interface_definition(&interface).unwrap().definition,
        b"menu \"main\"\n"
    );

    let output = encode_targeted_output_payload(b"hello", b"output").unwrap();
    let decoded = decode_targeted_output(&output).unwrap();
    assert_eq!(decoded.text, b"hello");
    assert_eq!(decoded.control, b"output");

    let winset =
        encode_winset_command_payload(b"default", b"is-visible=true;text=updated").unwrap();
    let decoded = decode_winset_command(&winset).unwrap();
    assert_eq!(decoded.control, b"default");
    assert_eq!(decoded.parameters, b"is-visible=true;text=updated");
    let assignments = decoded.simple_assignments().unwrap();
    assert_eq!(assignments[0].property, b"is-visible");
    assert_eq!(assignments[0].value, b"true");
    assert_eq!(assignments[1].property, b"text");
    assert_eq!(assignments[1].value, b"updated");
}

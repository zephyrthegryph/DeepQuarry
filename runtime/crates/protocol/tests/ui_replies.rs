use rustydream_protocol::{
    codec::{WireDecode, WireEncode, WireError, WireWriter},
    packet::{ClientPacket, kind},
    typed_value::ClientTypedValue,
    ui::{
        AlertReply, AlertReplySelection, AlertRequest, PROMPT_REPLY_TEXT_TAG, PromptInputFlags,
        PromptReply, PromptRequest, UiCorrelationError, UiCorrelationState,
        encode_prompt_reply_payload,
    },
};

#[test]
fn text_prompt_reply_golden_round_trip() {
    let golden = [
        PROMPT_REPLY_TEXT_TAG,
        b'm',
        b'a',
        b't',
        b'r',
        b'i',
        b'x',
        b'-',
        b't',
        b'e',
        b'x',
        b't',
        0,
        0x78,
        0x56,
        0x34,
        0x12,
    ];
    let reply = PromptReply::decode_exact(&golden).expect("captured text reply shape");
    assert_eq!(reply.value_tag, PROMPT_REPLY_TEXT_TAG);
    assert_eq!(reply.value, b"matrix-text");
    assert_eq!(reply.prompt_id, 0x1234_5678);
    assert_eq!(reply.encode_to_vec().unwrap(), golden);

    assert_eq!(
        ClientPacket::decode(kind::client::PROMPT_REPLY, &golden).unwrap(),
        ClientPacket::PromptReply(reply)
    );
}

#[test]
fn correlated_prompt_replies_enforce_proven_input_class_tags() {
    let request = PromptRequest {
        title: b"number",
        default_value: b"0",
        help: b"",
        input_flags: PromptInputFlags::NUMBER,
        descriptor_flags: 0,
        prompt_id: 12,
    };
    let mut state = UiCorrelationState::default();
    state.register_prompt_request(&request).unwrap();
    assert_eq!(
        state.accept_prompt(PromptReply {
            value_tag: PROMPT_REPLY_TEXT_TAG,
            value: b"wrong",
            prompt_id: 12,
        }),
        Err(UiCorrelationError::InvalidPromptValue)
    );
    state
        .accept_prompt(PromptReply {
            value_tag: 1,
            value: &1.5_f32.to_bits().to_le_bytes(),
            prompt_id: 12,
        })
        .unwrap();

    let reference = PromptRequest {
        title: b"object",
        default_value: b"",
        help: b"",
        input_flags: PromptInputFlags::OBJ | PromptInputFlags::NULLABLE,
        descriptor_flags: 0,
        prompt_id: 15,
    };
    state.register_prompt_request(&reference).unwrap();
    state
        .accept_prompt(PromptReply {
            value_tag: PROMPT_REPLY_TEXT_TAG,
            value: b"not-a-reference",
            prompt_id: 15,
        })
        .unwrap();
    let reference = PromptRequest {
        prompt_id: 16,
        ..reference
    };
    state.register_prompt_request(&reference).unwrap();
    let encoded =
        encode_prompt_reply_payload(16, ClientTypedValue::reference(0x11, u16::MAX, b"target"))
            .unwrap();
    state
        .accept_prompt(PromptReply::decode_exact(&encoded).unwrap())
        .unwrap();
}

#[test]
fn file_prompt_uses_the_shared_reply_selector_without_inventing_an_upload_packet() {
    let request = PromptRequest {
        title: b"file",
        default_value: b"",
        help: b"",
        input_flags: PromptInputFlags::FILE | PromptInputFlags::NULLABLE,
        descriptor_flags: 0,
        prompt_id: 13,
    };
    let mut state = UiCorrelationState::default();
    state.register_prompt_request(&request).unwrap();

    let encoded =
        encode_prompt_reply_payload(13, ClientTypedValue::alternate_text(b"opaque-cache-value"))
            .unwrap();
    let reply = PromptReply::decode_exact(&encoded).unwrap();
    assert_eq!(
        reply.typed_value().unwrap(),
        ClientTypedValue::TaggedFour(b"opaque-cache-value")
    );
    state.accept_prompt(reply).unwrap();

    let reply = PromptReply::decode_exact(&encoded).unwrap();
    assert!(matches!(
        request.classify_reply(reply).unwrap(),
        rustydream_protocol::ui::PromptReplyDisposition::Value(
            rustydream_protocol::typed_value::ClientTypedValueSemantic::AlternateText(
                b"opaque-cache-value"
            )
        )
    ));

    let cancelled = PromptRequest {
        prompt_id: 14,
        ..request
    };
    state.register_prompt_request(&cancelled).unwrap();
    let encoded = encode_prompt_reply_payload(14, ClientTypedValue::null()).unwrap();
    assert_eq!(
        cancelled
            .classify_reply(PromptReply::decode_exact(&encoded).unwrap())
            .unwrap(),
        rustydream_protocol::ui::PromptReplyDisposition::NullDismissal
    );
    state
        .accept_prompt(PromptReply::decode_exact(&encoded).unwrap())
        .unwrap();
}

#[test]
fn external_choice_scalar_is_distinct_from_indistinguishable_null_dismissal() {
    let request = PromptRequest {
        title: b"choice",
        default_value: b"",
        help: b"",
        input_flags: 0,
        descriptor_flags: 0x4000,
        prompt_id: 90,
    };
    let selected = encode_prompt_reply_payload(
        90,
        ClientTypedValue::TaggedZero {
            discriminator: 1,
            scalar_bits: 7,
        },
    )
    .unwrap();
    assert!(matches!(
        request
            .classify_reply(PromptReply::decode_exact(&selected).unwrap())
            .unwrap(),
        rustydream_protocol::ui::PromptReplyDisposition::Value(
            rustydream_protocol::typed_value::ClientTypedValueSemantic::Scalar {
                discriminator: 1,
                scalar_bits: 7
            }
        )
    ));
    let dismissed = encode_prompt_reply_payload(90, ClientTypedValue::null()).unwrap();
    assert_eq!(
        request
            .classify_reply(PromptReply::decode_exact(&dismissed).unwrap())
            .unwrap(),
        rustydream_protocol::ui::PromptReplyDisposition::NullDismissal
    );

    let wrong_file_tag = encode_prompt_reply_payload(13, ClientTypedValue::Text(b"path")).unwrap();
    let file = PromptRequest {
        input_flags: PromptInputFlags::FILE,
        descriptor_flags: 0,
        prompt_id: 13,
        ..request
    };
    assert_eq!(
        file.classify_reply(PromptReply::decode_exact(&wrong_file_tag).unwrap())
            .unwrap(),
        rustydream_protocol::ui::PromptReplyDisposition::Value(
            rustydream_protocol::typed_value::ClientTypedValueSemantic::Text(b"path")
        )
    );
}

#[test]
fn replies_are_correlated_by_id_kind_and_alert_button() {
    let mut state = UiCorrelationState::default();
    state.register_prompt(4).unwrap();
    let alert = AlertRequest {
        prompt_id: 7,
        help: b"help",
        title: b"title",
        buttons: vec![b"Yes", b"No"],
    };
    state.register_alert(&alert).unwrap();
    assert_eq!(
        state.accept_alert(AlertReply {
            prompt_id: 7,
            button: b"Maybe",
        }),
        Err(UiCorrelationError::UnknownAlertButton(7))
    );
    state
        .accept_alert(AlertReply {
            prompt_id: 7,
            button: b"",
        })
        .unwrap();
    state
        .accept_prompt(PromptReply {
            value_tag: PROMPT_REPLY_TEXT_TAG,
            value: b"answer",
            prompt_id: 4,
        })
        .unwrap();
    assert_eq!(
        state.accept_prompt(PromptReply {
            value_tag: PROMPT_REPLY_TEXT_TAG,
            value: b"late",
            prompt_id: 4,
        }),
        Err(UiCorrelationError::UnknownPromptId(4))
    );
}

#[test]
fn zero_button_alert_correlates_stock_ok_and_empty_close() {
    let request = AlertRequest {
        prompt_id: 21,
        help: b"",
        title: b"notice",
        buttons: vec![],
    };
    let mut state = UiCorrelationState::default();
    state.register_alert(&request).unwrap();
    state
        .accept_alert(AlertReply {
            prompt_id: 21,
            button: b"OK",
        })
        .unwrap();

    let request = AlertRequest {
        prompt_id: 22,
        ..request
    };
    state.register_alert(&request).unwrap();
    state
        .accept_alert(AlertReply {
            prompt_id: 22,
            button: b"",
        })
        .unwrap();
}

#[test]
fn non_text_prompt_values_use_the_shared_client_value_layout() {
    let number = [1, 0, 0, 0xf6, 0x42, 4, 3, 2, 1];
    let reply = PromptReply::decode_exact(&number).unwrap();
    assert_eq!(
        reply.typed_value().unwrap(),
        ClientTypedValue::NumberBits(123.0f32.to_bits())
    );

    let tagged_three = [3, 0x34, 0x12, 0xcd, 0xab, b'r', 0, 4, 3, 2, 1];
    let reply = PromptReply::decode_exact(&tagged_three).unwrap();
    assert_eq!(
        reply.typed_value().unwrap(),
        ClientTypedValue::TaggedThree {
            first: 0x1234,
            second: 0xabcd,
            trailing: b"r",
        }
    );
    assert_eq!(
        encode_prompt_reply_payload(
            0x0102_0304,
            ClientTypedValue::TaggedThree {
                first: 0x1234,
                second: 0xabcd,
                trailing: b"r",
            },
        )
        .unwrap(),
        tagged_three
    );
}

#[test]
fn alert_reply_golden_round_trip() {
    let golden = [0x04, 0x03, 0x02, 0x01, b'O', b'k', 0];
    let reply = AlertReply::decode_exact(&golden).expect("captured alert reply shape");
    assert_eq!(reply.prompt_id, 0x0102_0304);
    assert_eq!(reply.button, b"Ok");
    assert_eq!(reply.selection(), AlertReplySelection::Button(b"Ok"));
    assert_eq!(reply.encode_to_vec().unwrap(), golden);

    assert_eq!(
        ClientPacket::decode(kind::client::ALERT_REPLY, &golden).unwrap(),
        ClientPacket::AlertReply(reply)
    );
}

#[test]
fn reply_decoders_reject_truncation_and_text_trailing_bytes() {
    let prompt = [PROMPT_REPLY_TEXT_TAG, b'x', 0, 1, 0, 0, 0];
    for end in 0..prompt.len() {
        assert!(PromptReply::decode_exact(&prompt[..end]).is_err());
    }
    assert!(PromptReply::decode_exact(&[3, b'x', 0, 1, 0, 0, 0]).is_err());
    assert!(PromptReply::decode_exact(&[PROMPT_REPLY_TEXT_TAG, b'x', 0, 1, 0, 0, 0, 9]).is_err());

    let alert = [1, 0, 0, 0, b'O', b'k', 0];
    for end in 0..alert.len() {
        assert!(AlertReply::decode_exact(&alert[..end]).is_err());
    }
    assert!(AlertReply::decode_exact(&[1, 0, 0, 0, b'O', b'k']).is_err());
    assert!(AlertReply::decode_exact(&[1, 0, 0, 0, b'O', b'k', 0, 9]).is_err());
}

#[test]
fn empty_alert_selection_is_the_static_close_or_cancel_sentinel() {
    let golden = [7, 0, 0, 0, 0];
    let reply = AlertReply::decode_exact(&golden).unwrap();
    assert_eq!(reply.selection(), AlertReplySelection::EmptyDismissal);
    assert_eq!(reply.encode_to_vec().unwrap(), golden);
}

#[test]
fn reply_encoders_reject_interior_nul_without_mutating_writer() {
    let mut writer = WireWriter::new();
    writer.write_u8(0xaa);
    let prompt = PromptReply {
        value_tag: PROMPT_REPLY_TEXT_TAG,
        value: b"bad\0value",
        prompt_id: 1,
    };
    assert_eq!(
        prompt.encode(&mut writer),
        Err(WireError::InteriorNul { offset: 3 })
    );
    assert_eq!(writer.as_slice(), &[0xaa]);

    let alert = AlertReply {
        prompt_id: 1,
        button: b"bad\0button",
    };
    assert_eq!(
        alert.encode(&mut writer),
        Err(WireError::InteriorNul { offset: 3 })
    );
    assert_eq!(writer.as_slice(), &[0xaa]);
}

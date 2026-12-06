mod common;

use rustydream_protocol::{
    codec::{WireDecode, WireEncode},
    input::{MouseCommandValues, MouseOperation, VerbInvocation},
    packet::{ServerPacket, kind},
    typed_value::ClientTypedValue,
    ui::{
        TargetedOutput, encode_browser_content_payload, encode_targeted_output_payload,
        encode_targeted_output_payload_with_limits,
    },
};

fn pseudo_bytes(seed: &mut u32, maximum: usize) -> Vec<u8> {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let length = (*seed as usize % maximum).saturating_add(1);
    (0..length)
        .map(|_| {
            *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // Keep generated values non-NUL because these cases exercise
            // framing rather than the separately tested interior-NUL error.
            ((*seed >> 24) as u8).max(1)
        })
        .collect()
}

#[test]
fn generated_registered_verbs_and_mouse_commands_are_strict_and_lossless() {
    let mut seed = 0x5161_6870;
    for index in 0..64u16 {
        let text = pseudo_bytes(&mut seed, 48);
        let opaque = pseudo_bytes(&mut seed, 24);
        let arguments = [
            ClientTypedValue::Text(&text),
            ClientTypedValue::NumberBits(seed),
            ClientTypedValue::TaggedZero {
                discriminator: (seed >> 8) as u8,
                scalar_bits: seed.rotate_left(7),
            },
            ClientTypedValue::TaggedFour(&opaque),
        ];
        let verb = VerbInvocation {
            verb_index: index,
            arguments: arguments.to_vec(),
        }
        .encode_to_vec()
        .unwrap();
        common::assert_strict_roundtrip(&verb, |input| {
            VerbInvocation::decode_exact(input)
                .and_then(|value| value.encode_to_vec())
                .map_err(|error| error.to_string())
        });

        let operation = if index % 2 == 0 {
            MouseOperation::Click
        } else {
            MouseOperation::Drag
        };
        let click_values = [
            ClientTypedValue::number(1.0),
            ClientTypedValue::number(2.0),
            ClientTypedValue::number(3.0),
            ClientTypedValue::Text(&text),
            ClientTypedValue::Text(&opaque),
        ];
        let drag_values = [
            ClientTypedValue::number(1.0),
            ClientTypedValue::number(2.0),
            ClientTypedValue::reference(1, index, b"target"),
            ClientTypedValue::Text(&text),
            ClientTypedValue::Text(&opaque),
        ];
        let mouse = MouseCommandValues {
            command_reference: index,
            operation,
            target_reference_kind: (seed % 11) as u8,
            target_reference_payload: seed,
            values: if operation == MouseOperation::Click {
                &click_values
            } else {
                &drag_values
            },
        }
        .encode_to_vec()
        .unwrap();
        common::assert_strict_roundtrip(&mouse, |input| {
            rustydream_protocol::input::MouseCommand::decode_exact(input)
                .and_then(|value| value.encode_to_vec())
                .map_err(|error| error.to_string())
        });
    }
}

#[test]
fn generated_delimited_server_packets_obey_exact_boundaries_and_limits() {
    let mut seed = 0x72af_84a7;
    for _ in 0..64 {
        let text = pseudo_bytes(&mut seed, 64);
        let control = pseudo_bytes(&mut seed, 32);
        let output = encode_targeted_output_payload(&text, &control).unwrap();
        common::assert_strict_roundtrip(&output, |input| {
            let packet = ServerPacket::decode(kind::server::OUTPUT, input)
                .map_err(|error| error.to_string())?;
            packet.encode_payload().map_err(|error| error.to_string())
        });

        let html = pseudo_bytes(&mut seed, 96);
        let options = pseudo_bytes(&mut seed, 40);
        let browser = encode_browser_content_payload(&html, &options, 0).unwrap();
        common::assert_strict_roundtrip(&browser, |input| {
            let packet = ServerPacket::decode(kind::server::BROWSER_CONTENT, input)
                .map_err(|error| error.to_string())?;
            packet.encode_payload().map_err(|error| error.to_string())
        });
    }

    let oversized = vec![b'x'; 1025];
    assert!(encode_targeted_output_payload_with_limits(&oversized, b"control", 1024, 32).is_err());
    let invalid = TargetedOutput {
        text: b"bad\0text",
        control: b"control",
    };
    assert!(
        ServerPacket::TargetedOutput(invalid)
            .encode_payload()
            .is_err()
    );
}

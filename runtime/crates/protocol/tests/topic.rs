mod common;

use rustydream_protocol::{
    query::{
        TopicResponse, decode_frame, decode_topic_request, decode_topic_response,
        encode_topic_number_response, encode_topic_request, encode_topic_text_response,
        parse_topic_parameters,
    },
    transport::DecodeError,
};

#[test]
fn published_topic_request_layout_round_trips() {
    let bytes = encode_topic_request("status").unwrap();
    assert_eq!(bytes, b"\x00\x83\x00\x0d\0\0\0\0\0?status\0");
    let (frame, tail) = decode_frame(&bytes, 64 * 1024).unwrap();
    assert!(tail.is_empty());
    assert_eq!(decode_topic_request(frame).unwrap(), "?status");
}

#[test]
fn parameter_view_preserves_duplicates_delimiters_and_binary_escapes() {
    let raw = b"?src=%5Bref%5D;action=start&action=again;binary=%00%ff+z&bare";
    let parsed = parse_topic_parameters(raw, 1024, 16, 1024).unwrap();
    assert!(parsed.had_question_mark);
    assert_eq!(parsed.parameters.len(), 5);
    assert_eq!(parsed.parameters[0].raw, b"src=%5Bref%5D");
    assert_eq!(parsed.parameters[0].delimiter, None);
    assert_eq!(parsed.parameters[1].delimiter, Some(b';'));
    assert_eq!(parsed.parameters[2].delimiter, Some(b'&'));
    assert_eq!(parsed.parameters[1].value.as_deref(), Some(&b"start"[..]));
    assert_eq!(parsed.parameters[2].value.as_deref(), Some(&b"again"[..]));
    assert_eq!(
        parsed.parameters[3].value.as_deref(),
        Some(&[0, 0xff, b' ', b'z'][..])
    );
    assert_eq!(parsed.parameters[4].raw_value, None);
    assert_eq!(
        parsed.reference_targets().collect::<Vec<_>>(),
        vec![&b"[ref]"[..]]
    );
}

#[test]
fn parameter_view_enforces_all_untrusted_input_bounds() {
    assert!(parse_topic_parameters(b"?abc", 3, 4, 16).is_err());
    assert!(parse_topic_parameters(b"?a=1&b=2", 32, 1, 32).is_err());
    assert!(parse_topic_parameters(b"?a=%00%01", 32, 4, 2).is_err());
    assert!(parse_topic_parameters(b"?a=%0", 32, 4, 32).is_err());
    assert!(parse_topic_parameters(b"?a=%xz", 32, 4, 32).is_err());
}

#[test]
fn response_forms_round_trip_and_preserve_stream_tail() {
    let text = encode_topic_text_response("hello").unwrap();
    let mut stream = text.clone();
    stream.extend_from_slice(b"next");
    let (frame, tail) = decode_frame(&stream, 128).unwrap();
    assert_eq!(
        decode_topic_response(frame).unwrap(),
        TopicResponse::Text("hello")
    );
    assert_eq!(tail, b"next");

    let number = encode_topic_number_response(12.5).unwrap();
    let (frame, tail) = decode_frame(&number, 128).unwrap();
    assert!(tail.is_empty());
    assert_eq!(
        decode_topic_response(frame).unwrap(),
        TopicResponse::Number(12.5)
    );
}

#[test]
fn frame_decoder_distinguishes_incomplete_from_oversized() {
    assert_eq!(
        decode_frame(b"\0\x83\0\x03\x06", 100),
        Err(DecodeError::Incomplete { needed: 2 })
    );
    assert_eq!(
        decode_frame(b"\0\x83\xff\xff", 1024),
        Err(DecodeError::FrameTooLarge {
            declared: 65535,
            maximum: 1024
        })
    );
}

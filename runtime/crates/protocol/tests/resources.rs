mod common;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use rustydream_protocol::codec::WireError;
use rustydream_protocol::resources::{
    ALL_RESOURCES_CACHED_PAYLOAD, EARLY_RESOURCE_PLACEHOLDER_PAYLOAD, LARGE_FRAME_TYPE,
    RESOURCE_COMPRESSED_CHUNK_MAX, ResourceBundleEntry, ResourceCacheOutcome,
    ResourceExchangePayload, ResourceRepresentation, ResourceRequest, ResourceTransferProgress,
    ResourceTransferTracker, decode_large_server_frame, decode_resource_content_payload,
    decode_resource_exchange_payload, decode_resource_metadata_payload, decode_resource_request,
    decode_resource_transfer_header, encode_compressed_resource_metadata_payload,
    encode_compressed_resource_part_payload, encode_large_server_frame,
    encode_resource_content_payload, encode_resource_exchange_payload,
    encode_resource_metadata_payload, encode_resource_request_payload,
};
use rustydream_resources::{
    RscRecord, RscResource, byond_516_transform_resource, byond_516_transformed_resource_id,
    byond_516_untransform_resource, decode_rsc, encode_rsc,
};
use std::io::{Read, Write};

#[test]
fn bundle_representation_decodes_the_proven_type_marker() {
    let png = ResourceBundleEntry {
        outer_kind: 1,
        resource_type: 0x86,
        resource_id: 0x3f3e_4605,
        opaque_words: [0, 0],
        content_len: 0,
        name: "large.png",
        content: &[],
    };
    assert_eq!(
        png.representation(),
        ResourceRepresentation::DreamDaemonTransformed { resource_type: 6 }
    );
    assert_eq!(png.representation().wire_type(), 0x86);

    assert_eq!(
        ResourceRepresentation::decode(0),
        ResourceRepresentation::Compiler { resource_type: 0 }
    );
}

#[test]
fn cache_outcome_models_the_exact_hit_miss_differential() {
    assert_eq!(
        ResourceCacheOutcome::CacheMiss.acknowledgement_payload(),
        None
    );
    assert_eq!(
        ResourceCacheOutcome::AllAdvertisedResourcesCached.acknowledgement_payload(),
        Some(&ALL_RESOURCES_CACHED_PAYLOAD)
    );
    assert_eq!(ALL_RESOURCES_CACHED_PAYLOAD, [4, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        ResourceCacheOutcome::from_counts(3, 3).unwrap(),
        ResourceCacheOutcome::AllAdvertisedResourcesCached
    );
    assert_eq!(
        ResourceCacheOutcome::from_counts(3, 2).unwrap(),
        ResourceCacheOutcome::CacheMiss
    );
    assert_eq!(
        ResourceCacheOutcome::from_counts(3, 0).unwrap(),
        ResourceCacheOutcome::CacheMiss
    );
    assert_eq!(
        ResourceCacheOutcome::from_counts(0, 0).unwrap(),
        ResourceCacheOutcome::CacheMiss
    );
    assert!(ResourceCacheOutcome::from_counts(2, 3).is_err());
}

#[test]
fn interrupted_transfer_requires_fresh_identical_metadata_and_restarts_at_part_one() {
    let metadata_bytes =
        encode_compressed_resource_metadata_payload(0x1234, 3, 10, "resources", 6).unwrap();
    let metadata = decode_resource_exchange_payload(&metadata_bytes, 1024).unwrap();
    let mut tracker = ResourceTransferTracker::from_metadata(metadata, 1024).unwrap();

    let first = encode_compressed_resource_part_payload(0x1234, 1, 3, b"abc");
    let ResourceExchangePayload::Content(first) =
        decode_resource_exchange_payload(&first, 1024).unwrap()
    else {
        panic!("expected content")
    };
    tracker.accept(first).unwrap();
    tracker.interrupt();
    assert_eq!(tracker.progress(), ResourceTransferProgress::Interrupted);
    assert!(tracker.accept(first).is_err());

    let different =
        encode_compressed_resource_metadata_payload(0x5678, 3, 10, "resources", 6).unwrap();
    let different = decode_resource_exchange_payload(&different, 1024).unwrap();
    assert!(tracker.restart_from_metadata(different, 1024).is_err());
    assert_eq!(tracker.progress(), ResourceTransferProgress::Interrupted);

    let metadata = decode_resource_exchange_payload(&metadata_bytes, 1024).unwrap();
    tracker.restart_from_metadata(metadata, 1024).unwrap();
    assert_eq!(
        tracker.progress(),
        ResourceTransferProgress::AwaitingPart {
            next_part: 1,
            received_encoded_len: 0
        }
    );
    tracker.accept(first).unwrap();
}

#[test]
fn retained_fresh_connection_restart_matches_strict_tracker() {
    let evidence =
        include_str!("../../../captures/headless-resource-interruption-516.1687/evidence.json");
    const METADATA: &str = "d8d39af4ffffffff0000000003000000013d561f000a7265736f7572636573002323616374696f6e3d6c6f61645f72736300012bfe0a00";
    assert_eq!(evidence.matches(METADATA).count(), 2);
    let first = hex::decode(METADATA).unwrap();
    let second = hex::decode(METADATA).unwrap();
    assert_eq!(first, second);
    let header = decode_resource_transfer_header(&first).unwrap();
    assert_eq!(header.transfer_id, 0xf49a_d3d8);
    assert_eq!(header.part_count, 3);

    // The strict tracker consumes the normalized compressed-metadata view;
    // the retained stock payload additionally carries target-specific trailer
    // bytes. Recreate the observed identity/count/length to exercise restart.
    let normalized = encode_compressed_resource_metadata_payload(
        header.transfer_id,
        header.part_count,
        720_427,
        "resources",
        2_053_632,
    )
    .unwrap();
    let metadata = decode_resource_exchange_payload(&normalized, 3_000_000).unwrap();
    let mut tracker = ResourceTransferTracker::from_metadata(metadata, 3_000_000).unwrap();
    tracker.interrupt();
    let replacement = decode_resource_exchange_payload(&normalized, 3_000_000).unwrap();
    tracker
        .restart_from_metadata(replacement, 3_000_000)
        .unwrap();
    assert_eq!(
        tracker.progress(),
        ResourceTransferProgress::AwaitingPart {
            next_part: 1,
            received_encoded_len: 0
        }
    );
    assert!(evidence.contains("\"content_part_indexes\": [1, 2]"));
}

#[test]
fn request_metadata_and_content_round_trip() {
    let request = ResourceRequest {
        resource_id: 0x9b76_a5e4,
        sentinel: u32::MAX,
        reserved_prefix: 0,
        part_index: 0,
        reserved_suffix: [0, 0],
    };
    let encoded = encode_resource_request_payload(request);
    assert_eq!(decode_resource_request(&encoded).unwrap(), request);

    let metadata = encode_resource_metadata_payload(request.resource_id, "probe.txt", 5).unwrap();
    let decoded = decode_resource_metadata_payload(&metadata).unwrap();
    assert_eq!(decoded.resource_id, request.resource_id);
    assert_eq!(decoded.filename, "probe.txt");
    assert_eq!(decoded.content_len, 5);

    let content = encode_resource_content_payload(request.resource_id, b"hello");
    let decoded = decode_resource_content_payload(&content).unwrap();
    assert_eq!(decoded.resource_id, request.resource_id);
    assert_eq!(decoded.content, b"hello");
}

#[test]
fn resource_exchange_forms_are_classified_strictly() {
    assert_eq!(
        decode_resource_exchange_payload(&EARLY_RESOURCE_PLACEHOLDER_PAYLOAD, 1024).unwrap(),
        ResourceExchangePayload::EarlyPlaceholder
    );

    let plain = encode_resource_metadata_payload(7, "hello.txt", 5).unwrap();
    assert!(matches!(
        decode_resource_exchange_payload(&plain, 1024).unwrap(),
        ResourceExchangePayload::PlainMetadata(metadata)
            if metadata.filename == "hello.txt" && metadata.content_len == 5
    ));

    let compressed = encode_compressed_resource_metadata_payload(8, 3, 12, "resources", 6).unwrap();
    assert!(matches!(
        decode_resource_exchange_payload(&compressed, 1024).unwrap(),
        ResourceExchangePayload::CompressedMetadata(metadata)
            if metadata.header.part_count == 3 && metadata.compressed_len == 6
    ));

    let mut malformed = encode_resource_content_payload(7, b"hello");
    malformed[16] = 1;
    assert!(decode_resource_exchange_payload(&malformed, 1024).is_err());
    assert!(decode_resource_exchange_payload(&plain, plain.len() - 1).is_err());
}

#[test]
fn every_typed_resource_exchange_form_round_trips() {
    let values = [
        EARLY_RESOURCE_PLACEHOLDER_PAYLOAD.to_vec(),
        encode_resource_metadata_payload(7, "hello.txt", 5).unwrap(),
        encode_compressed_resource_metadata_payload(8, 3, 12, "resources", 6).unwrap(),
        encode_compressed_resource_part_payload(8, 1, 3, b"abc"),
    ];
    for bytes in values {
        let decoded = decode_resource_exchange_payload(&bytes, 1024).unwrap();
        assert_eq!(encode_resource_exchange_payload(decoded).unwrap(), bytes);
    }
}

#[test]
fn transfer_tracker_rejects_wrong_order_identity_and_lengths() {
    let metadata =
        encode_compressed_resource_metadata_payload(0x1234, 3, 10, "resources", 6).unwrap();
    let metadata = decode_resource_exchange_payload(&metadata, 1024).unwrap();
    let mut tracker = ResourceTransferTracker::from_metadata(metadata, 1024).unwrap();

    let second = encode_compressed_resource_part_payload(0x1234, 2, 3, b"def");
    let ResourceExchangePayload::Content(second) =
        decode_resource_exchange_payload(&second, 1024).unwrap()
    else {
        panic!("expected content")
    };
    assert!(tracker.accept(second).is_err());

    let first = encode_compressed_resource_part_payload(0x1234, 1, 3, b"abc");
    let ResourceExchangePayload::Content(first) =
        decode_resource_exchange_payload(&first, 1024).unwrap()
    else {
        panic!("expected content")
    };
    tracker.accept(first).unwrap();
    tracker.accept(second).unwrap();
    assert!(tracker.is_complete());
}

#[test]
fn transfer_tracker_failures_are_transactional_and_counts_are_bounded() {
    let metadata = encode_compressed_resource_metadata_payload(7, 3, 20, "resources", 6).unwrap();
    let metadata = decode_resource_exchange_payload(&metadata, 1024).unwrap();
    let mut tracker = ResourceTransferTracker::from_metadata(metadata, 1024).unwrap();

    let short_final = encode_compressed_resource_part_payload(7, 1, 3, b"a");
    let ResourceExchangePayload::Content(short_final) =
        decode_resource_exchange_payload(&short_final, 1024).unwrap()
    else {
        panic!("expected content")
    };
    tracker.accept(short_final).unwrap();

    let premature_final = encode_compressed_resource_part_payload(7, 2, 3, b"b");
    let ResourceExchangePayload::Content(premature_final) =
        decode_resource_exchange_payload(&premature_final, 1024).unwrap()
    else {
        panic!("expected content")
    };
    assert!(tracker.accept(premature_final).is_err());

    // The rejected final part must not consume either its index or bytes.
    let valid_final = encode_compressed_resource_part_payload(7, 2, 3, b"bcdef");
    let ResourceExchangePayload::Content(valid_final) =
        decode_resource_exchange_payload(&valid_final, 1024).unwrap()
    else {
        panic!("expected content")
    };
    tracker.accept(valid_final).unwrap();
    assert!(tracker.is_complete());

    let excessive =
        encode_compressed_resource_metadata_payload(8, u32::MAX, 1, "resources", 1).unwrap();
    let excessive = decode_resource_exchange_payload(&excessive, 1024).unwrap();
    assert!(ResourceTransferTracker::from_metadata(excessive, 1024).is_err());
}

#[test]
fn extended_transport_rejects_nested_zero_checksum_and_over_limit_frames() {
    let key = 0x1234_5678;
    let nested = encode_large_server_frame(LARGE_FRAME_TYPE, b"nested", key).unwrap();
    assert!(decode_large_server_frame(&nested, key, 1024).is_err());

    let valid = encode_large_server_frame(0x009f, b"payload", key).unwrap();
    let encoded_len = valid.len() - 10;
    assert!(decode_large_server_frame(&valid, key, encoded_len).is_ok());
    assert!(decode_large_server_frame(&valid, key, encoded_len - 1).is_err());

    let mut zero = vec![0x00, 0xa0, 0x00, 0x06, 0x00, 0x9f];
    zero.extend_from_slice(&0_u32.to_be_bytes());
    assert!(decode_large_server_frame(&zero, key, 1024).is_err());

    let mut corrupted = valid.clone();
    *corrupted.last_mut().unwrap() ^= 1;
    assert!(decode_large_server_frame(&corrupted, key, 1024).is_err());
    // A failed checksum is isolated: retrying the original frame succeeds.
    assert!(decode_large_server_frame(&valid, key, 1024).is_ok());
}

#[test]
fn official_cache_miss_reply_matches_golden_bytes() {
    let id = 0x9b76_a5e4;
    let expected = common::hex(
        "e4a5769b ffffffff 00000000 02000000 01 2d000000 00
         70726f62652d7265736f757263652d76312e74787400
         2323616374696f6e3d6c6f61645f7273630000",
    );
    assert_eq!(
        encode_resource_metadata_payload(id, "probe-resource-v1.txt", 45).unwrap(),
        expected
    );
}

#[test]
fn extended_frame_preserves_packet_and_payload() {
    let payload = vec![0x5a; 70_000];
    let key = 0x1234_5678;
    let encoded = encode_large_server_frame(0x009f, &payload, key).unwrap();
    let (packet_type, decoded, tail) = decode_large_server_frame(&encoded, key, 100_000).unwrap();
    assert_eq!(packet_type, 0x009f);
    assert_eq!(decoded, payload);
    assert!(tail.is_empty());
}

#[test]
fn part_request_constructor_enforces_capture_backed_invariants() {
    let request = ResourceRequest::for_part(0x9b76_a5e4, 3);
    assert_eq!(request.part_index, 3);
    assert_eq!(request.validate_516_1687().unwrap(), request);
    assert_eq!(
        decode_resource_request(&encode_resource_request_payload(request)).unwrap(),
        request
    );

    let mut unsupported_variant = request;
    unsupported_variant.reserved_prefix = 1;
    assert!(matches!(
        unsupported_variant.validate_516_1687(),
        Err(WireError::InvalidValue { .. })
    ));
}

#[test]
fn transformed_png_survives_multipart_extended_transport_exactly() {
    const COMPILER_RSC: &[u8] = include_bytes!("../../../resource_large_probe.rsc");
    const MAXIMUM: usize = 2 * 1024 * 1024;
    const RUNSUB_KEY: u32 = 0x4a91_763a;

    let compiler_records = decode_rsc(COMPILER_RSC).unwrap();
    let [RscRecord::Resource(compiler)] = compiler_records.as_slice() else {
        panic!("expected one compiler PNG resource")
    };
    let transformed_content = byond_516_transform_resource(compiler.unique_id, compiler.data);
    let transformed_id = byond_516_transformed_resource_id(compiler.unique_id);
    let served = RscResource {
        resource_type: compiler.resource_type | 0x80,
        unique_id: transformed_id,
        archive_timestamp: compiler.archive_timestamp,
        original_timestamp: compiler.original_timestamp,
        name: compiler.name,
        data: &transformed_content,
    };
    let bundle = encode_rsc(&[RscRecord::Resource(served)]).unwrap();

    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&bundle).unwrap();
    let compressed = gzip.finish().unwrap();
    let data_parts = compressed.len().div_ceil(RESOURCE_COMPRESSED_CHUNK_MAX);
    let part_count = u32::try_from(data_parts + 1).unwrap();

    let metadata = encode_compressed_resource_metadata_payload(
        transformed_id,
        part_count,
        u32::try_from(bundle.len()).unwrap(),
        "resources",
        u32::try_from(compressed.len()).unwrap(),
    )
    .unwrap();
    let metadata = decode_resource_exchange_payload(&metadata, MAXIMUM).unwrap();
    let mut tracker = ResourceTransferTracker::from_metadata(metadata, MAXIMUM).unwrap();
    let mut received = Vec::with_capacity(compressed.len());

    for (index, chunk) in compressed.chunks(RESOURCE_COMPRESSED_CHUNK_MAX).enumerate() {
        let payload = encode_compressed_resource_part_payload(
            transformed_id,
            u32::try_from(index + 1).unwrap(),
            part_count,
            chunk,
        );
        let frame = encode_large_server_frame(0x009f, &payload, RUNSUB_KEY).unwrap();
        let (packet_type, payload, tail) =
            decode_large_server_frame(&frame, RUNSUB_KEY, MAXIMUM).unwrap();
        assert_eq!(packet_type, 0x009f);
        assert!(tail.is_empty());
        let ResourceExchangePayload::Content(content) =
            decode_resource_exchange_payload(&payload, MAXIMUM).unwrap()
        else {
            panic!("expected a typed resource content part")
        };
        tracker.accept(content).unwrap();
        received.extend_from_slice(content.content);
    }
    assert!(tracker.is_complete());
    assert_eq!(received, compressed);

    let mut reconstructed_bundle = Vec::new();
    GzDecoder::new(received.as_slice())
        .read_to_end(&mut reconstructed_bundle)
        .unwrap();
    assert_eq!(reconstructed_bundle, bundle);
    let reconstructed_records = decode_rsc(&reconstructed_bundle).unwrap();
    let [RscRecord::Resource(reconstructed)] = reconstructed_records.as_slice() else {
        panic!("expected one reconstructed transformed PNG")
    };
    assert_eq!(reconstructed.unique_id, transformed_id);
    assert_eq!(reconstructed.resource_type, compiler.resource_type | 0x80);
    assert_eq!(
        byond_516_untransform_resource(compiler.unique_id, reconstructed.data),
        compiler.data
    );
}

/// `output(file, control)` under DreamDaemon (`fixtures/byond-516/interface_probe.dm`, its probe capture): plain metadata
/// whose action names the control, the file's type byte (0 for HTML) and its last path segment.
#[test]
fn output_file_metadata_matches_dreamdaemon() {
    let mut theirs = hex::decode("9ea3bc0fffffffff00000000020000000153000000").unwrap();
    theirs.push(0);
    theirs.extend_from_slice(b"interface_probe_spy.html\0##action=output_file;window=probe_spy\0\0");
    let ResourceExchangePayload::PlainMetadata(metadata) = decode_resource_exchange_payload(&theirs, 1 << 20).unwrap() else {
        panic!("not plain metadata")
    };
    assert_eq!(
        (metadata.resource_id, metadata.content_len, metadata.resource_type, metadata.filename, metadata.action),
        (0x0fbc_a39e, 0x53, 0, "interface_probe_spy.html", "##action=output_file;window=probe_spy")
    );
    assert_eq!(encode_resource_exchange_payload(ResourceExchangePayload::PlainMetadata(metadata)).unwrap(), theirs);
    // The probe's PNG under DreamDaemon: plain metadata carries the transformed type (0x86) in the same byte.
    let mut png = theirs.clone();
    png[21] = 0x86;
    let ResourceExchangePayload::PlainMetadata(metadata) = decode_resource_exchange_payload(&png, 1 << 20).unwrap() else {
        panic!("not plain metadata")
    };
    assert_eq!(metadata.resource_type, 0x86);
    // An output_file action names one control.
    let mut no_control = metadata;
    no_control.action = "##action=output_file;window=";
    assert!(encode_resource_exchange_payload(ResourceExchangePayload::PlainMetadata(no_control)).is_err());
}

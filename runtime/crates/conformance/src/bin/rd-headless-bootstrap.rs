//! Synthetic BYOND 516.1687 bootstrap client.
//!
//! This deliberately has no GUI/input dependencies. It is intended for
//! controlled loopback differential captures against a hidden DreamDaemon.

use std::{
    collections::BTreeSet,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use clap::Parser;
use rustydream_protocol::{
    initialization::{
        ClientPhaseOneForm5161687, ClientPhaseOneGuestExtension5161687,
        decode_client_phase_one_payload_516_1687, decode_server_phase_two_516_1687,
        encode_client_phase_one_form_516_1687,
    },
    packet::kind::client::{
        INITIALIZATION_ACK as CLIENT_INITIALIZATION_ACK_TYPE,
        INPUT_STATE as CLIENT_INPUT_STATE_TYPE, INVOKE_VERB as CLIENT_INVOKE_VERB_TYPE,
        RESOURCE_REQUEST as RESOURCE_EXCHANGE_TYPE,
        SELECT_RESOURCE as CLIENT_RESOURCE_REGISTRATION_TYPE, VIEW_READY as CLIENT_VIEW_READY_TYPE,
    },
    packet::{decode_browser_content, encode_client_topic_request_payload},
    resources::{
        ResourceRequest, decode_large_server_frame_header, decode_resource_cache_advertisements,
        decode_resource_content_payload, decode_resource_transfer_header,
        encode_client_resource_registration_payload, encode_resource_request_payload,
    },
    transport::{
        RunsubState, add_server_key_contribution, advance_interactive_sequence,
        decode_encrypted_server_frame, decode_interactive_server_handshake_plaintext,
        decode_large_server_frame, encode_encrypted_client_frame, recover_interactive_key,
    },
};

#[derive(Debug, Parser)]
#[command(about = "Headless synthetic client for a BYOND 516.1687 bootstrap")]
struct Args {
    #[arg(default_value = "127.0.0.1:17779")]
    address: SocketAddr,
    /// Continue collecting server frames after initialization until this
    /// receive timeout expires.
    #[arg(long, default_value_t = 0)]
    linger_ms: u64,
    /// Emulate browser-generated callbacks from received browse() pages:
    /// follow embedded byond:// Topic URLs and signal TGUI windows ready.
    #[arg(long)]
    auto_browser_callbacks: bool,
    /// Send one TGUI action after the named window publishes its ready callback.
    #[arg(long, requires = "auto_browser_callbacks")]
    tgui_act: Option<String>,
    /// Window id that receives --tgui-act.
    #[arg(long, default_value = "lobby_browser", requires = "tgui_act")]
    tgui_window: String,
    /// Request this resource id after initialization (hex, optional 0x).
    #[arg(long, value_parser = parse_u32)]
    request_resource: Option<u32>,
    /// Send the client-ready resource registration without requesting content.
    /// This keeps the authenticated connection alive for lifecycle/login tests.
    #[arg(long)]
    readiness_only: bool,
    /// One-based resource registration index for the initial request.
    #[arg(long, default_value_t = 1)]
    request_index: u16,
    /// Number of client resource-registration 0x003c messages before requesting.
    #[arg(long, default_value_t = 1)]
    readiness_count: u16,
    /// Zero-based 0x00fe registration index carried by initial 0x003c message(s).
    #[arg(long, default_value_t = 0)]
    readiness_word: u32,
    #[arg(long, value_parser = parse_u32, default_value = "ffffffff")]
    request_sentinel: u32,
    #[arg(long, default_value_t = 0)]
    request_reserved_prefix: u8,
    #[arg(long, default_value_t = 0)]
    request_reserved_suffix: u16,
    /// Override the world-scoped u32 at phase-one payload bytes 23..27.
    #[arg(long, value_parser = parse_u32)]
    phase_world_word: Option<u32>,
    #[arg(long, value_parser = parse_u16, default_value = "0x001a")]
    phase_one_type: u16,
    /// Replace the full plaintext phase-one payload.
    #[arg(long)]
    phase_one_payload_hex: Option<String>,
    /// Emit the statically reconstructed guest branch using this decimal
    /// Steam account id. Mutually exclusive with a raw phase-one payload.
    #[arg(
        long,
        conflicts_with = "phase_one_payload_hex",
        requires = "guest_identity_crc"
    )]
    guest_steam_id: Option<u64>,
    /// Guest identity CRC word (hex, optional 0x).
    #[arg(long, value_parser = parse_u32, requires = "guest_steam_id")]
    guest_identity_crc: Option<u32>,
    #[arg(long)]
    duplicate_phase_one: bool,
    #[arg(long, value_parser = parse_u16, default_value = "0x00b7")]
    phase_two_type: u16,
    #[arg(long, default_value = "")]
    phase_two_payload_hex: String,
    /// Comma-separated permutation/repetition of view,input,ack.
    #[arg(long, default_value = "view,input,ack")]
    init_order: String,
    #[arg(long, default_value = "00000000")]
    view_payload_hex: String,
    #[arg(long, default_value = "7f00")]
    input_payload_hex: String,
    #[arg(long, default_value = "")]
    ack_payload_hex: String,
    /// Send one packet after phase two but before initialization responses.
    #[arg(long, value_parser = parse_u16, requires = "pre_init_payload_hex")]
    pre_init_type: Option<u16>,
    #[arg(long, requires = "pre_init_type")]
    pre_init_payload_hex: Option<String>,
    /// Stop after the pre-initialization packet and observe for this many ms.
    #[arg(long, default_value_t = 0, requires = "pre_init_type")]
    pre_init_observe_ms: u64,
    /// Optional second 0x009f request id after metadata (hex).
    #[arg(long, value_parser = parse_u32, requires = "request_resource")]
    followup_resource: Option<u32>,
    /// Raw little-endian request-index word for the optional follow-up.
    #[arg(long, default_value_t = 1)]
    followup_index: u16,
    #[arg(long, default_value_t = 1)]
    followup_count: u32,
    /// Save concatenated resource part bodies (normally a gzip stream).
    #[arg(long, requires = "followup_resource")]
    save_transfer: Option<PathBuf>,
    /// Automatically request every content part advertised by metadata and
    /// save the concatenated bodies. This uses the server-issued transfer id.
    #[arg(long, requires = "request_resource")]
    download_transfer: Option<PathBuf>,
    /// Stop the automatic download after this many content parts. Dropping the
    /// process then simulates an interrupted client transfer.
    #[arg(long, requires = "download_transfer")]
    max_download_parts: Option<u16>,
    /// Send this active packet before every multipart content pull.
    #[arg(long, value_parser = parse_u16, requires = "interleave_payload_hex")]
    interleave_type: Option<u16>,
    #[arg(long, requires_all = ["interleave_type", "download_transfer"])]
    interleave_payload_hex: Option<String>,
    /// Request the next registered resource after completing the first transfer.
    #[arg(long, value_parser = parse_u32, requires = "followup_resource")]
    second_resource: Option<u32>,
    /// Zero-based 0x00fe registration index carried by 0x003c before the second request.
    #[arg(long, default_value_t = 1, requires = "second_resource")]
    second_readiness_word: u32,
    /// Send a terminal request/ack for the first transfer before a second resource.
    #[arg(long, requires = "second_resource")]
    terminal_index: Option<u16>,
    #[arg(long, value_parser = parse_u32, requires = "terminal_index")]
    terminal_resource: Option<u32>,
    /// Invoke this registered verb index after initialization (decimal or hex).
    #[arg(long, value_parser = parse_u16)]
    invoke_verb: Option<u16>,
    /// Wait after resource readiness before invoking the registered verb.
    #[arg(long, default_value_t = 0, requires = "invoke_verb")]
    invoke_delay_ms: u64,
    /// Wait until the server publishes the requested verb index before invoking it.
    #[arg(long, requires = "invoke_verb")]
    invoke_after_registration: bool,
    /// Full plaintext 0x0002 payload as hex. Bytes 2..4 are replaced by the
    /// requested verb index. Defaults to the public ten-byte sample shape.
    #[arg(long, default_value = "02000000020000000000")]
    invoke_payload_hex: String,
    /// Send one additional encrypted client frame after initialization.
    #[arg(long, value_parser = parse_u16, requires = "send_payload_hex")]
    send_type: Option<u16>,
    /// Hex payload for --send-type.
    #[arg(long, requires = "send_type")]
    send_payload_hex: Option<String>,

    /// More payloads of the --send-type kind, sent in order after it on the same connection (a mouse sequence: entered,
    /// then moved or exited). Repeatable.
    #[arg(long, requires = "send_type")]
    then_payload_hex: Vec<String>,
    /// Wait after initialization before sending --send-type.
    #[arg(long, default_value_t = 0, requires = "send_type")]
    send_delay_ms: u64,
    /// Add this signed wrapping offset to the sequence of --send-type.
    #[arg(long, default_value_t = 0, requires = "send_type")]
    send_sequence_offset: i16,
    /// Flip the final RUNSUB checksum byte of --send-type.
    #[arg(long, requires = "send_type")]
    corrupt_send_checksum: bool,
    /// Write only this many bytes of the encoded --send-type frame.
    #[arg(long, requires = "send_type")]
    partial_send_bytes: Option<usize>,
    /// Split the complete encrypted --send-type frame at this byte offset.
    #[arg(long, requires = "send_type", conflicts_with = "partial_send_bytes")]
    fragment_send_at: Option<usize>,
    /// Write --send-type and the initial resource request in one TCP write.
    #[arg(long, requires_all = ["send_type", "request_resource"], conflicts_with_all = ["partial_send_bytes", "corrupt_send_checksum", "fragment_send_at"])]
    coalesce_resource_request: bool,
    /// Wait for the first server 0x0062 prompt, append its issued prompt id to
    /// this shared typed-value body, and send a client 0x0062 reply.
    #[arg(long)]
    prompt_value_hex: Option<String>,
    /// Half-close the write side at a teardown checkpoint and exit.
    /// Values: phase1, phase2, initialization, readiness, metadata, part.
    #[arg(long)]
    half_close_after: Option<String>,
    #[arg(long, default_value_t = 1, requires = "half_close_after")]
    half_close_part: u16,
    /// Stop reading after sending this multipart part request, hold the socket
    /// briefly, then exit. Used to exercise server outbound backpressure.
    #[arg(long, requires = "download_transfer")]
    stall_after_part_request: Option<u16>,
}

fn half_close_at(args: &Args, point: &str, stream: &TcpStream) -> Result<bool> {
    if args.half_close_after.as_deref() != Some(point) {
        return Ok(false);
    }
    stream.shutdown(std::net::Shutdown::Write)?;
    std::thread::sleep(Duration::from_millis(20));
    Ok(true)
}

fn parse_u32(value: &str) -> Result<u32, String> {
    u32::from_str_radix(value.strip_prefix("0x").unwrap_or(value), 16)
        .map_err(|error| error.to_string())
}

fn parse_u16(value: &str) -> Result<u16, String> {
    if let Some(hex) = value.strip_prefix("0x") {
        u16::from_str_radix(hex, 16).map_err(|error| error.to_string())
    } else {
        value.parse::<u16>().map_err(|error| error.to_string())
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut stream = TcpStream::connect_timeout(&args.address, Duration::from_secs(5))
        .with_context(|| format!("connect {}", args.address))?;
    // Large compiler-backed resources may be transformed and compressed at
    // the serving boundary before each indexed reply.
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let client_hello = hex::decode("0001001604020000140100000e4a8e2cce83970600000000a0c0")?;
    stream.write_all(&client_hello)?;
    let server_hello = read_unsequenced_frame(&mut stream)?;
    if u16::from_be_bytes([server_hello[0], server_hello[1]]) != 1 {
        bail!("expected server handshake");
    }
    let initial_key = recover_interactive_key(0x2c8e_4a0e, 276, 516);
    let mut cipher = RunsubState::new(initial_key, 0);
    let plain = cipher.decrypt_message(&server_hello[4..])?;
    let hello = decode_interactive_server_handshake_plaintext(&plain)?;
    let key = add_server_key_contribution(initial_key, hello.key_contribution);

    let mut phase_one = if let Some(payload) = &args.phase_one_payload_hex {
        hex::decode(payload).context("decode --phase-one-payload-hex")?
    } else {
        hex::decode(
            "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000",
        )?
    };
    if let Some(steam_account_id) = args.guest_steam_id {
        let common = decode_client_phase_one_payload_516_1687(&phase_one)
            .context("decode baseline phase-one before guest extension")?;
        phase_one =
            encode_client_phase_one_form_516_1687(ClientPhaseOneForm5161687::GuestExtended {
                common,
                guest: ClientPhaseOneGuestExtension5161687 {
                    steam_account_id,
                    identity_crc: args
                        .guest_identity_crc
                        .expect("clap requires guest identity CRC"),
                },
            })
            .context("encode guest phase-one")?;
    }
    if let Some(word) = args.phase_world_word {
        if phase_one.len() < 27 {
            bail!("--phase-world-word requires a phase-one payload of at least 27 bytes");
        }
        phase_one[23..27].copy_from_slice(&word.to_le_bytes());
    }
    send(&mut stream, 0x83ce, args.phase_one_type, &phase_one, key)?;
    if half_close_at(&args, "phase1", &stream)? {
        return Ok(());
    }
    if args.duplicate_phase_one {
        send(&mut stream, 0x83ce, args.phase_one_type, &phase_one, key)?;
    }
    read_phase_two_and_cache(&mut stream, key)?;

    let phase_two = hex::decode(&args.phase_two_payload_hex).context("decode phase two payload")?;
    send(&mut stream, 0x1c8a, args.phase_two_type, &phase_two, key)?;
    if half_close_at(&args, "phase2", &stream)? {
        return Ok(());
    }
    read_until(&mut stream, key, 0x006a)?;

    let mut sent_pre_init = false;
    if let Some(kind) = args.pre_init_type {
        stream.set_read_timeout(Some(Duration::from_millis(150)))?;
        loop {
            match read_unsequenced_frame(&mut stream) {
                Ok(frame) => {
                    print_frame(&frame, key)?;
                }
                Err(error)
                    if error.downcast_ref::<std::io::Error>().is_some_and(|io| {
                        matches!(
                            io.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                        )
                    }) =>
                {
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        let payload = hex::decode(
            args.pre_init_payload_hex
                .as_deref()
                .expect("clap requires payload"),
        )?;
        send(&mut stream, 0x31b8, kind, &payload, key)?;
        sent_pre_init = true;
        if args.pre_init_observe_ms != 0 {
            stream.set_read_timeout(Some(Duration::from_millis(args.pre_init_observe_ms)))?;
            match read_unsequenced_frame(&mut stream) {
                Ok(frame) => {
                    print_frame(&frame, key)?;
                }
                Err(error)
                    if error.downcast_ref::<std::io::Error>().is_some_and(|io| {
                        matches!(
                            io.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                        )
                    }) => {}
                Err(error) => return Err(error),
            }
            return Ok(());
        }
    }

    let view = hex::decode(&args.view_payload_hex).context("decode view payload")?;
    let input = hex::decode(&args.input_payload_hex).context("decode input payload")?;
    let ack = hex::decode(&args.ack_payload_hex).context("decode ack payload")?;
    let sequences = if sent_pre_init {
        [0x1a03, 0xbad8, 0x299c]
    } else {
        [0x31b8, 0x1a03, 0xbad8]
    };
    let order: Vec<_> = args.init_order.split(',').collect();
    if order.len() != 3 {
        bail!("--init-order must contain exactly three comma-separated entries");
    }
    for (sequence, name) in sequences.into_iter().zip(order) {
        let (kind, payload) = match name {
            "view" => (CLIENT_VIEW_READY_TYPE, view.as_slice()),
            "input" => (CLIENT_INPUT_STATE_TYPE, input.as_slice()),
            "ack" => (CLIENT_INITIALIZATION_ACK_TYPE, ack.as_slice()),
            _ => bail!("unknown --init-order entry {name:?}"),
        };
        send(&mut stream, sequence, kind, payload, key)?;
    }
    if half_close_at(&args, "initialization", &stream)? {
        return Ok(());
    }
    read_until(&mut stream, key, 0x0018)?;
    let mut next_sequence = advance_interactive_sequence(sequences[2]);
    if args.request_resource.is_some() || args.readiness_only {
        for _ in 0..args.readiness_count {
            send(
                &mut stream,
                next_sequence,
                CLIENT_RESOURCE_REGISTRATION_TYPE,
                &encode_client_resource_registration_payload(args.readiness_word),
                key,
            )?;
            next_sequence = advance_interactive_sequence(next_sequence);
        }
    }
    if half_close_at(&args, "readiness", &stream)? {
        return Ok(());
    }
    let mut pending_verb = None;
    if let Some(verb_index) = args.invoke_verb {
        let mut payload =
            hex::decode(&args.invoke_payload_hex).context("decode --invoke-payload-hex")?;
        if payload.len() < 4 {
            bail!("--invoke-payload-hex must contain at least four bytes");
        }
        payload[2..4].copy_from_slice(&verb_index.to_le_bytes());
        if args.invoke_delay_ms == 0 && !args.invoke_after_registration {
            println!(
                "send type=0x0002 verb_index={verb_index} len={} hex={}",
                payload.len(),
                hex::encode(&payload)
            );
            send(
                &mut stream,
                next_sequence,
                CLIENT_INVOKE_VERB_TYPE,
                &payload,
                key,
            )?;
            next_sequence = advance_interactive_sequence(next_sequence);
        } else {
            pending_verb = Some((
                Instant::now() + Duration::from_millis(args.invoke_delay_ms),
                verb_index,
                payload,
            ));
        }
    }
    let mut initial_resource_request_sent = false;
    if let Some(kind) = args.send_type {
        if args.send_delay_ms != 0 {
            std::thread::sleep(Duration::from_millis(args.send_delay_ms));
        }
        let payload = hex::decode(args.send_payload_hex.as_deref().expect("clap requires it"))
            .context("decode --send-payload-hex")?;
        println!(
            "send type=0x{kind:04x} len={} hex={}",
            payload.len(),
            hex::encode(&payload)
        );
        let send_sequence = next_sequence.wrapping_add_signed(args.send_sequence_offset);
        let mut frame = encode_encrypted_client_frame(send_sequence, kind, &payload, key)?;
        if args.corrupt_send_checksum {
            let checksum = frame.last_mut().context("encoded frame has no checksum")?;
            *checksum ^= 1;
        }
        let write_len = args
            .partial_send_bytes
            .unwrap_or(frame.len())
            .min(frame.len());
        if args.coalesce_resource_request {
            let resource_id = args.request_resource.expect("clap requires resource");
            let request = encode_resource_request_payload(ResourceRequest {
                resource_id,
                sentinel: args.request_sentinel,
                reserved_prefix: args.request_reserved_prefix,
                part_index: args.request_index,
                reserved_suffix: args.request_reserved_suffix.to_le_bytes(),
            });
            let resource_frame = encode_encrypted_client_frame(
                advance_interactive_sequence(send_sequence),
                RESOURCE_EXCHANGE_TYPE,
                &request,
                key,
            )?;
            frame.extend_from_slice(&resource_frame);
            stream.write_all(&frame)?;
            initial_resource_request_sent = true;
        } else if let Some(split) = args.fragment_send_at {
            let split = split.min(write_len);
            stream.write_all(&frame[..split])?;
            std::thread::sleep(Duration::from_millis(10));
            stream.write_all(&frame[split..write_len])?;
        } else {
            stream.write_all(&frame[..write_len])?;
        }
        println!(
            "send wire sequence=0x{send_sequence:04x} bytes={write_len}/{} corrupt_checksum={}",
            frame.len(),
            args.corrupt_send_checksum
        );
        next_sequence = advance_interactive_sequence(next_sequence);
        for extra in &args.then_payload_hex {
            std::thread::sleep(Duration::from_millis(50));
            let payload = hex::decode(extra).context("decode --then-payload-hex")?;
            let frame = encode_encrypted_client_frame(next_sequence, kind, &payload, key)?;
            stream.write_all(&frame)?;
            println!("send type=0x{kind:04x} len={} hex={} sequence=0x{next_sequence:04x}", payload.len(), hex::encode(&payload));
            next_sequence = advance_interactive_sequence(next_sequence);
        }
    }
    if let Some(value_hex) = &args.prompt_value_hex {
        loop {
            let frame = read_unsequenced_frame(&mut stream)?;
            let (kind, payload) = decode_server_frame(&frame, key)?;
            println!(
                "type=0x{kind:04x} len={} hex={}",
                payload.len(),
                hex::encode(&payload)
            );
            if kind == 0x0062 {
                if payload.len() < 4 {
                    bail!("server prompt too short for prompt id");
                }
                let prompt_id = u32::from_le_bytes(payload[payload.len() - 4..].try_into()?);
                let mut reply = hex::decode(value_hex).context("decode --prompt-value-hex")?;
                reply.extend_from_slice(&prompt_id.to_le_bytes());
                println!("send prompt id={prompt_id} value_hex={value_hex}");
                send(&mut stream, next_sequence, 0x0062, &reply, key)?;
                next_sequence = advance_interactive_sequence(next_sequence);
                break;
            }
        }
    }
    if let Some(resource_id) = args.request_resource {
        let request = encode_resource_request_payload(ResourceRequest {
            resource_id,
            sentinel: args.request_sentinel,
            reserved_prefix: args.request_reserved_prefix,
            part_index: args.request_index,
            reserved_suffix: args.request_reserved_suffix.to_le_bytes(),
        });
        if !initial_resource_request_sent {
            send(
                &mut stream,
                next_sequence,
                RESOURCE_EXCHANGE_TYPE,
                &request,
                key,
            )?;
        }
        let metadata = read_typed_resource_frame(&mut stream, key)?;
        let header = decode_resource_transfer_header(&metadata)?;
        println!(
            "resource transfer id=0x{:08x} parts={}",
            header.transfer_id, header.part_count
        );
        if half_close_at(&args, "metadata", &stream)? {
            return Ok(());
        }
        if let Some(path) = &args.download_transfer {
            let part_count = u16::try_from(header.part_count)
                .context("resource part count does not fit request index")?;
            let mut transfer = Vec::new();
            for part_index in 1..part_count {
                if args
                    .max_download_parts
                    .is_some_and(|maximum| part_index > maximum)
                {
                    println!(
                        "stopped automatic transfer after {} content parts",
                        part_index - 1
                    );
                    break;
                }
                next_sequence = advance_interactive_sequence(next_sequence);
                if let Some(kind) = args.interleave_type {
                    let payload = hex::decode(
                        args.interleave_payload_hex
                            .as_deref()
                            .expect("clap requires interleave payload"),
                    )?;
                    send(&mut stream, next_sequence, kind, &payload, key)?;
                    next_sequence = advance_interactive_sequence(next_sequence);
                    read_until(&mut stream, key, 0x00a7)?;
                }
                let request = encode_resource_request_payload(ResourceRequest::for_part(
                    header.transfer_id,
                    part_index,
                ));
                send(
                    &mut stream,
                    next_sequence,
                    RESOURCE_EXCHANGE_TYPE,
                    &request,
                    key,
                )?;
                if args.stall_after_part_request == Some(part_index) {
                    std::thread::sleep(Duration::from_secs(4));
                    return Ok(());
                }
                let plaintext = read_resource_frame_diagnostic(&mut stream, key)?;
                let content = decode_resource_content_payload(&plaintext)?;
                transfer.extend_from_slice(content.content);
                if args.half_close_after.as_deref() == Some("part")
                    && part_index == args.half_close_part
                    && half_close_at(&args, "part", &stream)?
                {
                    return Ok(());
                }
            }
            std::fs::write(path, &transfer).with_context(|| format!("write {}", path.display()))?;
            println!(
                "saved automatic transfer bytes={} path={}",
                transfer.len(),
                path.display()
            );
        }
        if let Some(followup_id) = args.followup_resource {
            let mut transfer = Vec::new();
            for offset in 0..args.followup_count {
                next_sequence = advance_interactive_sequence(next_sequence);
                let followup = encode_resource_request_payload(ResourceRequest {
                    resource_id: followup_id,
                    sentinel: u32::MAX,
                    reserved_prefix: 0,
                    part_index: args.followup_index + offset as u16,
                    reserved_suffix: [0; 2],
                });
                send(
                    &mut stream,
                    next_sequence,
                    RESOURCE_EXCHANGE_TYPE,
                    &followup,
                    key,
                )?;
                let plaintext = read_resource_frame_diagnostic(&mut stream, key)?;
                let content = decode_resource_content_payload(&plaintext)?;
                transfer.extend_from_slice(content.content);
            }
            if let Some(path) = &args.save_transfer {
                std::fs::write(path, &transfer)
                    .with_context(|| format!("write {}", path.display()))?;
                println!(
                    "saved transfer bytes={} path={}",
                    transfer.len(),
                    path.display()
                );
            }
            if let Some(second_id) = args.second_resource {
                next_sequence = advance_interactive_sequence(next_sequence);
                if let Some(terminal_index) = args.terminal_index {
                    let terminal = encode_resource_request_payload(ResourceRequest {
                        resource_id: args.terminal_resource.unwrap_or(followup_id),
                        sentinel: u32::MAX,
                        reserved_prefix: 0,
                        part_index: terminal_index,
                        reserved_suffix: [0; 2],
                    });
                    send(
                        &mut stream,
                        next_sequence,
                        RESOURCE_EXCHANGE_TYPE,
                        &terminal,
                        key,
                    )?;
                    next_sequence = advance_interactive_sequence(next_sequence);
                }
                send(
                    &mut stream,
                    next_sequence,
                    CLIENT_RESOURCE_REGISTRATION_TYPE,
                    &encode_client_resource_registration_payload(args.second_readiness_word),
                    key,
                )?;
                next_sequence = advance_interactive_sequence(next_sequence);
                let second = encode_resource_request_payload(ResourceRequest {
                    resource_id: second_id,
                    sentinel: args.request_sentinel,
                    reserved_prefix: 0,
                    part_index: 1,
                    reserved_suffix: [0; 2],
                });
                send(
                    &mut stream,
                    next_sequence,
                    RESOURCE_EXCHANGE_TYPE,
                    &second,
                    key,
                )?;
                let metadata = read_typed_resource_frame(&mut stream, key)?;
                let header = decode_resource_transfer_header(&metadata)?;
                println!(
                    "second resource transfer id=0x{:08x} parts={}",
                    header.transfer_id, header.part_count
                );
            }
        }
    }
    if args.linger_ms != 0 {
        stream.set_read_timeout(Some(Duration::from_millis(args.linger_ms)))?;
        let mut browser_callbacks = BTreeSet::new();
        let mut registered_verbs = BTreeSet::new();
        let mut tgui_action_sent = false;
        loop {
            if pending_verb
                .as_ref()
                .is_some_and(|(deadline, verb_index, _)| {
                    Instant::now() >= *deadline
                        && (!args.invoke_after_registration
                            || registered_verbs.contains(verb_index))
                })
            {
                let (_, verb_index, payload) = pending_verb.take().unwrap();
                println!(
                    "send type=0x0002 verb_index={verb_index} len={} hex={}",
                    payload.len(),
                    hex::encode(&payload)
                );
                send(
                    &mut stream,
                    next_sequence,
                    CLIENT_INVOKE_VERB_TYPE,
                    &payload,
                    key,
                )?;
                next_sequence = advance_interactive_sequence(next_sequence);
            }
            match read_unsequenced_frame(&mut stream) {
                Ok(frame) => {
                    let (kind, payload) = decode_server_frame(&frame, key)?;
                    println!(
                        "type=0x{kind:04x} len={} hex={}",
                        payload.len(),
                        hex::encode(&payload)
                    );
                    if kind == 0x0011 && payload.len() >= 2 {
                        registered_verbs.insert(u16::from_le_bytes([payload[0], payload[1]]));
                    }
                    if args.auto_browser_callbacks && kind == 0x0084 {
                        for topic in browser_topics(&payload)? {
                            if browser_callbacks.insert(topic.clone()) {
                                let topic_payload =
                                    encode_client_topic_request_payload(topic.as_bytes())?;
                                println!("send browser callback topic={topic}");
                                send(&mut stream, next_sequence, 0x0081, &topic_payload, key)?;
                                next_sequence = advance_interactive_sequence(next_sequence);
                                let ready_marker =
                                    format!("type=ready&window_id={}", args.tgui_window);
                                if !tgui_action_sent
                                    && topic.contains(&ready_marker)
                                    && let Some(action) = &args.tgui_act
                                {
                                    let action_topic = format!(
                                        "?tgui=1&type=act/{action}&window_id={}&payload=%7B%7D",
                                        args.tgui_window
                                    );
                                    let action_payload = encode_client_topic_request_payload(
                                        action_topic.as_bytes(),
                                    )?;
                                    println!("send browser callback topic={action_topic}");
                                    send(&mut stream, next_sequence, 0x0081, &action_payload, key)?;
                                    next_sequence = advance_interactive_sequence(next_sequence);
                                    tgui_action_sent = true;
                                }
                            }
                        }
                    }
                }
                Err(error)
                    if error.downcast_ref::<std::io::Error>().is_some_and(|io| {
                        matches!(
                            io.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                        )
                    }) =>
                {
                    if pending_verb.is_some() {
                        continue;
                    }
                    break;
                }
                Err(error) => return Err(error),
            }
        }
    }
    Ok(())
}

fn browser_topics(payload: &[u8]) -> Result<Vec<String>> {
    let content = decode_browser_content(payload)?;
    let html = String::from_utf8_lossy(content.html);
    let options = String::from_utf8_lossy(content.options);
    let mut topics = Vec::new();
    for quote in ['\"', '\''] {
        let marker = format!("window.location.href={quote}byond://?");
        let mut remaining = html.as_ref();
        while let Some(start) = remaining.find(&marker) {
            let value = &remaining[start + marker.len() - 1..];
            let end = value.find(quote).unwrap_or(value.len());
            topics.push(value[..end].replace("&amp;", "&"));
            remaining = &value[end..];
        }
    }
    if html.contains("id=\"tgui:windowId\"")
        && let Some(window) = options
            .split([';', '&'])
            .find_map(|item| item.strip_prefix("window="))
        && !window.is_empty()
    {
        topics.push(format!(
            "?tgui=1&type=ready&window_id={window}&payload=%7B%7D"
        ));
    }
    Ok(topics)
}

#[cfg(test)]
mod tests {
    use super::browser_topics;
    use rustydream_protocol::packet::encode_browser_content_payload;

    #[test]
    fn browser_callbacks_follow_navigation_and_tgui_ready_but_not_inert_templates() {
        let html = br#"<meta id="tgui:windowId" content="browseroutput" />
            <script>window.location.href="byond://?asset_cache_confirm_arrival=7"</script>
            <script>const inert = `byond://?src=${target};action=click`;</script>"#;
        let payload = encode_browser_content_payload(
            html,
            b"window=browseroutput;file=browseroutput.html",
            0,
        )
        .unwrap();
        assert_eq!(
            browser_topics(&payload).unwrap(),
            [
                "?asset_cache_confirm_arrival=7",
                "?tgui=1&type=ready&window_id=browseroutput&payload=%7B%7D",
            ]
        );
    }
}

fn read_resource_frame_diagnostic(stream: &mut TcpStream, key: u32) -> Result<Vec<u8>> {
    let frame = read_unsequenced_frame(stream)?;
    match decode_server_frame(&frame, key) {
        Ok((kind, payload)) => {
            println!(
                "followup encrypted type=0x{kind:04x} len={} preview={}",
                payload.len(),
                hex::encode(&payload[..payload.len().min(64)])
            );
            Ok(payload)
        }
        Err(error) => {
            println!(
                "followup nonstandard/error={error}; raw_len={} raw_header={} raw_preview={}",
                frame.len(),
                hex::encode(&frame[..frame.len().min(4)]),
                hex::encode(&frame[..frame.len().min(68)])
            );
            Err(error.into())
        }
    }
}

fn read_typed_resource_frame(stream: &mut TcpStream, key: u32) -> Result<Vec<u8>> {
    loop {
        let frame = read_unsequenced_frame(stream)?;
        let (kind, payload) = decode_server_frame(&frame, key)?;
        let preview_len = payload.len().min(96);
        println!(
            "type=0x{kind:04x} len={} hex={}{}",
            payload.len(),
            hex::encode(&payload[..preview_len]),
            if preview_len == payload.len() {
                ""
            } else {
                "..."
            }
        );
        if kind == RESOURCE_EXCHANGE_TYPE {
            return Ok(payload.to_vec());
        }
        // Active server events may legally interleave with a resource reply.
        // Keep observing them instead of treating ordering as a protocol error.
    }
}

fn send(stream: &mut TcpStream, sequence: u16, kind: u16, payload: &[u8], key: u32) -> Result<()> {
    stream.write_all(&encode_encrypted_client_frame(
        sequence, kind, payload, key,
    )?)?;
    Ok(())
}

fn read_until(stream: &mut TcpStream, key: u32, terminal: u16) -> Result<()> {
    loop {
        let frame = read_unsequenced_frame(stream)?;
        let kind = print_frame(&frame, key)?;
        if kind == terminal {
            return Ok(());
        }
    }
}

fn read_phase_two_and_cache(stream: &mut TcpStream, key: u32) -> Result<()> {
    let mut declared_resources = None;
    let mut advertised_resources = 0usize;
    loop {
        let frame = read_unsequenced_frame(stream)?;
        let (kind, payload) = decode_server_frame(&frame, key)?;
        println!(
            "type=0x{kind:04x} len={} hex={}",
            payload.len(),
            hex::encode(&payload)
        );
        match kind {
            0x003b => {
                let phase = decode_server_phase_two_516_1687(&payload)?;
                declared_resources = Some(usize::try_from(phase.initialization_resource_count)?);
            }
            0x000e => {
                advertised_resources = advertised_resources
                    .checked_add(decode_resource_cache_advertisements(&payload)?.len())
                    .context("resource advertisement count overflow")?;
            }
            0x00cd => {
                let declared =
                    declared_resources.context("cache finalization preceded phase two")?;
                // Equal in the probe captures, not for the game: DreamDaemon's FluffStation login declares 3819 and
                // advertises 4102 (docs/net-threads.md section 12), and Dream Seeker goes on.
                if declared != advertised_resources {
                    println!(
                        "note: phase two declared {declared} initialization resources but advertised {advertised_resources}"
                    );
                }
                return Ok(());
            }
            _ => {}
        }
    }
}

fn print_frame(frame: &[u8], key: u32) -> Result<u16> {
    let (kind, payload) = decode_server_frame(frame, key)?;
    println!(
        "type=0x{kind:04x} len={} hex={}",
        payload.len(),
        hex::encode(payload)
    );
    Ok(kind)
}

fn read_unsequenced_frame(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut header = [0_u8; 4];
    stream.read_exact(&mut header)?;
    let length = u16::from_be_bytes([header[2], header[3]]) as usize;
    let mut frame = Vec::with_capacity(4 + length);
    frame.extend_from_slice(&header);
    frame.resize(4 + length, 0);
    stream.read_exact(&mut frame[4..])?;
    if header[..2] == [0x00, 0xa0] {
        let extended = decode_large_server_frame_header(&frame[4..])?;
        let encoded_len = usize::try_from(extended.encoded_len)?;
        let start = frame.len();
        frame.resize(
            start
                .checked_add(encoded_len)
                .context("large frame length overflow")?,
            0,
        );
        stream.read_exact(&mut frame[start..])?;
    }
    Ok(frame)
}

fn decode_server_frame(frame: &[u8], key: u32) -> Result<(u16, Vec<u8>)> {
    if frame.get(..2) == Some(&[0x00, 0xa0]) {
        let (kind, payload, tail) = decode_large_server_frame(frame, key, 64 * 1024 * 1024)?;
        debug_assert!(tail.is_empty());
        Ok((kind, payload))
    } else {
        let (kind, payload, tail) = decode_encrypted_server_frame(frame, key, 65535)?;
        debug_assert!(tail.is_empty());
        Ok((kind, payload.to_vec()))
    }
}

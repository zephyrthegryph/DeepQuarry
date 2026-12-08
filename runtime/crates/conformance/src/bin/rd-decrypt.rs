use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use rustydream_conformance::{Capture, Direction};
use rustydream_protocol::{
    transport::{
        DEFAULT_MAX_FRAME_LEN, RunsubState, add_server_key_contribution,
        decode_encrypted_client_frame, decode_encrypted_client_phase_one,
        decode_encrypted_server_frame, decode_interactive_client_handshake, decode_large_server_frame,
        decode_interactive_server_handshake_plaintext, recover_interactive_key,
    },
    world::{
        APPEARANCE_ASSIGNMENT_TYPE, APPEARANCE_DESCRIPTION_TYPE, MAP_INITIALIZATION_TYPE,
        VIEW_BOUNDS_TYPE, decode_appearance_assignment, decode_appearance_description,
        decode_map_initialization_prefix, decode_view_bounds,
    },
};

#[derive(Debug, Parser)]
#[command(about = "Decrypt and list a captured BYOND 516.1687 session")]
struct Args {
    capture: PathBuf,
    /// Include full plaintext hex rather than a bounded preview.
    #[arg(long)]
    full: bool,
    /// Print both directions as one sequence, each frame placed by the capture chunk that completes it
    /// (`[c<chunk>] C>S` / `S>C`), and keep going after a frame that does not decode.
    #[arg(long)]
    timeline: bool,
}

/// The capture chunk sequence that holds byte `offset` of one direction's stream.
fn chunk_at(ends: &[(usize, u64)], offset: usize) -> u64 {
    ends.iter().find(|(end, _)| *end > offset).or(ends.last()).map_or(0, |(_, seq)| *seq)
}

fn main() -> Result<()> {
    let args = Args::parse();
    let input =
        std::fs::read(&args.capture).with_context(|| format!("read {}", args.capture.display()))?;
    let capture: Capture = serde_json::from_slice(&input)?;
    capture.validate()?;
    let client = capture.directional_bytes(Direction::ClientToServer)?;
    let server = capture.directional_bytes(Direction::ServerToClient)?;
    let mut ends = [Vec::new(), Vec::new()];
    let mut totals = [0usize, 0usize];
    for chunk in &capture.chunks {
        let side = usize::from(chunk.direction == Direction::ServerToClient);
        totals[side] += chunk.bytes_hex.len() / 2;
        ends[side].push((totals[side], chunk.sequence));
    }
    let mut timeline: Vec<(u64, usize, usize, String)> = Vec::new();

    let (hello, client_tail) = decode_interactive_client_handshake(&client)?;
    let initial_key = recover_interactive_key(
        hello.encryption_key_modified,
        hello.minimum_version,
        hello.byond_version,
    );
    println!(
        "client hello: version={}.{} min={} sequence=0x{:04x} key=0x{initial_key:08x}",
        hello.byond_version, hello.byond_minor_version, hello.minimum_version, hello.first_sequence
    );

    anyhow::ensure!(server.len() >= 4, "server stream lacks handshake header");
    let server_hello_len = u16::from_be_bytes([server[2], server[3]]) as usize;
    anyhow::ensure!(
        server.len() >= 4 + server_hello_len,
        "truncated server handshake"
    );
    let mut cipher = RunsubState::new(initial_key, 0);
    let server_plain = cipher.decrypt_message(&server[4..4 + server_hello_len])?;
    let server_hello = decode_interactive_server_handshake_plaintext(&server_plain)?;
    let session_key = add_server_key_contribution(initial_key, server_hello.key_contribution);
    println!(
        "server hello: version={} min={} contribution=0x{:08x} session_key=0x{session_key:08x}",
        server_hello.byond_version, server_hello.minimum_version, server_hello.key_contribution
    );

    let mut emit = |side: usize, offset: usize, text: String| {
        if args.timeline {
            let arrow = if side == 0 { "C>S" } else { "S>C" };
            let at = chunk_at(&ends[side], offset);
            let index = timeline.len();
            timeline.push((at, side, index, format!("[c{at}] {arrow}{}", text.trim_start_matches(' '))));
        } else {
            println!("{text}");
        }
    };
    if !args.timeline {
        println!("\nClientToServer plaintext");
    }
    let (sequence, plaintext, mut tail) =
        decode_encrypted_client_phase_one(client_tail, session_key, DEFAULT_MAX_FRAME_LEN)?;
    emit(0, client.len() - tail.len() - 1, frame_text(sequence, 0x001a, &plaintext, args.full));
    let mut failure = None;
    while !tail.is_empty() {
        match decode_encrypted_client_frame(tail, session_key, DEFAULT_MAX_FRAME_LEN) {
            Ok((sequence, packet_type, plaintext, rest)) => {
                tail = rest;
                emit(0, client.len() - tail.len() - 1, frame_text(sequence, packet_type, &plaintext, args.full));
            }
            Err(error) if args.timeline => {
                emit(0, client.len() - tail.len(), format!(" client stream stops: {error}"));
                break;
            }
            Err(error) => {
                failure = Some(anyhow::Error::from(error));
                break;
            }
        }
    }

    if !args.timeline {
        println!("\nServerToClient plaintext");
    }
    let mut tail = &server[4 + server_hello_len..];
    while !tail.is_empty() && failure.is_none() {
        // `0x00a0`: the extended-length envelope of a payload past the u16 length (a resource transfer's parts).
        let decoded = if tail.len() >= 4 && tail[..4] == [0x00, 0xa0, 0x00, 0x06] {
            decode_large_server_frame(tail, session_key, 64 * 1024 * 1024)
        } else {
            decode_encrypted_server_frame(tail, session_key, DEFAULT_MAX_FRAME_LEN)
        };
        match decoded {
            Ok((packet_type, plaintext, rest)) => {
                tail = rest;
                emit(1, server.len() - tail.len() - 1, server_frame_text(packet_type, &plaintext, args.full));
            }
            Err(error) if args.timeline => {
                emit(1, server.len() - tail.len(), format!(" server stream stops: {error}"));
                break;
            }
            Err(error) => failure = Some(anyhow::Error::from(error)),
        }
    }
    timeline.sort();
    for (_, _, _, line) in timeline {
        println!("{line}");
    }
    failure.map_or(Ok(()), Err)
}

fn frame_text(sequence: u16, packet_type: u16, plaintext: &[u8], full: bool) -> String {
    format!(
        "  seq=0x{sequence:04x} type=0x{packet_type:04x} len={} hex={} text={}",
        plaintext.len(),
        preview_hex(plaintext, full),
        preview_text(plaintext)
    )
}

fn server_frame_text(packet_type: u16, plaintext: &[u8], full: bool) -> String {
    let mut text = format!(
        "  type=0x{packet_type:04x} len={} hex={} text={}",
        plaintext.len(),
        preview_hex(plaintext, full),
        preview_text(plaintext)
    );
    let mut println = |line: String| {
        text.push('\n');
        text.push_str(&line);
    };
    match packet_type {
        APPEARANCE_ASSIGNMENT_TYPE => {
            if let Ok(value) = decode_appearance_assignment(plaintext) {
                println(format!(
                    "    appearance-assignment target={:?} appearance={} effective={} reserved={:#04x}",
                    value.target,
                    value.appearance_id,
                    value.effective_appearance_id(),
                    value.reserved
                ));
            }
        }
        APPEARANCE_DESCRIPTION_TYPE => {
            if let Ok(value) = decode_appearance_description(plaintext) {
                println(format!(
                    "    appearance id={} name={:?} description={:?} resource={} state={:?} core_len={}",
                    value.appearance_id,
                    value.name,
                    value.description,
                    value.icon_resource_index,
                    value.icon_state,
                    value.core_data.len()
                ));
            }
        }
        MAP_INITIALIZATION_TYPE => {
            if let Ok(value) = decode_map_initialization_prefix(plaintext) {
                println(format!(
                    "    map-prefix le_word=0x{:04x} be_words={:?} opaque_len={}",
                    value.little_endian_word,
                    value.big_endian_words,
                    value.opaque_body.len()
                ));
            }
        }
        VIEW_BOUNDS_TYPE => {
            if let Ok(value) = decode_view_bounds(plaintext) {
                println(format!("    view-bounds words={value:?}"));
            }
        }
        _ => {}
    }
    text
}

fn preview_hex(bytes: &[u8], full: bool) -> String {
    const LIMIT: usize = 64;
    if full || bytes.len() <= LIMIT {
        hex::encode(bytes)
    } else {
        format!("{}...", hex::encode(&bytes[..LIMIT]))
    }
}

fn preview_text(bytes: &[u8]) -> String {
    const LIMIT: usize = 80;
    bytes
        .iter()
        .take(LIMIT)
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                char::from(byte)
            } else {
                '.'
            }
        })
        .collect()
}

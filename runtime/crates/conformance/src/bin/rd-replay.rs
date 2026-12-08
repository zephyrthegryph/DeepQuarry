//! Replay the server side of a recorded session to a new client (`runtime/docs/net-threads.md` "Browser windows").
//!
//! The recorded server frames are decrypted with the recording's key and sent again under the new client's key, so a real
//! Dream Seeker can be shown a recorded login in seconds instead of a world boot, and the stream cut (`--cut N`) or
//! thinned (`--drop 00fe,000e`) to find the frame a client stalls on. The server hello is the recording's (same key
//! contribution); the frames the recording sent before the client's `0x00b7` follow its phase one, the rest follow its
//! `0x00b7`, as recorded. What the client sends is decoded and printed (`C>S seq type len hex`). Loopback only.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Parser;
use rustydream_conformance::{Capture, Direction};
use rustydream_protocol::resources::encode_large_server_frame;
use rustydream_protocol::transport::{
    DEFAULT_MAX_FRAME_LEN, RunsubState, add_server_key_contribution, decode_encrypted_client_frame,
    decode_encrypted_client_phase_one, decode_encrypted_server_frame, decode_interactive_client_handshake,
    decode_interactive_server_handshake_plaintext, decode_large_server_frame, encode_encrypted_server_frame,
    recover_interactive_key,
};

#[derive(Debug, Parser)]
#[command(about = "Replay a recorded BYOND 516.1687 server stream to a new client")]
struct Args {
    capture: PathBuf,
    /// The loopback port to listen on.
    #[arg(long)]
    port: u16,
    /// Send only the first N recorded server frames (the hello not counted).
    #[arg(long)]
    cut: Option<usize>,
    /// Packet kinds (hex, comma separated) not to send, e.g. `00fe,0011`.
    #[arg(long, value_delimiter = ',')]
    drop: Vec<String>,
    /// Milliseconds to wait after the client's `0x00b7` before the rest (a live world's login takes about 2 s).
    #[arg(long, default_value_t = 0)]
    delay_ms: u64,
    /// Seconds to keep the connection open after the last frame is sent.
    #[arg(long, default_value_t = 30)]
    linger: u64,
}

/// One client stream decoder: the handshake, then phase one, then frames.
fn decode_hello(stream: &mut TcpStream) -> Result<(Vec<u8>, u32)> {
    let mut bytes = vec![0; 4];
    stream.read_exact(&mut bytes)?;
    let len = u16::from_be_bytes([bytes[2], bytes[3]]) as usize;
    bytes.resize(4 + len, 0);
    stream.read_exact(&mut bytes[4..])?;
    let (hello, _) = decode_interactive_client_handshake(&bytes)?;
    let key = recover_interactive_key(hello.encryption_key_modified, hello.minimum_version, hello.byond_version);
    Ok((bytes, key))
}

fn read_client_frame(stream: &mut TcpStream, key: u32, phase_one: bool) -> Result<Option<(u16, u16, Vec<u8>)>> {
    // Wait (up to the stream's read timeout) for the first byte only; the rest of a frame is read whole.
    let mut header = [0u8; 6];
    match stream.read(&mut header[..1]) {
        Ok(0) => anyhow::bail!("client closed the connection"),
        Ok(_) => {}
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    stream.set_read_timeout(None)?;
    stream.read_exact(&mut header[1..])?;
    let len = u16::from_be_bytes([header[4], header[5]]) as usize;
    let mut frame = header.to_vec();
    frame.resize(6 + len, 0);
    stream.read_exact(&mut frame[6..])?;
    if phase_one {
        let (sequence, plain, _) = decode_encrypted_client_phase_one(&frame, key, DEFAULT_MAX_FRAME_LEN)?;
        return Ok(Some((sequence, 0x001a, plain)));
    }
    let (sequence, kind, plain, _) = decode_encrypted_client_frame(&frame, key, DEFAULT_MAX_FRAME_LEN)?;
    Ok(Some((sequence, kind, plain)))
}

fn main() -> Result<()> {
    let args = Args::parse();
    let capture: Capture = serde_json::from_slice(&std::fs::read(&args.capture)?)?;
    capture.validate()?;
    let client = capture.directional_bytes(Direction::ClientToServer)?;
    let server = capture.directional_bytes(Direction::ServerToClient)?;
    let drop: Vec<u16> = args.drop.iter().map(|k| u16::from_str_radix(k.trim_start_matches("0x"), 16)).collect::<Result<_, _>>()?;

    // The recording's keys and its server frames in plaintext.
    let (hello, mut client_tail) = decode_interactive_client_handshake(&client)?;
    let old_initial = recover_interactive_key(hello.encryption_key_modified, hello.minimum_version, hello.byond_version);
    let hello_len = u16::from_be_bytes([server[2], server[3]]) as usize;
    let hello_plain = RunsubState::new(old_initial, 0).decrypt_message(&server[4..4 + hello_len])?;
    let contribution = decode_interactive_server_handshake_plaintext(&hello_plain)?.key_contribution;
    let old_key = add_server_key_contribution(old_initial, contribution);
    // Which recorded server frames came before the client's `0x00b7` (by capture chunk).
    let mut ends = [Vec::new(), Vec::new()];
    let mut totals = [0usize, 0usize];
    for chunk in &capture.chunks {
        let side = usize::from(chunk.direction == Direction::ServerToClient);
        totals[side] += chunk.bytes_hex.len() / 2;
        ends[side].push((totals[side], chunk.sequence));
    }
    let chunk_at = |side: usize, offset: usize| ends[side].iter().find(|(end, _)| *end > offset).map_or(u64::MAX, |(_, s)| *s);
    let (_, _, rest) = decode_encrypted_client_phase_one(client_tail, old_key, DEFAULT_MAX_FRAME_LEN)?;
    client_tail = rest;
    let mut b7_chunk = u64::MAX;
    while !client_tail.is_empty() {
        let (_, kind, _, rest) = decode_encrypted_client_frame(client_tail, old_key, DEFAULT_MAX_FRAME_LEN)?;
        client_tail = rest;
        if kind == 0x00b7 {
            b7_chunk = chunk_at(0, client.len() - client_tail.len() - 1);
            break;
        }
    }
    let mut frames: Vec<(u16, Vec<u8>, bool)> = Vec::new();
    let mut tail = &server[4 + hello_len..];
    while !tail.is_empty() {
        let (kind, plain, rest) = if tail.len() >= 4 && tail[..4] == [0x00, 0xa0, 0x00, 0x06] {
            decode_large_server_frame(tail, old_key, 64 * 1024 * 1024)?
        } else {
            decode_encrypted_server_frame(tail, old_key, DEFAULT_MAX_FRAME_LEN)?
        };
        tail = rest;
        let before_b7 = chunk_at(1, server.len() - tail.len() - 1) < b7_chunk;
        frames.push((kind, plain, before_b7));
    }
    let total = frames.len();
    if let Some(cut) = args.cut {
        frames.truncate(cut);
    }
    frames.retain(|(kind, _, _)| !drop.contains(kind));
    println!("replay: {} of {total} recorded server frames; dropped kinds {:?}", frames.len(), args.drop);

    let listener = TcpListener::bind(("127.0.0.1", args.port))?;
    println!("replay listening on 127.0.0.1:{}", args.port);
    let (mut stream, peer) = listener.accept()?;
    println!("client {peer}");
    let (_, new_initial) = decode_hello(&mut stream)?;
    let mut server_hello = Vec::with_capacity(4 + hello_len);
    let encoded = RunsubState::new(new_initial, 0).encrypt_message(&hello_plain);
    server_hello.extend_from_slice(&server[..2]);
    server_hello.extend_from_slice(&u16::try_from(encoded.len())?.to_be_bytes());
    server_hello.extend_from_slice(&encoded);
    stream.write_all(&server_hello)?;
    let key = add_server_key_contribution(new_initial, contribution);
    let encode = |kind: u16, plain: &[u8]| -> Result<Vec<u8>> {
        Ok(if plain.len() + 1 > usize::from(u16::MAX) {
            encode_large_server_frame(kind, plain, key)?
        } else {
            encode_encrypted_server_frame(kind, plain, key)?
        })
    };
    let print = |sequence: u16, kind: u16, plain: &[u8]| {
        let shown = &plain[..plain.len().min(64)];
        println!("C>S seq={sequence:#06x} type={kind:#06x} len={} hex={} text={}", plain.len(), hex::encode(shown),
            String::from_utf8_lossy(shown).replace(|c: char| c.is_control(), "."));
    };
    let (sequence, kind, plain) = read_client_frame(&mut stream, key, true)?.context("no phase one")?;
    print(sequence, kind, &plain);
    let mut sent = 0;
    for (kind, plain, _) in frames.iter().filter(|f| f.2) {
        stream.write_all(&encode(*kind, plain)?)?;
        sent += 1;
    }
    println!("sent {sent} frames before 0x00b7");
    loop {
        let (sequence, kind, plain) = read_client_frame(&mut stream, key, false)?.context("client closed before 0x00b7")?;
        print(sequence, kind, &plain);
        if kind == 0x00b7 {
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(args.delay_ms));
    for (kind, plain, _) in frames.iter().filter(|f| !f.2) {
        stream.write_all(&encode(*kind, plain)?)?;
        sent += 1;
    }
    println!("sent {sent} frames in all");
    let until = Instant::now() + Duration::from_secs(args.linger);
    while Instant::now() < until {
        stream.set_read_timeout(Some(Duration::from_millis(500)))?;
        match read_client_frame(&mut stream, key, false) {
            Ok(Some((sequence, kind, plain))) => print(sequence, kind, &plain),
            Ok(None) => {}
            Err(error) => {
                println!("client stream ends: {error}");
                break;
            }
        }
    }
    println!("replay done");
    Ok(())
}

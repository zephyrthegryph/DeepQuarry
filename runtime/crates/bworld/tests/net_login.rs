//! Step 2 of the network lane: a client logs in to a booted world. The recorded client side of
//! `captures/official-516.1687-login.json` (official Dream Seeker against DreamDaemon 516.1687 on the probe world) is replayed
//! against our server on loopback, and our server-to-client stream is compared with DreamDaemon's packet by packet. No BYOND
//! program runs: the client is the capture's own bytes, written by this test.
//!
//! The handshake is pinned (`RuntimeListenerOptions::pinned_handshake`) to the capture's key material, so the recorded client
//! frames decrypt and our frames decrypt with the capture's session key.
//!
//! Fields allowed to differ, each with its reason:
//! - appearance ids: session-local dense handles. DreamDaemon numbers appearances it never sends (its mob is 5, ours is 3);
//!   ids are compared through the one-to-one map the `0x0026` records establish, in order.
//! - `0x0072` instance word and interface token: per-server-instance values (`server-information-static-516.1687.md`).
//!
//! Packets of the map step (4) are listed and not compared: `0x0008` (atom table), `0x0007` (map body) and the `0x006a`
//! viewport form (ours is the typed initial index until the map is published).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustydream_bvm::Vm;
use rustydream_bworld::World;
use rustydream_bworld::net::Net;
use rustydream_bworld::run::Runner;
use rustydream_conformance::{Capture, Direction};
use rustydream_image::from_dmb::from_dmb;
use rustydream_protocol::transport::*;
use rustydream_server::runtime_listener::RuntimeListenerOptions;

fn probe() -> Runner {
    boot_fixture("protocol_probe.dmb")
}

fn boot_fixture(name: &str) -> Runner {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516").join(name);
    let image = Arc::new(from_dmb(&path).unwrap());
    let world = World::from_image(image.clone());
    let mut runner = Runner::new(Vm::new(image), world);
    let out = runner.boot(Some(Duration::from_secs(60)), None, false, |_| {});
    assert!(out.world_new_returned || (!out.world_new_started && out.global_init.is_none()), "{name}: world/New did not return");
    runner
}

fn capture(name: &str) -> Capture {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The capture's session key (from its handshakes).
fn session_key(c: &Capture) -> u32 {
    let client = c.directional_bytes(Direction::ClientToServer).unwrap();
    let server = c.directional_bytes(Direction::ServerToClient).unwrap();
    let (hello, _) = decode_interactive_client_handshake(&client).unwrap();
    let ik = recover_interactive_key(hello.encryption_key_modified, hello.minimum_version, hello.byond_version);
    let n = u16::from_be_bytes([server[2], server[3]]) as usize;
    let plain = RunsubState::new(ik, 0).decrypt_message(&server[4..4 + n]).unwrap();
    let sh = decode_interactive_server_handshake_plaintext(&plain).unwrap();
    add_server_key_contribution(ik, sh.key_contribution)
}

/// Every server frame after the handshake, decrypted.
fn server_frames(bytes: &[u8], key: u32) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    let mut t = bytes;
    while t.len() >= 4 {
        let n = u16::from_be_bytes([t[2], t[3]]) as usize;
        if t.len() < 4 + n {
            break;
        }
        let (k, p, rest) = decode_encrypted_server_frame(t, key, 65535).unwrap();
        out.push((k, p));
        t = rest;
    }
    out
}

/// The complete frames at the front of `pending`, taken out of it (a frame cut by a read stays for the next call).
fn take_frames(pending: &mut Vec<u8>, key: u32) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while pending.len() - at >= 4 {
        let n = u16::from_be_bytes([pending[at + 2], pending[at + 3]]) as usize;
        if pending.len() - at < 4 + n {
            break;
        }
        let (k, p, _) = decode_encrypted_server_frame(&pending[at..at + 4 + n], key, 65535).unwrap();
        out.push((k, p));
        at += 4 + n;
    }
    pending.drain(..at);
    out
}

/// Replay the capture's client chunks in order; after each, read what the server sends until it is quiet. Returns the
/// server's handshake bytes and everything after it.
fn replay(port: u16, c: &Capture) -> (Vec<u8>, Vec<u8>) {
    let (hello, rest, _) = replay_then(port, c, &[]);
    (hello, rest)
}

/// Read what the server sends until it is quiet for 400 ms (the world answers at its next tick, 100 ms).
fn read_quiet(s: &mut TcpStream, into: &mut Vec<u8>) {
    let until = Instant::now() + Duration::from_secs(10);
    let mut buf = [0u8; 65536];
    while Instant::now() < until {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => into.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
}

/// [`replay`], then each of `extra` (client frames) in turn: returns the server handshake, the login's answer and what
/// the extra frames brought.
fn replay_then(port: u16, c: &Capture, extra: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
    let mut received = Vec::new();
    for chunk in c.chunks.iter().filter(|ch| ch.direction == Direction::ClientToServer) {
        s.write_all(&chunk.bytes().unwrap()).unwrap();
        read_quiet(&mut s, &mut received);
    }
    let mut after = Vec::new();
    for frame in extra {
        if frame.is_empty() {
            // An empty frame: wait 5 s for what the world sends on its own (spawned output).
            let until = Instant::now() + Duration::from_secs(5);
            let mut buf = [0u8; 65536];
            while Instant::now() < until {
                match s.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => after.extend_from_slice(&buf[..n]),
                    Err(_) => {}
                }
            }
            continue;
        }
        s.write_all(frame).unwrap();
        read_quiet(&mut s, &mut after);
    }
    let n = u16::from_be_bytes([received[2], received[3]]) as usize;
    (received[..4 + n].to_vec(), received[4 + n..].to_vec(), after)
}

/// The sequence word of the capture's last client frame (the next frame carries its successor).
fn last_client_sequence(c: &Capture) -> u16 {
    let client = c.directional_bytes(Direction::ClientToServer).unwrap();
    let (_, mut t) = decode_interactive_client_handshake(&client).unwrap();
    let mut last = 0;
    while t.len() >= 6 {
        last = u16::from_be_bytes([t[0], t[1]]);
        let n = u16::from_be_bytes([t[4], t[5]]) as usize;
        t = &t[(6 + n).min(t.len())..];
    }
    last
}

/// Log in with the login capture, then run a verb and a movement through the protocol crate's encoders: the verb's
/// output and the mob's step come back (step 3). The capture has no verb or movement after login (the verb-command
/// captures send none), so this is a behaviour check, not a byte comparison.
#[test]
fn verb_and_movement_after_login() {
    use rustydream_protocol::codec::WireEncode;
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = probe();
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let ping = (0..runner.world.image.procs.len())
        .find(|&i| runner.world.proc_label(rustydream_image::ProcId(i as u32)).ends_with("probe_ping"))
        .expect("probe_ping verb") as u16;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let s1 = advance_interactive_sequence(last_client_sequence(&cap));
    let verb = rustydream_protocol::input::VerbInvocation::omitted(ping).encode_to_vec().unwrap();
    let s2 = advance_interactive_sequence(s1);
    let north = rustydream_protocol::input::MovementCommand { index: 1 }.encode_to_vec().unwrap();
    let frames = vec![encode_encrypted_client_frame(s1, 0x0002, &verb, key).unwrap(), encode_encrypted_client_frame(s2, 0x0002, &north, key).unwrap()];
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay_then(port, &cap2, &frames));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (_, _, after) = client.join().unwrap();
    let got = server_frames(&after, key);
    eprintln!("after verb: {:?}", got.iter().map(|(k, p)| format!("{k:04x} {}", hex::encode(p))).collect::<Vec<_>>());
    assert!(got.iter().any(|(k, p)| *k == 0x0027 && p.windows(10).any(|w| w == b"PROBE ping")), "verb output 'PROBE ping' not received");
    // Login put the mob at (2,2,1); North steps it to (2,3,1). The client has disconnected by now (its mob stays).
    use rustydream_bvm::Host;
    let north_turf = runner.world.turf_at(2, 3, 1).unwrap();
    let start_turf = runner.world.turf_at(2, 2, 1).unwrap();
    let on = |r: &mut Runner, t| r.world.contents(&rustydream_bvm::Value::Obj(t)).unwrap().len();
    assert_eq!((on(&mut runner, start_turf), on(&mut runner, north_turf)), (0, 1), "the mob did not step north from (2,2,1) to (2,3,1)");
}

/// `ui_output_probe.dm` after login: its `output()` (`0x00a7`) and `winset()` (`0x00a8`) payloads are byte-equal to the
/// headless capture's (the only payloads that capture keeps). Logged in with the login capture's client bytes (the
/// probe has the same login shape: `authenticate = 0`, a default mob).
#[test]
fn ui_output_matches_headless_capture() {
    let headless: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/headless-ui-output-516.1687/capture.headless.json.txt")).unwrap(),
    )
    .unwrap();
    let want: Vec<(u16, Vec<u8>)> = headless["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (u16::from_str_radix(f["selector"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap(), hex::decode(f["payload_hex"].as_str().unwrap()).unwrap()))
        .collect();
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = boot_fixture("ui_output_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay_then(port, &cap2, &[Vec::new()]));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (_, login, after) = client.join().unwrap();
    let mut got = server_frames(&login, key);
    got.extend(server_frames(&after, key));
    eprintln!("gaps {:?}\nfailures {:?}\nnow {}", runner.world.gaps, runner.failures.iter().map(|f| format!("{f:?}")).collect::<Vec<_>>(), runner.now);
    for (k, p) in &got {
        {
            eprintln!("ours {k:04x} {}", String::from_utf8_lossy(p));
        }
    }
    for (k, p) in &want {
        assert!(got.iter().any(|(gk, gp)| gk == k && gp == p), "no {k:04x} equal to the capture's {}", String::from_utf8_lossy(p));
    }
}

/// The map packets of the login (compared with appearance ids mapped, `mapfeed.rs`): counted for the shape check.
fn map_step(kind: u16, payload: &[u8]) -> bool {
    matches!(kind, 0x0008 | 0x0007) || (kind == 0x006a && payload.first() == Some(&0x09))
}

#[test]
fn login_replay_matches_dreamdaemon() {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = probe();
    // The capture's login key (the identity policy: the phase-one bytes carry none).
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    assert!(!phase_two.custom_click && !phase_two.custom_input, "protocol_probe.dm overrides no client input proc");
    // protocol_probe.dm: `client authenticate = 0`, which the image does not expose (net.rs `phase_two_fields`): the operator
    // setting `BWORLD_CLIENT_AUTHENTICATE=0` stands for it here.
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay(port, &cap2));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (hello, ours) = client.join().unwrap();

    let theirs_all = cap.directional_bytes(Direction::ServerToClient).unwrap();
    let hn = u16::from_be_bytes([theirs_all[2], theirs_all[3]]) as usize;
    assert_eq!(hello, theirs_all[..4 + hn], "pinned server handshake differs from the capture's");
    let theirs = server_frames(&theirs_all[4 + hn..], key);
    let ours = server_frames(&ours, key);

    // Appearance ids: the k-th 0x0026 of ours is the k-th of theirs.
    let ids = |frames: &[(u16, Vec<u8>)]| frames.iter().filter(|f| f.0 == 0x0026).map(|f| u32::from_le_bytes(f.1[..4].try_into().unwrap())).collect::<Vec<_>>();
    let id_map: BTreeMap<u32, u32> = ids(&ours).into_iter().zip(ids(&theirs)).collect();
    let remap = |kind: u16, p: &[u8]| -> Vec<u8> {
        let mut p = p.to_vec();
        // The map's appearance ids sit in section 5 of `0x0008` and `0x0007` (`mapfeed.rs`).
        let map_id = |id: u32| id_map.get(&id).copied().unwrap_or(id);
        if kind == 0x0008 {
            let ctx = rustydream_protocol::world::LifecycleMixedCodecContext::PINNED_516_1687;
            if let Ok(mut packet) = rustydream_protocol::world::decode_lifecycle_mixed_packet(&p, ctx) {
                packet.section_5.iter_mut().for_each(|r| r.value.secondary = map_id(r.value.secondary));
                return rustydream_protocol::world::encode_lifecycle_mixed_packet(&packet, ctx).unwrap();
            }
        }
        if kind == 0x0007 {
            let ctx = rustydream_protocol::world::MapInternalValueCodecContext {
                reference_width: rustydream_protocol::world::LifecycleReferenceWidth::ExtendedU32,
                maximum_depth: 32,
                maximum_list_count: 65535,
            };
            if let Ok(mut update) = rustydream_protocol::world::decode_map_world_update_516_1687(&p, ctx) {
                update.sections.section_5.iter_mut().for_each(|r| r.value.secondary = map_id(r.value.secondary));
                return rustydream_protocol::world::encode_map_world_update_516_1687(&update, ctx).unwrap();
            }
        }
        let at = match kind {
            0x0026 | 0x0038 => Some(0),
            0x0009 => Some(4),
            // The area composition names the area's appearance after the instance table's header.
            0x0020 => Some(15),
            _ => None,
        };
        if let Some(at) = at {
            let id = u32::from_le_bytes(p[at..at + 4].try_into().unwrap());
            if let Some(m) = id_map.get(&id) {
                p[at..at + 4].copy_from_slice(&m.to_le_bytes());
            }
        }
        p
    };

    let mut lines = Vec::new();
    let (mut equal, mut allowed, mut differ, mut map, mut extra) = (0, 0, Vec::new(), 0, 0);
    let mut o = ours.iter().peekable();
    for (tk, tp) in &theirs {
        if map_step(*tk, tp) {
            map += 1;
        }
        let Some((ok, op)) = o.next() else {
            lines.push(format!("{tk:04x} MISSING (ours ended)"));
            differ.push(*tk);
            continue;
        };
        if ok != tk {
            lines.push(format!("{tk:04x} MISMATCH ours sent {ok:04x} {}", hex::encode(op)));
            differ.push(*tk);
            continue;
        }
        let op = remap(*ok, op);
        if op == *tp {
            lines.push(format!("{tk:04x} equal ({} bytes)", tp.len()));
            equal += 1;
        } else if *tk == 0x0072 && server_information_differs_only_in_instance(tp, &op) {
            lines.push(format!("{tk:04x} equal except the instance word"));
            allowed += 1;
        } else {
            lines.push(format!("{tk:04x} DIFFERS\n    theirs {}\n    ours   {}", hex::encode(tp), hex::encode(&op)));
            differ.push(*tk);
        }
    }
    for (k, p) in o {
        lines.push(format!("{k:04x} EXTRA (ours only) {}", hex::encode(p)));
        extra += 1;
    }
    println!("login replay, {} DreamDaemon packets after the handshake:", theirs.len());
    for l in &lines {
        println!("  {l}");
    }
    println!("equal {equal} (map packets {map}), equal except allowed fields {allowed}, differ {}, extra {extra}", differ.len());
    for (g, n) in runner.world.gaps.iter().filter(|(g, _)| g.contains("client") || g.contains("network") || g.contains("verb") || g.contains("Login") || g.contains("login")) {
        println!("  gap x{n}: {g}");
    }
    assert!(differ.is_empty() && extra == 0, "packets differ from DreamDaemon's: {differ:04x?}");
    assert_eq!((equal, allowed, map), (27, 1, 3), "the comparison's shape changed");
}

/// `0x0072` is `world.name | 00 | "SR" | status | 00 | nine zero bytes | instance_word:u32le | remainder`
/// (`initialization-packets-516.1687.md`): equal outside the instance word.
fn server_information_differs_only_in_instance(theirs: &[u8], ours: &[u8]) -> bool {
    if theirs.len() != ours.len() {
        return false;
    }
    let Some(name_end) = theirs.iter().position(|b| *b == 0) else { return false };
    let status_at = name_end + 1 + 2;
    let Some(status_len) = theirs[status_at..].iter().position(|b| *b == 0) else { return false };
    let word = status_at + status_len + 1 + 9;
    theirs.iter().zip(ours).enumerate().all(|(i, (a, b))| a == b || (word..word + 4).contains(&i))
}

/// Print a capture decrypted, frame by frame (`NET_DUMP=<capture file name> cargo test ... -- --ignored dump_capture
/// --nocapture`): the reference for writing a replay comparison.
#[test]
#[ignore]
fn dump_capture() {
    let name = std::env::var("NET_DUMP").expect("NET_DUMP=<capture file name>");
    let c = capture(&name);
    let key = session_key(&c);
    for ch in &c.chunks {
        let b = ch.bytes().unwrap();
        if ch.sequence <= 2 {
            println!("{} {:?} handshake/phase one ({} bytes)", ch.sequence, ch.direction, b.len());
            continue;
        }
        let mut t = &b[..];
        while !t.is_empty() {
            if ch.direction == Direction::ServerToClient {
                let (k, p, r) = decode_encrypted_server_frame(t, key, 65535).unwrap();
                println!("{} S {k:04x} {}", ch.sequence, hex::encode(&p));
                t = r;
            } else {
                let (s, k, p, r) = decode_encrypted_client_frame(t, key, 65535).unwrap();
                println!("{} C {s:04x} {k:04x} {}", ch.sequence, hex::encode(&p));
                t = r;
            }
        }
    }
}

/// Synthetic clients (`NET_CLIENTS=1,10,50`, default 1,10): each logs in with the login capture's client bytes, then
/// runs 200 rounds of a verb (waiting for its `PROBE ping`) and a movement key, all through the protocol crate's
/// encoders. Prints the world thread's time (network events and fibers, not the sleep between ticks) for the logins,
/// per tick while the clients play, and the clients' verb round trips. A measurement, not a pass/fail check.
#[test]
#[ignore]
fn synthetic_clients() {
    use rustydream_protocol::codec::WireEncode;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let counts: Vec<usize> = std::env::var("NET_CLIENTS").unwrap_or_else(|_| "1,10".into()).split(',').filter_map(|s| s.trim().parse().ok()).collect();
    let cap = Arc::new(capture("official-516.1687-login.json"));
    let key = session_key(&cap);
    let last = last_client_sequence(&cap);
    for n in counts {
        let mut runner = probe();
        runner.world.clients.key_policy = Some("BigBadE".into());
        let mut phase_two = runner.world.phase_two_fields();
        phase_two.authentication_disabled = true;
        let ping = (0..runner.world.image.procs.len())
            .find(|&i| runner.world.proc_label(rustydream_image::ProcId(i as u32)).ends_with("probe_ping"))
            .unwrap() as u16;
        // The flood guard is off: each client sends about 40 inputs a tick, far above a player (the guard has its own test).
        let rate = rustydream_server::runtime_listener::InputRate { per_second: 0.0, burst: 0.0 };
        let mut net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), input_rate: rate, ..Default::default() }).unwrap();
        net.latency = Some(Vec::new());
        let port = net.port;
        runner.world.net = Some(net);
        let logged = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicUsize::new(0));
        let go = Arc::new(AtomicBool::new(false));
        let rounds = 200;
        let mut threads = Vec::new();
        for _ in 0..n {
            let (cap, logged, done, go) = (cap.clone(), logged.clone(), done.clone(), go.clone());
            threads.push(std::thread::spawn(move || -> Vec<Duration> {
                let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
                let mut sink = Vec::new();
                for chunk in cap.chunks.iter().filter(|ch| ch.direction == Direction::ClientToServer) {
                    s.write_all(&chunk.bytes().unwrap()).unwrap();
                    read_quiet(&mut s, &mut sink);
                }
                logged.fetch_add(1, Ordering::SeqCst);
                while !go.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                s.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
                let verb = rustydream_protocol::input::VerbInvocation::omitted(ping).encode_to_vec().unwrap();
                let step = rustydream_protocol::input::MovementCommand { index: 4 }.encode_to_vec().unwrap();
                let mut seq = last;
                let mut trips = Vec::new();
                let mut buf = [0u8; 65536];
                // Map frames flow between the pings: keep a frame cut by a read for the next one.
                let mut pending = Vec::new();
                for round in 0..rounds {
                    seq = advance_interactive_sequence(seq);
                    let t = Instant::now();
                    s.write_all(&encode_encrypted_client_frame(seq, 0x0002, &verb, key).unwrap()).unwrap();
                    let until = Instant::now() + Duration::from_secs(10);
                    'wait: while Instant::now() < until {
                        if let Ok(k) = s.read(&mut buf) {
                            pending.extend_from_slice(&buf[..k]);
                            if take_frames(&mut pending, key).iter().any(|(k, p)| *k == 0x0027 && p.starts_with(b"PROBE ping")) {
                                break 'wait;
                            }
                        }
                    }
                    trips.push(t.elapsed());
                    seq = advance_interactive_sequence(seq);
                    let dir = if round % 2 == 0 { step.clone() } else { rustydream_protocol::input::MovementCommand { index: 8 }.encode_to_vec().unwrap() };
                    s.write_all(&encode_encrypted_client_frame(seq, 0x0002, &dir, key).unwrap()).unwrap();
                }
                done.fetch_add(1, Ordering::SeqCst);
                trips
            }));
        }
        let t0 = Instant::now();
        let l2 = logged.clone();
        runner.serve(Instant::now() + Duration::from_secs(120), |_| l2.load(Ordering::SeqCst) == n);
        let login_wall = t0.elapsed();
        let login_busy = runner.serve_busy;
        go.store(true, Ordering::SeqCst);
        let d2 = done.clone();
        let t1 = Instant::now();
        let ticks = runner.serve(Instant::now() + Duration::from_secs(120), |_| d2.load(Ordering::SeqCst) == n);
        let play_wall = t1.elapsed();
        let play_busy = runner.serve_busy - login_busy;
        let (coalesced, published): (u64, u64) = runner
            .world
            .clients
            .conns
            .iter()
            .map(|c| (c.outbound.map.coalesced.load(Ordering::Relaxed), c.outbound.map.published.load(Ordering::Relaxed)))
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        if let Some(m) = runner.world.map.as_ref() {
            let st = m.stats;
            eprintln!(
                "clients {n}: map: {} publishes, {} rows built, {} chunks rebuilt, {} frames fed ({published} published, {coalesced} coalesced before the connection took them), world thread {:.3} ms in all, {:.4} ms per tick",
                st.publishes,
                st.rows_built,
                st.chunks_rebuilt,
                st.frames_fed,
                st.busy.as_secs_f64() * 1000.0,
                st.busy.as_secs_f64() * 1000.0 / ticks.max(1) as f64
            );
        }
        let mut trips: Vec<Duration> = threads.into_iter().flat_map(|t| t.join().unwrap()).collect();
        let net = runner.world.net.as_ref().unwrap();
        if let Some((count, p50, p95, max)) = net.input_latency() {
            eprintln!(
                "clients {n}: world side: {count} inputs, inbox-to-DM-done p50 {:.3} ms p95 {:.3} ms max {:.3} ms, {:.1} us world thread per input, {} movement keys coalesced",
                p50.as_secs_f64() * 1000.0,
                p95.as_secs_f64() * 1000.0,
                max.as_secs_f64() * 1000.0,
                net.input_busy.as_secs_f64() * 1e6 / net.inputs.max(1) as f64,
                net.coalesced()
            );
        }
        trips.sort();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        eprintln!(
            "clients {n}: logins: world thread {:.2} ms total ({:.3} ms per client), wall {:.0} ms | play: {ticks} ticks in {:.0} ms, world thread {:.2} ms per tick, {:.4} ms per client per tick, {:.1} us per input | verb round trip p50 {:.1} ms p95 {:.1} ms max {:.1} ms ({} trips) | failures {} | gaps {}",
            ms(login_busy),
            ms(login_busy) / n as f64,
            ms(login_wall),
            ms(play_wall),
            ms(play_busy) / ticks.max(1) as f64,
            ms(play_busy) / ticks.max(1) as f64 / n as f64,
            ms(play_busy) * 1000.0 / (n * rounds * 2) as f64,
            ms(trips[trips.len() / 2]),
            ms(trips[trips.len() * 95 / 100]),
            ms(*trips.last().unwrap()),
            trips.len(),
            runner.failures.len(),
            runner.world.gaps.len(),
        );
    }
}

/// One client floods verbs as fast as its socket takes them while another plays normally: the flood guard (`InputRate`,
/// I/O side) drops the flooder's excess before it reaches the world thread, and the round-robin budget keeps the other
/// client's verbs answered at once. Prints both clients' numbers.
#[test]
fn flooding_client_does_not_delay_another() {
    use rustydream_protocol::codec::WireEncode;
    use std::sync::atomic::{AtomicBool, Ordering};
    let cap = Arc::new(capture("official-516.1687-login.json"));
    let key = session_key(&cap);
    let last = last_client_sequence(&cap);
    let mut runner = probe();
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let ping = (0..runner.world.image.procs.len())
        .find(|&i| runner.world.proc_label(rustydream_image::ProcId(i as u32)).ends_with("probe_ping"))
        .unwrap() as u16;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let login = move |cap: &Capture| {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let mut sink = Vec::new();
        for chunk in cap.chunks.iter().filter(|ch| ch.direction == Direction::ClientToServer) {
            s.write_all(&chunk.bytes().unwrap()).unwrap();
            read_quiet(&mut s, &mut sink);
        }
        s
    };
    let flood_sent = 5000;
    let done = Arc::new(AtomicBool::new(false));
    let (c1, d1) = (cap.clone(), done.clone());
    let login1 = login;
    let flooder = std::thread::spawn(move || {
        let mut s = login1(&c1);
        s.set_read_timeout(Some(Duration::from_millis(1))).unwrap();
        let verb = rustydream_protocol::input::VerbInvocation::omitted(ping).encode_to_vec().unwrap();
        let mut seq = last;
        let mut buf = [0u8; 65536];
        for _ in 0..flood_sent {
            seq = advance_interactive_sequence(seq);
            s.write_all(&encode_encrypted_client_frame(seq, 0x0002, &verb, key).unwrap()).unwrap();
            let _ = s.read(&mut buf);
        }
        while !d1.load(Ordering::SeqCst) {
            let _ = s.read(&mut buf);
        }
    });
    let (c2, d2) = (cap.clone(), done.clone());
    let player = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        let mut s = login(&c2);
        s.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        let verb = rustydream_protocol::input::VerbInvocation::omitted(ping).encode_to_vec().unwrap();
        let mut seq = last;
        let mut buf = [0u8; 65536];
        let mut trips = Vec::new();
        for _ in 0..50 {
            seq = advance_interactive_sequence(seq);
            let t = Instant::now();
            s.write_all(&encode_encrypted_client_frame(seq, 0x0002, &verb, key).unwrap()).unwrap();
            let mut got = Vec::new();
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if let Ok(k) = s.read(&mut buf) {
                    got.extend_from_slice(&buf[..k]);
                    if server_frames(&got, key).iter().any(|(k, p)| *k == 0x0027 && p.starts_with(b"PROBE ping")) {
                        break;
                    }
                }
            }
            trips.push(t.elapsed());
        }
        d2.store(true, Ordering::SeqCst);
        trips
    });
    let d3 = done.clone();
    runner.serve(Instant::now() + Duration::from_secs(60), |_| d3.load(Ordering::SeqCst));
    let mut trips = player.join().unwrap();
    flooder.join().unwrap();
    trips.sort();
    let answered = runner.world.net.as_ref().unwrap().inputs as usize;
    eprintln!(
        "flood: flooder sent {flood_sent} verbs, the world answered {answered} inputs in all; the other client's 50 verb round trips p50 {:.2} ms p95 {:.2} ms max {:.2} ms",
        trips[25].as_secs_f64() * 1000.0,
        trips[47].as_secs_f64() * 1000.0,
        trips[49].as_secs_f64() * 1000.0
    );
    assert!(answered < flood_sent, "the flood guard dropped nothing");
    assert!(trips[47] < Duration::from_millis(100), "the other client waited behind the flood");
}

/// One map packet as a comparable line: tables' slots and generations as sent, appearance ids renamed `A<n>` in order of
/// first use (DreamDaemon numbers appearances it never sends; the order of first use is what must agree).
fn map_line(kind: u16, payload: &[u8], names: &mut BTreeMap<u32, usize>) -> Option<String> {
    use rustydream_protocol::world::*;
    let mut name = |id: u32| {
        let n = names.len();
        format!("A{}", *names.entry(id).or_insert(n))
    };
    let ctx = MapInternalValueCodecContext { reference_width: LifecycleReferenceWidth::ExtendedU32, maximum_depth: 32, maximum_list_count: 65535 };
    let r = |p: u32, c: Option<u16>| format!("{p}/{}", c.unwrap_or(0));
    match kind {
        // Screen records: control word, obj table slot, generation, appearance (removal: slot and trailer).
        0x0076 => {
            let mut l = String::from("0076");
            for u in decode_screen_updates(payload).ok()? {
                match u.operation {
                    2 if u.data.len() == 12 => {
                        let slot = u32::from_le_bytes(u.data[2..6].try_into().unwrap());
                        let generation = u16::from_le_bytes([u.data[6], u.data[7]]);
                        let app = u32::from_le_bytes(u.data[8..12].try_into().unwrap());
                        l += &format!(" add ctl={:02x}{:02x} {slot}/{generation} app {}", u.data[0], u.data[1], name(app));
                    }
                    1 if u.data.len() == 7 => l += &format!(" rm {} trailer {:02x?}", u32::from_le_bytes(u.data[..4].try_into().unwrap()), &u.data[4..]),
                    op => l += &format!(" op{op} {:02x?}", u.data),
                }
            }
            Some(l)
        }
        0x0008 => {
            let p = decode_lifecycle_mixed_packet(payload, LifecycleMixedCodecContext::PINNED_516_1687).ok()?;
            let mut l = format!("0008 flags={:#04x} w2={:?} w4={:?}", p.header.raw_flags, p.header.optional_word_02, p.header.optional_word_04);
            for x in &p.section_1 { l += &format!(" del {}", r(x.primary, x.context)); }
            for x in &p.section_2 { l += &format!(" pos {} {:?}", r(x.primary, x.context), x.value); }
            for x in &p.section_4 { l += &format!(" dir {} {}", r(x.primary, x.context), x.value); }
            for x in &p.section_5 { l += &format!(" look {} {}", r(x.primary, x.context), name(x.value.secondary)); }
            l += &format!(" rect {} link {}", p.section_6.len(), p.section_3.len());
            Some(l)
        }
        0x0007 => {
            let u = decode_map_world_update_516_1687(payload, ctx).ok()?;
            let pre = &u.prefix;
            let mut l = format!("0007 flags={:#04x}", pre.flags.raw());
            if let Some(c) = &pre.common { l += &format!(" eye=({},{}) state={:#x} word={:#x}", c.position[0], c.position[1], c.state_byte, c.words[0]); }
            if let Some(a) = pre.skipped_a { l += &format!(" A={}", u16::from_le_bytes(a)); }
            if let Some(b) = pre.skipped_b { l += &format!(" B={}", u16::from_le_bytes(b)); }
            let s = &u.sections;
            for x in &s.section_1 { l += &format!(" del {}", r(x.primary, x.context)); }
            for x in &s.section_2 { l += &format!(" pos {} {:?}", r(x.primary, x.context), x.value); }
            for x in &s.section_4 { l += &format!(" dir {} {}", r(x.primary, x.context), x.value); }
            for x in &s.section_5 { l += &format!(" look {} {}", r(x.primary, x.context), name(x.value.secondary)); }
            l += &format!(" rect {} link {}", s.section_6.len(), s.section_3.len());
            Some(l)
        }
        0x00f1 => {
            let n = u16::from_le_bytes(payload.get(..2)?.try_into().ok()?) as usize;
            let mut l = "00f1".to_string();
            for i in 0..n {
                let at = 2 + i * 12;
                let cell = u32::from_le_bytes(payload.get(at..at + 4)?.try_into().ok()?);
                let a = u32::from_le_bytes(payload.get(at + 4..at + 8)?.try_into().ok()?);
                l += &format!(" cell {cell} {}", name(a));
            }
            Some(l)
        }
        0x006a if payload.first() == Some(&0x09) => Some(format!("006a initial cell {}", u32::from_le_bytes(payload[14..18].try_into().ok()?))),
        // The initial form with the stat panel (selector 0x0b: three more bytes before the index; scene 2's mob has Stat()).
        0x006a if payload.first() == Some(&0x0b) => Some(format!("006a initial cell {}", u32::from_le_bytes(payload[17..21].try_into().ok()?))),
        0x006a if payload.first() == Some(&0x08) => Some(format!("006a cell {}", u32::from_le_bytes(payload[3..7].try_into().ok()?))),
        _ => None,
    }
}

/// `net_scene_probe.dm` (a mob walks, an obj is made, moved, turned, renamed and deleted, an npc walks in and out of view,
/// the mob turns and walks north) under bworld, its map stream next to DreamDaemon's for the same scene
/// (`captures/headless-net-scene-516.1687/scene1.headless.txt`). Every `0x0008`, `0x0007` and `0x00f1` must agree (appearance
/// ids by order of first use); the `0x006a` cell updates are listed, not compared: DreamDaemon sends them with its stat
/// refresh (3 of the 7 moves in the capture), ours on every change of the mob's cell.
#[test]
fn scene_map_matches_dreamdaemon() {
    let (differ, extra_eye, _) = scene_compare("net_scene_probe.dmb", "scene1.headless.txt");
    assert_eq!(differ, 0, "the map stream differs from DreamDaemon's");
    assert!(extra_eye <= 2, "more eye-move 0008 than the one DreamDaemon left out");
}

/// `net_scene2_probe.dm` (objs made and deleted with slot reuse, an obj in the mob's contents, a turf renamed and one
/// replaced, an overlay, a screen object, an image, a sound) against `scene2.headless.txt`: the same comparison, up to the
/// overlay. Not built yet, listed by the run: overlays (appearances carry none), screen objects (DreamDaemon puts them in
/// the obj table at position 0xffff), and the scene stops at `client.screen += S` under bworld.
#[test]
fn scene2_map_matches_dreamdaemon() {
    let (_, _, equal_prefix) = scene_compare("net_scene2_probe.dmb", "scene2.headless.txt");
    // Login (3), A, B, A deleted (slot reused by C), C, the two turf changes: 9 packets.
    assert!(equal_prefix >= 9, "the map stream differs from DreamDaemon's before the overlay step ({equal_prefix} equal)");
    // Past the overlay step (not built) the screen step has DreamDaemon's shape; `scene_compare` checks the screen
    // appearance byte for byte.
}

/// Run scene probe `dmb` under bworld with a replayed login and compare its map stream with DreamDaemon's `capture`
/// (see [`scene_map_matches_dreamdaemon`]). Returns (packets that differ, eye-move `0x0008` of ours only, packets equal
/// before the first difference).
fn scene_compare(dmb: &str, capture_name: &str) -> (usize, usize, usize) {
    let theirs_text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/headless-net-scene-516.1687").join(capture_name)).unwrap();
    let mut names = BTreeMap::new();
    let theirs: Vec<String> = theirs_text
        .lines()
        .filter(|l| l.starts_with("type="))
        .filter_map(|l| {
            let kind = u16::from_str_radix(&l[7..11], 16).ok()?;
            let p = hex::decode(l.split("hex=").nth(1).unwrap_or("").trim()).ok()?;
            map_line(kind, &p, &mut names)
        })
        .collect();
    let (our_frames, runner) = probe_frames(dmb, 3);
    let mut names = BTreeMap::new();
    let ours: Vec<String> = our_frames.iter().filter_map(|(k, p)| map_line(*k, p, &mut names)).collect();
    // A screen object's appearance (`screen_loc` at core offset 33, flag 0x200): equal to DreamDaemon's past the id.
    for l in theirs_text.lines().filter(|l| l.starts_with("type=0x0026")) {
        let p = hex::decode(l.split("hex=").nth(1).unwrap_or("").trim()).unwrap();
        if p[4..].starts_with(b"screen thing\0") {
            let mine = our_frames.iter().find(|(k, q)| *k == 0x0026 && q[4..].starts_with(b"screen thing\0"));
            assert_eq!(mine.map(|(_, q)| hex::encode(&q[4..])), Some(hex::encode(&p[4..])), "screen appearance");
            println!("  screen appearance equal");
        }
    }
    let strict = |v: &[String]| v.iter().filter(|l| !l.starts_with("006a") || l.starts_with("006a initial")).cloned().collect::<Vec<_>>();
    let (t, o) = (strict(&theirs), strict(&ours));
    // Walk both in step. Allowed: an eye-move `0x0008` with no records that DreamDaemon did not send (it sent five of the six
    // in the capture, the counter word skipping none; the receiver ignores the word, `mapfeed.rs`); and, where the capture
    // ends (DreamDaemon's world deleted itself), packets of ours past its end.
    let eye_only = |l: &str| l.starts_with("0008 flags=0x03") || l.starts_with("0008 flags=0x05");
    let eye_only = |l: &str| eye_only(l) && l.ends_with("rect 0 link 0") && !l.contains(" pos ") && !l.contains(" del ");
    let (mut i, mut j, mut differ, mut extra_eye, mut equal_prefix) = (0, 0, 0, 0, 0);
    while i < t.len() || j < o.len() {
        match (t.get(i), o.get(j)) {
            (Some(a), Some(b)) if a == b => {
                println!("  = {a}");
                if differ == 0 {
                    equal_prefix += 1;
                }
                i += 1;
                j += 1;
            }
            (_, Some(b)) if eye_only(b) => {
                println!("  ours only (eye-move 0008 DreamDaemon did not send): {b}");
                extra_eye += 1;
                j += 1;
            }
            (None, Some(b)) => {
                println!("  past the capture's end: {b}");
                j += 1;
            }
            (a, b) => {
                differ += 1;
                println!("  theirs {}\n  ours   {}", a.map_or("-", String::as_str), b.map_or("-", String::as_str));
                i += 1;
                j += 1;
            }
        }
    }
    println!(
        "scene: {} map packets theirs, {} ours, {differ} differ, {extra_eye} eye-move 0008 of ours only; 006a cell updates theirs {} ours {}",
        t.len(),
        o.len(),
        theirs.len() - t.len(),
        ours.len() - o.len()
    );
    for f in runner.failures.iter().take(5) {
        println!("  runtime: {f:?}");
    }
    (differ, extra_eye, equal_prefix)
}

/// Run probe `dmb` (it opens its own port in world/New) under bworld, log in with the replayed login capture and wait
/// `waits` times 5 s for what the world sends on its own: the server frames after the login, and the runner.
fn probe_frames(dmb: &str, waits: usize) -> (Vec<(u16, Vec<u8>)>, Runner) {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    // The probe's world/New opens its port and spawns its cap: with a port open the scheduler follows the wall clock,
    // so boot is cut after world/New returns instead of waiting out the cap.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516").join(dmb);
    let image = Arc::new(from_dmb(&path).unwrap());
    let mut runner = Runner::new(Vm::new(image.clone()), World::from_image(image));
    let out = runner.boot(Some(Duration::from_secs(2)), None, false, |_| {});
    assert!(out.world_new_returned, "{dmb}: world/New did not return");
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    // The probe opened its own port in world/New; the replayed login needs the pinned handshake.
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay_then(port, &cap2, &vec![Vec::new(); waits]));
    runner.serve(Instant::now() + Duration::from_secs(15 + 5 * waits as u64), |_| client.is_finished());
    let (_, received, after) = client.join().unwrap();
    let mut all = received;
    all.extend_from_slice(&after);
    (server_frames(&all, key), runner)
}

/// One region packet (`0x0061`, `0x0014`, `0x0020`, `0x00f1`) as a line, appearance ids by order of first use.
fn region_line(kind: u16, payload: &[u8], names: &mut BTreeMap<u32, usize>) -> Option<String> {
    use rustydream_protocol::world::*;
    let mut name = |id: u32| {
        let n = names.len();
        format!("A{}", *names.entry(id).or_insert(n))
    };
    let runs = |first: Option<u32>, ops: &[TileAppearanceOperation], name: &mut dyn FnMut(u32) -> String| {
        let mut l: Vec<String> = first.map(|f| name(f)).into_iter().collect();
        for op in ops {
            l.push(match op {
                TileAppearanceOperation::Appearance(id) => name(*id),
                TileAppearanceOperation::RepeatPrevious { additional_minus_one } => format!("r{additional_minus_one}"),
            });
        }
        l.join(" ")
    };
    match kind {
        0x0061 | 0x0014 => {
            let d = decode_tile_appearance_operations(payload).ok()?;
            Some(format!("{kind:04x} origin={:?} {}", d.origin, runs(Some(d.first_appearance), &d.operations, &mut name)))
        }
        0x0020 => {
            let a = decode_area_composition_structural(payload).ok()?;
            let maps: Vec<String> = a.mappings.iter().map(|m| format!("{}->{}", m.instance_id, name(m.appearance_id))).collect();
            let ops: Vec<String> = a
                .instance_operations
                .iter()
                .map(|op| match op {
                    TileAppearanceOperation::Appearance(id) => format!("i{id}"),
                    TileAppearanceOperation::RepeatPrevious { additional_minus_one } => format!("r{additional_minus_one}"),
                })
                .collect();
            Some(format!("0020 {} map [{}]", ops.join(" "), maps.join(" ")))
        }
        0x00f1 => {
            let count = u16::from_le_bytes([payload[0], payload[1]]) as usize;
            let cells: Vec<String> = (0..count)
                .map(|i| {
                    let at = 2 + i * 12;
                    let cell = u32::from_le_bytes(payload[at..at + 4].try_into().unwrap());
                    format!("{cell}={}", name(u32::from_le_bytes(payload[at + 4..at + 8].try_into().unwrap())))
                })
                .collect();
            Some(format!("00f1 {}", cells.join(" ")))
        }
        _ => None,
    }
}

/// `net_bigmap_probe.dm` (a 100x100x2 map, view 7: the mob logs in to nullspace, lands at (51,51,1), walks 30 steps each
/// way, jumps to (3,97,2), sees one turf change in view and one out of it) under bworld against DreamDaemon's region
/// packets for the same run (`captures/headless-net-bigmap-516.1687/bigmap.headless.txt`): no turfs while in nullspace,
/// a 27x27 `0x0061` region around the eye, `0x0014` scrolls with the new cells when the padded view leaves it, a new
/// region for another level, `0x00f1` only inside the region. A client given the whole map at login (178 KB for the game)
/// stalled after its first wingets (docs/net-threads.md "Big maps").
#[test]
fn big_map_regions_match_dreamdaemon() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/headless-net-bigmap-516.1687/bigmap.headless.txt"),
    )
    .unwrap();
    let mut names = BTreeMap::new();
    let theirs: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with("type="))
        .filter_map(|l| {
            let kind = u16::from_str_radix(&l[7..11], 16).ok()?;
            let p = hex::decode(l.split("hex=").nth(1).unwrap_or("").trim()).ok()?;
            region_line(kind, &p, &mut names)
        })
        .collect();
    let (frames, runner) = probe_frames("net_bigmap_probe.dmb", 8);
    let mut names = BTreeMap::new();
    let ours: Vec<String> = frames.iter().filter_map(|(k, p)| region_line(*k, p, &mut names)).collect();
    for f in runner.failures.iter().take(5) {
        println!("  runtime: {f:?}");
    }
    for i in 0..theirs.len().max(ours.len()) {
        let (a, b) = (theirs.get(i).map_or("-", String::as_str), ours.get(i).map_or("-", String::as_str));
        println!("{} theirs {}\n  ours   {}", if a == b { "=" } else { "!" }, &a[..a.len().min(160)], &b[..b.len().min(160)]);
    }
    assert_eq!(ours, theirs, "the region packets differ from DreamDaemon's");
}

/// A `0x0002` mouse payload: operation, the stock `0xffff` command reference, the header reference (kind, payload), values.
fn mouse_payload(op: u16, kind: u8, payload: u32, values: &[Vec<u8>]) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&op.to_le_bytes());
    p.extend_from_slice(&0xffffu16.to_le_bytes());
    p.push(kind);
    p.extend_from_slice(&payload.to_le_bytes());
    p.push(values.len() as u8);
    for v in values {
        p.extend_from_slice(v);
    }
    p
}

fn mouse_text(s: &str) -> Vec<u8> {
    let mut v = vec![2];
    v.extend_from_slice(s.as_bytes());
    v.push(0);
    v
}

fn mouse_ref(kind: u8, payload: u32) -> Vec<u8> {
    let mut v = vec![0, kind];
    v.extend_from_slice(&payload.to_le_bytes());
    v
}

/// Mouse commands after login reach the game's procs (`mouse_route_probe.dm`): the header reference names the clicked
/// atom by the forms DreamDaemon resolves (`fixtures/byond-516/mouse_target_probe.dm`: kind 2 a mob by its `0x0007`
/// slot, kind 1 an obj by its `0x0008` slot, kind 3 a turf by `x | y << 16`, kind 4 an area), a tag-0 value is a
/// reference too, `/client/Click`'s `..()` runs the atom's `Click()` as the client's mob, and the operation words pick
/// the procs (3 Click, 4 DblClick, 5 MouseUp, 6 MouseDown).
#[test]
fn mouse_commands_reach_the_game() {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = boot_fixture("mouse_route_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    runner.world.log_capture = Some(Vec::new());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let commands = [
        // The client's own mob: generation 1, mob slot 0.
        mouse_payload(3, 2, 0, &[mouse_ref(3, 2 | (2 << 16)), mouse_text("mapwindow.map"), mouse_text("icon-x=1")]),
        // The turf at (2,3,1) (0-based 1,2).
        mouse_payload(3, 3, 1 | (2 << 16), &[mouse_text("l"), mouse_text("c"), mouse_text("p")]),
        // The area.
        mouse_payload(4, 4, 0, &[]),
        // The objs: slots 0 and 1 in the order the client was sent them.
        mouse_payload(6, 1, 0, &[]),
        mouse_payload(5, 1, 1, &[]),
        // The pointer over obj A, over it again, over obj B, over nothing (operation 8; DreamDaemon's hover order).
        mouse_payload(8, 1, 0, &[mouse_text("e1"), mouse_text("c"), mouse_text("p")]),
        mouse_payload(8, 1, 0, &[mouse_text("m1"), mouse_text("c"), mouse_text("p")]),
        mouse_payload(8, 1, 1, &[mouse_text("e2"), mouse_text("c"), mouse_text("p")]),
        mouse_payload(8, 0, 0, &[mouse_text("n"), mouse_text("c"), mouse_text("p")]),
        // Nothing (kind 0) and a slot the client was never sent: no proc runs.
        mouse_payload(3, 0, 0, &[]),
        mouse_payload(3, 1, 40, &[]),
    ];
    let mut seq = last_client_sequence(&cap);
    let mut frames: Vec<Vec<u8>> = commands
        .iter()
        .map(|p| {
            seq = advance_interactive_sequence(seq);
            encode_encrypted_client_frame(seq, 0x0002, p, key).unwrap()
        })
        .collect();
    // A link (`0x0081`) to obj A by its `ref()` text: BYOND's default `/client/Topic` calls `hsrc.Topic(href, href_list)`.
    let obj_a = {
        use rustydream_bvm::Host;
        let t = runner.world.turf_at(2, 3, 1).unwrap();
        match runner.world.contents(&rustydream_bvm::Value::Obj(t)).unwrap().first() {
            Some(rustydream_bvm::Value::Obj(o)) => o.0,
            other => panic!("obj A not at (2,3,1): {other:?}"),
        }
    };
    let link = format!("?src=[0x{:x}];x=1\0", 0x200_0000 | obj_a);
    seq = advance_interactive_sequence(seq);
    frames.push(encode_encrypted_client_frame(seq, 0x0081, link.as_bytes(), key).unwrap());
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay_then(port, &cap2, &frames));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    client.join().unwrap();
    let log: Vec<String> = runner.world.log_capture.take().unwrap().into_iter().filter(|l| l.contains('|')).collect();
    for l in &log {
        eprintln!("{l}");
    }
    let want = [
        "CLIENT_CLICK|1=BigBadE;2=turf 3,3;3=text:mapwindow.map;4=text:icon-x=1;",
        "CLICK|src=BigBadE|usr=BigBadE|1=turf 3,3;2=text:mapwindow.map;3=text:icon-x=1;",
        "CLIENT_CLICK|1=turf 2,3;2=text:l;3=text:c;4=text:p;",
        "CLICK|src=turf 2,3|usr=BigBadE|1=text:l;2=text:c;3=text:p;",
        "DBLCLICK|src=probe area|1=null;2=null;3=null;",
        "TOPIC|src=obj A|usr=BigBadE|x=1",
    ];
    for w in want {
        assert!(log.iter().any(|l| l == w), "missing log line {w:?}");
    }
    let downs: Vec<&String> = log.iter().filter(|l| l.starts_with("MOUSEDOWN|") || l.starts_with("MOUSEUP|")).collect();
    assert_eq!(downs.len(), 2, "MouseDown on obj slot 0 and MouseUp on obj slot 1: {downs:?}");
    assert!(downs.iter().any(|l| l.contains("src=obj A")) && downs.iter().any(|l| l.contains("src=obj B")), "{downs:?}");
    assert_eq!(log.iter().filter(|l| l.starts_with("CLIENT_CLICK|")).count(), 2, "kind 0 and an unknown slot run no proc");
    let hover: Vec<&str> = log.iter().filter(|l| l.starts_with("ENTERED|") || l.starts_with("EXITED|") || l.starts_with("MOVE|")).map(String::as_str).collect();
    assert_eq!(
        hover,
        [
            "ENTERED|src=obj A|1=text:e1;2=text:c;3=text:p;",
            "MOVE|src=obj A|1=text:m1;2=text:c;3=text:p;",
            "EXITED|src=obj A|1=text:e1;2=text:c;3=text:p;",
            "ENTERED|src=obj B|1=text:e2;2=text:c;3=text:p;",
            "EXITED|src=obj B|1=text:e2;2=text:c;3=text:p;",
        ]
    );
}

/// `alert()` and `input()` to a client park the asking proc until the reply (`docs/net-threads.md` "Prompts"): the client
/// answers each prompt by the id the server gave it and the world logs the answers in order.
#[test]
fn prompts_park_until_the_reply() {
    use rustydream_protocol::packet::ServerPacket;
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = boot_fixture("prompt_route_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    runner.world.log_capture = Some(Vec::new());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let mut received = Vec::new();
        for chunk in cap2.chunks.iter().filter(|ch| ch.direction == Direction::ClientToServer) {
            s.write_all(&chunk.bytes().unwrap()).unwrap();
            read_quiet(&mut s, &mut received);
        }
        let n = u16::from_be_bytes([received[2], received[3]]) as usize;
        let mut pending = received[4 + n..].to_vec();
        let mut seq = last_client_sequence(&cap2);
        let mut asked = Vec::new();
        let until = Instant::now() + Duration::from_secs(30);
        let mut buf = [0u8; 65536];
        while asked.len() < 4 && Instant::now() < until {
            for (kind, payload) in take_frames(&mut pending, key) {
                let reply = match ServerPacket::decode(kind, &payload) {
                    Ok(ServerPacket::Alert(a)) => {
                        asked.push(format!("alert {:?}", a.buttons.iter().map(|b| String::from_utf8_lossy(b).into_owned()).collect::<Vec<_>>()));
                        let mut body = a.prompt_id.to_le_bytes().to_vec();
                        body.extend_from_slice(b"No\0");
                        Some((0x0092, body))
                    }
                    Ok(ServerPacket::Prompt(p)) => {
                        asked.push(format!("prompt {} {:#x}", String::from_utf8_lossy(p.title), p.input_flags));
                        let mut body = match asked.len() {
                            2 => b"\x02Ada\0".to_vec(),
                            3 => b"\x01\x00\x00\x20\x41".to_vec(),
                            _ => vec![0, 0, 0, 0, 0, 0],
                        };
                        body.extend_from_slice(&p.prompt_id.to_le_bytes());
                        Some((0x0062, body))
                    }
                    _ => None,
                };
                if let Some((t, body)) = reply {
                    seq = advance_interactive_sequence(seq);
                    s.write_all(&encode_encrypted_client_frame(seq, t, &body, key).unwrap()).unwrap();
                }
            }
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => pending.extend_from_slice(&buf[..n]),
                Err(_) => {}
            }
        }
        read_quiet(&mut s, &mut pending);
        asked
    });
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let asked = client.join().unwrap();
    let log: Vec<String> = runner.world.log_capture.take().unwrap().into_iter().filter(|l| l.contains('|')).collect();
    eprintln!("asked {asked:?}\nlog {log:?}");
    assert_eq!(asked, ["alert [\"Yes\", \"No\"]", "prompt Text title 0x4", "prompt Number title 0x8", "prompt Null title 0x84"]);
    // `input() in list` is not sent (the choice-list source is not mapped): null at once.
    assert_eq!(log, ["ALERT|No", "TEXT|Ada", "NUM|11", "NULL|1", "CHOICE|"]);
}

/// `winget()` and `winexists()` park the asking proc until the client answers (`docs/net-threads.md` "winget"). The queries
/// are DreamDaemon's bytes for the same probe and the answers a real Dream Seeker's (`fixtures/byond-516/winget_capture.sh`):
/// `0x00a9` with the text, NUL and a zero u32, in the order asked.
#[test]
fn winget_parks_until_the_answer() {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = boot_fixture("winget_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    runner.world.log_capture = Some(Vec::new());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let mut received = Vec::new();
        for chunk in cap2.chunks.iter().filter(|ch| ch.direction == Direction::ClientToServer) {
            s.write_all(&chunk.bytes().unwrap()).unwrap();
            read_quiet(&mut s, &mut received);
        }
        let n = u16::from_be_bytes([received[2], received[3]]) as usize;
        let mut pending = received[4 + n..].to_vec();
        let mut seq = last_client_sequence(&cap2);
        // Dream Seeker's answers to the probe's five queries.
        let answers: [&[u8]; 5] = [b"640x440", b"pos=960%2c500;is-visible=true", b"", b"true", b"MAIN"];
        let mut asked: Vec<String> = Vec::new();
        let until = Instant::now() + Duration::from_secs(30);
        let mut buf = [0u8; 65536];
        while asked.len() < answers.len() && Instant::now() < until {
            for (kind, payload) in take_frames(&mut pending, key) {
                if kind != 0x00a9 {
                    continue;
                }
                let mut body = answers[asked.len()].to_vec();
                body.extend_from_slice(&[0, 0, 0, 0, 0]);
                asked.push(payload.iter().map(|b| format!("{b:02x}")).collect());
                seq = advance_interactive_sequence(seq);
                s.write_all(&encode_encrypted_client_frame(seq, 0x00a9, &body, key).unwrap()).unwrap();
            }
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => pending.extend_from_slice(&buf[..n]),
                Err(_) => {}
            }
        }
        read_quiet(&mut s, &mut pending);
        asked
    });
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let asked = client.join().unwrap();
    let log: Vec<String> = runner.world.log_capture.take().unwrap().into_iter().filter(|l| l.contains('|')).collect();
    eprintln!("asked {asked:?}\nlog {log:?}");
    // DreamDaemon's queries for the same calls (capture of `winget_capture.sh`).
    assert_eq!(
        asked,
        [
            "6d61696e77696e646f770073697a650000000000",
            "6d61696e77696e646f7700706f733b69732d76697369626c650000000000",
            "6e6f73756368636f6e74726f6c0073697a650000000000",
            "0068776d6f64650000000000",
            "6d61696e77696e646f7700000000000001",
        ]
    );
    // What DreamDaemon logged with the real Dream Seeker.
    assert_eq!(log, ["WINGET1|640x440", "WINGET2|pos=960%2c500;is-visible=true", "WINGET3|", "WINGET4|true", "WINEXISTS|MAIN"]);
}

/// `client << sound(...)` reaches the client as sound commands (`0x006d`, `docs/net-threads.md` "Sounds"): the one-sample WAV
/// on channel 7 repeating at volume 42 has DreamDaemon's bytes after the resource index (`01 00 00 00 07 6b 00` with flags
/// 0x00010000), the stop is DreamDaemon's exact `ff ff 00 00 00 00 07 ff 00`, a pan of -50 is the 19-byte form with pan byte
/// 0x41, and a position the 26-byte form with the floats 1, -2, 3 and falloff 1.
#[test]
fn sounds_reach_the_client() {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516");
    let mut runner = boot_fixture("sound_route_probe.dmb");
    runner.world.log_capture = Some(Vec::new());
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let rsc = fixtures.join("sound_route_probe.rsc");
    let net = Net::open_with(0, Some(&rsc), RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay_then(port, &cap2, &[Vec::new()]));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (_, login, after) = client.join().unwrap();
    let mut all = login;
    all.extend_from_slice(&after);
    let sounds: Vec<Vec<u8>> = take_frames(&mut all, key).into_iter().filter(|(k, _)| *k == 0x006d).map(|(_, p)| p).collect();
    for s in &sounds {
        eprintln!("sound {}", s.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    assert_eq!(sounds.len(), 6, "six sound commands");
    // `world << 'sound_probe.wav'` reaches the client the same way (and DreamDaemon writes nothing to the log for it).
    assert_eq!(&sounds[5][2..], &sounds[4][2..]);
    let log = runner.world.log_capture.take().unwrap();
    assert!(log.iter().any(|l| l.contains("SOUND|sent")) && !log.iter().any(|l| l.contains("sound_probe")), "{log:?}");
    // `<< 'sound_probe.wav'`: DreamDaemon's bytes after the resource index (`fixtures/byond-516/sound_file_dd.sh`).
    assert_eq!(&sounds[4][2..], &[0, 0, 0, 0, 0, 0xff, 0, 1, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0xff]);
    assert_ne!(&sounds[0][..2], &[0xff, 0xff], "a play names a resource");
    assert_eq!(&sounds[0][2..], &[0x00, 0x00, 0x01, 0x00, 0x07, 0x6b, 0x00]);
    assert_eq!(sounds[1], [0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0x07, 0xff, 0x00]);
    assert_eq!(sounds[2].len(), 19);
    assert_eq!(&sounds[2][6..12], &[0x03, 0xff, 0x00, 0x01, 0x41, 0x00]);
    assert_eq!(sounds[2][18], 0xff, "environment default");
    assert_eq!(sounds[3].len(), 26);
    assert_eq!(sounds[3][9], 2);
    let f = |i: usize| f32::from_le_bytes(sounds[3][i..i + 4].try_into().unwrap());
    assert_eq!((f(10), f(14), f(18), f(22)), (1.0, -2.0, 3.0, 1.0));
}

/// `client.screen` reaches the client (`docs/net-threads.md` "Screen objects"): two objects are described with their
/// `screen_loc`, added in one `0x0076` before the `0x0008` that creates them at 0xffff, and the one taken off the screen is
/// removed in `0x0076` (slot and DreamDaemon's trailer `00 01 00`) and in `0x0008`.
#[test]
fn screen_objects_reach_the_client() {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let mut runner = boot_fixture("screen_route_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay_then(port, &cap2, &[Vec::new()]));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (_, login, after) = client.join().unwrap();
    let mut all = login;
    all.extend_from_slice(&after);
    let frames = server_frames(&all, key);
    let mut names = BTreeMap::new();
    let lines: Vec<String> = frames.iter().filter_map(|(k, p)| map_line(*k, p, &mut names)).filter(|l| l.contains("65535") || l.starts_with("0076") || l.contains(" del ")).collect();
    for l in &lines {
        eprintln!("{l}");
    }
    let locs: Vec<String> = frames
        .iter()
        .filter(|(k, p)| *k == 0x0026 && p[4..].starts_with(b"hud\0"))
        .map(|(_, p)| {
            let d = rustydream_protocol::world::decode_appearance_description(p).unwrap();
            rustydream_protocol::world::decode_icon_screen_loc(d.core_data).unwrap_or("?").to_string()
        })
        .collect();
    assert_eq!(locs, ["CENTER", "1:5,2:-4"]);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[0].starts_with("0076 add ctl=0002 ") && lines[0].matches(" add ").count() == 2, "{}", lines[0]);
    assert!(lines[1].starts_with("0008") && lines[1].matches("Absolute { x: 65535, y: 65535, scalar: Some(65535) }").count() == 2, "{}", lines[1]);
    assert!(lines[2].starts_with("0076 rm ") && lines[2].ends_with("trailer [00, 01, 00]"), "{}", lines[2]);
    assert!(lines[3].starts_with("0008") && lines[3].contains(" del "), "{}", lines[3]);
}

/// Logout, reconnect and bans (`docs/net-threads.md` "Logout, reconnect, bans"): `world/IsBanned` refuses a key before a
/// client exists; `del(client)` closes the connection and runs the mob's `Logout()`; the key's next login gets the same mob
/// back (BYOND's default `client/New`); the last connection closing logs out too. The order without the IsBanned lines is
/// DreamDaemon's (`fixtures/byond-516/login_route_sequence.sh`).
#[test]
fn kick_logout_and_reconnect() {
    let cap = capture("official-516.1687-login.json");
    let mut runner = boot_fixture("login_route_probe.dmb");
    runner.world.log_capture = Some(Vec::new());
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), ..Default::default() }).unwrap();
    let port = net.port;
    runner.world.net = Some(net);
    for key in ["banned", "BigBadE", "BigBadE"] {
        runner.world.clients.key_policy = Some(key.into());
        let cap2 = cap.clone();
        // Wait 5 s after the login: the kick comes a second in.
        let client = std::thread::spawn(move || replay_then(port, &cap2, &[Vec::new()]));
        runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
        client.join().unwrap();
        runner.serve(Instant::now() + Duration::from_millis(500), |_| false);
    }
    let log: Vec<String> = runner.world.log_capture.take().unwrap().into_iter().filter(|l| l.contains('|')).collect();
    eprintln!("{log:#?}");
    let lines: Vec<String> = log.iter().map(|l| l.split('|').take(2).collect::<Vec<_>>().join("|")).collect();
    assert_eq!(
        lines,
        ["ISBANNED|banned", "ISBANNED|bigbade", "LOGIN|BigBadE", "CLIENT|1", "KICK|BigBadE", "LOGOUT|BigBadE", "ISBANNED|bigbade", "LOGIN|BigBadE", "CLIENT|1", "LOGOUT|BigBadE"]
    );
    // `istype(C)` with `var/client/C` (the type is primitive 59), a client's text (its key), its own var initializers and its
    // `view` from `world.view`, as DreamDaemon logged them.
    assert!(log.iter().filter(|l| l.starts_with("CLIENT|")).all(|l| l == "CLIENT|1|BigBadE|1|2|15x13"), "{log:?}");
    let mob_of = |prefix: &str| log.iter().filter(|l| l.starts_with(prefix)).map(|l| l.rsplit('|').next().unwrap().to_string()).collect::<Vec<_>>();
    let logins = mob_of("LOGIN|");
    assert_eq!(logins.len(), 2);
    assert_eq!(logins[0], logins[1], "the reconnect gets the same mob");
    assert_eq!(runner.world.clients.conns.len(), 0, "every connection is gone");
}

/// The world's own interface reaches the client before its first browse() (`docs/net-threads.md` "Browser windows"): the
/// `.dmf` text from the `.rsc` with `world.hub` in `0x00af`, `client.script` in `0x008d`, the hub in `0x00ef` and `0x0072`.
/// The expected bytes are DreamDaemon's for `interface_probe.dm` (`fixtures/byond-516/interface_capture.sh`; a real Dream
/// Seeker, whose page then called back with a Topic).
#[test]
fn world_interface_reaches_the_client() {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516");
    let mut runner = boot_fixture("interface_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    runner.world.rsc_path = Some(fixtures.join("interface_probe.rsc"));
    let phase_two = runner.world.phase_two_fields();
    let hub = runner.world.listener_hub();
    assert_eq!(hub, "Probe.interfaceprobe");
    let rsc = fixtures.join("interface_probe.rsc");
    let options = RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), world_hub: hub, ..Default::default() };
    let net = Net::open_with(0, Some(&rsc), options).unwrap();
    let port = net.port;
    // As `OpenPort` does: appearances find their icons' registrations in the listener's catalog.
    runner.world.attach_net(net);
    let cap2 = cap.clone();
    let client = std::thread::spawn(move || replay(port, &cap2));
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (_, mut login) = client.join().unwrap();
    let frames = take_frames(&mut login, key);
    let first = |kind: u16| frames.iter().find(|(k, _)| *k == kind).map(|(_, p)| p.clone()).unwrap_or_else(|| panic!("no {kind:#06x}"));
    // DreamDaemon: the skin resource id (`interface_probe.dmf`), the hub, three zeros.
    assert_eq!(first(0x00ef), b"\xbd\x37\x8f\x33Probe.interfaceprobe\0\0\0");
    assert_eq!(first(0x008d), b"<style>body{color:#123456}</style>\0\n\0");
    // The `.rsc` holds the `.dmf` as compiled (LF line ends); a checkout may have turned the file's into CRLF.
    let dmf = String::from_utf8(std::fs::read(fixtures.join("interface_probe.dmf")).unwrap()).unwrap().replace("\r\n", "\n");
    let mut interface = dmf.into_bytes();
    interface.extend_from_slice(b"\0Probe.interfaceprobe\0\0\0");
    assert_eq!(first(0x00af), interface);
    assert!(first(0x0072).windows(21).any(|w| w == b"Probe.interfaceprobe\0"));
    // The order DreamDaemon keeps: the script and the interface before the server information and the first browse().
    let at = |kind: u16| frames.iter().position(|(k, _)| *k == kind).unwrap();
    assert!(at(0x008d) < at(0x00af) && at(0x00af) < at(0x0072) && at(0x0072) < at(0x0084));
    // The mob's icon: its appearance references the PNG's registration, which only the `0x000e` table introduced (no
    // `0x00fe` names it); the game's login died here once names were no longer sent (`docs/net-threads.md` 12).
    let mob = frames
        .iter()
        .filter(|(k, _)| *k == 0x0026)
        .filter_map(|(_, p)| rustydream_protocol::world::decode_appearance_icon_sections(p).ok().and_then(|s| s.icon_resource_index()))
        .next()
        .expect("an appearance with an icon");
    assert!(!frames.iter().any(|(k, p)| *k == 0x00fe && p[..4] == mob.to_le_bytes()), "the icon was named");
    // DreamDaemon's probe capture: the same table (skin, the mob's icon, ...) and the mob's appearance at registration 1.
    assert_eq!(hex::encode(first(0x000e)), "bd378f3300a46574de06dbdab026006a5d83bd069ea3bc0f00");
    assert_eq!(mob, 1);
}

/// A resource the page names (`browse_rsc()`) and the client lacks is selected with `0x003c` and served the way
/// DreamDaemon serves a game's selection (`docs/net-threads.md` "Browser windows"): compressed metadata
/// (`##action=load_rsc`, namespace `resources`), then, on the client's part request (`0x009f`, 13 bytes), the gzipped
/// `.rsc` bundle. One `0x003c` may carry several registrations; the PNG goes in transformed (type `0x86`), the script as
/// it is (type 0) under its project path.
#[test]
fn selected_resources_arrive_as_a_bundle() {
    use flate2::read::GzDecoder;
    use rustydream_protocol::codec::WireEncode;
    use rustydream_protocol::resources::{ResourceExchangePayload, decode_resource_exchange_payload};
    use rustydream_resources::{RscRecord, decode_rsc};
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516");
    let (mut runner, client) = interface_probe_session(|mut probe| {
        let names: BTreeMap<String, u32> = probe
            .login
            .iter()
            .filter(|(k, _)| *k == 0x00fe)
            .map(|(_, p)| (String::from_utf8(p[4..p.len() - 1].to_vec()).unwrap(), u32::from_le_bytes(p[..4].try_into().unwrap())))
            .collect();
        let mut bundles = Vec::new();
        for selection in [vec!["probe.png"], vec!["probe.js", "probe.png"]] {
            let payload: Vec<u8> = selection.iter().flat_map(|n| names[*n].to_le_bytes()).collect();
            let answer = probe.send(0x003c, &payload);
            let metadata = answer.iter().find(|(k, _)| *k == 0x009f).expect("selection metadata").1.clone();
            let ResourceExchangePayload::CompressedMetadata(m) = decode_resource_exchange_payload(&metadata, 1 << 20).unwrap() else {
                panic!("not compressed metadata: {}", hex::encode(&metadata))
            };
            assert_eq!((m.namespace, m.action, m.header.part_count), ("resources", "##action=load_rsc", 2));
            let request = rustydream_protocol::resources::ResourceRequest { resource_id: m.header.transfer_id, sentinel: u32::MAX, reserved_prefix: 0, part_index: 1, reserved_suffix: [0, 0] }
                .encode_to_vec()
                .unwrap();
            assert_eq!(request.len(), 13);
            let content = probe.send(0x009f, &request).into_iter().find(|(k, _)| *k == 0x009f).expect("bundle content").1;
            let ResourceExchangePayload::Content(c) = decode_resource_exchange_payload(&content, 1 << 20).unwrap() else { panic!("not content") };
            assert_eq!((c.resource_id, c.part_index), (m.header.transfer_id, 1));
            let mut bundle = Vec::new();
            GzDecoder::new(c.content).read_to_end(&mut bundle).unwrap();
            assert_eq!(bundle.len(), m.uncompressed_len as usize);
            bundles.push(bundle);
        }
        bundles
    });
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let bundles = client.join().unwrap();
    let entries = |b: &Vec<u8>| -> Vec<(u8, String, Vec<u8>)> {
        decode_rsc(b)
            .unwrap()
            .into_iter()
            .filter_map(|r| match r {
                RscRecord::Resource(r) => Some((r.resource_type, r.name.to_string(), r.data.to_vec())),
                RscRecord::Invalid(_) => None,
            })
            .collect()
    };
    let single = entries(&bundles[0]);
    assert_eq!(single.len(), 1);
    assert_eq!((single[0].0, single[0].1.as_str()), (0x86, "interface_probe.png"));
    assert_ne!(single[0].2, std::fs::read(fixtures.join("interface_probe.png")).unwrap(), "a PNG goes in transformed");
    let both = entries(&bundles[1]);
    let js = std::fs::read(fixtures.join("interface_probe.js")).unwrap();
    assert_eq!(both.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), vec![(0, "interface_probe.js"), (0x86, "interface_probe.png")]);
    assert_eq!(both[0].2, js, "a script goes in as it is");
}

/// A client logged in to `interface_probe.dmb` (its skin, hub and `.rsc`) with the login capture's bytes: the frames of
/// the login's answer, and `send` for one more client frame (it returns what the world answers).
struct ProbeClient {
    stream: TcpStream,
    key: u32,
    sequence: u16,
    login: Vec<(u16, Vec<u8>)>,
}

impl ProbeClient {
    fn send(&mut self, kind: u16, payload: &[u8]) -> Vec<(u16, Vec<u8>)> {
        self.sequence = advance_interactive_sequence(self.sequence);
        self.stream.write_all(&encode_encrypted_client_frame(self.sequence, kind, payload, self.key).unwrap()).unwrap();
        let mut got = Vec::new();
        read_quiet(&mut self.stream, &mut got);
        take_frames(&mut got, self.key)
    }
}

/// Boot `interface_probe.dmb` with its port open and run `client` against it on a thread (the caller serves the world
/// until the thread is done).
fn interface_probe_session<T: Send + 'static>(
    client: impl FnOnce(ProbeClient) -> T + Send + 'static,
) -> (Runner, std::thread::JoinHandle<T>) {
    let cap = capture("official-516.1687-login.json");
    let key = session_key(&cap);
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516");
    let mut runner = boot_fixture("interface_probe.dmb");
    runner.world.clients.key_policy = Some("BigBadE".into());
    runner.world.rsc_path = Some(fixtures.join("interface_probe.rsc"));
    let mut phase_two = runner.world.phase_two_fields();
    phase_two.authentication_disabled = true;
    let hub = runner.world.listener_hub();
    let rsc = fixtures.join("interface_probe.rsc");
    let options = RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), world_hub: hub, ..Default::default() };
    let net = Net::open_with(0, Some(&rsc), options).unwrap();
    let port = net.port;
    // As `OpenPort` does: appearances find their icons' registrations in the listener's catalog.
    runner.world.attach_net(net);
    let handle = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let mut received = Vec::new();
        for chunk in cap.chunks.iter().filter(|ch| ch.direction == Direction::ClientToServer) {
            stream.write_all(&chunk.bytes().unwrap()).unwrap();
            read_quiet(&mut stream, &mut received);
        }
        let n = u16::from_be_bytes([received[2], received[3]]) as usize;
        let mut login = received[4 + n..].to_vec();
        let login = take_frames(&mut login, key);
        client(ProbeClient { stream, key, sequence: last_client_sequence(&cap), login })
    });
    (runner, handle)
}

/// `output(file, control)` (`interface_probe.dm`: the spy page into the hidden `probe_spy` browser) is sent as the file,
/// as DreamDaemon sends it (`docs/net-threads.md` "Browser windows"): plain `0x009f` metadata with
/// `##action=output_file;window=probe_spy` and no selection before it; the client pulls part 1 by the file's id and gets
/// the page as it is.
#[test]
fn output_file_reaches_the_client() {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516");
    let (mut runner, client) = interface_probe_session(|mut probe| {
        let metadata = probe.login.iter().find(|(k, p)| *k == 0x009f && p.windows(18).any(|w| w == b"action=output_file")).expect("output_file metadata").1.clone();
        let id = u32::from_le_bytes(metadata[..4].try_into().unwrap());
        let request = [id.to_le_bytes().as_slice(), &[0xff; 4], &[0, 1, 0, 0, 0]].concat();
        let content = probe.send(0x009f, &request).into_iter().find(|(k, _)| *k == 0x009f).expect("output_file content").1;
        (metadata, content)
    });
    runner.serve(Instant::now() + Duration::from_secs(60), |_| client.is_finished());
    let (metadata, content) = client.join().unwrap();
    // DreamDaemon's metadata for the same call (the probe capture), after the resource id.
    let mut theirs = hex::decode("ffffffff00000000020000000153000000").unwrap();
    theirs.push(0);
    theirs.extend_from_slice(b"interface_probe_spy.html\0##action=output_file;window=probe_spy\0\0");
    assert_eq!(hex::encode(&metadata[4..]), hex::encode(&theirs));
    let page = std::fs::read(fixtures.join("interface_probe_spy.html")).unwrap();
    assert_eq!(&content[..4], &metadata[..4]);
    assert_eq!(&content[4..20], &[0xff, 0xff, 0xff, 0xff, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(&content[20..], page.as_slice());
}

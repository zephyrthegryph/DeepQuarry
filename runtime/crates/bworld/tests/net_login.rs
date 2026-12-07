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

/// Packets of the map step: listed, not compared.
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
        let at = match kind {
            0x0026 | 0x0038 => Some(0),
            0x0009 => Some(4),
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
    let (mut equal, mut allowed, mut differ, mut step4, mut extra, mut known) = (0, 0, Vec::new(), 0, 0, 0);
    let mut o = ours.iter().peekable();
    for (tk, tp) in &theirs {
        if map_step(*tk, tp) {
            // Ours sends the typed initial viewport index where DreamDaemon sends its map viewport.
            if *tk == 0x006a {
                if let Some((0x006a, p)) = o.peek() {
                    lines.push(format!("{tk:04x} map step: theirs {} ours {}", hex::encode(tp), hex::encode(p)));
                    o.next();
                    step4 += 1;
                    continue;
                }
            }
            if o.peek().is_some_and(|(k, p)| *k == *tk && map_step(*k, p)) {
                o.next();
            }
            lines.push(format!("{tk:04x} map step (not produced yet): {}", hex::encode(tp)));
            step4 += 1;
            continue;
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
        } else if *tk == 0x0026 && mob_flag_only(tp, &op) {
            // Known, unexplained: DreamDaemon's login mob has raw appearance flag 0x40 (0x46 = 0x04 | density 0x02 | 0x40),
            // ours 0x06. No turf, area, screen object or view center in the corpus has it; both captured login mobs (key
            // BigBadE) do. Hypothesis, untested: the player's gender, which BYOND gives a mob it makes for a key.
            lines.push(format!("{tk:04x} KNOWN DIFFERENCE: login mob raw flag 0x40\n    theirs {}\n    ours   {}", hex::encode(tp), hex::encode(&op)));
            known += 1;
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
    println!("equal {equal}, equal except allowed fields {allowed}, known differences {known}, map step {step4}, differ {}, extra {extra}", differ.len());
    for (g, n) in runner.world.gaps.iter().filter(|(g, _)| g.contains("client") || g.contains("network") || g.contains("verb") || g.contains("Login") || g.contains("login")) {
        println!("  gap x{n}: {g}");
    }
    assert!(differ.is_empty() && extra == 0, "packets differ from DreamDaemon's: {differ:04x?}");
    assert_eq!((equal, allowed, known, step4), (23, 1, 1, 3), "the comparison's shape changed");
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

/// Two `0x0026` that differ only in bit 0x40 of the raw flags (core byte 12).
fn mob_flag_only(theirs: &[u8], ours: &[u8]) -> bool {
    if theirs.len() != ours.len() {
        return false;
    }
    let skip = |p: &[u8], at: usize| p[at..].iter().position(|b| *b == 0).map(|n| at + n + 1);
    let core = (|| {
        let a = skip(theirs, 4)?;
        let b = skip(theirs, a)?;
        skip(theirs, b + 4)
    })();
    let Some(core) = core else { return false };
    theirs.iter().zip(ours).enumerate().all(|(i, (a, b))| a == b || (i == core + 12 && (a ^ b) == 0x40))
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
        let mut net = Net::open_with(0, None, RuntimeListenerOptions { world_login: true, pinned_handshake: true, world_phase_two: Some(phase_two), input_rate: rate }).unwrap();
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
                for round in 0..rounds {
                    seq = advance_interactive_sequence(seq);
                    let t = Instant::now();
                    s.write_all(&encode_encrypted_client_frame(seq, 0x0002, &verb, key).unwrap()).unwrap();
                    let mut got = Vec::new();
                    let until = Instant::now() + Duration::from_secs(10);
                    'wait: while Instant::now() < until {
                        if let Ok(k) = s.read(&mut buf) {
                            got.extend_from_slice(&buf[..k]);
                            if server_frames(&got, key).iter().any(|(k, p)| *k == 0x0027 && p.starts_with(b"PROBE ping")) {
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

use super::*;
use crate::daemon::protocol;
use std::{sync::mpsc, time::Duration};

fn endpoint() -> Endpoint {
    let mut endpoint = Endpoint::current().unwrap();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    endpoint.name = wide(&format!(
        r"\\.\pipe\dmbd-frame-test-{}-{}-{}",
        endpoint.sid,
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    endpoint
}
fn client(endpoint: &Endpoint) -> Stream {
    (0..200)
        .find_map(|_| {
            let stream = connect(endpoint).ok();
            if stream.is_none() {
                std::thread::sleep(Duration::from_millis(5));
            }
            stream
        })
        .expect("private current-user frame test pipe connects")
}

#[test]
fn large_frames_cross_pipe_quota_in_both_directions_and_preserve_following_frame() {
    let endpoint = endpoint();
    let listener = listener(&endpoint).unwrap();
    // Match the actual 128-row page shape, with enough per-row data to exceed
    // the 64KiB kernel quota. Do not shrink the logical request or reply.
    let value = serde_json::json!({"items": (0..128).map(|ordinal| serde_json::json!({
        "ordinal": ordinal, "provenance": "source\\nested\\current.dm".repeat(80),
    })).collect::<Vec<_>>()});
    assert!(serde_json::to_vec(&value).unwrap().len() > 65536);
    let expected = value.clone();
    let (ack_send, ack_receive) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap();
        set_timeout(&mut stream, Duration::from_secs(5)).unwrap();
        let received: serde_json::Value = protocol::receive(&mut stream).unwrap();
        assert_eq!(received, expected);
        protocol::send(&mut stream, &received).unwrap();
        protocol::send(&mut stream, &serde_json::json!({"following": true})).unwrap();
        ack_receive.recv_timeout(Duration::from_secs(5)).unwrap();
    });
    let mut stream = client(&endpoint);
    set_timeout(&mut stream, Duration::from_secs(5)).unwrap();
    protocol::send(&mut stream, &value).unwrap();
    let received: serde_json::Value = protocol::receive(&mut stream).unwrap();
    assert_eq!(received, value);
    let following: serde_json::Value = protocol::receive(&mut stream).unwrap();
    assert_eq!(following, serde_json::json!({"following": true}));
    ack_send.send(()).unwrap();
    worker.join().unwrap();
}

/// A request's output stops at its reply: the client exits on the reply, and a line written to its closing pipe retried
/// ERROR_NO_DATA until the stream's deadline (the build deadline, 30 min) while the request's slot stayed held, so every request
/// after a whole compile waited behind the patch-base spill's post-reply line.
#[test]
fn a_line_after_the_reply_never_writes_to_the_departed_client() {
    let endpoint = endpoint();
    let listener = listener(&endpoint).unwrap();
    let worker = std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap();
        // Long enough that a write retried against the closed pipe is unmistakable, short enough to fail the test, not hang it.
        set_timeout(&mut stream, Duration::from_secs(20)).unwrap();
        let stream = std::sync::Arc::new(std::sync::Mutex::new(stream));
        let output = crate::daemon::output_binding(std::sync::Arc::clone(&stream), crate::daemon::control::Cancellation::default());
        crate::daemon_eprintln!("during the request");
        crate::daemon::reply_and_detach(&stream, &protocol::Reply::Accepted, output).unwrap();
        // The client has gone; give its close time to reach this end of the pipe.
        std::thread::sleep(Duration::from_millis(200));
        let started = std::time::Instant::now();
        crate::daemon_eprintln!("after the reply");
        started.elapsed()
    });
    let mut stream = client(&endpoint);
    set_timeout(&mut stream, Duration::from_secs(5)).unwrap();
    let mut diagnostics = Vec::new();
    loop {
        match protocol::receive::<protocol::Reply>(&mut stream).unwrap() {
            protocol::Reply::Diagnostic { stdout: false, bytes } => diagnostics.extend(bytes),
            protocol::Reply::Accepted => break,
            _ => panic!("only the request's line and its reply reach the client"),
        }
    }
    assert_eq!(diagnostics, b"during the request\n");
    drop(stream);
    let elapsed = worker.join().expect("a post-reply line must not fail on the departed client's pipe");
    assert!(elapsed < Duration::from_secs(2), "a post-reply line waited {elapsed:?} on the departed client's pipe");
}

/// A client killed mid-build (Ctrl-C, a run cap): the next diagnostic line must fail at once, cancel the request and not panic.
/// The write loop used to retry ERROR_NO_DATA until the 30-min build deadline, then `emit` panicked and the host was reset.
#[test]
fn a_line_to_a_killed_client_cancels_the_request_at_once() {
    let endpoint = endpoint();
    let listener = listener(&endpoint).unwrap();
    let (closed_send, closed_receive) = mpsc::channel::<()>();
    let (accepted_send, accepted_receive) = mpsc::channel::<()>();
    let worker = std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap();
        accepted_send.send(()).unwrap();
        set_timeout(&mut stream, Duration::from_secs(20)).unwrap();
        let stream = std::sync::Arc::new(std::sync::Mutex::new(stream));
        let token = crate::daemon::control::Cancellation::default();
        let output = crate::daemon::output_binding(std::sync::Arc::clone(&stream), token.clone());
        closed_receive.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let started = std::time::Instant::now();
        crate::daemon_eprintln!("a stage line after the client died");
        crate::daemon_eprintln!("and another");
        let elapsed = started.elapsed();
        let cancelled = token.is_cancelled();
        drop(output);
        (elapsed, cancelled)
    });
    let stream = client(&endpoint);
    // Close only after the daemon accepted: an instance whose client left before acceptance is discarded, never served.
    accepted_receive.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(stream);
    closed_send.send(()).unwrap();
    let (elapsed, cancelled) = worker.join().expect("a departed client is not a panic");
    assert!(elapsed < Duration::from_secs(2), "a line to a killed client waited {elapsed:?}");
    assert!(cancelled, "the request of a departed client is cancelled");
}

/// A client that dies while its build writes nothing (a long front end, a queued request) is noticed by the liveness probe.
#[test]
fn the_client_watch_cancels_a_silent_request_whose_client_died() {
    let endpoint = endpoint();
    let listener = listener(&endpoint).unwrap();
    let (closed_send, closed_receive) = mpsc::channel::<()>();
    let worker = std::thread::spawn(move || {
        let stream = listener.accept().unwrap();
        let stream = std::sync::Arc::new(std::sync::Mutex::new(stream));
        assert!(peer_alive(&stream.lock().unwrap()), "a connected client is alive");
        let token = crate::daemon::control::Cancellation::default();
        let watch = crate::daemon::watch_client(std::sync::Arc::clone(&stream), token.clone(), "test".into());
        std::thread::sleep(Duration::from_millis(700));
        assert!(!token.is_cancelled(), "a live silent client is not cancelled");
        closed_send.send(()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !token.is_cancelled() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(watch);
        token.is_cancelled()
    });
    let stream = client(&endpoint);
    closed_receive.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(stream);
    assert!(worker.join().unwrap(), "the watch cancels the request of a departed client");
}

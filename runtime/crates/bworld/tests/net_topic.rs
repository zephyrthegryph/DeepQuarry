//! Step 1 of the network lane: `world.OpenPort` listens and a stateless `0x83` query is answered by `world/Topic` on the world
//! thread. The client is the protocol crate's own encoder over loopback; no BYOND program runs.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustydream_bvm::{Value, Vm};
use rustydream_bworld::World;
use rustydream_bworld::run::Runner;
use rustydream_image::from_dmb::from_dmb;
use rustydream_protocol::query::{TopicResponse, decode_frame, decode_topic_response, encode_topic_request};

fn probe() -> Runner {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516/protocol_probe.dmb");
    let image = Arc::new(from_dmb(&path).unwrap());
    let world = World::from_image(image.clone());
    let mut runner = Runner::new(Vm::new(image), world);
    let out = runner.boot(Some(Duration::from_secs(60)), None, false, |_| {});
    assert!(out.world_new_returned, "probe world/New did not return");
    runner
}

/// One query from its own thread: connect, send, read the whole reply until the server closes.
fn query(port: u16, topic: &str) -> std::thread::JoinHandle<Vec<u8>> {
    let request = encode_topic_request(topic).unwrap();
    std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(&request).unwrap();
        let mut reply = Vec::new();
        let _ = s.read_to_end(&mut reply);
        reply
    })
}

#[test]
fn open_port_answers_topic_through_world_topic() {
    let mut runner = probe();
    // world.OpenPort(0): any free port, through the same host call DM makes.
    let opened = rustydream_bworld::net::open_port(&mut runner.world, &Value::Num(0.0));
    assert_eq!(opened, 1.0);
    let port = runner.world.net.as_ref().unwrap().port;
    assert_ne!(port, 0);

    let status = query(port, "status");
    let other = query(port, "unknown-topic");
    let deadline = Instant::now() + Duration::from_secs(20);
    runner.serve(deadline, |_| status.is_finished() && other.is_finished());

    let reply = status.join().unwrap();
    let (frame, tail) = decode_frame(&reply, 1024).unwrap();
    assert!(tail.is_empty());
    // protocol_probe.dm: `if(T == "status") return "name=official-probe"`.
    assert_eq!(decode_topic_response(frame).unwrap(), TopicResponse::Text("name=official-probe"));
    // `return ..()`: the default world/Topic gives null, which closes the query without a reply.
    assert!(other.join().unwrap().is_empty());
}

#[test]
fn open_port_refuses_the_local_dreamdaemon_port() {
    let mut runner = probe();
    assert_eq!(rustydream_bworld::net::open_port(&mut runner.world, &Value::Num(1337.0)), 0.0);
    assert!(runner.world.net.is_none());
}

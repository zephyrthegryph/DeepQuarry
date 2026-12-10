//! Several compile roots building at once through the real request handler (tools/dmb/doc/retained_frontend.md, "Several
//! worktrees compiling at once"): builds of two roots admitted together publish exactly what the same builds publish one after
//! the other in another daemon, and a cancelled request of one root leaves the other root's build, and the cancelled root's next
//! build, intact. Each wait is bounded, so a deadlock fails the test instead of hanging it.
use super::retirement_pipe::{hello, serve_once};
use super::*;

static ENDPOINTS: AtomicU64 = AtomicU64::new(0);
fn endpoint() -> (u128, transport::Endpoint, transport::Listener) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = nonce ^ (u128::from(std::process::id()) << 64) ^ (u128::from(ENDPOINTS.fetch_add(1, Ordering::AcqRel)) << 100);
    let endpoint = transport::Endpoint::generation(id).unwrap();
    let listener = transport::listener(&endpoint).unwrap();
    (id, endpoint, listener)
}
fn daemon(id: u128) -> Arc<Shared> {
    let mut shared = shared();
    Arc::get_mut(&mut shared).unwrap().compiler = id;
    shared
}
fn finish(stream: &mut transport::Stream) -> Result<BuildOutcome, crate::request_failure::RequestFailure> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let remaining = deadline.checked_duration_since(Instant::now()).unwrap_or(Duration::ZERO);
        assert!(!remaining.is_zero(), "a fixture build did not finish within 60 s (deadlock?)");
        transport::set_timeout(stream, remaining).unwrap();
        match protocol::receive::<Reply>(stream).unwrap() {
            Reply::Diagnostic { .. } => {}
            Reply::Completed(outcome) => return Ok(outcome),
            Reply::Rejected(error) => return Err(error),
            _ => panic!("unexpected reply after Accepted"),
        }
    }
}
fn submit(endpoint: &transport::Endpoint, id: u128, request: BuildRequest) -> transport::Stream {
    let mut client = hello(endpoint, id, false);
    protocol::send(&mut client, &Request::Build(request)).unwrap();
    assert!(matches!(protocol::receive::<Reply>(&mut client).unwrap(), Reply::Accepted));
    client
}
type Pair = (crate::publish::OutputPair, Vec<u8>, Vec<u8>);
fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(Instant::now() < deadline, "{what} within 30 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}
/// One build after the other through `shared`'s handler: the serial reference.
fn serial(roots: &Roots, shared: &Arc<Shared>, id: u128, endpoint: &transport::Endpoint, listener: &transport::Listener, index: usize) -> Pair {
    let request = request(roots, index, false);
    let destination = request.artifact_directory.clone().unwrap();
    std::thread::scope(|scope| {
        let server = scope.spawn(|| serve_once(listener, shared));
        let mut client = submit(endpoint, id, request);
        let pair = published(finish(&mut client).unwrap(), &destination);
        drop(client);
        server.join().unwrap().unwrap();
        pair
    })
}
/// Builds of roots 0 and 1 admitted together: both hosts are held until both requests hold their admission (running == 2), so the
/// two builds start at the same moment, then both are released.
fn together(roots: &Roots, shared: &Arc<Shared>, id: u128, endpoint: &transport::Endpoint, listener: &transport::Listener) -> [Pair; 2] {
    let requests = [request(roots, 0, false), request(roots, 1, false)];
    let slots = requests.clone().map(|request| shared.slot(request.project.clone(), Some(&request)));
    let held = slots.each_ref().map(|slot| slot.host.lock().unwrap());
    std::thread::scope(|scope| {
        let servers = [scope.spawn(|| serve_once(listener, shared)), scope.spawn(|| serve_once(listener, shared))];
        let clients = requests.map(|request| {
            scope.spawn(move || {
                let destination = request.artifact_directory.clone().unwrap();
                let mut client = submit(endpoint, id, request);
                let pair = published(finish(&mut client).unwrap(), &destination);
                drop(client);
                pair
            })
        });
        wait_for("both builds admitted at once", || *shared.running.lock().unwrap() == 2);
        drop(held);
        let pairs = clients.map(|client| client.join().unwrap());
        for server in servers {
            server.join().unwrap().unwrap();
        }
        pairs
    })
}
fn fresh(roots: &Roots, index: usize) -> Pair {
    let request = request(roots, index, true);
    let destination = request.artifact_directory.clone().unwrap();
    let _binding = control::bind(control::Cancellation::default());
    published(crate::request_runner::run_build(request).unwrap(), &destination)
}

#[test]
fn two_roots_compiling_at_once_publish_their_serial_outputs_and_a_cancelled_one_poisons_nothing() {
    let roots = Roots::new();
    let (concurrent_id, concurrent_endpoint, concurrent_listener) = endpoint();
    let (serial_id, serial_endpoint, serial_listener) = endpoint();
    let concurrent = daemon(concurrent_id);
    let reference = daemon(serial_id);
    let revisions = [
        [SOURCE.to_string(), SOURCE.replace("var/value = 7", "var/value = 8")],
        // A body edit in root 0 and an added procedure in root 1: a hot patch and an append, side by side.
        [
            SOURCE.replace("return value", "return value + 1"),
            format!("{}/proc/added()\n    return 3\n", SOURCE.replace("var/value = 7", "var/value = 8")),
        ],
    ];
    for (revision, sources) in revisions.iter().enumerate() {
        for (index, source) in sources.iter().enumerate() {
            roots.edit(index, source);
        }
        let at_once = together(&roots, &concurrent, concurrent_id, &concurrent_endpoint, &concurrent_listener);
        for index in 0..2 {
            let one_by_one = serial(&roots, &reference, serial_id, &serial_endpoint, &serial_listener, index);
            assert_eq!(at_once[index].0, one_by_one.0, "revision {revision} root {index}: concurrent and serial pairs differ");
            assert_eq!((&at_once[index].1, &at_once[index].2), (&one_by_one.1, &one_by_one.2));
            assert_equivalent_outputs(&at_once[index], &fresh(&roots, index), &format!("revision {revision} root {index} vs fresh"));
        }
    }

    // Cancellation: root 0's request is admitted and held at its host; root 1 builds meanwhile; a newer request of root 0 supersedes
    // (cancels) the held one. Root 1's output and root 0's next output equal the serial daemon's.
    roots.edit(0, &SOURCE.replace("return value", "return value + 5"));
    roots.edit(1, &SOURCE.replace("var/value = 7", "var/value = 13"));
    let first = request(&roots, 0, false);
    let slot = concurrent.slot(first.project.clone(), Some(&first));
    let held = slot.host.lock().unwrap();
    let (other, superseded, newer) = std::thread::scope(|scope| {
        // One server per connection, started when its client is about to connect: a server's acceptance window (2 s,
        // `accept_until`) must not span another request's build. The third connection (`newer`) comes only after root 1's
        // whole build, so a server started with the first two missed it whenever that build took over 2 s.
        let mut servers = vec![
            scope.spawn(|| serve_once(&concurrent_listener, &concurrent)),
            scope.spawn(|| serve_once(&concurrent_listener, &concurrent)),
        ];
        let mut cancelled = submit(&concurrent_endpoint, concurrent_id, first);
        wait_for("root 0's held request admitted", || *concurrent.running.lock().unwrap() == 1);
        let other = scope.spawn(|| {
            let request = request(&roots, 1, false);
            let destination = request.artifact_directory.clone().unwrap();
            let mut client = submit(&concurrent_endpoint, concurrent_id, request);
            published(finish(&mut client).unwrap(), &destination)
        });
        let other = other.join().unwrap();
        let second = request(&roots, 0, false);
        let destination = second.artifact_directory.clone().unwrap();
        servers.push(scope.spawn(|| serve_once(&concurrent_listener, &concurrent)));
        let mut newer = submit(&concurrent_endpoint, concurrent_id, second);
        let superseded = finish(&mut cancelled);
        drop(held);
        let newer = published(finish(&mut newer).unwrap(), &destination);
        drop(cancelled);
        for server in servers {
            server.join().unwrap().unwrap();
        }
        (other, superseded, newer)
    });
    assert!(superseded.is_err(), "the superseded request of root 0 must not publish");
    for (index, pair) in [(0, &newer), (1, &other)] {
        let one_by_one = serial(&roots, &reference, serial_id, &serial_endpoint, &serial_listener, index);
        assert_eq!(pair.0, one_by_one.0, "after the cancellation, root {index} differs from the serial daemon");
        assert_equivalent_outputs(pair, &fresh(&roots, index), &format!("after the cancellation, root {index} vs fresh"));
    }
    for shared in [&concurrent, &reference] {
        assert_eq!(*shared.running.lock().unwrap(), 0);
        assert_eq!(*shared.workers.lock().unwrap(), 0);
    }
}

//! What a call costs through today's generated bodies (`call_direct`, aot-10), against the interpreter: the micro-benchmark's
//! `bench_call3` loop less its empty loop, ns per call, the bodies off and on. The bodies must be generated from the
//! micro-benchmark build (`runtime/tools/aot_corpus_proof.sh` leaves that set in `src/gen`):
//!   AOT_BENCH_DMB=data/aot/bench/conf.dmb cargo test --profile lane -p rustydream-game-aot --test call_cost -- --ignored --nocapture
//! Compare with `aot::call_cost` in bvm (the native call end to end), which uses the same `.dmb` and iteration count.

use std::sync::Arc;
use std::time::Instant;

use rustydream_bvm::aot::Select;
use rustydream_bvm::conformance as c;
use rustydream_bvm::{Scheduler, Value, Vm};

const N: f32 = 1_000_000.0;

#[test]
#[ignore]
fn call_direct_cost() {
    let Some(dmb) = std::env::var_os("AOT_BENCH_DMB") else {
        eprintln!("AOT_BENCH_DMB not set");
        return;
    };
    let image = Arc::new(rustydream_image::from_dmb::from_dmb(std::path::Path::new(&dmb)).expect("dmb"));
    let entries = rustydream_game_aot::entries::<c::MemHost>();
    for on in [false, true] {
        let mut vm = Vm::new(image.clone());
        if on {
            let r = vm.install_aot(&entries, &Select::All);
            assert!(r.installed > 0, "no body of the micro-benchmark is generated: {}", r.summary());
        }
        let mut host = c::MemHost::new(image.clone());
        vm.run_global_init(&mut host).expect("global init");
        let mut sched = Scheduler::new();
        let mut best = |name: &[u8]| {
            let p = vm.find_global_proc(name).expect("bench proc");
            let mut ns = f64::MAX;
            for _ in 0..5 {
                let t = Instant::now();
                sched.call(&mut vm, &mut host, p, Value::Null, vec![Value::Num(N)]).expect("bench call");
                ns = ns.min(t.elapsed().as_nanos() as f64 / f64::from(N));
            }
            ns
        };
        let empty = best(b"bench_empty");
        let call3 = best(b"bench_call3");
        eprintln!(
            "call_cost: bodies {}: empty loop {empty:.1} ns, bench_f3(i, 2, 3) loop {call3:.1} ns: {:.1} ns a call",
            if on { "on (call_direct)" } else { "off (interpreted)" },
            call3 - empty
        );
    }
}

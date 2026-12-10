//! `explore <game.dmb|img>`: boot the program and print every stage and every distinct runtime error site.
//! Environment: `BWORLD_PARAMS` (`a=b&c=d`, the world params), `BWORLD_TIMEOUT` (seconds of real time to run; 600 at most, the default), `BWORLD_MAX_TICK` (stop when world.time passes it), `BWORLD_RSC` (the `.rsc`, a Windows path such as `$(pwd -W)/x.rsc`: a named file that does not exist fails the boot).
//! `BVM_PROFILE=1` also counts heap allocations by opcode (`[profile] ... allocations by opcode`): this binary's allocator counts
//! every allocation into `rustydream_bvm::ALLOCATIONS` while `rustydream_bvm::COUNT_ALLOCATIONS` is set.

/// The system allocator, counting allocations when asked (one relaxed load per allocation otherwise).
struct CountingAlloc;

unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        rustydream_bvm::note_allocation();
        // SAFETY: forwarded unchanged to the system allocator, which this type stands in for.
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: as `alloc`.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        rustydream_bvm::note_allocation();
        // SAFETY: as `alloc`.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

fn main() {
    // The generated native bodies (`runtime/docs/aot.md`): `Runner::new` installs what is registered.
    #[cfg(feature = "aot")]
    rustydream_bworld::aot::register(rustydream_game_aot::world_entries);
    if std::env::var_os("BVM_PROFILE").is_some() {
        rustydream_bvm::COUNT_ALLOCATIONS.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let path = std::env::args().nth(1).unwrap();
    let opts = rustydream_bworld::boot::BootOptions {
        input: path.into(),
        world_params: std::env::var("BWORLD_PARAMS").ok(),
        max_tick: std::env::var("BWORLD_MAX_TICK").ok().and_then(|s| s.parse().ok()),
        stage_timeout_seconds: std::env::var("BWORLD_TIMEOUT").ok().and_then(|s| s.parse().ok()),
        ..Default::default()
    };
    if let Err(e) = rustydream_bworld::boot::run(&opts) {
        eprintln!("FAILED: {e}");
        std::process::exit(1);
    }
}

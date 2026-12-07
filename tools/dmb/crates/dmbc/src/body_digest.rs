//! One digest per procedure body, held on the body's code identity (`dm_tree::frontend::BodyCodeIdentity::source_digest`).
//!
//! Startup keys, source checks and local warnings each hashed every body's text on every request (120k bodies). An identity
//! is minted with the parsed text it names and is carried between requests only with that text, so its digest is computed
//! the first time a request asks and read from then on: a body edit hashes the bodies of the file it re-parsed.
//! `DMB_BODY_DIGEST_VERIFY=1` hashes every body's text as well and reports any held digest that differs.
use dm_tree::frontend::{BodyCodeIdentity, BodyOccurrence, ColdFrontend};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn verify() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_BODY_DIGEST_VERIFY").is_some_and(|value| value == "1"))
}
static VERIFIED: AtomicU64 = AtomicU64::new(0);
static DIFFERED: AtomicU64 = AtomicU64::new(0);
static COMPUTED: AtomicU64 = AtomicU64::new(0);
static HELD: AtomicU64 = AtomicU64::new(0);

/// The digest of `source`, the text of the body `code` names.
pub(crate) fn of_code(code: &BodyCodeIdentity, source: &str) -> u128 {
    let held = code.held_digest();
    if held.is_some() {
        HELD.fetch_add(1, Ordering::Relaxed);
    } else {
        COMPUTED.fetch_add(1, Ordering::Relaxed);
    }
    let digest = code.source_digest(source);
    if verify() {
        VERIFIED.fetch_add(1, Ordering::Relaxed);
        let fresh = xxhash_rust::xxh3::xxh3_128(source.as_bytes());
        if fresh != digest {
            DIFFERED.fetch_add(1, Ordering::Relaxed);
            return fresh;
        }
    }
    digest
}
/// The held digest of `code`, without its text (`None`: not computed yet, or verifying, which needs the text).
pub(crate) fn held(code: &BodyCodeIdentity) -> Option<u128> {
    if verify() {
        return None;
    }
    let held = code.held_digest();
    if held.is_some() {
        HELD.fetch_add(1, Ordering::Relaxed);
    }
    held
}
/// The digest of a current body of `frontend`: its code identity's, else its text's (`None` when its input is not issued).
pub(crate) fn of_body(frontend: &ColdFrontend, body: &BodyOccurrence) -> Option<u128> {
    let code = frontend.body_code(body).ok();
    if let Some(digest) = code.as_ref().and_then(|code| held(code.identity())) {
        return Some(digest);
    }
    let input = frontend.body_input(body).ok()?;
    Some(match &code {
        Some(code) => of_code(code.identity(), input.source()),
        None => {
            COMPUTED.fetch_add(1, Ordering::Relaxed);
            xxhash_rust::xxh3::xxh3_128(input.source().as_bytes())
        }
    })
}
/// `body digests: held=<n> computed=<n>` since the last call, plus the verification counts when verifying.
pub(crate) fn take_report() -> String {
    let n = |c: &AtomicU64| c.swap(0, Ordering::Relaxed);
    let mut line = format!("body digests: held={} computed={}", n(&HELD), n(&COMPUTED));
    if verify() {
        let (verified, differed) = (n(&VERIFIED), n(&DIFFERED));
        line.push_str(&format!(
            " verify: checked={verified} differed={differed}{}",
            if differed == 0 { "" } else { " DIFFERS" }
        ));
    }
    line
}

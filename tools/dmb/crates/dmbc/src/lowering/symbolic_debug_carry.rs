//! The debug origins of a rebound unit, carried from the request that bound it last.
//!
//! A unit's debug origins are its recorded body-relative anchors bound to the current body (`rebase_debug`): one origin-row
//! lookup per anchor, 120 thousand units per request. Most units are the same text at the same source line as the request
//! before, and then every anchor maps to the same (file, line): only an anchor that reads the text *after* the body (the
//! lexer cursor after the last statement looks at the next significant token) can differ. The carry therefore keeps, per
//! unit, the origins it bound and the indexes of the anchors that read outside the body; a hit asks only those again.
//! `DMB_DEBUG_CARRY_VERIFY=1` rebinds every carried unit the long way and reports a difference.
use super::*;
use crate::debug_sources::{
    DebugOrigin, DebugOrigins, FrozenDebugOrigins, OriginAccess, RelativeDebugAnchor,
};
use std::collections::BTreeMap;
use std::sync::Weak;

const SHARDS: usize = 64;

/// What one unit's origins were bound under.
pub(super) struct DebugCarry {
    code: Weak<dm_tree::frontend::BodyCodeIdentity>,
    path: Arc<str>,
    line: usize,
    expanded_len: usize,
    source_len: u32,
    anchors: Arc<[RelativeDebugAnchor]>,
    frozen: FrozenDebugOrigins,
    /// Anchors whose origin reads text after the body, with the origin they gave.
    outside: Vec<(usize, DebugOrigin)>,
}
/// The session's carries by unit, sharded so the workers that rebind different units do not serialize.
pub(super) struct DebugCarries {
    shards: Box<[Mutex<BTreeMap<UnitIdentity, Arc<DebugCarry>>>]>,
}
impl Default for DebugCarries {
    fn default() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::new(BTreeMap::new())).collect(),
        }
    }
}
fn shard_of(identity: &UnitIdentity) -> usize {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (identity.owner, identity.name, identity.occurrence).hash(&mut hasher);
    hasher.finish() as usize % SHARDS
}
fn verify_enabled() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_DEBUG_CARRY_VERIFY").is_some_and(|value| value == "1"))
}
fn same_origin(a: &DebugOrigin, b: &DebugOrigin) -> bool {
    a.line == b.line && (Arc::ptr_eq(&a.semantic_path, &b.semantic_path) || a.semantic_path == b.semantic_path)
}
impl DebugCarries {
    fn find(&self, identity: &UnitIdentity) -> Option<Arc<DebugCarry>> {
        self.shards[shard_of(identity)]
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(identity)
            .cloned()
    }
    fn keep(&self, identity: UnitIdentity, carry: DebugCarry) {
        self.shards[shard_of(&identity)]
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(identity, Arc::new(carry));
    }
    /// The unit's origins bound to `body`: the carried ones when the unit is the same text at the same line and the anchors
    /// that read outside it still answer the same, else bound again (`None`: an anchor does not bind, as `rebase_debug`).
    pub(super) fn bind(
        &self,
        frontend: &ColdFrontend,
        identity: UnitIdentity,
        body: &BodyOccurrence,
        code: &Arc<dm_tree::frontend::BodyCodeIdentity>,
        anchors: &Arc<[RelativeDebugAnchor]>,
    ) -> Option<FrozenDebugOrigins> {
        static HIT: dm_profile::Accumulator = dm_profile::Accumulator::new("local.rebind.debug_carried");
        let length = body.expanded_span.end.checked_sub(body.expanded_span.start)?;
        if let Some(carry) = self.find(&identity) {
            if carry.code.upgrade().is_some_and(|held| Arc::ptr_eq(&held, code))
                && carry.line == body.source.line
                && carry.expanded_len == length
                && carry.source_len == body.source.span.end.saturating_sub(body.source.span.start)
                && (Arc::ptr_eq(&carry.anchors, anchors) || carry.anchors[..] == anchors[..])
                && (Arc::ptr_eq(&carry.path, &body.source.semantic_path) || carry.path == body.source.semantic_path)
            {
                let timer = HIT.time();
                let mapper = frontend.site_mapper();
                let still = carry.outside.iter().all(|(index, origin)| {
                    anchors[*index]
                        .bind(body.expanded_span.start, length)
                        .and_then(|anchor| {
                            crate::debug_sources::diagnostic_origin_mapped(frontend, &mapper, anchor).ok()
                        })
                        .is_some_and(|now| same_origin(&now, origin))
                });
                drop(timer);
                if still {
                    if verify_enabled() {
                        self.verify(frontend, &identity, body, anchors, &carry.frozen);
                    }
                    return Some(carry.frozen.clone());
                }
            }
        }
        let origins = crate::lowering_memo::rebase_debug(frontend, body, anchors)?;
        let outside = outside_anchors(frontend, body, length, anchors, &origins);
        let frozen: FrozenDebugOrigins = origins.into();
        self.keep(
            identity,
            DebugCarry {
                code: Arc::downgrade(code),
                path: Arc::clone(&body.source.semantic_path),
                line: body.source.line,
                expanded_len: length,
                source_len: body.source.span.end.saturating_sub(body.source.span.start),
                anchors: Arc::clone(anchors),
                frozen: frozen.clone(),
                outside,
            },
        );
        Some(frozen)
    }
    fn verify(
        &self,
        frontend: &ColdFrontend,
        identity: &UnitIdentity,
        body: &BodyOccurrence,
        anchors: &Arc<[RelativeDebugAnchor]>,
        carried: &FrozenDebugOrigins,
    ) {
        static MISMATCHES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let fresh = crate::lowering_memo::rebase_debug(frontend, body, anchors).map(FrozenDebugOrigins::from);
        if fresh.as_ref() != Some(carried) {
            if MISMATCHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 8 {
                crate::daemon_eprintln!(
                    "native debug carry mismatch: {:?} at {}:{}",
                    identity, body.source.semantic_path, body.source.line
                );
            }
        }
    }
}
/// The anchors of a body that read text after it: a lexer cursor whose next significant token lies at or past the body's
/// end (the other anchors, and a cursor whose token is inside the body, depend on the body's own text and lines only).
fn outside_anchors(
    frontend: &ColdFrontend,
    body: &BodyOccurrence,
    length: usize,
    anchors: &[RelativeDebugAnchor],
    origins: &DebugOrigins,
) -> Vec<(usize, DebugOrigin)> {
    let text = frontend.expanded.text.as_ref();
    let end = body.expanded_span.end;
    anchors
        .iter()
        .enumerate()
        .filter_map(|(index, anchor)| {
            let RelativeDebugAnchor::LexerCursorAfterBodyOffset(offset) = anchor else {
                return None;
            };
            let at = body.expanded_span.start.checked_add(*offset)?;
            let _ = length;
            let inside = dm_syntax::next_significant_token(text, at)
                .is_some_and(|token| token.span.start < end);
            (!inside).then(|| (index, origins.entries[index].clone()))
        })
        .collect()
}

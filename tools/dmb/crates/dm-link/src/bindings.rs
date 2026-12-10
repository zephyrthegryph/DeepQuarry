//! Immutable linker assignment owner, distinct from current symbolic contents.
//! Equality admission occurs only after the ordinary builder validates every
//! current collision, allocation order, fixed index and reservation policy.
use super::*;

#[derive(Clone, Debug)]
pub struct BindingTables {
    inner: Arc<BindingData>,
    /// Identity of this build. Equal tables of independent sessions share `inner` storage, but reuse admission keys on
    /// the build that issued the tables, so two sessions never admit each other's cached plans by equal value.
    issue: Arc<()>,
}
#[derive(Debug)]
pub(super) struct BindingData {
    indexes: ShardedMap<Key, u32>,
    slots: Arc<BTreeMap<SymbolId, (SymbolId, SymbolId)>>,
    /// The key-ordered view, built only for callers that iterate in key order (`assignments()`).
    sorted: std::sync::OnceLock<BTreeMap<Key, u32>>,
}
impl PartialEq for BindingData {
    fn eq(&self, other: &Self) -> bool {
        self.indexes == other.indexes && self.slots == other.slots
    }
}
impl Eq for BindingData {}
impl BindingTables {
    pub(super) fn validated(
        indexes: BTreeMap<Key, u32>,
        slots: BTreeMap<SymbolId, (SymbolId, SymbolId)>,
        previous: Option<&Self>,
    ) -> Self {
        Self::validated_map(indexes.into_iter().collect(), Arc::new(slots), previous)
    }
    pub(super) fn validated_map(
        indexes: ShardedMap<Key, u32>,
        slots: Arc<BTreeMap<SymbolId, (SymbolId, SymbolId)>>,
        previous: Option<&Self>,
    ) -> Self {
        if let Some(previous) = previous
            .filter(|previous| previous.inner.indexes == indexes && previous.inner.slots == slots)
        {
            return previous.clone();
        }
        // A second session of the same inputs builds an equal table; hold one allocation for both.
        let fingerprint = super::shared_pool::fingerprint(&indexes);
        Self {
            inner: super::shared_pool::bindings(
                fingerprint,
                BindingData {
                    indexes,
                    slots,
                    sorted: Default::default(),
                },
            ),
            issue: Arc::new(()),
        }
    }
    /// Tables issued by a link session: its own shards, never pooled (the session keeps mutating its copy).
    pub(super) fn from_session(
        indexes: ShardedMap<Key, u32>,
        slots: Arc<BTreeMap<SymbolId, (SymbolId, SymbolId)>>,
    ) -> Self {
        Self {
            inner: Arc::new(BindingData {
                indexes,
                slots,
                sorted: Default::default(),
            }),
            issue: Arc::new(()),
        }
    }
    #[inline]
    pub fn index(&self, key: &Key) -> Option<u32> {
        self.inner.indexes.get(key).copied()
    }
    /// Every assignment in key order. Built on first use; hot callers use `index` or `for_each`.
    pub fn assignments(&self) -> &BTreeMap<Key, u32> {
        self.inner
            .sorted
            .get_or_init(|| self.inner.indexes.iter().map(|(key, index)| (*key, *index)).collect())
    }
    /// Every assignment, in no defined order.
    pub fn iter(&self) -> impl Iterator<Item = (&Key, &u32)> {
        self.inner.indexes.iter()
    }
    pub fn len(&self) -> usize {
        self.inner.indexes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.inner.indexes.is_empty()
    }
    pub(super) fn index_map(&self) -> &ShardedMap<Key, u32> {
        &self.inner.indexes
    }
    pub(super) fn slots_owner(&self) -> &Arc<BTreeMap<SymbolId, (SymbolId, SymbolId)>> {
        &self.inner.slots
    }
    pub fn same_owner(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.issue, &other.issue)
    }
    /// Actual immutable owner descriptor and logical index counts for opt-in census.
    /// Private hash shards and Arc control blocks are deliberately not estimated.
    pub fn storage(&self) -> (usize, usize, usize, usize) {
        (
            Arc::as_ptr(&self.inner) as usize,
            std::mem::size_of::<BindingData>(),
            self.inner.indexes.len(),
            self.inner.slots.len(),
        )
    }
    pub(super) fn slots(&self) -> &BTreeMap<SymbolId, (SymbolId, SymbolId)> {
        &self.inner.slots
    }
}

/// Latest successful validated binding owner for a live compiler session, and the session's link state
/// (`session::LinkSession`). This retains no diagnostic locations or historical variants.
type Pending = Arc<std::sync::Mutex<Option<BindingTables>>>;
/// The link session of a compiler session, shared by its requests. A request checks it out for the length of its
/// link and puts it back when it publishes (or its pre-request state when it does not).
#[derive(Default)]
enum SessionSlot {
    #[default]
    Empty,
    Present(Box<super::session::LinkSession>),
    CheckedOut,
    /// A stored session being read back on a thread of its own (`RetainedBindings::restoring`): the first use joins it.
    Restoring(std::thread::JoinHandle<Option<super::session::LinkSession>>),
}
struct Checkout {
    session: Box<super::session::LinkSession>,
    before: Box<super::session::LinkSession>,
}
pub struct RetainedBindings {
    current: Pending,
    publication: Arc<dm_session::ArtifactPublication<Pending>>,
    attempt: dm_session::ArtifactAttempt<Pending>,
    publishable: bool,
    session: Arc<std::sync::Mutex<SessionSlot>>,
    checkout: std::sync::Mutex<Option<Checkout>>,
    assignment_reuses: std::sync::atomic::AtomicUsize,
}
impl Default for RetainedBindings {
    fn default() -> Self {
        let current = Arc::new(std::sync::Mutex::new(None));
        let publication = Arc::new(dm_session::ArtifactPublication::default());
        let attempt = publication.begin(Arc::clone(&current));
        Self {
            current,
            publication,
            attempt,
            publishable: true,
            session: Default::default(),
            checkout: Default::default(),
            assignment_reuses: Default::default(),
        }
    }
}
/// How a request's link was made (for diagnostics and tests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkPath {
    /// The session applied the request's delta.
    Delta,
    /// The session rebuilt from every contributor (first request, or a declined delta: the reason).
    Rebuild(String),
    /// The full build ran outside the session (the reason).
    Full(String),
}
impl RetainedBindings {
    /// The checked-out session's numbered string rows that no contributor holds (`LinkSession::orphan_strings`);
    /// `None` when no session is checked out.
    pub fn orphan_strings(&self) -> Option<Vec<Key>> {
        self.checkout
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|checkout| checkout.session.orphan_strings())
    }
    /// A compiler session's owner holding a link session read back from disk (`LinkSession::from_parts`): its first
    /// request applies a delta to it, and a full build numbers against its bindings.
    pub fn restored(session: super::session::LinkSession) -> Self {
        let owner = Self::default();
        *owner.current.lock().unwrap_or_else(|e| e.into_inner()) = session.bindings().cloned();
        *owner.session.lock().unwrap_or_else(|e| e.into_inner()) = SessionSlot::Present(Box::new(session));
        owner
    }
    /// `restored`, with the session still being read back on `reading` (off the request path: the request's front end,
    /// lowering and the rest run meanwhile). The first use of the session joins it (`settled`); `None` from the thread (no
    /// file, or one refused) leaves the owner empty, as without a stored session.
    pub fn restoring(reading: std::thread::JoinHandle<Option<super::session::LinkSession>>) -> Self {
        let owner = Self::default();
        *owner.session.lock().unwrap_or_else(|e| e.into_inner()) = SessionSlot::Restoring(reading);
        owner
    }
    /// The session slot, with a restore in progress finished first. A restored session's bindings become this owner's
    /// previous bindings when it has none (a request owner made while the session was still being read), so a full build
    /// numbers against them exactly as the session's delta does.
    fn settled(&self) -> std::sync::MutexGuard<'_, SessionSlot> {
        let mut slot = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(&*slot, SessionSlot::Restoring(_)) {
            let SessionSlot::Restoring(reading) = std::mem::take(&mut *slot) else {
                unreachable!("matched above")
            };
            let _wait = dm_profile::detail_timer("link.session.restore_wait");
            if let Some(session) = reading.join().ok().flatten() {
                *slot = SessionSlot::Present(Box::new(session));
            }
        }
        if let SessionSlot::Present(session) = &*slot {
            let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
            if current.is_none() {
                *current = session.bindings().cloned();
            }
        }
        slot
    }
    pub fn for_request(&self, publishable: bool) -> Arc<Self> {
        let previous = self.previous();
        let current = Arc::new(std::sync::Mutex::new(previous));
        let attempt = if publishable {
            self.publication.begin(Arc::clone(&current))
        } else {
            self.publication.begin_ephemeral(Arc::clone(&current))
        };
        Arc::new(Self {
            current,
            publication: Arc::clone(&self.publication),
            attempt,
            publishable,
            session: Arc::clone(&self.session),
            checkout: Default::default(),
            assignment_reuses: Default::default(),
        })
    }
    fn previous(&self) -> Option<BindingTables> {
        self.publication
            .with_published(|current| current.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .unwrap_or_else(|| self.current.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    /// Put the checked-out session back: its new state when this request published, its state before otherwise.
    fn return_session(&self, published: bool) {
        let Some(checkout) = self.checkout.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let session = if published {
            checkout.session
        } else {
            dm_profile::detail_note(format_args!(
                "detail link session rolled back: request did not publish"
            ));
            checkout.before
        };
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = SessionSlot::Present(session);
    }
    pub fn publish_successful(&self) -> bool {
        let published = self.attempt.publish_successful();
        self.return_session(published);
        published
    }
    fn visit_owners(&self, mut visit: impl FnMut(&Pending)) {
        visit(&self.current);
        self.publication.with_published(|current| {
            if !Arc::ptr_eq(current, &self.current) {
                visit(current);
            }
        });
    }

    /// Observe the current immutable owner without cloning or rebuilding tables.
    /// The callback must not call back into this retained owner.
    pub fn visit_current(&self, mut visitor: impl FnMut(Option<&BindingTables>)) {
        self.visit_owners(|owner| {
            let current = owner.lock().unwrap_or_else(|e| e.into_inner());
            visitor(current.as_ref());
        });
    }
    /// The link session's last applied contributors in replay order (`LinkSession::contributor_order`); `None` while the
    /// session is checked out or empty.
    pub fn contributor_order(&self) -> Option<Arc<[super::session::Contributor]>> {
        match &*self.settled() {
            SessionSlot::Present(session) => Some(session.contributor_order()),
            _ => None,
        }
    }
    /// The link session's contributors by id (`LinkSession::contributor_sources`); `None` while the session is checked out
    /// or empty.
    pub fn contributor_sources(
        &self,
    ) -> Option<super::ShardedMap<super::session::ContributorId, Arc<dyn super::session::ContributorSource>>> {
        match &*self.settled() {
            SessionSlot::Present(session) => Some(session.contributor_sources()),
            _ => None,
        }
    }
    /// A copy of the link session (shard handles and source handles only), for storing it off the request path; `None`
    /// while it is checked out or empty.
    pub fn session_snapshot(&self) -> Option<super::session::LinkSession> {
        match &*self.settled() {
            SessionSlot::Present(session) => Some(session.as_ref().clone()),
            _ => None,
        }
    }
    /// Contributors the link session holds (0 while it is checked out or empty).
    pub fn session_contributors(&self) -> usize {
        match &*self.settled() {
            SessionSlot::Present(session) => session.contributor_count(),
            _ => 0,
        }
    }
    /// Requests whose bindings were the previous request's (nothing was numbered differently).
    pub fn assignment_reuses(&self) -> usize {
        self.assignment_reuses
            .load(std::sync::atomic::Ordering::Relaxed)
    }
    /// The full build with the previous bindings (no session).
    pub fn build(&self, inventory: LinkInventory) -> Result<LinkTables, LinkError> {
        // A restore in progress gives this full build its previous bindings.
        drop(self.settled());
        let mut inventory = Some(inventory);
        self.attempt
            .with_pending(|_| self.build_pending(inventory.take().expect("one pending build")))
            .unwrap_or_else(|| {
                LinkTables::build(inventory.take().expect("sealed build retains input"))
            })
    }
    fn build_pending(&self, inventory: LinkInventory) -> Result<LinkTables, LinkError> {
        let previous = self.current.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let tables = LinkTables::build_with_bindings(inventory, previous.as_ref())?;
        if previous
            .as_ref()
            .is_some_and(|previous| previous.same_owner(&tables.binding_tables()))
        {
            self.assignment_reuses
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(tables.binding_tables());
        Ok(tables)
    }
    /// Link through the session: the delta of `input` applied to the session's state. `verify` (when given) is run on
    /// the full build with the previous bindings and must agree exactly (`DMB_LINK_VERIFY=1`). Falls back to the full
    /// build (`full_build`, given the previous bindings) when the session cannot be used or the inputs are invalid,
    /// so errors keep the cold order.
    /// Returns the tables, how they were made and the previous bindings they were numbered against.
    pub fn build_session<E>(
        &self,
        input: &super::session::SessionInput,
        full_build: impl FnOnce(Option<&BindingTables>) -> Result<LinkTables, E>,
    ) -> Result<(LinkTables, LinkPath, Option<BindingTables>), E> {
        if !self.publishable || self.attempt.with_pending(|_| ()).is_none() {
            let previous = self.previous();
            return full_build(previous.as_ref()).map(|tables| {
                (tables, LinkPath::Full("request does not publish".into()), previous)
            });
        }
        let taken = {
            let mut slot = self.settled();
            match std::mem::replace(&mut *slot, SessionSlot::CheckedOut) {
                SessionSlot::Present(session) => Some(session),
                SessionSlot::Empty => Some(Box::new(super::session::LinkSession::seeded(
                    self.previous().as_ref(),
                ))),
                SessionSlot::CheckedOut => None,
                SessionSlot::Restoring(_) => unreachable!("a settled slot is not restoring"),
            }
        };
        let Some(mut session) = taken else {
            let previous = self.previous();
            return self.with_current(full_build(previous.as_ref())).map(|tables| {
                (
                    tables,
                    LinkPath::Full("link session busy (concurrent request)".into()),
                    previous,
                )
            });
        };
        let before = session.clone();
        let outcome = if session.contributor_count() == 0 {
            session
                .rebuild(input)
                .map(|(rebuilt, tables, _)| {
                    *session = rebuilt;
                    (tables, LinkPath::Rebuild("first request of the session".into()))
                })
                .map_err(super::session::Decline::Error)
        } else {
            match session.apply(input) {
                Ok((tables, _)) => Ok((tables, LinkPath::Delta)),
                Err(super::session::Decline::NeedsRebuild(reason)) => {
                    dm_profile::detail_note(format_args!("detail link delta declined: {reason}"));
                    before
                        .rebuild(input)
                        .map(|(rebuilt, tables, _)| {
                            *session = rebuilt;
                            (tables, LinkPath::Rebuild(reason))
                        })
                        .map_err(super::session::Decline::Error)
                }
                Err(error) => Err(error),
            }
        };
        match outcome {
            Ok((tables, path)) => {
                if before
                    .bindings()
                    .is_some_and(|previous| previous.same_owner(&tables.binding_tables()))
                {
                    self.assignment_reuses
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                *self.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(tables.binding_tables());
                let previous = before.bindings().cloned();
                *self.checkout.lock().unwrap_or_else(|e| e.into_inner()) = Some(Checkout {
                    session,
                    before,
                });
                Ok((tables, path, previous))
            }
            Err(decline) => {
                let reason = match &decline {
                    super::session::Decline::Error(error) => format!("{error:?}"),
                    super::session::Decline::NeedsRebuild(reason) => reason.clone(),
                };
                dm_profile::detail_note(format_args!(
                    "detail link delta declined: invalid inputs, full build reports: {reason}"
                ));
                // The session is not trusted past an invalid input: the next request starts from these bindings.
                *self.session.lock().unwrap_or_else(|e| e.into_inner()) = SessionSlot::Empty;
                let previous = before.bindings().cloned();
                self.with_current(full_build(previous.as_ref())).map(|tables| {
                    (
                        tables,
                        LinkPath::Full(format!("invalid delta inputs: {reason}")),
                        previous,
                    )
                })
            }
        }
    }
    fn with_current<E>(&self, tables: Result<LinkTables, E>) -> Result<LinkTables, E> {
        if let Ok(tables) = &tables {
            *self.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(tables.binding_tables());
        }
        tables
    }
}
impl Drop for RetainedBindings {
    fn drop(&mut self) {
        // A request that checked the session out and never published returns the state it found.
        self.return_session(false);
    }
}
#[cfg(test)]
#[path = "bindings_tests.rs"]
mod tests;

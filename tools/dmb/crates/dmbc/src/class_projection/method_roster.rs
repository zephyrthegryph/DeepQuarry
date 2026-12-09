//! Ordered symbolic method output, issued only after current member admission.
//! The owning ClassProjections retains one latest recipe, not output history.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MethodInput {
    pub owner: SymbolId,
    pub name: SymbolId,
    pub verb: bool,
    pub key: Key,
    pub declared: bool,
}
pub(super) struct MethodRoster {
    inputs: Arc<[MethodInput]>,
    pub declarations: Arc<BTreeMap<Key, bool>>,
    pub chains: Arc<[ProcedureChain]>,
    /// Per chain, the index of its first input (chains are in first-encounter order): the delta places a new or moved
    /// chain among the kept ones by it (`after`).
    firsts: Arc<[usize]>,
    pub membership: Arc<[Key]>,
}
/// The inputs a delta's window holds at most (old and new together); a larger change produces the roster whole.
const DELTA_WINDOW: usize = 128;
/// `DMB_INIT_VERIFY=1`: a roster made by delta is compared with one produced whole.
fn verify_enabled() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_INIT_VERIFY").is_some_and(|value| value == "1"))
}
impl MethodRoster {
    /// The live roster of a session that produced these same inputs, else a new one. A second worktree or variant of the
    /// same tree issues equal inputs, so it adopts the first one's roster and skips building its own.
    pub(super) fn shared(inputs: Vec<MethodInput>) -> Arc<Self> {
        Self::shared_from(None, inputs)
    }
    /// [`Self::shared`] where `previous` is the roster these inputs replace: a roster not in the pool is made from it by
    /// delta (`after`) when the change is small.
    pub(super) fn shared_after(previous: &Self, inputs: Vec<MethodInput>) -> Arc<Self> {
        Self::shared_from(Some(previous), inputs)
    }
    fn shared_from(previous: Option<&Self>, inputs: Vec<MethodInput>) -> Arc<Self> {
        static POOL: std::sync::OnceLock<crate::shared_pool::Pool<MethodRoster>> = std::sync::OnceLock::new();
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        inputs.len().hash(&mut hasher);
        for input in &inputs {
            (input.owner, input.name, input.verb, input.declared).hash(&mut hasher);
        }
        let fingerprint = hasher.finish();
        let pending = std::cell::RefCell::new(Some(inputs));
        POOL.get_or_init(crate::shared_pool::Pool::new).get_or_build(
            "method_roster",
            fingerprint,
            |held| pending.borrow().as_ref().is_some_and(|inputs| held.inputs.as_ref() == inputs.as_slice()),
            || {
                let inputs = pending.borrow_mut().take().expect("inputs consumed once");
                match previous {
                    Some(previous) => previous.after(inputs),
                    None => Self::produce(inputs),
                }
            },
        )
    }
    /// The roster of `inputs` made from this one by delta (incremental_core.md section 23, piece 7d): the inputs differ
    /// from this roster's in one window (the longest common prefix and suffix are the same inputs). Only the chains of the
    /// procedures in the window are built again; every other chain is this roster's, placed by its first input (shifted
    /// past the window). The declarations change only for the keys in the window; the membership is the same pass over
    /// the inputs as `produce` (copies, no lookups). A window of more than `DELTA_WINDOW` inputs is produced whole.
    pub(super) fn after(&self, inputs: Vec<MethodInput>) -> Self {
        let old = &self.inputs[..];
        let prefix = old.iter().zip(&inputs).take_while(|(a, b)| a == b).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(inputs[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (old_end, new_end) = (old.len() - suffix, inputs.len() - suffix);
        if old_end - prefix + new_end - prefix > DELTA_WINDOW {
            crate::daemon_eprintln!(
                "native init methods: produced whole ({} inputs in the window, more than {DELTA_WINDOW})",
                old_end - prefix + new_end - prefix
            );
            return Self::produce(inputs);
        }
        let group = |input: &MethodInput| (input.owner, input.name, input.verb);
        let mut groups: Vec<(SymbolId, SymbolId, bool)> = Vec::new();
        let mut keys: Vec<Key> = Vec::new();
        for input in old[prefix..old_end].iter().chain(&inputs[prefix..new_end]) {
            if !groups.contains(&group(input)) {
                groups.push(group(input));
            }
            if !keys.contains(&input.key) {
                keys.push(input.key);
            }
        }
        // The window's chains, from every current input of their procedures, in input order.
        let mut rebuilt: Vec<(usize, ProcedureChain)> = Vec::new();
        let mut entries: Vec<Vec<(bool, Key)>> = vec![Vec::new(); groups.len()];
        let mut firsts: Vec<Option<usize>> = vec![None; groups.len()];
        let mut declarations = BTreeMap::clone(&self.declarations);
        for key in &keys {
            declarations.remove(key);
        }
        for (index, input) in inputs.iter().enumerate() {
            if let Some(at) = groups.iter().position(|g| *g == group(input)) {
                entries[at].push((input.declared, input.key));
                firsts[at].get_or_insert(index);
            }
            if keys.contains(&input.key) {
                declarations.insert(input.key, input.declared);
            }
        }
        for ((owner, name, verb), (first, entries)) in groups.iter().copied().zip(firsts.into_iter().zip(entries)) {
            if let Some(first) = first {
                rebuilt.push((first, Self::chain(owner, name, verb, entries)));
            }
        }
        rebuilt.sort_by_key(|(first, _)| *first);
        // Kept chains (no input in the window) keep their order; a first input after the window moves with it.
        let shift = |first: usize| if first < prefix { first } else { first - old_end + new_end };
        let mut chains = Vec::with_capacity(self.chains.len() + rebuilt.len());
        let mut chain_firsts = Vec::with_capacity(chains.capacity());
        let mut rebuilt = rebuilt.into_iter().peekable();
        for (chain, &first) in self.chains.iter().zip(self.firsts.iter()) {
            if groups.contains(&(chain.owner, chain.name, chain.verb)) {
                continue;
            }
            let first = shift(first);
            while let Some((at, _)) = rebuilt.peek().filter(|(at, _)| *at < first) {
                let at = *at;
                let (_, chain) = rebuilt.next().expect("peeked");
                chains.push(chain);
                chain_firsts.push(at);
            }
            chains.push(chain.clone());
            chain_firsts.push(first);
        }
        for (at, chain) in rebuilt {
            chains.push(chain);
            chain_firsts.push(at);
        }
        crate::daemon_eprintln!(
            "native init methods: delta ({} of {} inputs in the window, {} of {} chains rebuilt, {} kept)",
            new_end - prefix,
            inputs.len(),
            groups.len(),
            chains.len(),
            chains.len().saturating_sub(groups.len()),
        );
        let roster = Self {
            membership: Self::membership(&inputs),
            inputs: inputs.into(),
            declarations: Arc::new(declarations),
            chains: chains.into(),
            firsts: chain_firsts.into(),
        };
        if verify_enabled() {
            let whole = Self::produce(roster.inputs.to_vec());
            let differ = usize::from(whole.declarations != roster.declarations)
                + usize::from(whole.chains != roster.chains)
                + usize::from(whole.firsts != roster.firsts)
                + usize::from(whole.membership != roster.membership);
            crate::daemon_eprintln!(
                "native init methods verify: {} chains compared, {differ} differ{}",
                whole.chains.len(),
                if differ == 0 { "" } else { " MISMATCH" }
            );
        }
        roster
    }
    fn membership(inputs: &[MethodInput]) -> Arc<[Key]> {
        inputs
            .iter()
            .rev()
            .filter(|input| !input.declared)
            .chain(inputs.iter().rev().filter(|input| input.declared))
            .map(|input| input.key)
            .collect::<Vec<_>>()
            .into()
    }
    /// One procedure's chain from its inputs in input order: the implicit entries last-first, then the formal ones.
    fn chain(owner: SymbolId, name: SymbolId, verb: bool, entries: Vec<(bool, Key)>) -> ProcedureChain {
        let mut formal = Vec::new();
        let mut implicit = Vec::new();
        for (declared, key) in entries {
            if declared {
                formal.push(key);
            } else {
                implicit.push(key);
            }
        }
        implicit.reverse();
        formal.reverse();
        implicit.extend(formal);
        ProcedureChain {
            owner,
            name,
            verb,
            entries: implicit.into(),
        }
    }
    /// Current contributions have already passed the ordinary producer and its
    /// receipt admission. Exact ordered equality includes every namespace/key.
    pub(super) fn input(&self, ordinal: usize) -> Option<&MethodInput> {
        self.inputs.get(ordinal)
    }
    pub(super) fn input_prefix(&self, len: usize) -> Vec<MethodInput> {
        self.inputs[..len].to_vec()
    }
    pub(super) fn len(&self) -> usize {
        self.inputs.len()
    }
    #[cfg(test)]
    pub(super) fn admit(&self, current: &[MethodInput]) -> bool {
        self.inputs.as_ref() == current
    }
    pub(super) fn produce(inputs: Vec<MethodInput>) -> Self {
        let mut declarations = BTreeMap::new();
        let mut group_order = Vec::new();
        let mut groups: BTreeMap<(SymbolId, SymbolId, bool), Vec<(bool, Key)>> = BTreeMap::new();
        for (index, input) in inputs.iter().enumerate() {
            declarations.insert(input.key, input.declared);
            let group = (input.owner, input.name, input.verb);
            if !groups.contains_key(&group) {
                group_order.push((group, index));
            }
            groups
                .entry(group)
                .or_default()
                .push((input.declared, input.key));
        }
        let membership = Self::membership(&inputs);
        let firsts = group_order.iter().map(|(_, first)| *first).collect();
        let chains = group_order
            .into_iter()
            .map(|((owner, name, verb), _)| {
                let entries = groups
                    .remove(&(owner, name, verb))
                    .expect("issued encounter group");
                Self::chain(owner, name, verb, entries)
            })
            .collect::<Vec<_>>()
            .into();
        Self {
            inputs: inputs.into(),
            declarations: Arc::new(declarations),
            chains,
            firsts,
            membership,
        }
    }
    pub(crate) fn census(&self, census: &mut crate::heap_census::HeapCensus) {
        census.slice(
            "retained.class_projection.method_inputs",
            &self.inputs,
            true,
        );
        census.slice(
            "retained.class_projection.method_membership",
            &self.membership,
            true,
        );
        if census.slice(
            "retained.class_projection.method_chains",
            &self.chains,
            true,
        ) {
            for chain in self.chains.iter() {
                census.slice(
                    "retained.class_projection.method_chain_entries",
                    &chain.entries,
                    true,
                );
            }
        }
        if census.arc_object(
            "retained.class_projection.method_declarations",
            &self.declarations,
        ) {
            census.unknown(
                "retained.class_projection.method_declarations",
                "Private BTreeMap node backing is unavailable",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(owner: &str, name: &str, occurrence: u32, declared: bool, verb: bool) -> MethodInput {
        let owner = SymbolId::of(owner);
        let name = SymbolId::of(name);
        MethodInput {
            owner,
            name,
            verb,
            declared,
            key: if verb {
                Key::Verb {
                    owner,
                    name,
                    occurrence,
                }
            } else {
                Key::Proc {
                    owner,
                    name,
                    occurrence,
                }
            },
        }
    }
    #[test]
    fn interleaved_membership_and_chains_preserve_independent_encounter_order() {
        let inputs = vec![
            entry("/datum/a", "p", 0, true, false),
            entry("/datum/b", "q", 0, false, false),
            entry("/datum/a", "p", 1, false, false),
            entry("/datum/a", "q", 0, true, true),
            entry("/datum/a", "p", 2, false, false),
        ];
        let roster = MethodRoster::produce(inputs.clone());
        assert_eq!(
            roster.membership.as_ref(),
            &[
                inputs[4].key,
                inputs[2].key,
                inputs[1].key,
                inputs[3].key,
                inputs[0].key
            ]
        );
        assert_eq!(
            roster.chains[0].entries.as_ref(),
            &[inputs[4].key, inputs[2].key, inputs[0].key]
        );
        assert_eq!(roster.chains[1].owner, inputs[1].owner);
        assert!(roster.chains[2].verb);
        assert!(roster.admit(&inputs));
        let mut changed = inputs.clone();
        changed.swap(1, 2);
        assert!(!roster.admit(&changed));
        changed = inputs.clone();
        changed[2].declared = true;
        assert!(!roster.admit(&changed));
        changed = inputs.clone();
        changed[2].key = entry("/datum/a", "p", 99, false, false).key;
        assert!(!roster.admit(&changed));
        assert!(!roster.admit(&inputs[..4]));
        let fresh = MethodRoster::produce(inputs);
        assert_eq!(roster.chains, fresh.chains);
        assert_eq!(roster.declarations, fresh.declarations);
        assert_eq!(roster.membership, fresh.membership);
    }
    #[test]
    fn a_roster_after_added_removed_and_moved_inputs_equals_one_produced_whole() {
        let base = vec![
            entry("/datum/a", "p", 0, true, false),
            entry("/datum/b", "q", 0, false, false),
            entry("/datum/a", "p", 1, false, false),
            entry("/datum/c", "r", 0, true, false),
            entry("/datum/a", "q", 0, true, true),
            entry("/datum/b", "q", 1, false, false),
            entry("/datum/a", "p", 2, false, false),
            entry("/datum/d", "s", 0, true, false),
        ];
        let assert_same = |previous: &MethodRoster, inputs: Vec<MethodInput>| {
            let delta = previous.after(inputs.clone());
            let whole = MethodRoster::produce(inputs);
            assert_eq!(delta.chains, whole.chains);
            assert_eq!(delta.firsts, whole.firsts);
            assert_eq!(delta.declarations, whole.declarations);
            assert_eq!(delta.membership, whole.membership);
            assert_eq!(delta.inputs, whole.inputs);
            delta
        };
        let roster = MethodRoster::produce(base.clone());
        // A procedure removed whole (its chain goes), one entry of a longer chain removed, one added in the middle.
        let mut removed = base.clone();
        removed.remove(3);
        let after_removal = assert_same(&roster, removed.clone());
        let mut fewer = base.clone();
        fewer.remove(2);
        assert_same(&roster, fewer);
        let mut added = removed.clone();
        added.insert(1, entry("/datum/e", "t", 0, true, false));
        assert_same(&after_removal, added);
        // A chain's first input removed: the chain moves to its next input's place.
        let mut first_gone = base.clone();
        first_gone.remove(1);
        assert_same(&roster, first_gone);
        // An input moved earlier, at the start and at the end; nothing changed.
        let mut moved = base.clone();
        let input = moved.remove(6);
        moved.insert(0, input);
        assert_same(&roster, moved);
        let mut appended = base.clone();
        appended.push(entry("/datum/b", "q", 2, true, false));
        assert_same(&roster, appended);
        assert_same(&roster, base[..5].to_vec());
        assert_same(&roster, base.clone());
    }
}

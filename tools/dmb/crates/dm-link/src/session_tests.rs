use super::*;
use crate::sharded::FxHasher;
use std::hash::{Hash, Hasher};

/// A test contributor: fixed rows, the same when its rows are equal (sources are rebuilt every request).
struct Rows {
    inventory: LinkInventory,
    /// Offer the rows as slices (`row_slices`), as the base inventory's sections do.
    sliced: bool,
}
impl ContributorSource for Rows {
    fn rows(&self, rows: &mut LinkInventory) {
        rows.entries.extend(self.inventory.entries.iter().cloned());
        rows.spellings.extend(self.inventory.spellings.iter().cloned());
        rows.slots.extend(self.inventory.slots.iter().copied());
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        previous.as_any().downcast_ref::<Self>().is_some_and(|previous| {
            let (a, b) = (&previous.inventory, &self.inventory);
            a.entries.len() == b.entries.len()
                && a.entries
                    .iter()
                    .zip(&b.entries)
                    .all(|(a, b)| a.key == b.key && a.content == b.content)
                && a.spellings == b.spellings
                && a.slots == b.slots
        })
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn row_slices(&self) -> Option<RowSlices<'_>> {
        self.sliced.then(|| RowSlices {
            entries: &self.inventory.entries,
            spellings: &self.inventory.spellings,
            slots: &self.inventory.slots,
        })
    }
    fn stored_digest(&self) -> Option<u128> {
        STATE_DIGESTS.with(|on| on.get()).then(|| {
            let half = |seed: u64| {
                let mut hasher = FxHasher::default();
                seed.hash(&mut hasher);
                for entry in &self.inventory.entries {
                    entry.key.hash(&mut hasher);
                    entry.content.as_ref().hash(&mut hasher);
                }
                self.inventory.spellings.hash(&mut hasher);
                for slot in &self.inventory.slots {
                    (slot.symbol, slot.owner, slot.name).hash(&mut hasher);
                }
                hasher.finish()
            };
            (u128::from(half(1)) << 64) | u128::from(half(2))
        })
    }
}

thread_local! {
    /// Whether the test contributors state a digest of their rows (`ContributorSource::stored_digest`).
    static STATE_DIGESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// xorshift: deterministic, no dependency.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }
}

fn spelled(inventory: &mut LinkInventory, text: &str) -> SymbolId {
    let id = SymbolId::of(text);
    inventory.spellings.push((id, Arc::from(text.as_bytes())));
    id
}
fn string(inventory: &mut LinkInventory, text: &str) -> Key {
    let id = spelled(inventory, text);
    inventory.entries.push(Entry {
        key: Key::String(id),
        content: Arc::<[u8]>::from(text.as_bytes()).into(),
    });
    Key::String(id)
}

/// One unit: a method `/t{owner}/p{name}` with `body` content, some strings, maybe an argument-source helper.
#[derive(Clone)]
struct Unit {
    owner: u32,
    name: u32,
    body: u32,
    strings: Vec<u32>,
    helper: bool,
    static_var: bool,
}
impl Unit {
    fn key(&self) -> Key {
        Key::Proc {
            owner: SymbolId::of(&format!("/t{}", self.owner)),
            name: SymbolId::of(&format!("p{}", self.name)),
            occurrence: 0,
        }
    }
    fn source(&self) -> Arc<dyn ContributorSource> {
        let mut inventory = LinkInventory::default();
        let owner = spelled(&mut inventory, &format!("/t{}", self.owner));
        let name = spelled(&mut inventory, &format!("p{}", self.name));
        for text in &self.strings {
            string(&mut inventory, &format!("s{text}"));
        }
        inventory.entries.push(Entry {
            key: self.key(),
            content: format!("body {}", self.body).into_bytes().into(),
        });
        if self.helper {
            inventory.entries.push(Entry {
                key: Key::ArgumentSource {
                    owner,
                    name,
                    verb: false,
                    occurrence: 0,
                    argument: 0,
                },
                content: b"helper".to_vec().into(),
            });
        }
        if self.static_var {
            // A slot alias onto a base variable.
            let slot = spelled(&mut inventory, &format!("slot{}", self.name % 3));
            let var_owner = spelled(&mut inventory, "/t0");
            let var_name = spelled(&mut inventory, &format!("v{}", self.name % 3));
            inventory.slots.push(SlotAlias {
                symbol: slot,
                owner: var_owner,
                name: var_name,
            });
        }
        Arc::new(Rows { inventory, sliced: self.name % 2 == 0 })
    }
}

/// The base: engine strings pinned under a prefix, types in a supplied order, variables.
#[derive(Clone)]
struct Base {
    types: Vec<u32>,
    variables: Vec<u32>,
    engine_strings: u32,
    fields: Vec<u32>,
}
impl Base {
    fn source(&self) -> (Arc<dyn ContributorSource>, Vec<(Key, u32)>, Vec<Key>, Vec<Key>) {
        let mut inventory = LinkInventory::default();
        let mut fixed = Vec::new();
        for n in 0..self.engine_strings {
            fixed.push((string(&mut inventory, &format!("engine{n}")), n));
        }
        let mut type_order = Vec::new();
        for n in &self.types {
            let id = spelled(&mut inventory, &format!("/t{n}"));
            inventory.entries.push(Entry {
                key: Key::Type(id),
                content: Arc::<[u8]>::from(&[][..]).into(),
            });
            type_order.push(Key::Type(id));
        }
        let owner = spelled(&mut inventory, "/t0");
        for n in &self.variables {
            let name = spelled(&mut inventory, &format!("v{n}"));
            inventory.entries.push(Entry {
                key: Key::Variable { owner, name },
                content: Arc::<[u8]>::from(&[][..]).into(),
            });
        }
        let mut leads = Vec::new();
        for n in &self.fields {
            leads.push(string(&mut inventory, &format!("s{n}")));
        }
        (Arc::new(Rows { inventory, sliced: true }), fixed, type_order, leads)
    }
}

struct World {
    base: Base,
    units: Vec<Unit>,
}
impl World {
    fn input(&self) -> SessionInput {
        let (base, fixed, type_order, leads) = self.base.source();
        let mut contributors = vec![Contributor {
            id: ContributorId::Base(0),
            source: base,
        }];
        let mut roster = Vec::new();
        for unit in &self.units {
            contributors.push(Contributor {
                id: ContributorId::Keyed(unit.key()),
                source: unit.source(),
            });
            roster.push(unit.key());
        }
        SessionInput {
            contributors,
            fixed,
            orders: BTreeMap::from([(Table::Type, type_order)]),
            lead_orders: BTreeMap::from([(Table::Procedure, roster), (Table::String, leads)]),
            reserved_prefixes: BTreeMap::from([(Table::String, self.base.engine_strings)]),
            strip_debug_ops: false,
            workers: 1,
        }
    }
}

/// The full build of `input` (append orders completed the way the compiler completes them).
fn full(input: &SessionInput, previous: Option<&BindingTables>) -> Result<LinkTables, LinkError> {
    let mut inventory = input.full_inventory();
    let fixed: FxHashSet<Key> = input.fixed.iter().map(|(key, _)| *key).collect();
    let mut procedures = input.lead_orders[&Table::Procedure].clone();
    let mut seen: FxHashSet<Key> = procedures.iter().copied().collect();
    let mut strings: Vec<Key> = input.lead_orders[&Table::String]
        .iter()
        .copied()
        .filter(|key| !fixed.contains(key))
        .collect();
    let mut seen_strings: FxHashSet<Key> = strings.iter().copied().collect();
    for entry in inventory.entry_iter() {
        match entry.key {
            Key::ArgumentSource { .. } | Key::Initializer(_) if seen.insert(entry.key) => {
                procedures.push(entry.key)
            }
            Key::String(_) if !fixed.contains(&entry.key) && seen_strings.insert(entry.key) => {
                strings.push(entry.key)
            }
            _ => {}
        }
    }
    inventory.append_orders.insert(Table::Procedure, procedures);
    inventory.append_orders.insert(Table::String, strings);
    LinkTables::build_with_bindings(inventory, previous)
}

fn mutate(world: &mut World, random: &mut Random, next_name: &mut u32) {
    match random.below(10) {
        0 | 1 => {
            // body edit
            if !world.units.is_empty() {
                let at = random.below(world.units.len() as u64) as usize;
                world.units[at].body += 1;
            }
        }
        2 => {
            // string set edit (drops one string, adds another)
            if !world.units.is_empty() {
                let at = random.below(world.units.len() as u64) as usize;
                let unit = &mut world.units[at];
                if !unit.strings.is_empty() && random.below(2) == 0 {
                    unit.strings.remove(random.below(unit.strings.len() as u64) as usize);
                }
                unit.strings.push(random.below(40) as u32);
            }
        }
        3 => {
            // new proc in the middle of the roster
            let at = random.below(world.units.len() as u64 + 1) as usize;
            *next_name += 1;
            world.units.insert(
                at,
                Unit {
                    owner: random.below(4) as u32,
                    name: *next_name,
                    body: 0,
                    strings: vec![random.below(40) as u32],
                    helper: random.below(3) == 0,
                    static_var: random.below(4) == 0,
                },
            );
        }
        4 => {
            // proc removal
            if world.units.len() > 1 {
                world.units.remove(random.below(world.units.len() as u64) as usize);
            }
        }
        5 => {
            // type added in the middle of the class order, or removed
            let types = &mut world.base.types;
            if random.below(3) == 0 && types.len() > 3 {
                // order changed, no key added or removed (a reparent): slots stay, positions move
                let a = 1 + random.below(types.len() as u64 - 1) as usize;
                let b = 1 + random.below(types.len() as u64 - 1) as usize;
                types.swap(a, b);
            } else if random.below(2) == 0 || types.len() < 3 {
                let at = random.below(types.len() as u64 + 1) as usize;
                let fresh = 100 + random.below(1000) as u32;
                if !types.contains(&fresh) {
                    types.insert(at, fresh);
                }
            } else {
                let at = 1 + random.below(types.len() as u64 - 1) as usize;
                if types[at] >= 4 {
                    types.remove(at);
                }
            }
        }
        6 => {
            // variable added or removed (v0..v2 stay: slots target them)
            let variables = &mut world.base.variables;
            if random.below(2) == 0 {
                let fresh = 3 + random.below(30) as u32;
                if !variables.contains(&fresh) {
                    variables.push(fresh);
                }
            } else if variables.len() > 3 {
                let at = 3 + random.below(variables.len() as u64 - 3) as usize;
                variables.remove(at);
            }
        }
        7 => {
            // field-name registration added or removed
            let fields = &mut world.base.fields;
            if random.below(2) == 0 {
                fields.push(random.below(40) as u32);
                fields.dedup();
            } else if !fields.is_empty() {
                fields.remove(random.below(fields.len() as u64) as usize);
            }
        }
        8 => {
            // helper toggled
            if !world.units.is_empty() {
                let at = random.below(world.units.len() as u64) as usize;
                world.units[at].helper ^= true;
            }
        }
        _ => {
            // procedures reordered (the roster is the declaration order)
            if world.units.len() > 2 {
                let a = random.below(world.units.len() as u64) as usize;
                let b = random.below(world.units.len() as u64) as usize;
                world.units.swap(a, b);
            }
        }
    }
}

fn session_step(session: &mut LinkSession, input: &SessionInput) -> (LinkTables, bool) {
    if session.contributor_count() == 0 {
        let (rebuilt, tables, _) = session.rebuild(input).unwrap();
        *session = rebuilt;
        return (tables, true);
    }
    let before = session.clone();
    match session.apply(input) {
        Ok((tables, _)) => (tables, false),
        Err(Decline::NeedsRebuild(_)) => {
            let (rebuilt, tables, _) = before.rebuild(input).unwrap();
            *session = rebuilt;
            (tables, true)
        }
        Err(Decline::Error(error)) => panic!("valid inputs refused: {error:?}"),
    }
}

#[test]
fn random_contributor_sequences_number_exactly_like_the_full_build_with_previous_bindings() {
    for seed in 1..=12u64 {
        let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
        let mut next_name = 0;
        let mut world = World {
            base: Base {
                types: (0..8).collect(),
                variables: (0..6).collect(),
                engine_strings: 5,
                fields: vec![1, 2, 3],
            },
            units: Vec::new(),
        };
        for _ in 0..12 {
            mutate(&mut world, &mut Random(random.next() | 1), &mut next_name);
            next_name += 1;
            world.units.push(Unit {
                owner: (next_name % 4),
                name: next_name,
                body: 0,
                strings: vec![next_name % 40, (next_name * 7) % 40],
                helper: next_name % 3 == 0,
                static_var: next_name % 5 == 0,
            });
        }
        let mut session = LinkSession::seeded(None);
        let mut previous: Option<BindingTables> = None;
        let mut deltas = 0;
        for step in 0..60 {
            let input = world.input();
            let reference = full(&input, previous.as_ref()).unwrap();
            let (tables, rebuilt) = session_step(&mut session, &input);
            deltas += usize::from(!rebuilt);
            let mismatches = compare(&tables, &reference, 20);
            assert!(mismatches.is_empty(), "seed {seed} step {step}: {mismatches:#?}");
            for (key, index) in tables.iter_assignments() {
                assert!(!is_reserved_table_index(key.table(), index), "{key:?} at reserved {index}");
            }
            // Every class slot's position is its place in the supplied class order.
            for (position, key) in input.orders[&Table::Type].iter().enumerate() {
                let slot = tables.index(*key).unwrap();
                assert_eq!(tables.class_position(slot), position as u32, "seed {seed} step {step}: {key:?}");
            }
            if let Some(delta) = tables.delta().filter(|delta| !delta.full) {
                // A class slot moves only to fill the slot of a class that left (swap-remove), never for the order.
                let class_moved = delta.moved.iter().any(|(key, _, _)| key.table() == Table::Type);
                let class_left = delta.removed.iter().any(|(key, _)| key.table() == Table::Type);
                assert!(!class_moved || class_left, "seed {seed} step {step}: a class slot moved for the order");
            }
            // Rollback: a request that changes everything and is undone leaves the session as it was.
            if step % 7 == 3 {
                let snapshot = session.clone();
                let mut other = World {
                    base: world.base.clone(),
                    units: world.units.clone(),
                };
                for _ in 0..3 {
                    mutate(&mut other, &mut random, &mut next_name);
                }
                let _ = session_step(&mut session, &other.input());
                session = snapshot;
                let again = full(&input, previous.as_ref()).unwrap();
                assert!(compare(&tables, &again, 1).is_empty());
            }
            previous = Some(tables.binding_tables());
            mutate(&mut world, &mut random, &mut next_name);
        }
        assert!(deltas > 30, "seed {seed}: only {deltas} steps took the delta path");
    }
    // Removals were numbered from the removed rows (`carry_removed`), not only by the general path.
    assert!(super::session::REMOVED_BY_DELTA.load(std::sync::atomic::Ordering::Relaxed) > 0);
}

#[test]
fn rollback_restores_the_state_exactly() {
    let world = World {
        base: Base {
            types: (0..4).collect(),
            variables: (0..4).collect(),
            engine_strings: 3,
            fields: vec![1],
        },
        units: (1..6)
            .map(|name| Unit {
                owner: name % 2,
                name,
                body: 0,
                strings: vec![name, name + 1],
                helper: name == 2,
                static_var: name == 3,
            })
            .collect(),
    };
    let mut session = LinkSession::seeded(None);
    let input = world.input();
    let (first, _) = session_step(&mut session, &input);
    let snapshot = session.clone();
    let mut changed = World {
        base: world.base.clone(),
        units: world.units.clone(),
    };
    changed.units.remove(1);
    changed.units[0].strings = vec![30];
    changed.base.types.insert(1, 77);
    let (second, rebuilt) = session_step(&mut session, &changed.input());
    assert!(!rebuilt);
    assert!(!compare(&second, &first, 1).is_empty());
    session = snapshot;
    // The same request again: no change at all, the same bindings.
    let (again, _) = session_step(&mut session, &world.input());
    assert!(compare(&again, &first, 10).is_empty());
    let delta = again.delta().unwrap();
    assert!(delta.same_bindings(), "{delta:?}");
    assert!(again.binding_tables().same_owner(&first.binding_tables()));
}

#[test]
fn a_body_edit_is_a_content_change_with_the_same_bindings() {
    let mut world = World {
        base: Base {
            types: (0..3).collect(),
            variables: (0..3).collect(),
            engine_strings: 2,
            fields: vec![],
        },
        units: (1..4)
            .map(|name| Unit {
                owner: 0,
                name,
                body: 0,
                strings: vec![name],
                helper: false,
                static_var: false,
            })
            .collect(),
    };
    let mut session = LinkSession::seeded(None);
    let (first, _) = session_step(&mut session, &world.input());
    world.units[1].body = 9;
    let (second, rebuilt) = session_step(&mut session, &world.input());
    assert!(!rebuilt);
    let delta = second.delta().unwrap();
    assert!(delta.same_bindings());
    assert_eq!(delta.content_changed, vec![world.units[1].key()]);
    assert_eq!(delta.dirty, vec![ContributorId::Keyed(world.units[1].key())]);
    assert!(second.binding_tables().same_owner(&first.binding_tables()));
    // A string dropped by its only user leaves; the highest string moves into its index.
    world.units[0].strings.clear();
    let (third, _) = session_step(&mut session, &world.input());
    let delta = third.delta().unwrap();
    assert_eq!(delta.removed.len(), 1);
    assert!(delta.moved.len() <= 1);
    let reference = full(&world.input(), Some(&second.binding_tables())).unwrap();
    assert!(compare(&third, &reference, 10).is_empty());
    // Images bound against the second bindings carry through this delta unless an answer is a moved or removed index.
    assert!(delta.relative_to(&second.binding_tables()));
    assert!(!delta.relative_to(&first.binding_tables()) || first.binding_tables().same_owner(&second.binding_tables()));
    let (_, gone) = delta.removed[0];
    assert!(delta.invalidates(&[gone]));
    for (_, old, _) in &delta.moved {
        assert!(delta.invalidates(&[*old]));
    }
    let untouched: Vec<u32> = third
        .binding_tables()
        .iter()
        .map(|(_, index)| *index)
        .filter(|index| *index != gone && !delta.moved.iter().any(|(_, old, _)| old == index))
        .collect();
    assert!(!untouched.is_empty());
    assert!(!delta.invalidates(&untouched));
    // A rebuild is relative to the same previous bindings and reports what moved from them.
    let (_, rebuilt_tables, rebuilt) = session.rebuild(&world.input()).unwrap();
    assert!(rebuilt.full && rebuilt.relative_to(&third.binding_tables()));
    assert!(rebuilt.moved.is_empty() && rebuilt.removed.is_empty() && !rebuilt.slots_changed);
    assert!(compare(&rebuilt_tables, &third, 10).is_empty());
}

#[test]
fn invalid_inputs_are_refused_for_the_full_build_to_report() {
    let world = World {
        base: Base {
            types: (0..2).collect(),
            variables: (0..3).collect(),
            engine_strings: 1,
            fields: vec![],
        },
        units: vec![Unit {
            owner: 0,
            name: 1,
            body: 0,
            strings: vec![1],
            helper: false,
            static_var: false,
        }],
    };
    let mut session = LinkSession::seeded(None);
    session_step(&mut session, &world.input());
    let mut input = world.input();
    // A second contributor gives the same string other bytes.
    let mut colliding = LinkInventory::default();
    let id = spelled(&mut colliding, "s1");
    colliding.entries.push(Entry {
        key: Key::String(id),
        content: b"other".to_vec().into(),
    });
    input.contributors.push(Contributor {
        id: ContributorId::Base(1),
        source: Arc::new(Rows { inventory: colliding, sliced: false }),
    });
    assert!(matches!(
        session.clone().apply(&input),
        Err(Decline::Error(LinkError::ContentCollision(_)))
    ));
    assert!(matches!(full(&input, None), Err(LinkError::ContentCollision(_))));
}

#[test]
fn contributors_passed_back_by_position_classify_like_the_full_walk() {
    let mut world = World {
        base: Base {
            types: (0..3).collect(),
            variables: (0..3).collect(),
            engine_strings: 2,
            fields: vec![1],
        },
        units: (1..6)
            .map(|name| Unit {
                owner: name % 2,
                name,
                body: 0,
                strings: vec![name, name + 3],
                helper: name == 2,
                static_var: name == 4,
            })
            .collect(),
    };
    let mut session = LinkSession::seeded(None);
    let input = world.input();
    let (first, _) = session_step(&mut session, &input);
    // The very same allocations again: every contributor is clean by position, nothing changes.
    let (again, rebuilt) = session_step(&mut session, &input);
    assert!(!rebuilt);
    let delta = again.delta().unwrap();
    assert!(delta.same_bindings() && delta.dirty.is_empty(), "{delta:?}");
    assert_eq!(delta.clean, input.contributors.len());
    assert!(compare(&again, &first, 10).is_empty());
    // One body edit among held allocations: only that contributor is dirty.
    world.units[2].body = 5;
    let mut edited = copy(&input);
    edited.contributors[3].source = world.units[2].source();
    let previous = again.binding_tables();
    let (third, rebuilt) = session_step(&mut session, &edited);
    assert!(!rebuilt);
    let delta = third.delta().unwrap();
    assert_eq!(delta.dirty, vec![ContributorId::Keyed(world.units[2].key())]);
    assert!(compare(&third, &full(&edited, Some(&previous)).unwrap(), 10).is_empty());
    // Held allocations at other positions (a reorder): the positional walk is redone in full and still matches.
    let mut moved = copy(&edited);
    moved.contributors.swap(1, 4);
    let roster = moved.lead_orders.get_mut(&Table::Procedure).unwrap();
    roster.swap(0, 3);
    let previous = third.binding_tables();
    let (fourth, rebuilt) = session_step(&mut session, &moved);
    assert!(!rebuilt);
    assert!(compare(&fourth, &full(&moved, Some(&previous)).unwrap(), 10).is_empty());
    // A held contributor named twice is refused, positional or not.
    let mut twice = copy(&moved);
    let duplicate = twice.contributors[2].clone();
    twice.contributors.push(duplicate);
    assert!(matches!(session.clone().apply(&twice), Err(Decline::NeedsRebuild(_))));
    // Named twice with the second one first (looked up, then met by the cursor).
    let mut twice = copy(&moved);
    let duplicate = twice.contributors[4].clone();
    twice.contributors.insert(1, duplicate);
    assert!(matches!(session.clone().apply(&twice), Err(Decline::NeedsRebuild(_))));
    // A contributor removed from the middle: the held ones after it shift, are met by the aligned cursor and stay clean;
    // the removed one is the only change.
    let mut shorter = copy(&moved);
    let gone = shorter.contributors.remove(2);
    let ContributorId::Keyed(gone_key) = gone.id else { panic!("a unit") };
    shorter.lead_orders.get_mut(&Table::Procedure).unwrap().retain(|key| *key != gone_key);
    let previous = fourth.binding_tables();
    let (fifth, rebuilt) = session_step(&mut session, &shorter);
    assert!(!rebuilt);
    let delta = fifth.delta().unwrap();
    assert_eq!(delta.removed_contributors, vec![gone.id]);
    assert!(delta.dirty.is_empty(), "{delta:?}");
    assert_eq!(delta.clean, shorter.contributors.len());
    assert!(compare(&fifth, &full(&shorter, Some(&previous)).unwrap(), 10).is_empty());
    // A contributor inserted in the middle: only it is dirty.
    let mut longer = copy(&shorter);
    let unit = Unit { owner: 1, name: 40, body: 0, strings: vec![7], helper: false, static_var: false };
    longer.contributors.insert(2, Contributor { id: ContributorId::Keyed(unit.key()), source: unit.source() });
    longer.lead_orders.get_mut(&Table::Procedure).unwrap().push(unit.key());
    let previous = fifth.binding_tables();
    let (sixth, rebuilt) = session_step(&mut session, &longer);
    assert!(!rebuilt);
    let delta = sixth.delta().unwrap();
    assert_eq!(delta.dirty, vec![ContributorId::Keyed(unit.key())]);
    assert!(delta.removed_contributors.is_empty());
    assert!(compare(&sixth, &full(&longer, Some(&previous)).unwrap(), 10).is_empty());
}

fn copy(input: &SessionInput) -> SessionInput {
    SessionInput {
        contributors: input.contributors.clone(),
        fixed: input.fixed.clone(),
        orders: input.orders.clone(),
        lead_orders: input.lead_orders.clone(),
        reserved_prefixes: input.reserved_prefixes.clone(),
        strip_debug_ops: input.strip_debug_ops,
        workers: input.workers,
    }
}

#[test]
fn rows_added_on_several_threads_number_like_rows_added_in_turn() {
    for seed in 1..=8u64 {
        let mut random = Random(0x51_7cc1_b727_220a ^ seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
        let mut next_name = 0;
        let mut world = World {
            base: Base {
                types: (0..8).collect(),
                variables: (0..6).collect(),
                engine_strings: 5,
                fields: vec![1, 2, 3],
            },
            units: Vec::new(),
        };
        for _ in 0..40 {
            mutate(&mut world, &mut Random(random.next() | 1), &mut next_name);
            next_name += 1;
            world.units.push(Unit {
                owner: (next_name % 4),
                name: next_name,
                body: 0,
                strings: vec![next_name % 40, (next_name * 7) % 40],
                helper: next_name % 3 == 0,
                static_var: next_name % 5 == 0,
            });
        }
        let mut previous: Option<BindingTables> = None;
        let mut serial = LinkSession::seeded(None);
        let mut parallel = LinkSession::seeded(None);
        for step in 0..6 {
            let one = world.input();
            let mut several = copy(&one);
            several.workers = 3;
            // A new session seeded with the previous bindings: every contributor's rows are added at once.
            let (fresh_serial, a, _) = LinkSession::seeded(previous.as_ref()).rebuild(&one).unwrap();
            let (fresh_parallel, b, _) = LinkSession::seeded(previous.as_ref()).rebuild(&several).unwrap();
            assert!(compare(&a, &b, 20).is_empty(), "seed {seed} step {step}: {:#?}", compare(&a, &b, 20));
            assert_eq!(fresh_serial.orphan_strings(), fresh_parallel.orphan_strings());
            // The sessions then take the same deltas.
            let (x, _) = session_step(&mut serial, &one);
            let (y, _) = session_step(&mut parallel, &several);
            assert!(compare(&x, &y, 20).is_empty(), "seed {seed} step {step}: {:#?}", compare(&x, &y, 20));
            previous = Some(b.binding_tables());
            mutate(&mut world, &mut random, &mut next_name);
        }
    }
}

/// A new process reads back the session the previous one stored (`to_parts`, `from_parts`), and its requests number exactly
/// like the session that was never stored: contributors that state a digest are clean without a row walk, the others are
/// diffed against their stored rows.
#[test]
fn a_session_read_back_from_its_parts_numbers_like_the_session_never_stored() {
    for (seed, digests) in [(3u64, true), (5, false), (8, true), (13, false)] {
        STATE_DIGESTS.with(|on| on.set(digests));
        let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
        let mut next_name = 0;
        let mut world = World {
            base: Base { types: (0..8).collect(), variables: (0..6).collect(), engine_strings: 5, fields: vec![1, 2, 3] },
            units: Vec::new(),
        };
        for _ in 0..12 {
            next_name += 1;
            world.units.push(Unit {
                owner: next_name % 4,
                name: next_name,
                body: 0,
                strings: vec![next_name % 40, (next_name * 7) % 40],
                helper: next_name % 3 == 0,
                static_var: next_name % 5 == 0,
            });
        }
        let mut live = LinkSession::seeded(None);
        let mut restored = LinkSession::seeded(None);
        let mut restores = 0;
        for step in 0..40 {
            let input = world.input();
            let (expected, _) = session_step(&mut live, &input);
            let restore = step % 5 == 2;
            if restore {
                let parts = restored.to_parts().expect("a state a request left whole");
                restored = LinkSession::from_parts(parts.clone()).expect("its own parts read back");
                assert_eq!(restored.to_parts().as_ref(), Some(&parts), "seed {seed} step {step}: parts differ after a read");
                restores += 1;
            }
            let (tables, rebuilt) = session_step(&mut restored, &input);
            let mismatches = compare(&tables, &expected, 20);
            assert!(mismatches.is_empty(), "seed {seed} step {step}: {mismatches:#?}");
            if restore && !rebuilt {
                let delta = tables.delta().expect("a delta");
                if digests {
                    assert!(delta.clean > 0, "seed {seed} step {step}: no stored contributor was clean by its digest");
                } else {
                    assert_eq!(delta.clean, 0, "seed {seed} step {step}: a contributor without a digest was clean");
                }
            }
            mutate(&mut world, &mut random, &mut next_name);
        }
        assert_eq!(restores, 8);
    }
    STATE_DIGESTS.with(|on| on.set(false));
}

/// Damaged parts are refused, never installed.
#[test]
fn parts_that_disagree_with_their_rows_are_refused() {
    let mut world = World {
        base: Base { types: (0..3).collect(), variables: (0..3).collect(), engine_strings: 2, fields: vec![1] },
        units: Vec::new(),
    };
    for name in 1..6 {
        world.units.push(Unit { owner: name % 2, name, body: 0, strings: vec![name], helper: false, static_var: true });
    }
    let mut session = LinkSession::seeded(None);
    session_step(&mut session, &world.input());
    let parts = session.to_parts().unwrap();
    assert_eq!(LinkSession::from_parts(parts.clone()).unwrap().to_parts().unwrap(), parts);
    let mut unused = parts.clone();
    unused.spelling_refs[0] = 0;
    for contributor in &mut unused.contributors {
        contributor.spellings.retain(|at| *at != 0);
    }
    assert!(LinkSession::from_parts(unused).is_err(), "unused spelling");
    let mut orphan = parts.clone();
    for contributor in &mut orphan.contributors {
        contributor.slots.clear();
    }
    assert!(LinkSession::from_parts(orphan).is_err(), "slot without contributor rows");
    let mut wrong = parts.clone();
    let slot = wrong.contributors.iter_mut().flat_map(|c| &mut c.slots).next().unwrap();
    slot.2 = slot.1;
    assert!(LinkSession::from_parts(wrong).is_err(), "slot with a different target");
    let mut duplicate = parts.clone();
    duplicate.slots.push(duplicate.slots[0]);
    assert!(LinkSession::from_parts(duplicate).is_err(), "duplicate slot");
    let mut targets = parts.clone();
    targets.slot_targets[0].1 += 1;
    assert!(LinkSession::from_parts(targets).is_err(), "incorrect slot target count");
    let mut lingering = parts.clone();
    lingering.slot_targets.push(((parts.slots[0].0, parts.slots[0].0), 0));
    assert!(LinkSession::from_parts(lingering).is_ok(), "unused targets may linger at zero");
    let mut counted = parts.clone();
    let at = counted.refs.iter().position(|refs| *refs != u32::MAX).unwrap();
    counted.refs[at] += 1;
    assert!(LinkSession::from_parts(counted).is_err(), "a count the rows do not make");
    let mut low = parts.clone();
    low.refs[at] = 0;
    assert!(LinkSession::from_parts(low).is_err(), "zero count on a held key");
    let mut extra = parts.clone();
    extra.contributors[0].entries.push(at as u32);
    assert!(LinkSession::from_parts(extra).is_err(), "an extra row underflows its count");
    let mut bad_spelling = parts.clone();
    bad_spelling.spelling_refs[0] += 1;
    assert!(LinkSession::from_parts(bad_spelling).is_err(), "a missing spelling reference");
    let mut short = parts.clone();
    short.content.pop();
    assert!(LinkSession::from_parts(short).is_err(), "a truncated content blob");
    let mut spelled = parts.clone();
    if let Some(byte) = spelled.spelling_bytes.first_mut() {
        *byte ^= 1;
    }
    assert!(LinkSession::from_parts(spelled).is_err(), "a spelling that does not spell its id");
    let mut unsorted = parts;
    unsorted.keys.swap(0, 1);
    assert!(LinkSession::from_parts(unsorted).is_err(), "keys out of order");
}

#[test]
fn borrowed_and_replayed_contributors_store_and_digest_identically() {
    let mut world = World {
        base: Base { types: (0..3).collect(), variables: (0..3).collect(), engine_strings: 2, fields: vec![1] },
        units: vec![],
    };
    for name in 1..64 {
        world.units.push(Unit { owner: name % 2, name, body: name, strings: vec![1, name, 1], helper: true, static_var: true });
    }
    let mut input = world.input();
    let mut session = LinkSession::seeded(None);
    session_step(&mut session, &input);
    let expected = session.to_parts().unwrap();
    for contributor in &mut input.contributors {
        let mut inventory = LinkInventory::default();
        contributor.source.rows(&mut inventory);
        let reversed = Rows { inventory, sliced: contributor.source.row_slices().is_none() };
        assert_eq!(rows_digest(contributor.source.as_ref()), rows_digest(&reversed));
        contributor.source = Arc::new(reversed);
    }
    let mut other = LinkSession::seeded(None);
    session_step(&mut other, &input);
    assert_eq!(other.to_parts().unwrap(), expected);
    let restored = LinkSession::from_parts(expected.clone()).unwrap();
    assert_eq!(restored.to_parts().unwrap(), expected);
    assert_eq!(restored.refs, session.refs);
    assert_eq!(restored.indexes, session.indexes);
    assert_eq!(restored.content, session.content);
}

#[test]
fn an_idle_save_can_yield_even_with_an_empty_session() {
    let session = LinkSession::seeded(None);
    assert!(session.to_parts_until(&|| true).is_none());
}

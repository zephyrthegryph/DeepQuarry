//! Stable-roster invalidation scheduling; semantic inheritance stays in one core.
//!
//! Full construction and retained updates call the same inheritance resolver.
use crate::declaration_contributions::{DeclarationKey, KeyedDeclarations};
use crate::{DefinitionMode, MemberId, MemberKind, SemanticTree, Skeleton, Target};
use dm_ir::SymbolId;
use std::collections::HashMap;
use std::sync::Arc;
#[path = "metadata_structural.rs"]
mod structural;
pub(crate) use structural::StructuralMetadata;
#[path = "metadata_adjacency.rs"]
mod adjacency;
#[path = "metadata_splice.rs"]
pub(crate) mod splice;
#[path = "metadata_stable_graph.rs"]
mod stable_graph;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Type {
        path: SymbolId,
        parent: Option<SymbolId>,
    },
    Member {
        owner: SymbolId,
        name: SymbolId,
        kind: MemberKind,
        mode: DefinitionMode,
    },
}
fn key_order(key: DeclarationKey) -> (u64, u8, u64, u8, u32) {
    use crate::declaration_contributions::DeclarationFamily;
    let (family, name, kind) = match key.family {
        DeclarationFamily::Type => (0, 0, 0),
        DeclarationFamily::Member { name, kind } => (
            1,
            name.bits(),
            match kind {
                MemberKind::Var => 0,
                MemberKind::Proc => 1,
                MemberKind::Verb => 2,
            },
        ),
    };
    (key.owner.bits(), family, name, kind, key.occurrence)
}
fn shape(skeleton: &Skeleton) -> Shape {
    match skeleton {
        Skeleton::Type {
            path,
            explicit_parent,
        } => Shape::Type {
            path: *path,
            parent: *explicit_parent,
        },
        Skeleton::Member {
            owner,
            name,
            kind,
            mode,
            ..
        } => Shape::Member {
            owner: *owner,
            name: *name,
            kind: *kind,
            mode: *mode,
        },
    }
}
/// Issued only from a successfully constructed tree and its exact authored roster.
/// Array IDs may be retained ONLY while this structural roster remains exact.
pub(crate) struct MetadataDependencies {
    roster: Vec<Shape>,
    members_at_declaration: Vec<Option<usize>>,
    nodes: Vec<DependencyNode>,
    projection: Vec<usize>,
    /// Node index of each member slot (`u32::MAX` for none).
    by_slot: Vec<u32>,
}
struct DependencyNode {
    key: DeclarationKey,
    member: MemberId,
    // Stable source keys, never historical dense output/member coordinates.
    dependants: Option<Arc<Vec<DeclarationKey>>>,
}
impl MetadataDependencies {
    pub(crate) fn visit_storage(&self, mut visit: impl FnMut(usize, usize, usize)) {
        fn vector<T>(values: &Vec<T>, visit: &mut impl FnMut(usize, usize, usize)) {
            visit(
                values.as_ptr() as usize,
                values.len().saturating_mul(std::mem::size_of::<T>()),
                values.capacity().saturating_mul(std::mem::size_of::<T>()),
            );
        }
        // All shape fields are scalar; an added owned field must update this audit.
        for value in &self.roster {
            match value {
                Shape::Type { path: _, parent: _ }
                | Shape::Member {
                    owner: _,
                    name: _,
                    kind: _,
                    mode: _,
                } => (),
            }
        }
        vector(&self.roster, &mut visit);
        vector(&self.members_at_declaration, &mut visit);
        vector(&self.nodes, &mut visit);
        vector(&self.projection, &mut visit);
        vector(&self.by_slot, &mut visit);
    }
    pub(crate) fn capture(tree: &SemanticTree, declarations: &KeyedDeclarations) -> Option<Self> {
        Self::capture_current(tree, declarations, None)
    }
    fn capture_current(
        tree: &SemanticTree,
        declarations: &KeyedDeclarations,
        previous: Option<(&Self, &std::collections::BTreeSet<DeclarationKey>)>,
    ) -> Option<Self> {
        if tree.declarations().len() != declarations.len() {
            return None;
        }
        let mut members_at_declaration = Vec::with_capacity(declarations.len());
        let mut nodes = Vec::with_capacity(tree.members.len());
        let mut keys = vec![None; tree.members.len()];
        for (row, target) in declarations.ordered().zip(tree.declarations()) {
            match (&row.skeleton, target) {
                (Skeleton::Type { .. }, Target::Type(_)) => members_at_declaration.push(None),
                (Skeleton::Member { .. }, Target::Member(id)) => {
                    if keys[id.index()].replace(row.key).is_some() {
                        return None;
                    }
                    members_at_declaration.push(Some(nodes.len()));
                    nodes.push(DependencyNode {
                        key: row.key,
                        member: *id,
                        dependants: None,
                    });
                }
                _ => return None,
            }
        }
        // A freed slot (a member a stable splice removed) has no key; every declared one has one.
        let projection: HashMap<_, _> = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.key, index))
            .collect();
        if projection.len() != nodes.len() {
            return None;
        }
        if let Some((previous, changed)) = previous {
            adjacency::bind(tree, &keys, &projection, &mut nodes, previous, changed)?;
        } else {
            // Dependants in declaration order.
            for (id, member) in tree.members_in_order() {
                if let Some(previous) = member.previous {
                    let edges = nodes[*projection.get(keys.get(previous.index())?.as_ref()?)?]
                        .dependants
                        .get_or_insert_with(|| Arc::new(Vec::new()));
                    Arc::make_mut(edges).push((*keys.get(id.index())?)?);
                }
            }
        }
        let mut stable_projection: Vec<_> = (0..nodes.len()).collect();
        stable_projection.sort_unstable_by_key(|&index| key_order(nodes[index].key));
        let mut by_slot = vec![u32::MAX; tree.members.len()];
        for (index, node) in nodes.iter().enumerate() {
            by_slot[node.member.index()] = index as u32;
        }
        Some(Self {
            roster: declarations.skeletons().map(shape).collect(),
            members_at_declaration,
            nodes,
            projection: stable_projection,
            by_slot,
        })
    }
    pub(crate) fn visit_edges(&self, mut visit: impl FnMut(&Arc<Vec<DeclarationKey>>)) {
        for node in &self.nodes {
            if let Some(edges) = &node.dependants {
                visit(edges);
            }
        }
    }
    /// Reissue every dense member mapping from the current validated tree. Only
    /// exact CURRENT stable-key adjacency permits sharing a predecessor owner.
    /// Structural semantic resolution remains the common full constructor.
    pub(crate) fn capture_rebased(
        tree: &SemanticTree,
        declarations: &KeyedDeclarations,
        previous: Option<(&Self, &KeyedDeclarations)>,
    ) -> Option<Self> {
        let Some((old, old_declarations)) = previous else {
            return Self::capture(tree, declarations);
        };
        let delta = declarations.delta_since(old_declarations);
        let changed = delta.changes.iter().map(|change| change.key).collect();
        Self::capture_current(tree, declarations, Some((old, &changed)))
    }

    fn slot(&self, key: DeclarationKey) -> Option<usize> {
        let order = key_order(key);
        let index = self
            .projection
            .binary_search_by_key(&order, |&index| key_order(self.nodes[index].key))
            .ok()?;
        Some(self.projection[index])
    }
    /// Exact shape/ordering equality authorizes retaining arena IDs. Return dirty
    /// members in existing inheritance order, including reopened/inherited links.
    pub(crate) fn changed<'a, 'b>(
        &self,
        previous: impl ExactSizeIterator<Item = &'a Skeleton> + Clone,
        current: impl ExactSizeIterator<Item = &'b Skeleton> + Clone,
    ) -> Option<Vec<MemberId>> {
        if previous.len() != self.roster.len()
            || current.len() != self.roster.len()
            || previous.clone().map(shape).ne(self.roster.iter().copied())
            || current.clone().map(shape).ne(self.roster.iter().copied())
        {
            return None;
        }
        let mut dirty = vec![false; self.nodes.len()];
        let mut queue = Vec::new();
        for (index, (old, new)) in previous.zip(current).enumerate() {
            if old != new {
                let slot = self.members_at_declaration[index]?;
                if !dirty[slot] {
                    dirty[slot] = true;
                    queue.push(slot);
                }
            }
        }
        let mut next = 0;
        while let Some(&id) = queue.get(next) {
            next += 1;
            for child in self.nodes[id].dependants.as_deref().into_iter().flatten() {
                let child = self.slot(*child)?;
                if !dirty[child] {
                    dirty[child] = true;
                    queue.push(child);
                }
            }
        }
        // The dirty cone in inheritance order (a predecessor before its
        // dependants), from its own edges: work proportional to the cone.
        let mut indegree: HashMap<usize, u32> = queue.iter().map(|&node| (node, 0)).collect();
        for &node in &queue {
            for child in self.nodes[node].dependants.as_deref().into_iter().flatten() {
                *indegree.get_mut(&self.slot(*child)?)? += 1;
            }
        }
        let mut ready: Vec<usize> = queue.iter().copied().filter(|node| indegree[node] == 0).collect();
        ready.sort_unstable();
        let mut ordered = Vec::with_capacity(queue.len());
        let mut cursor = 0;
        while let Some(&node) = ready.get(cursor) {
            cursor += 1;
            ordered.push(self.nodes[node].member);
            for child in self.nodes[node].dependants.as_deref().into_iter().flatten() {
                let child = self.slot(*child)?;
                let remaining = indegree.get_mut(&child)?;
                *remaining -= 1;
                if *remaining == 0 {
                    ready.push(child);
                }
            }
        }
        (ordered.len() == queue.len()).then_some(ordered)
    }
}

/// The f32 bits of a declaration initializer that is exactly one numeric
/// literal token (decimal or `0x` hexadecimal), after macro expansion.
pub(crate) fn numeric_literal(
    expression: &Option<dm_ir::SymbolicExpression>,
    symbols: &dm_ir::SymbolTable,
) -> Option<u32> {
    let tokens = &expression.as_ref()?.tokens;
    if tokens.len() != 1 {
        return None;
    }
    let text = symbols.text(tokens[0].text)?;
    if !text.bytes().all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b'.' | b'x' | b'X')) {
        return None;
    }
    let value = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()? as f32,
        None => text.parse::<f32>().ok()?,
    };
    value.is_finite().then(|| value.to_bits())
}
/// The default a declaration initializer spells: none, one numeric literal or one plain string literal.
pub(crate) fn default_literal(
    expression: &Option<dm_ir::SymbolicExpression>,
    symbols: &dm_ir::SymbolTable,
) -> Option<crate::DefaultLiteral> {
    if expression.is_none() {
        return Some(crate::DefaultLiteral::Null);
    }
    numeric_literal(expression, symbols)
        .map(crate::DefaultLiteral::Number)
        .or_else(|| plain_text_literal(expression, symbols).map(crate::DefaultLiteral::Text))
}
/// The token symbol of a declaration initializer that is exactly one plain string literal: double quotes, no escape,
/// no `[` interpolation, no quote or line break inside.
pub(crate) fn plain_text_literal(
    expression: &Option<dm_ir::SymbolicExpression>,
    symbols: &dm_ir::SymbolTable,
) -> Option<dm_ir::SymbolId> {
    let tokens = &expression.as_ref()?.tokens;
    let [token] = &tokens[..] else {
        return None;
    };
    if token.kind != dm_syntax::TokenKind::String {
        return None;
    }
    let text = symbols.text(token.text)?;
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.bytes().any(|byte| matches!(byte, b'\\' | b'[' | b'"' | b'\r' | b'\n'))).then_some(token.text)
}
/// Every changed row is a formal var (flags 0 or tmp) whose metadata differs
/// only in its initializer, between none, a numeric literal and a plain string literal.
fn default_edits<'a, 'b>(
    previous: impl ExactSizeIterator<Item = &'a Skeleton>,
    current: impl ExactSizeIterator<Item = &'b Skeleton>,
    previous_symbols: &dm_ir::SymbolTable,
    symbols: &dm_ir::SymbolTable,
) -> Option<Vec<crate::DefaultEdit>> {
    let literal = default_literal;
    let mut edits = Vec::new();
    let trace = std::env::var_os("DMB_DEFAULT_EDIT_TRACE").is_some();
    for (old, new) in previous.zip(current) {
        if old == new {
            continue;
        }
        if trace {
            eprintln!("default edit candidate: {old:?} -> {new:?}");
        }
        let (
            Skeleton::Member { owner, name, kind: MemberKind::Var, mode: DefinitionMode::Declare, metadata: before, .. },
            Skeleton::Member { owner: new_owner, name: new_name, kind: MemberKind::Var, mode: DefinitionMode::Declare, metadata: after, .. },
        ) = (old, new)
        else {
            return None;
        };
        if owner != new_owner || name != new_name || !matches!(after.flags, 0 | 4) {
            return None;
        }
        let old = literal(&before.declared_initializer, previous_symbols)?;
        let new = literal(&after.declared_initializer, symbols)?;
        let strip = |metadata: &crate::MemberMetadata| {
            let mut metadata = metadata.clone();
            metadata.initializer = None;
            metadata.declared_initializer = None;
            metadata.canonical = Arc::from([]);
            metadata
        };
        if strip(before) != strip(after) {
            return None;
        }
        edits.push(crate::DefaultEdit {
            owner: *owner,
            name: *name,
            old,
            new,
        });
    }
    (!edits.is_empty()).then_some(edits)
}
pub(crate) fn resolution_order(
    len: usize,
    previous: impl Fn(usize) -> Option<MemberId>,
) -> Vec<MemberId> {
    dependency_order(len, |index| previous(index).map(MemberId::index))
        .into_iter()
        .map(|index| MemberId(index as u32))
        .collect()
}
/// Shared dependency ordering for validated member and type graphs.
pub(crate) fn dependency_order(
    len: usize,
    previous: impl Fn(usize) -> Option<usize>,
) -> Vec<usize> {
    let mut resolved = vec![false; len];
    let mut order = Vec::with_capacity(len);
    for start in 0..len {
        let mut chain = Vec::new();
        let mut cursor = Some(start);
        while let Some(index) = cursor {
            if resolved[index] {
                break;
            }
            chain.push(index);
            cursor = previous(index);
        }
        for index in chain.into_iter().rev() {
            resolved[index] = true;
            order.push(index);
        }
    }
    order
}
pub(crate) fn apply_opaque_base<M: crate::member_binding::MemberWrite + ?Sized>(
    tree: &SemanticTree,
    members: &mut M,
    index: usize,
) {
    let member = members.member(index);
    if member.definition != DefinitionMode::Override
        || member.previous.is_some()
        || member.kind != MemberKind::Var
    {
        return;
    }
    let mut owner = Some(member.owner);
    while let Some(current) = owner {
        if let Some(opaque) = tree
            .intrinsic_fields
            .get(&(tree.types[current.index()].path, member.name))
        {
            let declared_type = match opaque.declared_type {
                dm_ir::DeclaredTypeKnowledge::Known(path) => Some(path),
                dm_ir::DeclaredTypeKnowledge::Unsupported
                | dm_ir::DeclaredTypeKnowledge::KnownUntyped => None,
            };
            if member.metadata.declared_type == declared_type
                && member.metadata.inherited_opaque.as_ref() == Some(opaque)
            {
                return;
            }
            let mut metadata = member.metadata.as_ref().clone();
            metadata.declared_type = declared_type;
            metadata.inherited_opaque = Some(opaque.clone());
            members.set_metadata(index, Arc::new(metadata));
            return;
        }
        owner = tree.parent(current);
    }
}
pub(crate) fn resolve_metadata<M: crate::member_binding::MemberWrite + ?Sized>(
    tree: &SemanticTree,
    members: &mut M,
    order: &[MemberId],
) {
    for &id in order {
        let i = id.index();
        apply_opaque_base(tree, members, i);
        let member = members.member(i);
        if member.definition == DefinitionMode::Override && member.kind == MemberKind::Var {
            if let Some(previous) = member.previous {
                let inherited = members.member(previous.index()).metadata;
                let current = member.metadata;
                if current.inherited_opaque == inherited.inherited_opaque
                    && current.declared_type == inherited.declared_type
                    && current.list_element_type == inherited.list_element_type
                    && current.flags == inherited.flags
                    && current.array == inherited.array
                    && current.declared_initializer == inherited.declared_initializer
                {
                    continue;
                }
                let mut metadata = current.as_ref().clone();
                metadata.inherited_opaque = inherited.inherited_opaque.clone();
                metadata.declared_type = inherited.declared_type;
                metadata.list_element_type = inherited.list_element_type;
                metadata.flags = inherited.flags;
                metadata.array = inherited.array.clone();
                metadata.declared_initializer = inherited.declared_initializer.clone();
                members.set_metadata(i, Arc::new(metadata));
            }
        }
    }
}
impl MetadataDependencies {
    pub(crate) fn update<'a, 'b>(
        &self,
        previous_tree: &SemanticTree,
        previous: impl ExactSizeIterator<Item = &'a Skeleton> + Clone,
        current: impl ExactSizeIterator<Item = &'b Skeleton> + Clone,
        mut symbols: dm_ir::SymbolTable,
        executor: &dm_exec::BuildExecutor,
    ) -> Option<SemanticTree> {
        let dirty = self.changed(previous.clone(), current.clone())?;
        let mut tree = previous_tree.clone();
        tree.appended_callables = None;
        tree.default_edits = default_edits(previous, current.clone(), &previous_tree.symbols, &symbols).map(|edits| {
            Arc::new(crate::DefaultEdits {
                from_identity: previous_tree.identity,
                edits,
            })
        });
        // Current exact symbol authority replaces old lexical spellings. Keep
        // only implicit parent paths that the full constructor would ensure.
        for node in previous_tree.types() {
            if symbols.text(node.path).is_none() {
                let text = previous_tree.symbols.text(node.path)?;
                if symbols.intern(text).ok()? != node.path {
                    return None;
                }
            }
        }
        tree.symbols = std::sync::Arc::new(symbols);
        // Exact skeleton equality proved by changed() gives an empty cone.
        // Only lexical authority changed: keep the already admitted immutable
        // declaration/member/inventory owners rather than revisit every row.
        if dirty.is_empty() {
            return Some(tree);
        }
        let dirty_set: std::collections::HashSet<_> = dirty.iter().copied().collect();
        let mut members = previous_tree.members.clone();
        for (index, skeleton) in current.enumerate() {
            if let (
                Some(slot),
                Skeleton::Member {
                    metadata, content, ..
                },
            ) = (self.members_at_declaration[index], skeleton)
            {
                let id = self.nodes[slot].member;
                if dirty_set.contains(&id) {
                    // Reset from CURRENT authored metadata before inheritance;
                    // never treat old effective flags/arrays as authored input.
                    members[id.index()].metadata = std::sync::Arc::clone(metadata);
                    members[id.index()].content = *content;
                }
            }
        }
        resolve_metadata(&tree, &mut members, &dirty);
        let names: std::collections::HashSet<_> =
            dirty.iter().map(|id| members[id.index()].name).collect();
        // changed() proved exact owner/name/kind/mode and parent structure.
        // Only procedure-metadata presence can change a source name's index
        // contribution here; defaults/settings/signatures cannot. Inspect the
        // dirty cone, preserving the authenticated immutable global index owner
        // without rebuilding all names for an unrelated value edit.
        let changed_callable_presence = dirty.iter().any(|id| {
            let before = &previous_tree.members[id.index()];
            let after = &members[id.index()];
            matches!(after.kind, MemberKind::Proc | MemberKind::Verb)
                && before.metadata.procedure.is_some() != after.metadata.procedure.is_some()
        });
        tree.members = members;
        if changed_callable_presence {
            tree.refresh_member_callable_names();
        }
        tree.refresh_host_selections(&dirty);
        tree.rebuild_inventory_selectors(&names, executor);
        Some(tree)
    }
}

#[cfg(test)]
#[path = "metadata_stable_key_tests.rs"]
mod stable_key_tests;

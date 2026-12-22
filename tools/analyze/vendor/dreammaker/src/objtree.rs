//! The object tree representation, used as a parsing target.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::mem::size_of;

use get_size::GetSize;
use get_size_derive::GetSize;

use indexmap::IndexMap;
use foldhash::fast::RandomState;

use crate::heap_size_of_index_map;

use super::ast::{
    ProcReturnType, Block, Expression, Ident, Parameter, PathOp, ProcDeclBuilder, ProcDeclKind, ProcFlags,
    VarSuffix, VarType, VarTypeBuilder,
};
use super::constants::Constant;
use super::docs::DocCollection;
use super::{Context, DMError, Location, Severity};

// ----------------------------------------------------------------------------
// Symbol IDs

/// An identifier referring to a symbol in the object tree.
#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SymbolId(u32);

impl GetSize for SymbolId {}

#[derive(Debug)]
pub struct SymbolIdSource(SymbolId);

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Copy, Clone, Debug)]
pub enum SymbolIdCategory {
    ObjectTree,
    Preprocessor,
    LocalVars,
}

const SYMBOL_ID_BITS: u32 = 32 - 2;

impl SymbolIdSource {
    pub fn new(category: SymbolIdCategory) -> SymbolIdSource {
        SymbolIdSource(SymbolId((category as u32) << SYMBOL_ID_BITS))
    }

    pub fn allocate(&mut self) -> SymbolId {
        let prev = self.0;
        (self.0).0 += 1;
        prev
    }
}

// ----------------------------------------------------------------------------
// Variables

pub type Vars = IndexMap<String, Constant, RandomState>;

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Clone, GetSize)]
pub struct VarDeclaration {
    pub var_type: VarType,
    pub location: Location,
    pub id: SymbolId,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Clone, GetSize)]
pub struct VarValue {
    pub location: Location,
    /// Syntactic value, as specified in the source.
    pub expression: Option<Expression>,
    /// Evaluated value for non-static and non-tmp vars.
    pub constant: Option<Constant>,
    pub being_evaluated: bool,
    pub docs: DocCollection,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Clone, GetSize)]
pub struct TypeVar {
    // A previous definition hidden by this value cannot be reconstructed from a file patch.
    pub overwritten: bool,
    pub value: VarValue,
    pub declaration: Option<VarDeclaration>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Clone, GetSize)]
pub struct ProcDeclaration {
    pub location: Location,
    pub kind: ProcDeclKind,
    // todo: tie this into our return type, add support for the funky types
    pub return_type: ProcReturnType,
    pub flags: ProcFlags,
    pub id: SymbolId,
}

fn heap_size_of_location_range(_range: &Option<Range<Location>>) -> usize {
    size_of::<Range<Location>>()
}

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Clone, GetSize)]
pub struct ProcValue {
    pub location: Location,
    pub parameters: Box<[Parameter]>,
    pub docs: DocCollection,
    pub code: LazyCode,
    #[get_size(size_fn = heap_size_of_location_range)]
    pub body_range: Option<Range<Location>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Clone, Default, GetSize)]
pub struct TypeProc {
    pub value: Vec<ProcValue>,
    pub declaration: Option<ProcDeclaration>,
}

impl TypeProc {
    #[inline]
    pub fn main_value(&self) -> &ProcValue {
        self.value.last().expect("TypeProc::value is empty")
    }
}

// ----------------------------------------------------------------------------
// Types

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, GetSize)]
pub struct Type {
    pub path: String,
    path_last_slash: usize,
    pub location: Location,
    location_specificity: usize,
    /// Where a parse made the type (its first mention): the graph is in this order, so a type a splice adds goes where a parse puts it
    /// (`ObjectTree::splice_patch_ex`).
    created: Location,
    // Per-file winners survive a later patch that moves or removes the
    // original winning mention. Locations alone lose that information.
    file_mentions: Vec<(usize, Location, Location)>,
    /// Variables which this type has declarations or overrides for.
    #[get_size(size_fn = heap_size_of_index_map)]
    pub vars: IndexMap<String, TypeVar, RandomState>,
    /// Procs and verbs which this type has declarations or overrides for.
    #[get_size(size_fn = heap_size_of_index_map)]
    pub procs: IndexMap<String, TypeProc, RandomState>,
    parent_path: NodeIndex,
    parent_type: NodeIndex,
    pub docs: DocCollection,
    pub id: SymbolId,
    children: BTreeMap<String, NodeIndex>,
}

impl Type {
    pub fn name(&self) -> &str {
        if self.is_root() {
            ""
        } else {
            &self.path[self.path_last_slash + 1..]
        }
    }

    pub fn parent_path_str(&self) -> &str {
        &self.path[..self.path_last_slash]
    }

    pub fn parent_type_index(&self) -> Option<NodeIndex> {
        if self.parent_type == NodeIndex::end() {
            None
        } else {
            Some(self.parent_type)
        }
    }

    /// Checks whether this node is the root node, on which global vars and
    /// procs reside.
    #[inline]
    pub fn is_root(&self) -> bool {
        self.path.is_empty()
    }

    pub fn pretty_path(&self) -> &str {
        if self.is_root() {
            "(global)"
        } else {
            &self.path
        }
    }

    /// Checks whether this type's path is a subpath of the given path.
    #[inline]
    pub fn is_subpath_of(&self, parent: &str) -> bool {
        ispath(&self.path, parent)
    }

    // Used in the constant evaluator which holds an &mut ObjectTree and thus
    // can't be used with TypeRef.
    pub(crate) fn get_value<'a>(&'a self, name: &str, objtree: &'a ObjectTree) -> Option<&'a VarValue> {
        let mut current = Some(self);
        while let Some(ty) = current {
            if let Some(var) = ty.vars.get(name) {
                return Some(&var.value);
            }
            current = objtree.parent_of(ty);
        }
        None
    }

    pub(crate) fn get_var_declaration<'a>(&'a self, name: &str, objtree: &'a ObjectTree) -> Option<&'a VarDeclaration> {
        let mut current = Some(self);
        while let Some(ty) = current {
            if let Some(var) = ty.vars.get(name) {
                if let Some(ref decl) = var.declaration {
                    return Some(decl);
                }
            }
            current = objtree.parent_of(ty);
        }
        None
    }
}

#[inline]
pub fn ispath(path: &str, parent: &str) -> bool {
    debug_assert!(path.starts_with('/') && parent.starts_with('/'));
    let parent = parent.trim_end_matches('/');
    match path.strip_prefix(parent) {
        Some(rest) => rest.is_empty() || rest.starts_with('/'),
        None => false,
    }
}

// ----------------------------------------------------------------------------
// Type references

#[derive(Copy, Clone)]
pub struct TypeRef<'a> {
    tree: &'a ObjectTree,
    idx: NodeIndex,
}

impl<'a> TypeRef<'a> {
    #[inline]
    pub(crate) fn new(tree: &'a ObjectTree, idx: NodeIndex) -> TypeRef<'a> {
        TypeRef { tree, idx }
    }

    #[inline]
    pub fn get(self) -> &'a Type {
        &self.tree[self.idx]
    }

    pub fn tree(self) -> &'a ObjectTree {
        self.tree
    }

    pub fn index(self) -> NodeIndex {
        self.idx
    }

    /// Find the parent **path**, without taking `parent_type` into account.
    pub fn parent_path(&self) -> Option<TypeRef<'a>> {
        if self.is_root() {
            None
        } else {
            Some(TypeRef::new(self.tree, self.parent_path))
        }
    }

    /// Find the parent **type** based on `parent_type` var, or parent path if unspecified.
    pub fn parent_type(&self) -> Option<TypeRef<'a>> {
        let idx = self.parent_type;
        self.tree.graph.get(idx.index()).map(|_| TypeRef::new(self.tree, idx))
    }

    /// Find the parent type of this without returning root.
    pub fn parent_type_without_root(&self) -> Option<TypeRef<'a>> {
        let idx = self.parent_type;
        if idx == NodeIndex::new(0) {
            return None;
        }
        self.tree.graph.get(idx.index()).map(|_| TypeRef::new(self.tree, idx))
    }

    /// Find a child **path** with the given name, if it exists.
    pub fn child(&self, name: &str) -> Option<TypeRef<'a>> {
        self.children.get(name).map(|&idx| TypeRef::new(self.tree, idx))
    }

    /// Iterate over all child **paths**.
    pub fn children<'b>(&'b self) -> impl Iterator<Item=TypeRef<'a>> + 'b {
        self.children.values().map(move |&idx| TypeRef::new(self.tree, idx))
    }

    /// Recursively visit this and all child **paths**.
    pub fn recurse<F: FnMut(TypeRef<'a>)>(&self, f: &mut F) {
        f(*self);
        for child in self.children() {
            child.recurse(f);
        }
    }

    /// Recursively visit this and all parent **types**.
    pub fn visit_parent_types<F: FnMut(TypeRef<'a>)>(&self, f: &mut F) {
        let mut next = Some(*self);
        while let Some(current) = next {
            f(current);
            next = current.parent_type();
        }
    }

    pub fn iter_parent_types(&self) -> impl Iterator<Item=TypeRef<'a>> {
        struct ParentTypeIter<'a>(Option<TypeRef<'a>>);
        impl<'a> Iterator for ParentTypeIter<'a> {
            type Item = TypeRef<'a>;
            fn next(&mut self) -> Option<TypeRef<'a>> {
                match self.0 {
                    Some(v) => {
                        self.0 = v.parent_type();
                        Some(v)
                    },
                    None => None,
                }
            }
        }
        ParentTypeIter(Some(*self))
    }

    /// Recursively visit this and all parent **paths**.
    pub fn visit_parent_paths<F: FnMut(TypeRef<'a>)>(&self, f: &mut F) {
        let mut next = Some(*self);
        while let Some(current) = next {
            f(current);
            next = current.parent_path();
        }
    }

    /// Navigate the tree according to the given path operator.
    pub fn navigate(self, op: PathOp, name: &str) -> Option<TypeRef<'a>> {
        match op {
            // '/' always looks for a direct child
            PathOp::Slash => self.child(name),
            // '.' looks for a child of us or of any of our parents
            PathOp::Dot => {
                let mut next = Some(self);
                while let Some(current) = next {
                    if let Some(child) = current.child(name) {
                        return Some(child);
                    }
                    next = current.parent_path();
                }
                None
            },
            // ':' looks for a child of us or of any of our children
            PathOp::Colon => {
                if let Some(child) = self.child(name) {
                    return Some(child);
                }
                for &idx in self.children.values() {
                    if let Some(child) = TypeRef::new(self.tree, idx).navigate(PathOp::Colon, name) {
                        // Yes, simply returning the first thing that matches
                        // is the correct behavior.
                        return Some(child);
                    }
                }
                None
            },
        }
    }

    /// Find another type relative to this type.
    pub fn navigate_path<S: AsRef<str>>(self, pieces: &[(PathOp, S)]) -> Option<NavigatePathResult<'a>> {
        let mut next = Some(self);
        if let Some(&(PathOp::Slash, _)) = pieces.first() {
            next = Some(self.tree.root());
        }

        let mut iter = pieces.iter();
        while let Some(&(op, ref s)) = iter.next() {
            let name = s.as_ref();
            if let Some(current) = next {
                // Check if it's `proc` or `verb` in the path.
                // Note that this doesn't catch this confusing corner case:
                //    /proc/foo()
                //    /proc/bar()
                //        return .foo
                // It also doesn't yet handle the difference between `:proc`,
                // `.proc`, and `/proc`, treating everything as `.proc`.
                if let Some(kind) = ProcDeclKind::from_name(s.as_ref()) {
                    if let Some((_, name)) = iter.next() {
                        if let Some(proc_ref) = current.get_proc(name.as_ref()) {
                            return Some(NavigatePathResult::ProcPath(proc_ref, kind));
                        } else {
                            // The proc doesn't exist, so lookup fails.
                            return None;
                        }
                    }
                    return Some(NavigatePathResult::ProcGroup(current, kind));
                }

                // Otherwise keep navigating as normal.
                next = current.navigate(op, name.as_ref());
            } else {
                return None;
            }
        }
        next.map(NavigatePathResult::Type)
    }

    /// Checks whether this type is a subtype of the given type.
    pub fn is_subtype_of(self, parent: &Type) -> bool {
        let mut current = Some(self);
        while let Some(ty) = current.take() {
            if std::ptr::eq(ty.get(), parent) {
                return true;
            }
            current = ty.parent_type();
        }
        false
    }

    #[inline]
    pub fn get_value(self, name: &str) -> Option<&'a VarValue> {
        self.get().get_value(name, self.tree)
    }

    #[inline]
    pub fn get_var_declaration(self, name: &str) -> Option<&'a VarDeclaration> {
        self.get().get_var_declaration(name, self.tree)
    }

    pub fn get_proc(self, name: &str) -> Option<ProcRef<'a>> {
        let mut current: Option<TypeRef<'a>> = Some(self);
        while let Some(ty) = current {
            if let Some((name, proc)) = ty.get().procs.get_key_value(name) {
                return Some(ProcRef {
                    ty,
                    list: &proc.value,
                    name,
                    idx: proc.value.len() - 1,
                });
            }
            current = ty.parent_type();
        }
        None
    }

    pub fn get_proc_declaration(self, name: &str) -> Option<&'a ProcDeclaration> {
        let mut current: Option<TypeRef<'a>> = Some(self);
        while let Some(ty) = current {
            if let Some(proc) = ty.get().procs.get(name) {
                if let Some(decl) = proc.declaration.as_ref() {
                    return Some(decl);
                }
            }
            current = ty.parent_type();
        }
        None
    }

    pub fn iter_self_procs(self) -> impl Iterator<Item=ProcRef<'a>> {
        self.get().procs.iter().flat_map(move |(name, type_proc)| {
            let list = &type_proc.value;
            (0..list.len()).map(move |idx| ProcRef {
                ty: self,
                list,
                name,
                idx,
            })
        })
    }
}

impl<'a> std::ops::Deref for TypeRef<'a> {
    type Target = Type;
    fn deref(&self) -> &Type {
        self.get()
    }
}

impl<'a> fmt::Debug for TypeRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}({})", self.path, self.idx.index())
    }
}

impl<'a> fmt::Display for TypeRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.pretty_path())
    }
}

impl<'a> std::cmp::PartialEq for TypeRef<'a> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.tree, other.tree) && self.idx == other.idx
    }
}

impl<'a> std::cmp::Eq for TypeRef<'a> {}

impl<'a> std::hash::Hash for TypeRef<'a> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.idx.hash(state);
    }
}

#[derive(Debug, Copy, Clone)]
pub enum NavigatePathResult<'o> {
    Type(TypeRef<'o>),
    ProcGroup(TypeRef<'o>, ProcDeclKind),
    ProcPath(ProcRef<'o>, ProcDeclKind),
}

impl<'o> NavigatePathResult<'o> {
    pub fn ty(self) -> TypeRef<'o> {
        match self {
            NavigatePathResult::Type(ty) => ty,
            NavigatePathResult::ProcGroup(ty, _) => ty,
            NavigatePathResult::ProcPath(proc, _) => proc.ty(),
        }
    }

    pub fn to_path(self) -> Vec<Ident> {
        let mut path: Vec<Ident> = self.ty().path.split('/').skip(1).map(ToOwned::to_owned).collect();
        match self {
            NavigatePathResult::Type(_) => {},
            NavigatePathResult::ProcGroup(_, kind) => path.push(kind.to_string()),
            NavigatePathResult::ProcPath(proc, kind) => {
                path.push(kind.to_string());
                path.push(proc.name().to_owned());
            }
        }
        path
    }
}

// ----------------------------------------------------------------------------
// Proc references

#[derive(Clone, Copy)]
pub struct ProcRef<'a> {
    ty: TypeRef<'a>,
    list: &'a [ProcValue],
    name: &'a str,
    idx: usize,
}

impl<'a> ProcRef<'a> {
    pub fn get(self) -> &'a ProcValue {
        &self.list[self.idx]
    }

    pub fn ty(self) -> TypeRef<'a> {
        self.ty
    }

    pub fn name(&self) -> &str {
        self.name
    }

    pub fn index(self) -> usize {
        self.idx
    }

    pub fn tree(self) -> &'a ObjectTree {
        self.ty.tree()
    }

    /// Check if the target ProcValue is a builtin.
    #[inline]
    pub fn is_builtin(self) -> bool {
        self.get().location.is_builtins()
    }

    /// Look up the immediate parent, `..()`.
    pub fn parent_proc(self) -> Option<ProcRef<'a>> {
        if let Some(idx) = self.idx.checked_sub(1) {
            Some(ProcRef {
                ty: self.ty,
                list: self.list,
                name: self.name,
                idx,
            })
        } else {
            self.ty.parent_type().and_then(|ty| ty.get_proc(self.name))
        }
    }

    /// Returns whether this is the public-facing version (final override) of this proc.
    pub fn is_externally_visible(self) -> bool {
        self.idx + 1 == self.list.len()
    }

    /// Check whether this proc is indicated to be varargs.
    pub fn is_varargs(self) -> bool {
        self.parameters.iter().any(|p| p.name == "...")
    }

    /// Get the declaration corresponding to this proc reference.
    pub fn get_declaration(self) -> Option<&'a ProcDeclaration> {
        self.ty.get_proc_declaration(self.name)
    }

    /// Recursively visit this and all public-facing procs which override it.
    pub fn recurse_children<F: FnMut(ProcRef<'a>)>(self, f: &mut F) {
        self.ty.recurse(&mut move |ty| {
            if let Some(proc) = ty.get().procs.get(self.name) {
                f(ProcRef {
                    ty,
                    list: &proc.value,
                    name: self.name,
                    idx: proc.value.len() - 1,
                });
            }
        });
    }
}

impl<'a> std::ops::Deref for ProcRef<'a> {
    type Target = ProcValue;
    fn deref(&self) -> &ProcValue {
        self.get()
    }
}

impl<'a> fmt::Debug for ProcRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}/proc/{}[{}/{}]", self.ty, self.name, self.idx, self.list.len())
    }
}

impl<'a> fmt::Display for ProcRef<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/proc/{}", self.ty.path, self.name)?;
        if self.list.len() > 1 {
            write!(f, "[{}/{}]", self.idx, self.list.len())?;
        }
        Ok(())
    }
}

impl<'a> std::cmp::PartialEq for ProcRef<'a> {
    fn eq(&self, other: &ProcRef<'a>) -> bool {
        self.ty == other.ty && self.name == other.name && self.idx == other.idx
    }
}

impl<'a> std::cmp::Eq for ProcRef<'a> {}

impl<'a> std::hash::Hash for ProcRef<'a> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.ty.hash(state);
        self.name.hash(state);
        self.idx.hash(state);
    }
}

// ----------------------------------------------------------------------------
// The object tree itself

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Debug, Default, GetSize)]
pub struct ObjectTree {
    graph: Vec<Type>,
    types: BTreeMap<String, NodeIndex>,
}

impl ObjectTree {
    pub fn with_builtins() -> ObjectTree {
        let mut builder = ObjectTreeBuilder::default();
        builder.register_builtins();
        builder.skip_finish()
    }

    // ------------------------------------------------------------------------
    // Access

    pub fn node_indices(&self) -> impl Iterator<Item=NodeIndex> {
        (0..self.graph.len()).map(NodeIndex::new)
    }

    pub fn iter_types(&self) -> impl Iterator<Item=TypeRef<'_>> + '_ {
        self.node_indices().map(move |idx| TypeRef::new(self, idx))
    }

    pub fn root(&self) -> TypeRef<'_> {
        TypeRef::new(self, NodeIndex::new(0))
    }

    pub fn find(&self, path: &str) -> Option<TypeRef<'_>> {
        if path.is_empty() {
            return Some(self.root());
        }
        self.types.get(path).map(|&ix| TypeRef::new(self, ix))
    }

    pub fn expect(&self, path: &str) -> TypeRef<'_> {
        match self.types.get(path) {
            Some(&ix) => TypeRef::new(self, ix),
            None => panic!("type not found: {path:?}"),
        }
    }

    pub fn parent_of(&self, type_: &Type) -> Option<&Type> {
        self.graph.get(type_.parent_type.index())
    }

    pub fn type_by_path<I>(&self, path: I) -> Option<TypeRef<'_>>
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let (exact, ty) = self.type_by_path_approx(path);
        if exact {
            Some(ty)
        } else {
            None
        }
    }

    pub fn type_by_path_approx<I>(&self, path: I) -> (bool, TypeRef<'_>)
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let mut current = NodeIndex::new(0);
        let mut first = true;
        'outer: for each in path {
            let each: &str = each.as_ref();

            if let Some(&target) = self[current].children.get(each) {
                current = target;
                if each == "list" && first {
                    // any lookup under list/ is list/
                    break 'outer;
                }
                first = false;
                continue 'outer;
            }
            return (false, TypeRef::new(self, current));
        }
        (true, TypeRef::new(self, current))
    }

    pub fn type_by_constant(&self, constant: &Constant) -> Option<TypeRef<'_>> {
        match constant {
            Constant::String(string_path) => self.find(string_path),
            Constant::Prefab(pop) => self.type_by_path(pop.path.iter()),
            _ => None,
        }
    }

    /// Drop all code ASTs to attempt to reduce memory usage.
    pub fn drop_code(&mut self) {
        for node in self.graph.iter_mut() {
            for (_, typroc) in node.procs.iter_mut() {
                for proc in typroc.value.iter_mut() {
                    proc.code = LazyCode::from(None);
                }
            }
        }
    }
}

impl std::ops::Index<NodeIndex> for ObjectTree {
    type Output = Type;

    fn index(&self, ix: NodeIndex) -> &Type {
        self.graph.get(ix.index()).expect("node index out of range")
    }
}

impl std::ops::IndexMut<NodeIndex> for ObjectTree {
    fn index_mut(&mut self, ix: NodeIndex) -> &mut Type {
        self.graph.get_mut(ix.index()).expect("node index out of range")
    }
}

pub struct ObjectTreeBuilder {
    inner: ObjectTree,
    symbols: SymbolIdSource,
}

impl Default for ObjectTreeBuilder {
    fn default() -> Self {
        let mut symbols = SymbolIdSource::new(SymbolIdCategory::ObjectTree);
        let mut tree = ObjectTree {
            graph: Vec::with_capacity(0x4000),
            types: Default::default(),
        };
        tree.graph.push(Type {
            path: String::new(),
            path_last_slash: usize::MAX,
            location: Default::default(),
            location_specificity: 0,
            created: Location::builtins(),
            file_mentions: Vec::new(),
            vars: Default::default(),
            procs: Default::default(),
            parent_type: NodeIndex::end(),
            docs: Default::default(),
            id: symbols.allocate(),

            children: Default::default(),
            parent_path: NodeIndex::end(),
        });
        ObjectTreeBuilder {
            inner: tree,
            symbols,
        }
    }
}

impl ObjectTreeBuilder {
    // ------------------------------------------------------------------------
    // Parsing

    pub fn get_path(&self, index: NodeIndex) -> &str {
        &self.inner[index].path
    }

    pub fn extend_docs(&mut self, index: NodeIndex, collection: DocCollection) {
        self.inner[index].docs.extend(collection)
    }

    pub fn root_index(&self) -> NodeIndex {
        NodeIndex(0)
    }

    pub fn register_builtins(&mut self) {
        super::builtins::register_builtins(self);
    }

    // ------------------------------------------------------------------------
    // Finalization

    pub fn skip_finish(self) -> ObjectTree {
        self.inner
    }

    pub(crate) fn finish(mut self, context: &Context, parser_fatal_errored: bool) -> ObjectTree {
        self.assign_parent_types(context);
        if !parser_fatal_errored {
            super::constants::evaluate_all(context, &mut self.inner);
        }
        self.inner
    }

    fn assign_parent_types(&mut self, context: &Context) {
        for (path, &type_idx) in self.inner.types.iter() {
            let mut location = self.inner[type_idx].location;
            let idx = if path == "/datum"
                || path == "/list"
                || path == "/alist"
                || path == "/savefile"
                || path == "/world"
                || path == "/vector"
                || path == "/pixloc"
                || path == "/callee"
            {
                // These types have no parent and cannot have one added. In the official compiler:
                // - setting list or savefile/parent_type is denied with the same error as setting something's parent type to them;
                // - setting datum/parent_type infinite loops the compiler;
                // - setting world/parent_type compiles but has no runtime effect.

                // Here, let's try to error if anything is set.
                if let Some(var) = self.inner[type_idx].vars.get("parent_type") {
                    // This check won't catch invalid redeclarations like `/datum/var/parent_type`, but that's fine for now.
                    if var.value.expression.is_some() {
                        context.register_error(DMError::new(
                            var.value.location,
                            format!("not allowed to change {path}/parent_type"),
                        ));
                    }
                }

                NodeIndex::new(0)
            } else {
                let constant_buf;
                let mut parent_type_buf;
                let empty_string;
                let parent_type = if path == "/atom" {
                    "/datum"
                } else if path == "/turf" || path == "/area" {
                    "/atom"
                } else if path == "/obj" || path == "/mob" {
                    "/atom/movable"
                } else {
                    let mut parent_type = match path.rfind('/').unwrap() {
                        0 if path == "/client" => "",
                        0 => "/datum",
                        idx => &path[..idx],
                    };
                    if let Some(var) = self.inner[type_idx].vars.get("parent_type") {
                        location = var.value.location;

                        // At this point, accept either expressions (user code)
                        // or pre-evaluated constants (builtins).
                        let constant = if let Some(constant) = var.value.constant.as_ref() {
                            Ok(constant)
                        } else if let Some(expr) = var.value.expression.clone() {
                            match expr.simple_evaluate(location) {
                                Ok(constant) => {
                                    constant_buf = constant;
                                    Ok(&constant_buf)
                                }
                                Err(e) => Err(e),
                            }
                        } else if path == "/client" {
                            empty_string = Constant::String("".into());
                            Ok(&empty_string)
                        } else {
                            // A weird situation which should not happen.
                            Err(DMError::new(location, format!("missing {path}/parent_type")))
                        };

                        match constant {
                            Ok(Constant::String(s)) => {
                                parent_type = s;
                            }
                            Ok(Constant::Prefab(ref pop)) if pop.vars.is_empty() => {
                                parent_type_buf = String::new();
                                for piece in pop.path.iter() {
                                    parent_type_buf.push('/');
                                    parent_type_buf.push_str(piece);
                                }
                                parent_type = &parent_type_buf;
                            }
                            Ok(other) => {
                                context.register_error(DMError::new(location, format!("value of {path}/parent_type must be a string or typepath, got {other}")));
                            }
                            Err(e) => {
                                context.register_error(e);
                            }
                        }
                    }
                    parent_type
                };

                if path == "/client" && parent_type.is_empty() {
                    // client has no parent by default, but can be safely reparented to /datum
                    NodeIndex::new(0)
                } else if let Some(&idx) = self.inner.types.get(parent_type) {
                    idx
                } else {
                    context.register_error(DMError::new(
                        location,
                        format!("bad parent type for {path}: {parent_type}"),
                    ));
                    NodeIndex::new(0)  // on bad parent_type, fall back to the root
                }
            };

            self.inner.graph[type_idx.index()].parent_type = idx;
        }
    }

    // ------------------------------------------------------------------------
    // Parsing

    pub(crate) fn subtype_or_add(&mut self, location: Location, parent: NodeIndex, child: &str, len: usize) -> NodeIndex {
        if let Some(&target) = self.inner[parent].children.get(child) {
            note_mention(location, target, len);
            let node = &mut self.inner[target];
            if node.location_specificity > len {
                node.location_specificity = len;
                node.location = location;
            }
            return target;
        }

        // time to add a new child
        let path = format!("{}/{}", self.inner[parent].path, child);
        let node = NodeIndex::new(self.inner.graph.len());
        self.inner.graph.push(Type {
            path: path.clone(),
            path_last_slash: self.inner[parent].path.len(),
            vars: Default::default(),
            procs: Default::default(),
            location,
            location_specificity: len,
            created: location,
            file_mentions: Vec::new(),
            parent_type: NodeIndex::end(),
            docs: Default::default(),
            id: self.symbols.allocate(),
            children: Default::default(),
            parent_path: parent,
        });
        self.inner[parent].children.insert(child.to_owned(), node);
        self.inner.types.insert(path, node);
        note_mention(location, node, len);
        node
    }

    fn insert_var(
        &mut self,
        ty: NodeIndex,
        name: &str,
        value: VarValue,
        declaration: Option<VarDeclaration>,
    ) -> &mut TypeVar {
        // TODO: warn and merge docs for repeats
        match self.inner[ty].vars.entry(name.to_owned()) {
            indexmap::map::Entry::Vacant(slot) => {
                slot.insert(TypeVar { value, declaration, overwritten: false })
            },
            indexmap::map::Entry::Occupied(slot) => {
                let type_var = slot.into_mut();
                type_var.overwritten = true;
                if let Some(declaration) = declaration {
                    type_var.declaration = Some(declaration);
                }
                type_var.value = value;
                type_var
            },
        }
    }

    pub(crate) fn declare_var(
        &mut self,
        ty: NodeIndex,
        name: &str,
        location: Location,
        docs: DocCollection,
        var_type: VarType,
        expression: Option<Expression>,
    ) -> &mut TypeVar {
        let id = self.symbols.allocate();
        self.insert_var(ty, name, VarValue {
            location,
            expression,
            docs,
            constant: None,
            being_evaluated: false,
        }, Some(VarDeclaration {
            var_type,
            location,
            id,
        }))
    }

    pub(crate) fn override_var(
        &mut self,
        ty: NodeIndex,
        name: &str,
        location: Location,
        docs: DocCollection,
        expression: Expression,
    ) -> &mut TypeVar {
        self.insert_var(ty, name, VarValue {
            location,
            expression: Some(expression),
            docs,
            constant: None,
            being_evaluated: false,
        }, None)
    }

    fn get_from_path<'a, I: Iterator<Item=&'a str>>(
        &mut self,
        location: Location,
        mut path: I,
        len: usize,
    ) -> Result<(NodeIndex, &'a str), DMError> {
        let mut current = NodeIndex::new(0);
        let mut last = match path.next() {
            Some(name) => name,
            None => return Err(DMError::new(location, "cannot register root path")),
        };
        if is_decl(last) {
            return Ok((current, last));
        }
        for each in path {
            current = self.subtype_or_add(location, current, last, len);
            last = each;
            if is_decl(last) {
                break;
            }
        }

        Ok((current, last))
    }

    fn register_var<'a, I>(
        &mut self,
        location: Location,
        parent: NodeIndex,
        mut prev: &'a str,
        mut rest: I,
        comment: DocCollection,
        suffix: VarSuffix,
    ) -> Result<Option<&mut TypeVar>, DMError>
    where
        I: Iterator<Item=&'a str>,
    {
        use super::ast::VarTypeFlags;
        let mut is_declaration = false;
        let mut flags = VarTypeFlags::default();

        if is_var_decl(prev) {
            is_declaration = true;
            prev = match rest.next() {
                Some(name) => name,
                None => return Ok(None), // var{} block, children will be real vars
            };
            while let Some(flag) = VarTypeFlags::from_name(prev) {
                if let Some(name) = rest.next() {
                    flags |= flag;
                    prev = name;
                } else {
                    return Ok(None); // var/const{} block, children will be real vars
                }
            }
        } else if is_proc_decl(prev) {
            return Err(DMError::new(location, "proc looks like a var"));
        }

        let mut type_path = Vec::new();
        for each in rest {
            type_path.push(prev.to_owned());
            prev = each;
        }
        let mut var_type = VarTypeBuilder {
            flags,
            type_path,
            input_type: None,
        };
        var_type.suffix(&suffix);

        let symbols = &mut self.symbols;
        let node = &mut self.inner.graph[parent.index()];
        // TODO: warn and merge docs for repeats
        Ok(Some(node.vars.entry(prev.to_owned()).and_modify(|v| v.overwritten = true).or_insert_with(|| TypeVar {
            overwritten: false,
            value: VarValue {
                location,
                expression: suffix.into_initializer(),
                constant: None,
                being_evaluated: false,
                docs: comment,
            },
            declaration: if is_declaration {
                Some(VarDeclaration {
                    var_type: var_type.build(),
                    location,
                    id: symbols.allocate(),
                })
            } else {
                None
            },
        })))
    }

    // It's fine.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn register_proc(
        &mut self,
        context: &Context,
        location: Location,
        parent: NodeIndex,
        name: &str,
        declaration: Option<ProcDeclBuilder>,
        parameters: Vec<Parameter>,
        return_type: ProcReturnType,
        code: Option<Block>,
        body_range: Option<Range<Location>>,
    ) -> Result<(usize, &mut ProcValue), DMError> {
        let node = &mut self.inner.graph[parent.index()];
        let proc = node.procs.entry(name.to_owned()).or_insert_with(|| TypeProc {
            value: Vec::with_capacity(1),
            declaration: None,
        });
        if let Some(decl_builder) = declaration {
            if let Some(ref decl) = proc.declaration {
                DMError::new(location, format!("duplicate definition of {}/{}", decl_builder.kind, name))
                    .with_note(decl.location, "previous definition")
                    .register(context);
            } else {
                proc.declaration = Some(ProcDeclaration {
                    location,
                    kind: decl_builder.kind,
                    flags: decl_builder.flags,
                    return_type,
                    id: self.symbols.allocate(),
                });
            }
        }

        let value = ProcValue {
            location,
            parameters: parameters.into(),
            docs: Default::default(),
            code: LazyCode::parsed(code),
            body_range,
        };

        // DM really does reorder the declaration to appear before the override,
        // but only when a `/proc` block appeared somewhere prior to the
        // override. http://www.byond.com/forum/post/2441385
        // Correctly implementing the "existence of a /proc block" check would
        // be too onerous, so let's assume the user wrote something that they
        // expect DM to compile.
        let len = proc.value.len();
        match declaration {
            Some(decl) if !proc.value.is_empty() => {
                // Show the hint now, make up for it by putting the original
                // at the beginning of the list (so `..()` finds it).
                // Configuration can be used to upgrade this above a hint.
                DMError::new(proc.value[0].location, format!("override of {}/{} precedes definition", node.path, name))
                    .set_severity(Severity::Hint)
                    .with_errortype("override_precedes_definition")
                    .with_note(location, format!("{}/{}/{} is defined here", node.path, decl, name))
                    .register(context);
                proc.value.insert(0, value);
                Ok((len, proc.value.first_mut().unwrap()))
            },
            _ => {
                proc.value.push(value);
                Ok((len, proc.value.last_mut().unwrap()))
            }
        }
    }

    pub(crate) fn add_builtin_type(
        &mut self,
        elems: &[&'static str],
    ) -> &mut Type {
        self.add_type(
            Location::builtins(),
            elems.iter().cloned(),
            elems.len() + 1,
            Default::default(),
        ).unwrap()
    }

    // an entry which may be anything depending on the path
    fn add_type<'a, I: Iterator<Item = &'a str>>(
        &mut self,
        location: Location,
        mut path: I,
        len: usize,
        comment: DocCollection,
    ) -> Result<&mut Type, DMError> {
        let (parent, child) = self.get_from_path(location, &mut path, len)?;
        assert!(!is_var_decl(child) && !is_proc_decl(child));
        let idx = self.subtype_or_add(location, parent, child, len);
        self.inner[idx].docs.extend(comment);
        Ok(&mut self.inner[idx])
    }

    pub(crate) fn add_builtin_var(
        &mut self,
        elems: &[&'static str],
        value: Option<Constant>,
    ) -> &mut VarValue {
        let location = Location::builtins();
        let mut path = elems.iter().copied();
        let len = elems.len() + 1;

        let (parent, initial) = self.get_from_path(location, &mut path, len).unwrap();
        if let Some(type_var) = self.register_var(location, parent, initial, path, Default::default(), Default::default()).unwrap() {
            type_var.value.location = location;
            type_var.value.constant = value;
            &mut type_var.value
        } else {
            panic!("var must have a name")
        }
    }

    pub(crate) fn add_builtin_proc(
        &mut self,
        elems: &[&'static str],
        params: &[&'static str],
    ) -> &mut ProcValue {
        self.add_proc(
            &Default::default(),
            Location::builtins(),
            elems.iter().copied(),
            elems.len() + 1,
            params.iter().copied().map(|param| Parameter { name: param.into(), .. Default::default() }).collect(),
            None,
            None,
        ).unwrap().1
    }

    // an entry which is definitely a proc because an argument list is specified
    fn add_proc<'a, I: Iterator<Item = &'a str>>(
        &mut self,
        context: &Context,
        location: Location,
        mut path: I,
        len: usize,
        parameters: Vec<Parameter>,
        code: Option<Block>,
        body_range: Option<Range<Location>>,
    ) -> Result<(usize, &mut ProcValue), DMError> {
        let (parent, mut proc_name) = self.get_from_path(location, &mut path, len)?;
        let mut declaration = None;
        if let Some(kind) = ProcDeclKind::from_name(proc_name) {
            let mut next_entry = path.next();
            let flags = ProcFlags::from_name(next_entry.unwrap_or(""));
            if flags.is_some() {
                // did something? take another step
                next_entry = path.next();
            }
            declaration = Some(ProcDeclBuilder::new(kind, flags));
            proc_name = match next_entry {
                Some(name) => name,
                None => return Err(DMError::new(location, "proc must have a name")),
            };
        } else if is_var_decl(proc_name) {
            return Err(DMError::new(location, "var looks like a proc"));
        }
        if let Some(other) = path.next() {
            return Err(DMError::new(
                location,
                format!("proc name must be a single identifier (spurious {other:?})"),
            ));
        }

        self.register_proc(context, location, parent, proc_name, declaration, parameters, ProcReturnType::default(), code, body_range)
    }
}

/// Building a tree from another front end's declarations (dmbc's semantic tree): the parser's own registration steps, public.
/// Types are added by absolute path, vars declared or overridden in the order the caller gives, procs registered with their
/// converted bodies; [`ObjectTreeBuilder::finish_tree`] assigns parent types and evaluates constants as the parser's finish does.
impl ObjectTreeBuilder {
    /// A builder holding BYOND's builtin types, vars and procs, as the parser starts with.
    pub fn with_builtin_types() -> ObjectTreeBuilder {
        let mut builder = ObjectTreeBuilder::default();
        builder.register_builtins();
        builder
    }

    /// The type at an absolute path (`/obj/item`), adding every missing step. `/` (or the empty path) is the root.
    pub fn add_type_path(&mut self, location: Location, path: &str) -> NodeIndex {
        let pieces: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let len = pieces.len() + 1;
        let mut current = self.root_index();
        for piece in pieces {
            current = self.subtype_or_add(location, current, piece, len);
        }
        current
    }

    /// The node of an existing type path.
    pub fn type_index(&self, path: &str) -> Option<NodeIndex> {
        if path.is_empty() || path == "/" {
            return Some(self.root_index());
        }
        self.inner.types.get(path).copied()
    }

    /// `var/<flags>/<type>/name = expression` on `ty`.
    pub fn add_var_declaration(
        &mut self,
        ty: NodeIndex,
        name: &str,
        location: Location,
        var_type: VarType,
        expression: Option<Expression>,
    ) -> &mut TypeVar {
        self.declare_var(ty, name, location, Default::default(), var_type, expression)
    }

    /// `name = expression` on `ty`: a value for a var declared on it or a parent.
    pub fn add_var_override(&mut self, ty: NodeIndex, name: &str, location: Location, expression: Expression) -> &mut TypeVar {
        self.override_var(ty, name, location, Default::default(), expression)
    }

    /// A proc definition (`declaration` set: `proc/name`, `verb/name`) or override on `ty`, with its body.
    #[allow(clippy::too_many_arguments)]
    pub fn add_proc_value(
        &mut self,
        context: &Context,
        location: Location,
        ty: NodeIndex,
        name: &str,
        declaration: Option<ProcDeclBuilder>,
        parameters: Vec<Parameter>,
        return_type: ProcReturnType,
        code: Option<Block>,
    ) -> Result<(usize, &mut ProcValue), DMError> {
        self.register_proc(context, location, ty, name, declaration, parameters, return_type, code, None)
    }

    /// Finish the tree as the parser does: parent types assigned, and constants evaluated unless the parse failed fatally.
    pub fn finish_tree(self, context: &Context, fatal: bool) -> ObjectTree {
        self.finish(context, fatal)
    }
}

#[inline]
fn is_var_decl(s: &str) -> bool {
    s == "var"
}

#[inline]
fn is_proc_decl(s: &str) -> bool {
    s == "proc" || s == "verb"
}

#[inline]
fn is_decl(s: &str) -> bool {
    is_var_decl(s) || is_proc_decl(s)
}

/// Node identifier.
#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Copy, Clone, Default, PartialEq, PartialOrd, Eq, Ord, Hash, Debug)]
pub struct NodeIndex(u32);

impl NodeIndex {
    #[inline]
    pub fn new(x: usize) -> Self {
        NodeIndex(x as u32)
    }

    #[inline]
    pub fn index(self) -> usize {
        self.0 as usize
    }

    #[inline]
    pub fn end() -> Self {
        NodeIndex(u32::MAX)
    }
}

impl GetSize for NodeIndex {}

// ----------------------------------------------------------------------------
// Incremental update (FluffStation's analyzer, tools/analyze/src/sem/model_store.rs)

/// What one file contributes to a tree: every item located in it, by type. [`ObjectTree::splice_patch`] puts it in place of what the
/// file contributed before.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct FilePatch {
    pub types: Vec<PatchType>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct PatchType {
    #[serde(default)]
    pub repeated_fields: bool,
    pub path: String,
    /// The type's location, when it is in the file.
    pub location: Option<Location>,
    pub vals: Vec<(String, VarValue)>,
    pub var_decls: Vec<(String, VarDeclaration)>,
    pub procs: Vec<(String, Vec<ProcValue>)>,
    pub proc_decls: Vec<(String, ProcDeclaration)>,
    /// The file's own best mention of the type: (specificity, location), the pair a parse keeps the smallest of ([`record_mentions`]).
    /// Present when the tree the patch was taken from recorded its mentions (a file parsed alone does).
    #[serde(default)]
    pub mention: Option<(u32, Location)>,
    /// The file's first mention of the type: where a parse makes it when no earlier file mentions it.
    #[serde(default)]
    pub first: Option<Location>,
    /// The type's doc comments, when it is located in the file (a type the file adds takes them).
    #[serde(default)]
    pub docs: Option<DocCollection>,
}

/// The best mention of each type in each file a parse read: (file, type) -> (specificity, location), the smallest pair. A type's location
/// is the smallest such pair over every file, so the mentions of one file say whether its edit moves the location ([`ObjectTree::splice_patch`]).
pub type Mentions = std::collections::HashMap<(crate::FileId, NodeIndex), (usize, Location, Location)>;

thread_local! {
    static MENTIONS: std::cell::RefCell<Option<Mentions>> = const { std::cell::RefCell::new(None) };
}

/// Starts (or stops) recording [`Mentions`] for the parses on this thread.
pub fn record_mentions(on: bool) {
    MENTIONS.with(|m| *m.borrow_mut() = on.then(Mentions::default));
}

/// The mentions recorded on this thread since [`record_mentions`] (and stops recording).
pub fn take_mentions() -> Option<Mentions> {
    MENTIONS.with(|m| m.borrow_mut().take())
}

fn note_mention(location: Location, node: NodeIndex, len: usize) {
    if location.is_builtins() {
        return;
    }
    MENTIONS.with(|m| {
        if let Some(map) = m.borrow_mut().as_mut() {
            let slot = map.entry((location.file, node)).or_insert((len, location, location));
            if (len, location) < (slot.0, slot.1) {
                slot.0 = len;
                slot.1 = location;
            }
            if location < slot.2 {
                slot.2 = location;
            }
        }
    });
}

/// What [`ObjectTree::splice_patch_ex`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spliced {
    pub fields_changed: bool,
    /// Definitions whose body, parameters or location changed, plus proc entries added, removed or redefined.
    pub changed: usize,
    /// Whether the structure changed: a proc entry added, removed or given another signature (what `Sem::structure_digest` reads).
    pub structural: bool,
}

/// The first definition of a proc entry: where a parse made the entry (builtins first). A type's entries are in this order.
fn first_mention(tp: &TypeProc) -> Location {
    tp.value.iter().map(|v| v.location).min().unwrap_or_else(Location::builtins)
}

/// A proc entry's shape as the structure digest reads it: each definition's parameters and whether it has a body, and the declaration.
fn proc_shape(tp: &TypeProc) -> String {
    let mut s = String::new();
    for v in &tp.value {
        s.push('(');
        for p in v.parameters.iter() {
            s.push_str(&format!("{}:{}:{}:{:?},", p.name, p.var_type.flags.bits(), p.var_type.type_path.join("/"), p.input_type));
        }
        s.push_str(if v.code.has_body() { ")b" } else { ")n" });
    }
    if let Some(d) = &tp.declaration {
        s.push_str(&format!("d{:?}{}{:?}", d.kind, d.flags.bits(), d.return_type));
    }
    s
}

impl ObjectTree {
    /// Everything located in `file`.
    pub fn file_patch(&self, file: crate::FileId) -> FilePatch {
        self.file_patch_with(file, None)
    }

    /// Where this tree and `other` differ, first `max` places (a debugging aid for `MODEL_VERIFY`: which type, var or proc a splice
    /// got wrong). Symbol ids are not compared.
    pub fn differences(&self, other: &ObjectTree, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut note = |s: String| {
            if out.len() < max {
                out.push(s);
            }
        };
        if self.graph.len() != other.graph.len() {
            note(format!("{} types, the other has {}", self.graph.len(), other.graph.len()));
        }
        for (i, (a, b)) in self.graph.iter().zip(other.graph.iter()).enumerate() {
            let p = &a.path;
            if a.path != b.path {
                note(format!("type #{i}: {} here, {} there", a.path, b.path));
                continue;
            }
            if a.location != b.location || a.location_specificity != b.location_specificity {
                note(format!("{p}: location {:?}/{} here, {:?}/{} there", a.location, a.location_specificity, b.location, b.location_specificity));
            }
            if a.created != b.created {
                note(format!("{p}: made at {:?} here, {:?} there", a.created, b.created));
            }
            if a.parent_path != b.parent_path || a.parent_type != b.parent_type {
                note(format!("{p}: parents {:?}/{:?} here, {:?}/{:?} there", a.parent_path, a.parent_type, b.parent_path, b.parent_type));
            }
            if a.children != b.children {
                note(format!("{p}: children differ"));
            }
            if a.docs != b.docs {
                note(format!("{p}: docs differ"));
            }
            let av: Vec<&String> = a.vars.keys().collect();
            let bv: Vec<&String> = b.vars.keys().collect();
            if av != bv {
                note(format!("{p}: vars {:?} here, {:?} there", av, bv));
            }
            for (n, va) in &a.vars {
                let Some(vb) = b.vars.get(n) else { continue };
                if va.value.location != vb.value.location || va.value.expression != vb.value.expression || va.value.constant != vb.value.constant {
                    note(format!("{p}/{n}: value differs ({:?} here, {:?} there)", va.value.location, vb.value.location));
                }
                if va.declaration.as_ref().map(|d| (d.location, &d.var_type)) != vb.declaration.as_ref().map(|d| (d.location, &d.var_type)) {
                    note(format!("{p}/{n}: declaration differs"));
                }
            }
            let ap: Vec<&String> = a.procs.keys().collect();
            let bp: Vec<&String> = b.procs.keys().collect();
            if ap != bp {
                let first = ap.iter().zip(bp.iter()).position(|(x, y)| x != y).unwrap_or(ap.len().min(bp.len()));
                note(format!("{p}: proc entries differ from #{first} ({:?} here, {:?} there; {} and {} entries)", ap.get(first), bp.get(first), ap.len(), bp.len()));
            }
            for (n, pa) in &a.procs {
                let Some(pb) = b.procs.get(n) else { continue };
                if pa.value.len() != pb.value.len() {
                    note(format!("{p}/{n}: {} definitions here, {} there", pa.value.len(), pb.value.len()));
                    continue;
                }
                for (k, (x, y)) in pa.value.iter().zip(pb.value.iter()).enumerate() {
                    if x.location != y.location {
                        note(format!("{p}/{n} #{k}: at {:?} here, {:?} there", x.location, y.location));
                    } else if x.parameters != y.parameters {
                        note(format!("{p}/{n} #{k}: parameters differ"));
                    } else if x.code != y.code {
                        // The first place the two bodies' debug forms part, with a little of each.
                        let (dx, dy) = (format!("{:?}", &*x.code), format!("{:?}", &*y.code));
                        let at = dx.bytes().zip(dy.bytes()).position(|(c, d)| c != d).unwrap_or(dx.len().min(dy.len()));
                        let cut = |s: &str| s.get(at.saturating_sub(60)..(at + 120).min(s.len())).unwrap_or("").to_string();
                        note(format!("{p}/{n} #{k}: body differs: here ..{}.. there ..{}..", cut(&dx), cut(&dy)));
                    } else if x.docs != y.docs {
                        note(format!("{p}/{n} #{k}: docs differ"));
                    }
                }
                let da = pa.declaration.as_ref().map(|d| (d.location, d.kind, d.flags, &d.return_type));
                let db = pb.declaration.as_ref().map(|d| (d.location, d.kind, d.flags, &d.return_type));
                if da != db {
                    note(format!("{p}/{n}: declaration differs"));
                }
            }
        }
        if self.types != other.types {
            note("the path index differs".to_string());
        }
        out
    }

    /// Clears every type's doc comments. A splice keeps an existing type's docs as they were (a type collects them from every file that
    /// documents it, so one file's edit cannot say what they become); nothing in FluffStation's analyzer reads them.
    pub fn clear_type_docs(&mut self) {
        for t in self.graph.iter_mut() {
            t.docs = DocCollection::default();
        }
    }

    /// Clears every symbol id (types, var and proc declarations): two trees that differ only in them compare equal after.
    pub fn clear_symbol_ids(&mut self) {
        for t in self.graph.iter_mut() {
            t.id = SymbolId(0);
            for v in t.vars.values_mut() {
                if let Some(d) = v.declaration.as_mut() {
                    d.id = SymbolId(0);
                }
            }
            for p in t.procs.values_mut() {
                if let Some(d) = p.declaration.as_mut() {
                    d.id = SymbolId(0);
                }
            }
        }
    }

    /// [`file_patch`](Self::file_patch) with the file's own type mentions from the parse that made this tree ([`take_mentions`]).
    pub fn file_patch_with(&self, file: crate::FileId, mentions: Option<&Mentions>) -> FilePatch {
        let in_file = |l: &Location| l.file == file;
        let mut out = FilePatch::default();
        for (ix, t) in self.graph.iter().enumerate() {
            let seen = mentions.and_then(|m| m.get(&(file, NodeIndex::new(ix))));
            let mention = seen.map(|(s, l, _)| (*s as u32, *l));
            let first = seen.map(|(_, _, f)| *f);
            let docs = in_file(&t.location).then(|| t.docs.clone()).filter(|d| !d.is_empty());
            let mut pt = PatchType { path: t.path.clone(), location: in_file(&t.location).then_some(t.location), mention, first, docs, ..Default::default() };
            for (name, tv) in &t.vars {
                if in_file(&tv.value.location) {
                    pt.repeated_fields |= tv.overwritten;
                    pt.vals.push((name.clone(), tv.value.clone()));
                }
                if let Some(d) = &tv.declaration {
                    if in_file(&d.location) {
                        pt.var_decls.push((name.clone(), d.clone()));
                    }
                }
            }
            for (name, tp) in &t.procs {
                let vals: Vec<ProcValue> = tp.value.iter().filter(|v| in_file(&v.location)).cloned().collect();
                if !vals.is_empty() {
                    pt.procs.push((name.clone(), vals));
                }
                if let Some(d) = &tp.declaration {
                    if in_file(&d.location) {
                        pt.proc_decls.push((name.clone(), d.clone()));
                    }
                }
            }
            if pt.location.is_some() || pt.mention.is_some() || !pt.vals.is_empty() || !pt.var_decls.is_empty() || !pt.procs.is_empty() || !pt.proc_decls.is_empty() {
                out.types.push(pt);
            }
        }
        out
    }

    /// Replaces what `file` contributes to this tree with what it contributes to `partial`: a tree parsed from the same file list (so
    /// `file` has the same id in both) holding the new text of `file` after every file whose preprocessor state it needs.
    pub fn splice_file(&mut self, file: crate::FileId, partial: &ObjectTree) -> Result<usize, String> {
        self.splice_patch(file, &partial.file_patch(file))
    }

    /// Adds the types `patch` names that the tree does not have (a type the file alone mentions, so no other file made it): each where a
    /// parse makes it, in the order of the first mentions ([`Type::created`]), with every node index after it moved up. Refused: a new
    /// type with vars of its own (their initial values are evaluated with the whole tree), one whose first mention is unknown, and a tree
    /// whose types are not in the order they were made. Returns how many were added.
    fn add_patch_types(&mut self, file: crate::FileId, patch: &FilePatch) -> Result<usize, String> {
        let mut new: Vec<&PatchType> = patch.types.iter().filter(|t| !t.path.is_empty() && !self.types.contains_key(&t.path)).collect();
        if new.is_empty() {
            return Ok(0);
        }
        for t in &new {
            if t.vals.len() != t.var_decls.len() || t.vals.iter().any(|(n, _)| n == "parent_type") {
                return Err(format!("type {} has nonlocal initializers", t.path));
            }
            match (t.first, t.mention) {
                (Some(f), Some((_, l))) if f.file == file && l.file == file => {}
                _ => return Err(format!("type {} is new and the file's mentions of it are unknown", t.path)),
            }
        }
        // A parent before its child: a parse makes every step of a path, outermost first.
        new.sort_by_key(|t| (t.first.unwrap(), t.path.matches('/').count()));
        for t in &new {
            let path = t.path.as_str();
            let last = path.rfind('/').unwrap_or(0);
            let (parent_path, child) = (&path[..last], &path[last + 1..]);
            let parent = if parent_path.is_empty() { NodeIndex::new(0) } else { *self.types.get(parent_path).ok_or_else(|| format!("type {path} is new under a missing {parent_path}"))? };
            let first = t.first.unwrap();
            let (spec, loc) = t.mention.map(|(s, l)| (s as usize, l)).unwrap();
            // After every type made before it (or at its spot: its parent, made by the same mention).
            let at = 1 + self.graph[1..].partition_point(|x| x.created <= first);
            // The graph is in the order the types were made; around this spot it must be, or the spot is not where a parse puts it.
            if (at > 1 && first < self.graph[at - 1].created) || self.graph.get(at).is_some_and(|n| n.created < first) || (at > 2 && self.graph[at - 1].created < self.graph[at - 2].created) {
                return Err(format!("type {path} is new and the types around its place are not in the order they were made"));
            }
            self.shift_nodes(at);
            let parent = if parent.index() >= at { NodeIndex::new(parent.index() + 1) } else { parent };
            // A top-level path's parent type is /datum (`assign_parent_types`); any other's is the path it is under.
            let parent_type = if parent_path.is_empty() { self.types.get("/datum").copied().unwrap_or(NodeIndex::new(0)) } else { parent };
            self.graph.insert(at, Type {
                path: path.to_string(),
                path_last_slash: last,
                location: loc,
                location_specificity: spec,
                created: first,
            file_mentions: Vec::new(),
                vars: Default::default(),
                procs: Default::default(),
                parent_path: parent,
                parent_type,
                docs: t.docs.clone().unwrap_or_default(),
                id: SymbolId(0),
                children: Default::default(),
            });
            self.graph[parent.index()].children.insert(child.to_string(), NodeIndex::new(at));
            self.types.insert(path.to_string(), NodeIndex::new(at));
        }
        Ok(new.len())
    }

    /// Moves every node index at or after `at` up by one (a type is about to be inserted there).
    pub fn remember_mentions(&mut self, mentions: Mentions) {
        for ((_, node), entry) in mentions {
            self.graph[node.index()].file_mentions.push(entry);
        }
        for t in &mut self.graph {
            t.file_mentions.sort_unstable();
        }
    }

    // Keep NodeIndex consumers coherent when a definition moves past another
    // definition. Stable ties preserve parent-before-child creation order.
    fn reorder_created(&mut self) -> Result<(), String> {
        let mut order: Vec<_> = (0..self.graph.len()).collect();
        order[1..].sort_by_key(|&i| self.graph[i].created);
        let mut mapped = vec![NodeIndex::end(); order.len()];
        for (new, old) in order.into_iter().enumerate() {
            mapped[old] = NodeIndex::new(new);
        }
        let remap = |n: &mut NodeIndex| {
            if *n != NodeIndex::end() { *n = mapped[n.index()]; }
        };
        for (i, t) in self.graph.iter_mut().enumerate() {
            remap(&mut t.parent_path);
            remap(&mut t.parent_type);
            for child in t.children.values_mut() { remap(child); }
            if i != 0 && t.parent_path != NodeIndex::end() && t.parent_path.index() >= mapped[i].index() {
                return Err(format!("ambiguous parent creation order for {}", t.path));
            }
        }
        for node in self.types.values_mut() { remap(node); }
        // Apply the permutation without copying any type contents.
        for i in 1..mapped.len() {
            while mapped[i].index() != i {
                let j = mapped[i].index();
                self.graph.swap(i, j);
                mapped.swap(i, j);
            }
        }
        Ok(())
    }

    fn shift_nodes(&mut self, at: usize) {
        let bump = |n: &mut NodeIndex| {
            if *n != NodeIndex::end() && n.index() >= at {
                *n = NodeIndex::new(n.index() + 1);
            }
        };
        for t in self.graph.iter_mut() {
            bump(&mut t.parent_path);
            bump(&mut t.parent_type);
            for c in t.children.values_mut() {
                bump(c);
            }
        }
        for v in self.types.values_mut() {
            bump(v);
        }
    }

    /// [`splice_patch_ex`](Self::splice_patch_ex), counting the changed definitions.
    pub fn splice_patch(&mut self, file: crate::FileId, patch: &FilePatch) -> Result<usize, String> {
        let result = self.splice_patch_ex(file, patch)?;
        if result.fields_changed { self.refold_fields()?; }
        Ok(result.changed)
    }

    /// Replaces what `file` contributes to this tree with `patch` ([`ObjectTree::file_patch`] of a tree holding its new text).
    ///
    /// Accepted: every proc body, parameter default and location in `file` changing; a proc entry the file alone defines (every
    /// definition of that name on that type, and its declaration, are in the file) added, removed or redefined, in the place a parse
    /// gives it (a type's entries are in the order of their first definition); a type's location moving by the file's own mentions
    /// ([`PatchType::mention`]: the smallest (specificity, location) pair wins, as in a parse). Refused (an `Err`, and the caller parses
    /// the whole tree): a new type, a var declared, valued or re-valued differently, a definition added to or removed from a proc another
    /// file defines too, a changed signature of such a proc, a type whose mentions in the file became less specific while it was located
    /// there. An accepted edit gives the tree a full parse of the new text gives, up to the symbol ids of new proc declarations (nothing
    /// reads them).
    pub fn splice_patch_ex(&mut self, file: crate::FileId, patch: &FilePatch) -> Result<Spliced, String> {
        use std::collections::{HashMap, HashSet};
        let in_file = |l: &Location| l.file == file;
        let mut p_type: HashMap<&str, &PatchType> = HashMap::new();
        let mut p_vals: HashMap<(&str, &str), &VarValue> = HashMap::new();
        let mut p_var_decls: HashMap<(&str, &str), &VarDeclaration> = HashMap::new();
        let mut p_procs: HashMap<(&str, &str), &Vec<ProcValue>> = HashMap::new();
        let mut p_proc_decls: HashMap<(&str, &str), &ProcDeclaration> = HashMap::new();
        // Each type's proc entries in the patch, in the partial tree's order (the order the file defines them in).
        let mut p_type_procs: HashMap<&str, Vec<&str>> = HashMap::new();
        // The file's first mention of each type it mentions.
        let firsts: HashMap<&str, Location> = patch.types.iter().filter_map(|t| t.first.map(|f| (t.path.as_str(), f))).collect();
        let mut moved = false;
        // Include expansion and builtins can make unrelated graph ranges
        // non-monotonic in Location order. A line move wholly within this
        // file cannot change their order. Compare actual parser order for
        // the affected file before falling back to a global permutation.
        let mut relocated = false;
        let mut old_range = None;
        let mut old_end = 0;
        let mut old_count = 0;
        for (index, t) in self.graph.iter().enumerate().skip(1) {
            if t.created.file == file {
                old_range.get_or_insert(index);
                old_end = index + 1;
                old_count += 1;
            }
        }
        let was_sorted = self.graph[1..].windows(2).all(|p| p[0].created <= p[1].created);
        for t in self.graph.iter_mut().skip(1) {
            if t.created.is_builtins() { continue; }
            let first = firsts.get(t.path.as_str()).copied();
            if t.created.file != file && !first.is_some_and(|f| f < t.created) { continue; }
            let foreign = t.file_mentions.iter().filter(|(_, _, f)| f.file != file).map(|m| m.2).min();
            let creation = first.into_iter().chain(foreign).min()
                .ok_or_else(|| format!("type {} lost its last mention", t.path))?;
            relocated |= creation.file != t.created.file;
            moved |= creation != t.created;
            t.created = creation;
        }
        if moved && self.graph[1..].windows(2).any(|p| p[0].created > p[1].created) {
            let same_order = !relocated && old_range.is_some_and(|start| {
                old_end - start == old_count &&
                self.graph[start..old_end].iter().map(|t| t.path.as_str()).eq(
                    patch.types.iter().filter_map(|t| {
                        t.first?;
                        let index = self.types.get(t.path.as_str())?.index();
                        (start..old_end).contains(&index).then_some(t.path.as_str())
                    })
                )
            });
            if !same_order {
                if !was_sorted { return Err("ambiguous creation order in the original type graph".into()); }
                self.reorder_created()?;
            }
        }
        // Types the file adds go into the graph first, where a parse makes them; their procs are then the file's own entries below.
        if patch.types.iter().any(|t| t.repeated_fields) {
            return Err("patch has overlapping field definitions".into());
        }
        let added = self.add_patch_types(file, patch)?;
        for t in &patch.types {
            p_type.insert(t.path.as_str(), t);
            for (name, v) in &t.vals {
                p_vals.insert((t.path.as_str(), name.as_str()), v);
            }
            for (name, d) in &t.var_decls {
                p_var_decls.insert((t.path.as_str(), name.as_str()), d);
            }
            for (name, vals) in &t.procs {
                p_procs.insert((t.path.as_str(), name.as_str()), vals);
                p_type_procs.entry(t.path.as_str()).or_default().push(name.as_str());
            }
            for (name, d) in &t.proc_decls {
                p_proc_decls.insert((t.path.as_str(), name.as_str()), d);
            }
        }
        let mut out = Spliced { changed: added, structural: added > 0, fields_changed: false };
        let mut seen_var_decls = 0usize;
        let mut used_procs: HashSet<(String, String)> = HashSet::new();
        let mut used_proc_decls: HashSet<(String, String)> = HashSet::new();
        for t in self.graph.iter_mut() {
            let path_owned = t.path.clone();
            let path = path_owned.as_str();
            let pt = p_type.get(path).copied();
            if !path.is_empty() {
                let mention = pt.and_then(|p| p.mention);
                t.file_mentions.retain(|(_, loc, _)| loc.file != file);
                if let (Some((s, loc)), Some(first)) = (mention, pt.and_then(|p| p.first)) {
                    t.file_mentions.push((s as usize, loc, first));
                    t.file_mentions.sort_unstable();
                }
                if in_file(&t.location) && !t.file_mentions.is_empty() && (pt.is_none() || mention.is_some()) {
                    let (specificity, location, _) = t.file_mentions[0];
                    t.location = location;
                    t.location_specificity = specificity;
                } else if in_file(&t.location) {
                    match (mention, pt.and_then(|p| p.location)) {
                        // The file made the location: its best mention now is the location while it is no less specific (every other
                        // file's mentions lost to the old one, so they lose to an equal or better one here).
                        (Some((s, l)), _) if s as usize <= t.location_specificity => {
                            t.location = l;
                            t.location_specificity = s as usize;
                        }
                        (Some(_), _) => return Err(format!("type {path}: its mentions in the file became less specific")),
                        // A patch without mentions (from a tree that did not record them): the location it gives, as before.
                        (None, Some(l)) => t.location = l,
                        (None, None) => return Err(format!("type {path} is no longer located in the file")),
                    }
                } else if let Some((s, l)) = mention {
                    // Another file made the location and every mention this file had lost to it: a new one wins only if smaller.
                    if (s as usize, l) < (t.location_specificity, t.location) {
                        t.location = l;
                        t.location_specificity = s as usize;
                        out.changed += 1;
                    }
                }
            }
            // Replace an independently owned field set in source order. A declaration
            // and its initializer must belong to the same file. Preserve older
            // files' order even if several declarations share a macro location.
            let local = |v: &TypeVar| !v.overwritten && in_file(&v.value.location)
                && v.declaration.as_ref().is_some_and(|d| d.location == v.value.location);
            let before: Vec<_> = t.vars.iter().filter(|(_, v)| local(v)).map(|(n, _)| n.as_str()).collect();
            let fresh: Vec<_> = pt.into_iter().flat_map(|p| &p.var_decls)
                .filter(|(name, _)| t.vars.get(name).is_none_or(&local)).collect();
            if !before.iter().copied().eq(fresh.iter().map(|(n, _)| n.as_str())) {
                if path.is_empty() || t.vars.values().any(|v| v.overwritten)
                    || before.contains(&"parent_type") || fresh.iter().any(|(n,_)| n == "parent_type") {
                    return Err(format!("ambiguous field order on {path}"));
                }
                let mut entries: Vec<_> = std::mem::take(&mut t.vars).into_iter().filter(|(_, v)| !local(v)).collect();
                if entries.windows(2).any(|w| w[0].1.value.location > w[1].1.value.location) {
                    return Err(format!("unordered fields on {path}"));
                }
                for (name, d) in fresh {
                    let value = p_vals.get(&(path, name.as_str())).filter(|v| v.location == d.location)
                        .ok_or_else(|| format!("shared initializer on {path}/{name}"))?;
                    entries.push((name.clone(), TypeVar { value: (**value).clone(), declaration: Some(d.clone()), overwritten: false }));
                }
                entries.sort_by_key(|(_, v)| v.value.location);
                t.vars.extend(entries);
                out.fields_changed = true;
                out.structural = true;
                out.changed += 1;
            }
            for (name, tv) in t.vars.iter_mut() {
                let key = (path, name.as_str());
                let independent = local(tv);
                if in_file(&tv.value.location) {
                    let Some(p) = p_vals.get(&key) else { return Err(format!("var value {path}/{name} is gone")) };
                    if p.expression != tv.value.expression {
                        if name == "parent_type" || path.is_empty() || !local(tv) {
                            return Err(format!("var value {path}/{name} changed"));
                        }
                        out.fields_changed = true;
                        out.structural = true;
                        out.changed += 1;
                    }
                    // Equal up to locations (a `Spanned` term compares its element only): take the new spans.
                    tv.value.location = p.location;
                    tv.value.expression = p.expression.clone();
                    tv.value.docs = p.docs.clone();
                }
                if let Some(d) = tv.declaration.as_mut() {
                    if in_file(&d.location) {
                        let Some(p) = p_var_decls.get(&key) else { return Err(format!("var declaration {path}/{name} is gone")) };
                        if p.var_type != d.var_type {
                            if !independent || path.is_empty() || name == "parent_type" {
                                return Err(format!("var declaration {path}/{name} changed"));
                            }
                            out.fields_changed = true;
                            out.structural = true;
                            out.changed += 1;
                        }
                        d.location = p.location;
                        d.var_type = p.var_type.clone();
                        seen_var_decls += 1;
                    }
                }
            }
            // The entries the file alone defines: every definition and the declaration are in it. The patch replaces them whole.
            let owned: HashSet<String> = t
                .procs
                .iter()
                .filter(|(_, tp)| tp.value.iter().all(|v| in_file(&v.location)) && tp.declaration.as_ref().is_none_or(|d| in_file(&d.location)))
                .map(|(n, _)| n.clone())
                .collect();
            // The patch's entries that are the file's alone after the edit: owned ones, and names the type has no entry for.
            let fresh: Vec<&str> = p_type_procs.get(path).map(|v| v.iter().copied().filter(|n| owned.contains(*n) || !t.procs.contains_key(*n)).collect()).unwrap_or_default();
            if !owned.is_empty() || !fresh.is_empty() {
                // A parse makes a type's entries in the order of their first definition; a tree that is not in that order (an older
                // splice moved definitions within a file) cannot say where a new one goes.
                let keys: Vec<Location> = t.procs.values().map(first_mention).collect();
                if keys.windows(2).any(|w| w[1] < w[0]) {
                    return Err(format!("the procs of {path} are not in definition order"));
                }
            }
            for (name, tp) in t.procs.iter_mut() {
                if owned.contains(name) {
                    continue;
                }
                let key = (path, name.as_str());
                let mine: Vec<usize> = tp.value.iter().enumerate().filter(|(_, v)| in_file(&v.location)).map(|(i, _)| i).collect();
                if !mine.is_empty() {
                    let Some(p) = p_procs.get(&key) else { return Err(format!("proc {path}/{name} is gone")) };
                    if p.len() != mine.len() {
                        return Err(format!("proc {path}/{name}: {} definitions, now {}", mine.len(), p.len()));
                    }
                    for (i, v) in mine.iter().zip(p.iter()) {
                        let same_params = tp.value[*i].parameters.len() == v.parameters.len()
                            && tp.value[*i].parameters.iter().zip(v.parameters.iter()).all(|(a, b)| a.name == b.name && a.var_type == b.var_type && a.input_type == b.input_type);
                        if !same_params || tp.value[*i].code.is_some() != v.code.is_some() {
                            return Err(format!("proc {path}/{name}: the signature changed"));
                        }
                        if tp.value[*i].code != v.code || tp.value[*i].parameters != v.parameters || tp.value[*i].location != v.location {
                            out.changed += 1;
                        }
                        tp.value[*i] = v.clone();
                    }
                    used_procs.insert((path.to_string(), name.clone()));
                }
                if let Some(d) = tp.declaration.as_mut() {
                    if in_file(&d.location) {
                        let Some(p) = p_proc_decls.get(&key) else { return Err(format!("proc declaration {path}/{name} is gone")) };
                        if p.kind != d.kind || p.return_type != d.return_type || p.flags != d.flags {
                            return Err(format!("proc declaration {path}/{name} changed"));
                        }
                        d.location = p.location;
                        d.return_type = p.return_type.clone();
                        used_proc_decls.insert((path.to_string(), name.clone()));
                    }
                }
            }
            if owned.is_empty() && fresh.is_empty() {
                continue;
            }
            // Rebuild the entries: the others as they are, the file's own from the patch, in the order of first definition. A tie between
            // one of each (two entries first defined at one spot, as one macro can) has no known order.
            let before: Vec<(String, String)> = t.procs.iter().map(|(n, tp)| (n.clone(), proc_shape(tp))).collect();
            let old = std::mem::take(&mut t.procs);
            let mut entries: Vec<(Location, bool, String, TypeProc)> = Vec::with_capacity(old.len() + fresh.len());
            for (name, tp) in old {
                if !owned.contains(&name) {
                    entries.push((first_mention(&tp), false, name, tp));
                }
            }
            for name in &fresh {
                let key = (path, *name);
                let value: Vec<ProcValue> = p_procs.get(&key).map(|v| (*v).clone()).unwrap_or_default();
                if value.is_empty() {
                    return Err(format!("proc {path}/{name} has a declaration and no definition"));
                }
                let declaration = p_proc_decls.get(&key).map(|d| (*d).clone());
                if declaration.is_some() {
                    used_proc_decls.insert((path.to_string(), name.to_string()));
                }
                used_procs.insert((path.to_string(), name.to_string()));
                let tp = TypeProc { value, declaration };
                entries.push((first_mention(&tp), true, name.to_string(), tp));
            }
            // Stable: the other entries keep their order among themselves, the file's keep the patch's.
            entries.sort_by_key(|e| e.0);
            if entries.windows(2).any(|w| w[0].0 == w[1].0 && w[0].1 != w[1].1) {
                return Err(format!("the procs of {path}: two entries are first defined at one spot"));
            }
            let mut rebuilt: IndexMap<String, TypeProc, RandomState> = IndexMap::with_capacity_and_hasher(entries.len(), Default::default());
            for (_, _, name, tp) in entries {
                rebuilt.insert(name, tp);
            }
            t.procs = rebuilt;
            let after: Vec<(String, String)> = t.procs.iter().map(|(n, tp)| (n.clone(), proc_shape(tp))).collect();
            if before != after {
                out.structural = true;
            }
            out.changed += owned.len().max(fresh.len());
        }
        // Everything the new text defines must have had a place in the old tree or be an entry of its own (a var, or a definition of a
        // proc another file defines too, is a structure change). A var value the file sets that a later file overrides is not in the
        // tree either way.
        if seen_var_decls != p_var_decls.len() {
            return Err("the file declares a new var".to_string());
        }
        if let Some((path, name)) = p_procs.keys().find(|(p, n)| !used_procs.contains(&(p.to_string(), n.to_string()))) {
            return Err(format!("the file adds a definition of {path}/{name}, which another file defines too"));
        }
        if let Some((path, name)) = p_proc_decls.keys().find(|(p, n)| !used_proc_decls.contains(&(p.to_string(), n.to_string()))) {
            return Err(format!("the file declares {path}/{name}, which another file defines"));
        }
        for (path, name) in p_vals.keys() {
            let ix = if path.is_empty() { Some(NodeIndex(0)) } else { self.types.get(*path).copied() };
            let Some(ix) = ix else { return Err(format!("var value {path}/{name}: no such type")) };
            if self.graph[ix.index()].vars.get(*name).is_none() {
                return Err(format!("var value {path}/{name} is new"));
            }
        }
        Ok(out)
    }
}

impl ObjectTree {
    /// Fold once after all file patches have been installed. A reference
    /// may point across files or into an inherited initializer.
    pub fn refold_fields(&mut self) -> Result<(), String> {
        for t in &mut self.graph {
            for v in t.vars.values_mut() {
                if v.value.location.file != Location::builtins().file {
                    v.value.constant = None;
                    v.value.being_evaluated = false;
                }
            }
        }
        let ctx = crate::Context::default();
        super::constants::evaluate_all(&ctx, self);
        if ctx.errors().iter().any(|e| e.severity() == crate::Severity::Error) {
            return Err("field edits require fresh initializer diagnostics".into());
        }
        Ok(())
    }

    /// The type graph in `n` slices (each serializes on its own) and the path index: see [`ObjectTree::from_parts`].
    pub fn parts(&self, n: usize) -> (Vec<&[Type]>, &BTreeMap<String, NodeIndex>) {
        let size = self.graph.len().div_ceil(n.max(1)).max(1);
        (self.graph.chunks(size).collect(), &self.types)
    }

    /// The tree [`ObjectTree::parts`] described, its slices concatenated in order.
    pub fn from_parts(slices: Vec<Vec<Type>>, types: BTreeMap<String, NodeIndex>) -> ObjectTree {
        let mut graph = Vec::with_capacity(slices.iter().map(|s| s.len()).sum());
        for s in slices {
            graph.extend(s);
        }
        ObjectTree { graph, types }
    }
}

impl ObjectTree {
    /// Forgets every proc's body range. Its end is the location of the first token after the body, which for the last proc of a file is
    /// in whatever file the parse read next: a fact of the include order, not of the file. FluffStation's analyzer never reads it, and a
    /// tree without it is the same whether a file was parsed alone or with the rest (`splice_file`).
    pub fn drop_body_ranges(&mut self) {
        for t in self.graph.iter_mut() {
            for tp in t.procs.values_mut() {
                for v in tp.value.iter_mut() {
                    v.body_range = None;
                }
            }
        }
    }
}


// ----------------------------------------------------------------------------
// Lazily decoded proc bodies (FluffStation's analyzer: tools/analyze/src/sem/model_store.rs)

/// A proc body. Parsed, it holds the block; read back from storage, it holds the encoded bytes and decodes them on first use, so a tree read
/// from disk pays only for the bodies something looks at. Derefs to `Option<Block>`.
pub struct LazyCode {
    cell: std::sync::OnceLock<Option<Block>>,
    raw: Option<Box<[u8]>>,
}

/// When set, a parsed proc body is encoded as soon as it is built and decoded again only when something reads it, so a full parse holds
/// compact bytes instead of every body's syntax tree (several times larger). It costs an encode per body at parse time and a decode per
/// body read, so it is for a process that parses the whole tree and reads a few bodies (the analyzer's oracle test), not a lint run.
static COMPACT_PARSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turns compact parsing on or off; the code codec (`set_code_codec`) must be installed first.
pub fn set_compact_parse(on: bool) {
    COMPACT_PARSE.store(on, std::sync::atomic::Ordering::Relaxed);
}

impl LazyCode {
    /// A body straight from the parser: held as the block, or encoded at once under `set_compact_parse`.
    fn parsed(code: Option<Block>) -> LazyCode {
        if COMPACT_PARSE.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(enc) = ENCODER.get() {
                return LazyCode { cell: std::sync::OnceLock::new(), raw: Some(enc(&code).into_boxed_slice()) };
            }
        }
        LazyCode::from(code)
    }

    /// Whether the body was read back and not decoded yet.
    pub fn is_encoded(&self) -> bool {
        self.cell.get().is_none()
    }

    /// Whether there is a body, without decoding it (the codec stores an `Option` with a leading tag byte, 1 for `Some`, as bincode
    /// does: `set_code_codec`).
    pub fn has_body(&self) -> bool {
        match (self.cell.get(), &self.raw) {
            (Some(c), _) => c.is_some(),
            (None, Some(raw)) => raw.first() == Some(&1),
            (None, None) => false,
        }
    }

    fn get(&self) -> &Option<Block> {
        self.cell.get_or_init(|| match &self.raw {
            Some(b) => {
                DECODED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                    let bt = std::backtrace::Backtrace::force_capture().to_string();
                    let frame = bt.lines().map(|l| l.trim()).filter(|l| l.contains("analyze_core::")).take(3).collect::<Vec<_>>().join(" <- ");
                    *PROBES.lock().unwrap().entry(frame).or_default() += 1;
                }
                bincode_lite_decode(b)
            }
            None => None,
        })
    }
}

/// The encoding of a body is `serde`'s through the crate the caller stores with; the tree only keeps the bytes. The decoder is installed by the
/// caller (`set_code_decoder`) before a tree with encoded bodies is used.
static DECODED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Set to record who decodes bodies (`decode_probes`).
pub static PROBE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PROBES: std::sync::Mutex<std::collections::BTreeMap<String, usize>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// How many stored bodies were decoded so far.
pub fn decoded_count() -> usize {
    DECODED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Who decoded bodies (with `PROBE` set): first analyzer frames -> count.
pub fn decode_probes() -> Vec<(String, usize)> {
    PROBES.lock().unwrap().iter().map(|(k, v)| (k.clone(), *v)).collect()
}

static DECODER: std::sync::OnceLock<fn(&[u8]) -> Option<Block>> = std::sync::OnceLock::new();
static ENCODER: std::sync::OnceLock<fn(&Option<Block>) -> Vec<u8>> = std::sync::OnceLock::new();

/// Installs the functions that encode and decode a body (the analyzer uses bincode).
pub fn set_code_codec(encode: fn(&Option<Block>) -> Vec<u8>, decode: fn(&[u8]) -> Option<Block>) {
    let _ = ENCODER.set(encode);
    let _ = DECODER.set(decode);
}

fn bincode_lite_decode(b: &[u8]) -> Option<Block> {
    (DECODER.get().expect("set_code_codec before reading a stored tree"))(b)
}

impl From<Option<Block>> for LazyCode {
    fn from(code: Option<Block>) -> LazyCode {
        let cell = std::sync::OnceLock::new();
        let _ = cell.set(code);
        LazyCode { cell, raw: None }
    }
}

impl std::ops::Deref for LazyCode {
    type Target = Option<Block>;
    fn deref(&self) -> &Option<Block> {
        self.get()
    }
}

impl Clone for LazyCode {
    fn clone(&self) -> LazyCode {
        match (self.cell.get(), &self.raw) {
            (None, Some(raw)) => LazyCode { cell: std::sync::OnceLock::new(), raw: Some(raw.clone()) },
            _ => LazyCode::from(self.get().clone()),
        }
    }
}

impl PartialEq for LazyCode {
    fn eq(&self, other: &LazyCode) -> bool {
        self.get() == other.get()
    }
}

impl fmt::Debug for LazyCode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.get().fmt(f)
    }
}

impl GetSize for LazyCode {}

impl serde::Serialize for LazyCode {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match (self.cell.get(), &self.raw) {
            (None, Some(raw)) => s.serialize_bytes(raw),
            _ => {
                let enc = ENCODER.get().expect("set_code_codec before writing a tree");
                s.serialize_bytes(&enc(self.get()))
            }
        }
    }
}

impl<'de> serde::Deserialize<'de> for LazyCode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<LazyCode, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Box<[u8]>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an encoded proc body")
            }
            fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Box<[u8]>, E> {
                Ok(v.into())
            }
            fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> Result<Box<[u8]>, E> {
                Ok(v.into_boxed_slice())
            }
        }
        let raw = d.deserialize_byte_buf(V)?;
        Ok(LazyCode { cell: std::sync::OnceLock::new(), raw: Some(raw) })
    }
}

/// What a run of the hosting analyzer left in this crate's statics, cleared before its next request in the same process.
pub fn reset_run_state() {
    COMPACT_PARSE.store(false, std::sync::atomic::Ordering::Relaxed);
    DECODED.store(0, std::sync::atomic::Ordering::Relaxed);
    PROBE.store(false, std::sync::atomic::Ordering::Relaxed);
    PROBES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

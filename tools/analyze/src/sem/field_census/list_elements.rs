//! Element trust for typed lists (`var/list/T/x`): a list location's elements read as `T` in the strict census only when every way an
//! element gets into the list was judged, so `L[i]` and `for (x in L)` start from a `T` (or null) with no run-time check.
//!
//! A list location here is a field, global or declared local whose declaration names an element type. Its elements are trusted when the
//! location itself is (`Strict`) and:
//!
//! - every store of the whole list is a list made here whose members prove (`list(a, b)` with no keys, `list()`, `new /list(n)`, a
//!   `.Copy()` of a trusted list of a fitting element type), null, or a trusted list location of the same element type (the two then
//!   share one list, so the types must be equal);
//! - every element store proves: `L[i] = v` with a number index judges `v`; with another index the key becomes an element and is judged
//!   (the associated value is not an element and reads as unknown); `L += v`, `L |= v`, `L ^= v`, `L.Add(v)`, `L.Insert(i, v)`,
//!   `L.Splice(a, b, v)` judge `v`, and a list `v` adds its elements, so it must be a trusted list of a fitting element type
//!   or an unkeyed literal whose members fit;
//! - the list never escapes: a read of the location as a whole value anywhere but as the receiver of an index, `.len` or a list
//!   method the rules above cover, an `in` operand, a condition, an operand of an operator that makes a new value, or a whole store into a
//!   location of the same element type, hands the list to code that may add anything to it, so the location is not trusted.
//!
//! Like the rest of the strict census, a location is distrusted in one pass and the next pass reads it without its element type, until
//! nothing changes.

use dreammaker::ast::{AssignOp, BinaryOp, Expression, Follow, PropertyAccessKind, Statement, Term};

use super::{Decl, ProcCx, St, Verdict};

/// A list location whose elements the strict census may trust.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::sem) enum ElemLoc {
    /// (declaring type, var): a type var, static or global.
    Field(String, String),
    /// (owner type, proc, ordinal, local).
    Local(String, String, usize, String),
    /// (proc name, parameter): every definition of the name, as the parameter trust keys it (`ParamStatic`). Each argument is a whole
    /// store into it, and a caller's list it is given stays the caller's: a trusted list passed to it keeps its trust while the parameter's
    /// own element stores and reads are judged and it does not escape.
    Param(String, String),
}

/// Why a list location's elements are not trusted (the sidecar's `#elements blocked` counts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::sem) enum Why {
    /// The program reaches the var by name (`by_name.rs`).
    ReachedByName,
    /// A whole store of the list is not a list made here of proven members, null, or a trusted list of the same element type.
    WholeStore,
    /// A `for (x in ...)` variable: each element of another list is stored into it.
    LoopVar,
    /// An element store (`L[i] =`, `+=`, `Add`, ...) is not proven to fit.
    ElementStore,
    /// The list is read as a whole value that something may keep (stored, passed, returned, put in a list).
    Escapes,
    /// A list method that may add anything.
    OtherMethod,
    /// An assignment operator other than the judged ones.
    OtherOperator,
    /// Something follows the list other than an index, `.len`, `!` or a method (a field read, a `:` access).
    OtherFollow,
}

impl Why {
    pub(in crate::sem) fn label(self) -> &'static str {
        match self {
            Why::ReachedByName => "reached by name",
            Why::WholeStore => "whole store",
            Why::LoopVar => "loop variable",
            Why::ElementStore => "element store",
            Why::Escapes => "escapes",
            Why::OtherMethod => "other method",
            Why::OtherOperator => "other operator",
            Why::OtherFollow => "other follow",
        }
    }
}

/// List methods that add no element and keep the list where it is.
const READ_METHODS: &[&str] = &["Find", "FindLast", "Remove", "RemoveAll", "Cut", "Swap", "Copy", "Join"];

/// Built-ins that read a list argument and keep no hold of it.
const READ_BUILTINS: &[&str] = &["length", "islist", "isnull", "istype", "jointext", "max", "min", "pick"];

impl<'a, 's> ProcCx<'a, 's> {
    /// The list location `e` reads as a whole, with its declared element type.
    pub(super) fn elem_loc(&self, e: &Expression) -> Option<(ElemLoc, String)> {
        if let Expression::Base { term, follow } = e {
            if follow.is_empty() {
                match &term.elem {
                    Term::Expr(inner) => return self.elem_loc(inner),
                    Term::Ident(n) => {
                        if let Some(l) = self.locals.get(n.as_str()) {
                            return match &l.declared {
                                Some(Decl::List(Some(t))) if !l.redeclared => Some((
                                    if l.param {
                                        ElemLoc::Param(self.proc_name.clone(), n.to_string())
                                    } else {
                                        ElemLoc::Local(self.owner_path(), self.proc_name.clone(), self.ordinal, n.to_string())
                                    },
                                    t.clone(),
                                )),
                                _ => None,
                            };
                        }
                    }
                    _ => {}
                }
            } else if !matches!(follow.last().map(|f| &f.elem), Some(Follow::Field(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, _))) {
                return None;
            }
        }
        let fi = self.resolve_field(e)?;
        let f = &self.c.fields[fi];
        match &f.decl {
            Decl::List(Some(t)) => Some((ElemLoc::Field(f.owner.clone(), f.name.clone()), t.clone())),
            _ => None,
        }
    }

    /// Whether `alts`, the values an element store puts in a list of `elem`, all fit.
    fn elem_fits(&self, elem: &str, alts: &[St]) -> bool {
        self.c.judge(&Decl::Obj(elem.to_string()), alts) == Verdict::Proven
    }

    /// Whether the values of `alts` are lists whose trusted elements fit `elem` (or null): adding them adds only fitting elements.
    fn lists_fit(&self, elem: &str, alts: &[St]) -> bool {
        alts.iter().all(|a| match a {
            St::Null => true,
            St::List(Some(e)) => self.c.subtype(e, elem) == Some(true),
            _ => false,
        })
    }

    /// A non-mutating list operator produces a fresh list. Subtraction and
    /// intersection only remove values. Addition, union and symmetric difference
    /// must also account for every possible element from the right.
    pub(super) fn list_result(&self, left: &[St], added: Option<&[St]>) -> St {
        if self.c.strict.is_none() {
            return left[0].clone();
        }
        let [St::List(Some(elem))] = left else { return St::List(None) };
        if added.is_some_and(|v| !self.added_values_fit(elem, v)) {
            return St::List(None);
        }
        St::List(Some(elem.clone()))
    }

    fn added_values_fit(&self, elem: &str, v: &[St]) -> bool {
        !v.is_empty() && v.iter().all(|s| match s {
            St::List(_) => self.lists_fit(elem, std::slice::from_ref(s)),
            _ => self.elem_fits(elem, std::slice::from_ref(s)),
        })
    }

    /// Only a fresh, non-null left operand ensures that DM dispatches a list
    /// operation. An ordinary declared list may still be null.
    fn fresh_list_fits(&self, elem: &str, value: &Expression) -> bool {
        match value {
            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                Term::Expr(inner) => self.fresh_list_fits(elem, inner),
                Term::List(_) => self.whole_store_ok(elem, value),
                _ => false,
            },
            Expression::Base { follow, .. } => {
                // One direct call: no earlier safe navigation can skip the copy.
                matches!(&**follow, [f] if matches!(&f.elem, Follow::Call(PropertyAccessKind::Dot, m, _) if m.as_str() == "Copy"))
                    && self.whole_store_ok(elem, value)
            }
            Expression::BinaryOp { op: BinaryOp::Add | BinaryOp::BitOr | BinaryOp::BitXor, lhs, rhs } => {
                self.fresh_list_fits(elem, lhs) && self.addition_fits(elem, rhs)
            }
            Expression::BinaryOp { op: BinaryOp::Sub | BinaryOp::BitAnd, lhs, .. } => self.fresh_list_fits(elem, lhs),
            _ => false,
        }
    }

    /// List addition flattens one level. Check a literal member by member, including when
    /// a conditional selects a single element on one branch and a list on the other.
    fn addition_fits(&self, elem: &str, value: &Expression) -> bool {
        match value {
            Expression::TernaryOp { if_, else_, .. } => return self.addition_fits(elem, if_) && self.addition_fits(elem, else_),
            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                Term::Expr(inner) => return self.addition_fits(elem, inner),
                Term::List(_) => return self.whole_store_ok(elem, value),
                _ => {}
            },
            _ => {}
        }
        self.added_values_fit(elem, &self.eval(value))
    }

    /// Aliases share mutations in both directions. The source must lose its trust if
    /// the previous pass found that the destination escapes or accepts a bad store.
    fn alias_escapes(&self, dest: &ElemLoc, elem: &str, value: &Expression) -> bool {
        if self.c.strict.as_ref().is_some_and(|st| st.elems.contains(dest)) {
            return true;
        }
        // A conditional can select an alias or a fresh fallback list. Only an
        // alias with the same element declaration can stay in the trust set.
        match value {
            Expression::TernaryOp { if_, else_, .. } => self.alias_escapes(dest, elem, if_) || self.alias_escapes(dest, elem, else_),
            Expression::BinaryOp { op: BinaryOp::Or | BinaryOp::And, lhs, rhs } => {
                self.alias_escapes(dest, elem, lhs) || self.alias_escapes(dest, elem, rhs)
            }
            Expression::Base { term, follow } if follow.is_empty() && matches!(term.elem, Term::Null | Term::List(_)) => false,
            _ => !self.elem_loc(value).is_some_and(|(_, e)| e == elem),
        }
    }

    /// Whether storing `rhs` as the whole list of a location of `elem` keeps its elements `elem`.
    fn whole_store_ok(&self, elem: &str, rhs: &Expression) -> bool {
        match rhs {
            Expression::TernaryOp { if_, else_, .. } => return self.whole_store_ok(elem, if_) && self.whole_store_ok(elem, else_),
            Expression::BinaryOp { op: BinaryOp::Or | BinaryOp::And, lhs, rhs } => return self.whole_store_ok(elem, lhs) && self.whole_store_ok(elem, rhs),
            Expression::BinaryOp { .. } => return self.fresh_list_fits(elem, rhs),
            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                Term::Expr(inner) => return self.whole_store_ok(elem, inner),
                Term::Null => return true,
                Term::List(items) => {
                    return items.iter().all(|it| !matches!(it, Expression::AssignOp { .. }) && self.elem_fits(elem, &self.eval(it)));
                }
                Term::NewImplicit { .. } => return true,
                Term::NewPrefab { prefab, .. } => return super::prefab_abs(prefab).is_some_and(|p| p == "/list"),
                _ => {}
            },
            Expression::Base { term, follow } => {
                if let Some(Follow::Call(_, m, _)) = follow.last().map(|f| &f.elem) {
                    if m.as_str() == "Copy" {
                        let recv = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                        return self.lists_fit(elem, &self.eval(&recv));
                    }
                }
            }
            _ => {}
        }
        if let Some((_, e)) = self.elem_loc(rhs) {
            // The same list under two names: both must hold the same type, and the source must be trusted (its read keeps the type).
            return e == elem && matches!(&self.eval(rhs)[..], [St::List(Some(x))] if x == elem);
        }
        let v = self.eval(rhs);
        // Otherwise a list the host makes fresh (`view()`, `block()`) or keeps of its class (`contents`), or null. Any other list belongs to
        // whoever made it, who may add anything to it later.
        let host_made = match rhs {
            Expression::Base { term, follow } if follow.is_empty() => {
                matches!(&term.elem, Term::Call(n, _) if self.c.sem.objtree.root().get_proc(n.as_str()).is_some_and(|p| p.is_builtin()))
            }
            Expression::Base { follow, .. } => matches!(follow.last().map(|f| &f.elem), Some(Follow::Field(_, n)) if n.as_str() == "contents"),
            _ => false,
        };
        if host_made { !v.is_empty() && self.lists_fit(elem, &v) } else { v.iter().all(|s| matches!(s, St::Null)) }
    }

    /// Judges one statement's own expressions (not its nested blocks') for the list locations they store into or let escape.
    pub(super) fn elem_stmt(&self, st: &Statement, bad: &mut Vec<(ElemLoc, Why)>) {
        match st {
            Statement::Return(Some(e)) | Statement::Throw(e) => self.elem_expr(e, true, bad),
            Statement::Var(v) => {
                if let Some(value) = &v.value {
                    self.elem_local_init(v.name.as_str(), value, bad);
                }
            }
            Statement::Vars(vs) => {
                for v in vs.iter() {
                    if let Some(value) = &v.value {
                        self.elem_local_init(v.name.as_str(), value, bad);
                    }
                }
            }
            Statement::ForList(fl) => {
                // The loop stores each element of its list into the variable: not a list made here.
                let var = Expression::Base { term: Box::new(dreammaker::ast::Spanned::new(Default::default(), Term::Ident(fl.name.to_string()))), follow: Box::new([]) };
                if let Some((loc, _)) = self.elem_loc(&var) {
                    bad.push((loc, Why::LoopVar));
                }
                if let Some(l) = &fl.in_list {
                    self.elem_expr(l, false, bad);
                }
            }
            Statement::ForKeyValue(fk) => {
                if let Some(l) = &fk.in_list {
                    self.elem_expr(l, false, bad);
                }
            }
            Statement::ForLoop { init, inc, test, .. } => {
                for s in [init, inc].into_iter().flatten() {
                    self.elem_stmt(s, bad);
                }
                if let Some(t) = test {
                    self.elem_expr(t, false, bad);
                }
            }
            other => {
                for e in super::super::ast::stmt_exprs(other) {
                    self.elem_expr(e, false, bad);
                }
            }
        }
    }

    /// A field's initializer or a type's override of it: a whole store of the list.
    pub(super) fn elem_field_init(&self, fi: usize, value: &Expression, bad: &mut Vec<(ElemLoc, Why)>) {
        let f = &self.c.fields[fi];
        match &f.decl {
            Decl::List(Some(elem)) => {
                let loc = ElemLoc::Field(f.owner.clone(), f.name.clone());
                if !self.whole_store_ok(elem, value) {
                    bad.push((loc.clone(), Why::WholeStore));
                }
                self.elem_expr(value, self.alias_escapes(&loc, elem, value), bad);
            }
            _ => self.elem_expr(value, true, bad),
        }
    }

    /// A call's arguments: each is a whole store into its parameter when the parameter declares an element type, and a trusted list of
    /// that same type passed to it does not escape while the parameter keeps its own element trust (the previous pass's). Any other
    /// argument is kept by the callee.
    fn elem_args(&self, proc: &str, args: &[Expression], bad: &mut Vec<(ElemLoc, Why)>) {
        let ps = self.c.param_static.as_deref();
        for (i, a) in args.iter().enumerate() {
            let (param, value) = match a {
                Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => match lhs.as_term() {
                    Some(Term::Ident(n)) => (Some(n.to_string()), &**rhs),
                    Some(Term::String(n)) => (Some(n.to_string()), &**rhs),
                    _ => (None, a),
                },
                _ => (ps.filter(|ps| !ps.unordered.contains(proc)).and_then(|ps| ps.order.get(proc)).and_then(|o| o.get(i).cloned()), a),
            };
            let elem = param.as_ref().and_then(|p| ps.and_then(|ps| ps.decl.get(&(proc.to_string(), p.clone())))).and_then(|d| match d {
                Decl::List(Some(t)) => Some(t.clone()),
                _ => None,
            });
            let mut escaping = true;
            if let (Some(p), Some(elem)) = (param, elem) {
                let loc = ElemLoc::Param(proc.to_string(), p);
                if !self.whole_store_ok(&elem, value) {
                    bad.push((loc.clone(), Why::WholeStore));
                }
                escaping = self.alias_escapes(&loc, &elem, value);
            }
            self.elem_expr(value, escaping, bad);
        }
    }

    fn elem_local_init(&self, name: &str, value: &Expression, bad: &mut Vec<(ElemLoc, Why)>) {
        let var = Expression::Base { term: Box::new(dreammaker::ast::Spanned::new(Default::default(), Term::Ident(name.into()))), follow: Box::new([]) };
        match self.elem_loc(&var) {
            Some((loc, elem)) => {
                if !self.whole_store_ok(&elem, value) {
                    bad.push((loc.clone(), Why::WholeStore));
                }
                self.elem_expr(value, self.alias_escapes(&loc, &elem, value), bad);
            }
            None => self.elem_expr(value, true, bad),
        }
    }

    /// Walks `e`; `escaping`: its value is kept by whatever takes it (stored, passed, returned, put in another list).
    pub(super) fn elem_expr(&self, e: &Expression, escaping: bool, bad: &mut Vec<(ElemLoc, Why)>) {
        match e {
            Expression::BinaryOp { op, lhs, rhs } => {
                let pass = matches!(op, BinaryOp::And | BinaryOp::Or) && escaping;
                self.elem_expr(lhs, pass, bad);
                self.elem_expr(rhs, pass, bad);
            }
            Expression::TernaryOp { cond, if_, else_ } => {
                self.elem_expr(cond, false, bad);
                self.elem_expr(if_, escaping, bad);
                self.elem_expr(else_, escaping, bad);
            }
            Expression::AssignOp { op, lhs, rhs } => {
                // A retained assignment result is another alias of the destination.
                if escaping {
                    if let Some((loc, _)) = self.elem_loc(lhs) {
                        bad.push((loc, Why::Escapes));
                    }
                }
                self.elem_assign(*op, lhs, rhs, bad);
            }
            Expression::Base { term, follow } => self.elem_base(e, term, follow, escaping, bad),
        }
    }

    fn elem_assign(&self, op: AssignOp, lhs: &Expression, rhs: &Expression, bad: &mut Vec<(ElemLoc, Why)>) {
        // The whole list stored.
        if let Some((loc, elem)) = self.elem_loc(lhs) {
            self.elem_receivers(lhs, bad);
            match op {
                AssignOp::Assign | AssignOp::AndAssign | AssignOp::OrAssign => {
                    if !self.whole_store_ok(&elem, rhs) {
                        bad.push((loc.clone(), Why::WholeStore));
                    }
                    self.elem_expr(rhs, self.alias_escapes(&loc, &elem, rhs), bad);
                }
                AssignOp::AddAssign | AssignOp::BitOrAssign | AssignOp::BitXorAssign => {
                    if !self.addition_fits(&elem, rhs) {
                        bad.push((loc, Why::ElementStore));
                    }
                    // A list operand gives its elements, not itself; anything else is kept as an element.
                    self.elem_expr(rhs, !self.eval(rhs).iter().all(|s| matches!(s, St::List(_) | St::Null)), bad);
                }
                AssignOp::SubAssign | AssignOp::BitAndAssign => self.elem_expr(rhs, false, bad),
                _ => {
                    bad.push((loc, Why::OtherOperator));
                    self.elem_expr(rhs, true, bad);
                }
            }
            return;
        }
        // One element stored: `L[k] = v`.
        if let Expression::Base { term, follow } = lhs {
            if let Some(Follow::Index(_, ix)) = follow.last().map(|f| &f.elem) {
                let recv = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                if let Some((loc, elem)) = self.elem_loc(&recv) {
                    self.elem_receivers(&recv, bad);
                    let key = self.eval(ix);
                    let ok = match op {
                        AssignOp::Assign if key.iter().all(|s| matches!(s, St::Num)) => self.elem_fits(&elem, &self.eval(rhs)),
                        // A non-number index makes the key an element; the value is its association, never read as an element.
                        AssignOp::Assign => self.elem_fits(&elem, &key),
                        _ => false,
                    };
                    if !ok {
                        bad.push((loc, Why::ElementStore));
                    }
                    self.elem_expr(ix, true, bad);
                    self.elem_expr(rhs, true, bad);
                    return;
                }
            }
        }
        self.elem_expr(lhs, false, bad);
        self.elem_expr(rhs, true, bad);
    }

    /// The parts of a store target other than the location itself: its receiver's own reads and any index or argument in them.
    fn elem_receivers(&self, target: &Expression, bad: &mut Vec<(ElemLoc, Why)>) {
        if let Expression::Base { term, follow } = target {
            if !follow.is_empty() {
                let recv = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                self.elem_expr(&recv, false, bad);
            }
        }
    }

    fn elem_base(&self, whole: &Expression, term: &Box<dreammaker::ast::Spanned<Term>>, follow: &[dreammaker::ast::Spanned<Follow>], escaping: bool, bad: &mut Vec<(ElemLoc, Why)>) {
        // The term's own arguments.
        match &term.elem {
            Term::Expr(inner) => self.elem_expr(inner, escaping || !follow.is_empty(), bad),
            Term::Call(n, args) | Term::GlobalCall(n, args) => {
                if READ_BUILTINS.contains(&n.as_str()) && self.c.sem.objtree.root().get_proc(n.as_str()).is_some_and(|p| p.is_builtin()) {
                    for a in args.iter() {
                        self.elem_expr(a, false, bad);
                    }
                } else {
                    self.elem_args(n.as_str(), args, bad);
                }
            }
            Term::InterpString(_, parts) => {
                for (x, _) in parts.iter() {
                    if let Some(x) = x {
                        self.elem_expr(x, false, bad);
                    }
                }
            }
            Term::Input { args, in_list, .. } | Term::Locate { args, in_list } => {
                for a in args.iter() {
                    self.elem_expr(a, true, bad);
                }
                if let Some(l) = in_list {
                    self.elem_expr(l, false, bad);
                }
            }
            Term::SelfCall(args) | Term::ParentCall(args) => {
                let name = self.proc_name.clone();
                self.elem_args(&name, args, bad);
            }
            Term::List(args) => {
                for a in args.iter() {
                    self.elem_expr(a, true, bad);
                }
            }
            Term::NewImplicit { args } | Term::NewPrefab { args, .. } | Term::NewMiniExpr { args, .. } => {
                for a in args.iter().flat_map(|a| a.iter()) {
                    self.elem_expr(a, true, bad);
                }
            }
            Term::DynamicCall(a, b) => {
                for x in a.iter().chain(b.iter()) {
                    self.elem_expr(x, true, bad);
                }
            }
            Term::ExternalCall { library, function, args } => {
                for x in library.iter().map(|b| &**b).chain(std::iter::once(&**function)).chain(args.iter()) {
                    self.elem_expr(x, true, bad);
                }
            }
            _ => {}
        }
        // Each prefix that reads a list location, by what follows it.
        for i in 0..=follow.len() {
            if i > 0 && !matches!(follow[i - 1].elem, Follow::Field(..)) {
                continue;
            }
            let at = if i == follow.len() { whole.clone() } else { Expression::Base { term: term.clone(), follow: follow[..i].to_vec().into_boxed_slice() } };
            let Some((loc, elem)) = self.elem_loc(&at) else { continue };
            match follow.get(i).map(|f| &f.elem) {
                Some(Follow::Index(..)) => {}
                Some(Follow::Field(_, n)) if n.as_str() == "len" => {}
                Some(Follow::Unary(dreammaker::ast::UnaryOp::Not)) => {}
                Some(Follow::Call(_, m, args)) => {
                    let added: &[Expression] = match m.as_str() {
                        "Add" => args,
                        "Insert" => args.get(1..).unwrap_or(&[]),
                        "Splice" => args.get(2..).unwrap_or(&[]),
                        m if READ_METHODS.contains(&m) => &[],
                        _ => {
                            bad.push((loc.clone(), Why::OtherMethod));
                            &[]
                        }
                    };
                    for a in added {
                        if !self.addition_fits(&elem, a) {
                            bad.push((loc.clone(), Why::ElementStore));
                        }
                    }
                }
                Some(_) => bad.push((loc, Why::OtherFollow)),
                None if escaping => bad.push((loc, Why::Escapes)),
                None => {}
            }
        }
        // Indexes and method arguments: the receiver is not always a list, and a proc may keep what it is given.
        for (i, f) in follow.iter().enumerate() {
            match &f.elem {
                Follow::Index(_, ix) => self.elem_expr(ix, true, bad),
                Follow::Call(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, m, args)
                    if matches!(m.as_str(), "Add" | "Insert" | "Remove" | "RemoveAll") =>
                {
                    // A built-in list method consumes elements. A user proc with the same
                    // name could retain the actual list, so require a proven list receiver.
                    let recv = Expression::Base { term: term.clone(), follow: follow[..i].to_vec().into_boxed_slice() };
                    if matches!(&self.eval(&recv)[..], [St::List(_)]) {
                        for a in args.iter() {
                            self.elem_expr(a, false, bad);
                        }
                    } else {
                        self.elem_args(m.as_str(), args, bad);
                    }
                }
                Follow::Call(_, m, args) => self.elem_args(m.as_str(), args, bad),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sem::{Sem, field_census::typed_locations};
    use crate::tree::{SourceFile, Tree};

    #[test]
    fn flattened_arguments_do_not_escape_but_mutable_aliases_share_distrust() {
        let source = concat!(
            "/datum/element_probe/proc/Add(value)\n",
            "\treturn value\n",
            "/datum/element_probe/proc/probe(flag)\n",
            "\tvar/list/mob/source = list()\n",
            "\tvar/list/mob/destination = list()\n",
            "\tdestination.Add(source)\n",
            "\tvar/list/mob/fallback = source || list()\n",
            "\tvar/list/mob/combined = list(new /mob) + source + list(new /mob)\n",
            "\tvar/list/mob/copied = source.Copy() + new /mob\n",
            "\tvar/list/mob/invalid = source.Copy() + new /obj\n",
            "\tvar/list/mob/consumer = list()\n",
            "\tconsumer.Add(source.Copy())\n",
            "\tvar/list/mob/tainted = list()\n",
            "\ttainted.Add(source + new /obj)\n",
            "\tvar/unchecked = source.Copy()\n",
            "\tunchecked.Add(new /obj)\n",
            "\tvar/list/mob/indirect = list()\n",
            "\tindirect.Add(unchecked)\n",
            "\tdestination.Insert(1, list(new /mob, null))\n",
            "\tdestination.Add(flag ? new /mob : list(new /mob))\n",
            "\tvar/list/mob/nested = list()\n",
            "\tnested.Add(list(list(new /mob)))\n",
            "\tvar/list/mob/keyed = list()\n",
            "\tkeyed.Add(list(bad = new /mob))\n",
            "\tvar/list/mob/original = list()\n",
            "\tvar/list/mob/alias = original\n",
            "\talias.Add(new /obj)\n",
            "\tvar/list/mob/kept = list()\n",
            "\tsrc.Add(kept)\n",
        );
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("code")).unwrap();
        std::fs::write(root.path().join("code/probe.dm"), source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text("code/probe.dm", source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let text = typed_locations(&sem, true).text;
        let has = |name: &str| {
            let row = format!("E\tL\t/datum/element_probe\tprobe\t0\t{name}\t/mob");
            text.lines().any(|line| line == row)
        };
        for name in ["source", "destination", "fallback", "combined", "copied", "consumer"] {
            assert!(has(name), "missing proof for {name}: {text}");
        }
        for name in ["nested", "keyed", "original", "alias", "kept", "invalid", "tainted", "indirect"] {
            assert!(!has(name), "unexpected proof for {name}: {text}");
        }
    }
}

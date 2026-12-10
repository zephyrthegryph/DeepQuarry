//! The typed-locations sidecar (doc/rewrite/proposals/typed_fields.md section 7b, decision 7): for each field, global, local and return
//! with a declared type, whether the store rule proved every value it can hold, written as a table only of the proven rows. The native
//! runtime reads it beside the image (`runtime/crates/type-infer`, `--typed`), and nothing at run time depends on an unproven declaration.
//!
//! The census alone proves a store against the declarations it reads (a store `x = y` is proven when `y`'s declaration fits `x`'s), so one
//! pass is only as sound as every declaration it trusts. The sidecar runs the census in a strict mode until nothing changes: every read
//! trusts only the locations the previous pass proved (the first pass trusts every declaration), a parameter is never trusted (the open
//! calls of runtime/docs/typed_contracts.md section 8 pass anything), and a typed list's elements are never trusted (nothing judges
//! element stores). The fixed point is the greatest set of declarations whose stores all hold given each other.
//!
//! Format (tab-separated, `#` lines are comments):
//!
//! ```text
//! #fluff-typed-locations 1
//! F <declaring type> <var> <kind>            a type var or static (a GLOB var: /datum/controller/global_vars)
//! G <name> <kind>                            a root global
//! L <owner type> <proc> <ordinal> <local> <kind>
//! R <owner type> <proc> <ordinal> <kind>
//! ```
//!
//! `kind` is `num`, `text`, `path`, a type path (`/obj/item`, `/list`, `/alist`), or several joined by `|`; every row also allows null.
//! `ordinal` is the definition's place among the type's definitions of that proc name (`/obj/item/attack()` defined twice: 0 and 1), in
//! compile order; `/` is the owner of a global proc.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;

use dreammaker::objtree::TypeRef;

use super::{Census, Decl, InitKind, Scope, Shape, St, Verdict};
use crate::sem::Sem;

/// The locations the previous strict pass did not prove: reads of them are unknown.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Strict {
    /// (declaring type, var).
    pub fields: BTreeSet<(String, String)>,
    /// (owner, proc, ordinal, local).
    pub locals: HashSet<(String, String, usize, String)>,
    /// Proc name -> the owners of its definitions whose declared return is not proven.
    pub returns: BTreeMap<String, BTreeSet<String>>,
}

/// What one walked definition came to.
#[derive(Default)]
pub(super) struct ProcFacts {
    /// Declared local -> (its declaration, every store proven).
    pub locals: BTreeMap<String, (Decl, bool)>,
    /// The declared return and whether every `return` was proven and nothing stored into `.`.
    pub ret: Option<(Decl, bool)>,
    /// Typed loop variables that filter (`for (var/T/x in L)` without `as anything`): a read after the test holds a `T`, so strict
    /// reads trust them, but the image stores every element into the variable before its `istype` test, so the variable's location
    /// holds other values and no sidecar row is written (the store check found 45 such locations).
    pub filtered: BTreeSet<String>,
}

/// Built-in vars the host keeps of their kind whatever code stores (it refuses another value).
const HOST_KEPT: &[&str] = &["loc", "type", "parent_type", "x", "y", "z", "contents", "vars", "client"];

impl Strict {
    pub fn field_trusted(&self, c: &Census<'_>, owner: &str, name: &str) -> bool {
        match c.index.get(&(owner.to_string(), name.to_string())) {
            Some(_) => !self.fields.contains(&(owner.to_string(), name.to_string())),
            None => HOST_KEPT.contains(&name),
        }
    }

    /// Whether a call of `name` resolved on `t` may reach a definition whose return is not proven: one on a type `t` inherits it from or
    /// on a subtype of `t` (an override the call dispatches to).
    pub fn return_distrusted(&self, c: &Census<'_>, t: TypeRef<'_>, name: &str) -> bool {
        let Some(owners) = self.returns.get(name) else { return false };
        owners.iter().any(|o| {
            if o == "/" {
                return t.is_root();
            }
            match c.sem.ty(o) {
                Some(ot) => t.is_subtype_of(ot.get()) || ot.is_subtype_of(t.get()),
                None => true,
            }
        })
    }
}

/// A list read without its element type (the strict pass trusts no element).
pub(super) fn without_elements(v: Vec<St>) -> Vec<St> {
    v.into_iter().map(|s| if let St::List(Some(_)) = s { St::List(None) } else { s }).collect()
}

/// The row kind of a declaration, or None when it declares nothing the sidecar carries.
fn kind_of(d: &Decl, annotated: bool) -> Option<String> {
    Some(match d {
        Decl::Num => "num".into(),
        Decl::Text => "text".into(),
        Decl::Obj(p) => p.clone(),
        Decl::List(_) => "/list".into(),
        Decl::Alist => "/alist".into(),
        Decl::Untyped(Some(InitKind::Path)) if annotated => "path".into(),
        Decl::OneOf(ds) if annotated => {
            let ks: Option<Vec<String>> = ds.iter().map(|d| kind_of(d, true)).collect();
            ks?.join("|")
        }
        _ => return None,
    })
}

/// Whether field `i` is proven: it declares a kind, every store into it was proven, its by-name and tracked setter bodies proved theirs,
/// and nothing stores into a var of its name blind or behind the census's back.
fn field_proven(c: &Census<'_>, i: usize) -> Option<String> {
    let f = &c.fields[i];
    let kind = kind_of(&f.decl, f.shape == Shape::Schema)?;
    let all_proven = f.verdicts.keys().all(|v| *v == Verdict::Proven);
    (all_proven && f.boundary_ok && !c.blind_store_names.contains(&f.name) && !c.blind_fields.contains(&i)).then_some(kind)
}

/// The next pass's distrust from a finished pass.
fn distrust_of(c: &Census<'_>) -> Strict {
    let mut st = Strict::default();
    for (i, f) in c.fields.iter().enumerate() {
        if field_proven(c, i).is_none() {
            st.fields.insert((f.owner.clone(), f.name.clone()));
        }
    }
    for ((owner, pname, ord), facts) in &c.proc_facts {
        for (n, (_, ok)) in &facts.locals {
            if !ok {
                st.locals.insert((owner.clone(), pname.clone(), *ord, n.clone()));
            }
        }
    }
    // Returns: a walked definition by its facts; one the census did not walk (a test file, when tests are left out) is not proven; one
    // with no body returns null.
    let sem = c.sem;
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for (pname, tp) in &t.get().procs {
            if t.get_proc_declaration(pname).and_then(|d| super::return_st(&d.return_type)).is_none() {
                continue;
            }
            for (i, pv) in tp.value.iter().enumerate() {
                if pv.location.is_builtins() || pv.code.is_none() {
                    continue;
                }
                let ok = c.proc_facts.get(&(super::type_path(t), pname.clone(), i)).and_then(|f| f.ret.as_ref()).is_some_and(|(_, ok)| *ok);
                if !ok {
                    st.returns.entry(pname.clone()).or_default().insert(super::type_path(t));
                }
            }
        }
    }
    st
}

/// What the sidecar holds, with the counts for its header and the report.
pub struct Sidecar {
    pub text: String,
    pub passes: usize,
    /// (class, proven, declared).
    pub counts: Vec<(&'static str, usize, usize)>,
}

/// Runs the strict census to its fixed point and writes the proven rows.
pub fn typed_locations(sem: &Sem, with_tests: bool) -> Sidecar {
    let mut strict = Strict::default();
    let mut passes = 0;
    let c = loop {
        passes += 1;
        let mut c = Census::new(sem, with_tests, false);
        c.strict = Some(strict.clone());
        c.run_passes();
        let next = distrust_of(&c);
        // Distrust only grows from pass to pass (a read that becomes unknown can only make a store unproven), so this ends.
        if next == strict || passes >= 64 {
            break c;
        }
        strict = next;
    };
    let mut rows: Vec<String> = Vec::new();
    let (mut f_ok, mut f_all, mut g_ok, mut g_all) = (0, 0, 0, 0);
    for (i, f) in c.fields.iter().enumerate() {
        if kind_of(&f.decl, f.shape == Shape::Schema).is_none() {
            continue;
        }
        let global = f.scope == Scope::RootGlobal;
        if global { g_all += 1 } else { f_all += 1 }
        if let Some(k) = field_proven(&c, i) {
            if global {
                g_ok += 1;
                rows.push(format!("G\t{}\t{k}", f.name));
            } else {
                f_ok += 1;
                rows.push(format!("F\t{}\t{}\t{k}", f.owner, f.name));
            }
        }
    }
    let (mut l_ok, mut l_all, mut r_ok, mut r_all) = (0, 0, 0, 0);
    let mut facts: Vec<_> = c.proc_facts.iter().collect();
    facts.sort_by(|a, b| a.0.cmp(b.0));
    for ((owner, pname, ord), pf) in facts {
        for (n, (d, ok)) in &pf.locals {
            let Some(k) = kind_of(d, false) else { continue };
            l_all += 1;
            if *ok && !pf.filtered.contains(n) {
                l_ok += 1;
                rows.push(format!("L\t{owner}\t{pname}\t{ord}\t{n}\t{k}"));
            }
        }
        if let Some((d, ok)) = &pf.ret {
            let Some(k) = kind_of(d, false) else { continue };
            r_all += 1;
            if *ok && !strict.returns.get(pname).is_some_and(|o| o.contains(owner)) {
                r_ok += 1;
                rows.push(format!("R\t{owner}\t{pname}\t{ord}\t{k}"));
            }
        }
    }
    let params: usize = c.params.iter().filter(|((_, k), _)| *k != "untyped").map(|(_, n)| *n).sum();
    let counts = vec![("fields", f_ok, f_all), ("globals", g_ok, g_all), ("locals", l_ok, l_all), ("returns", r_ok, r_all), ("params", 0, params)];
    let mut text = String::new();
    let _ = writeln!(text, "#fluff-typed-locations 1");
    let _ = writeln!(text, "#source analyze sem typed-locations; tests {}; {passes} strict passes", if with_tests { "included" } else { "left out" });
    for (k, ok, all) in &counts {
        let _ = writeln!(text, "#proven {k} {ok} of {all}");
    }
    let _ = writeln!(text, "#params none: a call by a name the program does not spell (Call Proc, SDQL, NTSL) passes any value");
    for r in rows {
        let _ = writeln!(text, "{r}");
    }
    Sidecar { text, passes, counts }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_kinds_come_only_from_declarations() {
        assert_eq!(kind_of(&Decl::Num, false).as_deref(), Some("num"));
        assert_eq!(kind_of(&Decl::Obj("/obj/item".into()), false).as_deref(), Some("/obj/item"));
        assert_eq!(kind_of(&Decl::List(Some("/obj".into())), false).as_deref(), Some("/list"));
        // An initializer's kind is no declaration; an annotation's path or union is.
        assert_eq!(kind_of(&Decl::Untyped(Some(InitKind::Num)), true), None);
        assert_eq!(kind_of(&Decl::Untyped(Some(InitKind::Path)), false), None);
        assert_eq!(kind_of(&Decl::Untyped(Some(InitKind::Path)), true).as_deref(), Some("path"));
        assert_eq!(kind_of(&Decl::OneOf(vec![Decl::Num, Decl::Text]), true).as_deref(), Some("num|text"));
        assert_eq!(kind_of(&Decl::OneOf(vec![Decl::Num, Decl::Untyped(None)]), true), None);
    }

    #[test]
    fn strict_reads_drop_list_elements() {
        assert_eq!(without_elements(vec![St::List(Some("/obj".into())), St::Null]), vec![St::List(None), St::Null]);
    }
}

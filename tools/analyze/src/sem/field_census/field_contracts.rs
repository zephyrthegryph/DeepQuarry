//! Field coverage is separate from assignability. In particular an empty list
//! or an unobserved writer provides no evidence for an element type.
use super::*;
use crate::sem::field_annotation::{Alt, Ty, spelling};

#[derive(Default)]
pub(super) struct Evidence(BTreeMap<usize, Elements>);

#[derive(Default)]
pub(super) struct Elements {
    positions: BTreeSet<String>,
    keys: BTreeSet<String>,
    values: BTreeSet<String>,
    // Named fields remain correlated. A list(text = T) may project only
    // the union, but record(x = T, y = U) must verify each named slot.
    record_slots: BTreeMap<String, BTreeSet<String>>,
    // Preserve the order and width of each complete positional writer.
    tuple_rows: Vec<Vec<BTreeSet<String>>>,
    tuple_invalid: bool,
    opaque_key: bool,
    pub(super) unknown_source: bool,
    // A successful decode guarantees the recursive JSON domain but no
    // particular top-level shape (e.g. it need not be an object).
    decoded_json: bool,
    nested_appends: Vec<(bool, Elements)>,
}

pub(super) fn complete(ty: &Ty) -> bool {
    !ty.non_null().is_empty()
        && ty.0.iter().all(|alt| match alt {
            Alt::Any | Alt::List(None, _) => false,
            Alt::Obj(path) if matches!(path.as_str(), "/list" | "/alist") => false,
            Alt::List(Some(k), v) => complete(k) && v.as_ref().is_none_or(|v| complete(v)),
            Alt::Alist(k, v) => complete(k) && complete(v),
            Alt::Nested(leaf) => complete(leaf),
            // A fixed positional layout can reserve a slot for null (e.g.
            // the unused handoff column before a relation conflict flag).
            // This is an exact value, and at least one other column must
            // still supply a concrete domain for the row.
            Alt::Tuple(items) => items.iter().any(|t| !matches!(t.0.as_slice(), [Alt::Null]))
                && items.iter().all(|t| matches!(t.0.as_slice(), [Alt::Null]) || complete(t)),
            Alt::Record(fields) => !fields.is_empty() && fields.iter().all(|(_, t)| complete(t)),
            _ => true,
        })
}

fn collect(set: &mut BTreeSet<String>, kinds: &[St]) {
    for kind in kinds {
        set.insert(match kind {
            St::Text => "text".into(),
            St::Num => "num".into(),
            St::Res => "resource".into(),
            St::Null => "null".into(),
            St::Path => "path".into(),
            St::Proc => "/proc".into(),
            St::Obj(t) | St::New(t) => t.clone(),
            St::List(Some(t)) => format!("list({t})"),
            St::List(None) => "list".into(),
            _ => "?".into(),
        });
    }
}

fn inherit(slots: &mut BTreeSet<String>, ty: &Ty) {
    for alt in &ty.0 {
        slots.insert(spelling(&Ty(vec![alt.clone()])).unwrap_or_else(|| "?".into()));
    }
}

pub(super) fn collection(d: &Decl) -> bool {
    match d {
        Decl::List(_) | Decl::Alist | Decl::Untyped(Some(InitKind::List)) => true,
        Decl::OneOf(ds) => ds.iter().any(collection),
        _ => false,
    }
}

/// A nested literal occupies one slot. Only appending a top-level list
/// flattens its positions, so preserve the distinction in schema inference.
fn slot(set: &mut BTreeSet<String>, cx: &ProcCx<'_, '_>, item: &Expression) {
    if let Some(schema) = local_types::collection_schema(cx, item) {
        inherit(set, schema);
        return;
    }
    if matches!(item.as_term(), Some(Term::List(items)) if items.is_empty())
        || matches!(item.as_term(), Some(Term::NewPrefab { prefab, args }) if
            prefab_abs(prefab).as_deref() == Some("/list") && args.as_ref().is_none_or(|a| a.len() <= 1))
    {
        set.insert("list()".to_string());
        return;
    }
    if let Some(Term::Prefab(p)) = item.as_term() {
        if let Some(path) = prefab_abs(p).filter(|s| !s.contains("/proc/") && !s.contains("/verb/"))
        {
            set.insert(format!("path {path}"));
            return;
        }
    }
    let alist = match item.as_term() {
        Some(Term::List(_)) => false,
        Some(Term::Call(name, _)) if name == "alist" => true,
        _ => return collect(set, &cx.eval(item)),
    };
    let mut child = Elements::default();
    child.direct(cx, item);
    set.insert(child.candidate(alist).unwrap_or_else(|| "?".into()));
}

fn json_value(alt: &Alt) -> bool {
    let child = |t: &Ty| t.0.iter().all(json_value);
    match alt {
        Alt::Json | Alt::Num | Alt::Int | Alt::Bool | Alt::Text | Alt::Null => true,
        Alt::Tuple(items) => items.iter().all(child),
        Alt::Record(fields) => fields.iter().all(|(_, value)| child(value)),
        Alt::List(Some(k), None) => child(k),
        Alt::List(Some(k), Some(v)) => k.0 == [Alt::Text] && child(v),
        _ => false,
    }
}

/// Descend only the finite source type. A recursive source is compared
/// by its leaf domain, never by expanding the recursion on either side.
fn nested_fits(actual: &Alt, leaf: &Ty, subtype: &impl Fn(&str, &str) -> bool) -> bool {
    let child = |ty: &Ty| ty.0.iter().all(|alt| match alt {
        Alt::Null => leaf.nullable(),
        Alt::List(..) | Alt::Tuple(..) | Alt::Record(..) | Alt::Nested(_) => nested_fits(alt, leaf, subtype),
        _ => fits(&Ty(vec![alt.clone()]), leaf, subtype),
    });
    match actual {
        Alt::List(Some(k), v) => child(k) && v.as_ref().is_none_or(|v| child(v)),
        Alt::Tuple(fields) => fields.iter().all(child),
        Alt::Record(fields) => leaf.0.contains(&Alt::Text) && fields.iter().all(|(_, v)| child(v)),
        Alt::Nested(source) => child(source),
        _ => false,
    }
}

/// Check an observed slot against its intended domain, including nested
/// list literals. An unknown writer is unresolved even if all other slots fit.
fn fits(actual: &Ty, expected: &Ty, subtype: &impl Fn(&str, &str) -> bool) -> bool {
    actual.non_null().iter().all(|a| {
        expected.non_null().iter().any(|e| match (a, e) {
            (Alt::Obj(child), Alt::Obj(parent)) => subtype(child, parent),
            (Alt::Path(None), Alt::Path(None)) => true,
            (Alt::Path(Some(child)), Alt::Path(Some(parent))) => subtype(child, parent),
            (Alt::Path(_), Alt::Path(None)) => true,
            (Alt::List(Some(k), v), Alt::List(Some(ek), ev)) => {
                fits(k, ek, subtype)
                    && match (v, ev) {
                        (None, None) => true,
                        (Some(v), Some(ev)) => fits(v, ev, subtype),
                        _ => false,
                    }
            }
            (Alt::Alist(k, v), Alt::Alist(ek, ev)) => fits(k, ek, subtype) && fits(v, ev, subtype),
            (Alt::Record(fields), Alt::Record(expected)) => {
                let open = expected.last().is_some_and(|(k, _)| k == "*");
                let source_open = fields.last().is_some_and(|(k, _)| k == "*");
                expected.iter().all(|(k, target)| {
                    k == "*" || fields.iter().any(|(key, ty)| {
                        k == key && (!source_open || !ty.nullable() || (open && target.nullable()))
                    }) || (open && target.nullable() && !source_open)
                }) && fields.iter().all(|(key, ty)| {
                    expected.iter().find(|(k, _)| key == k || k == "*")
                        .is_some_and(|(_, target)| fits(ty, target, subtype))
                })
            }
            (Alt::Record(fields), Alt::List(Some(k), Some(v))) => {
                k.0 == [Alt::Text] && fields.iter().all(|(_, ty)| fits(ty, v, subtype))
            }
            (Alt::Tuple(items), Alt::Tuple(slots)) => {
                items.len() == slots.len()
                    && items
                        .iter()
                        .zip(slots)
                        .all(|(item, slot)| fits(item, slot, subtype))
            }
            (Alt::Tuple(items), Alt::List(Some(k), None)) => {
                items.iter().all(|item| fits(item, k, subtype))
            }
            (_, Alt::Json) => json_value(a),
            (_, Alt::Nested(leaf)) => nested_fits(a, leaf, subtype),
            (Alt::Text, Alt::Msg) => true,
            _ => a == e,
        })
    })
}

impl Elements {
    /// Appending a positional argument vector adds each slot as a value.
    /// A list-valued argument remains nested, unlike an individual += list.
    pub(super) fn append_arguments(&mut self, kinds: &[St]) {
        self.tuple_invalid = true;
        collect(&mut self.positions, kinds);
    }

    pub(super) fn admitted(&self, expected: &Ty, c: &Census<'_>) -> bool {
        let accepts = |slots: &BTreeSet<String>, ty: &Ty| {
            slots.iter().all(|slot| {
                if slot == "resource" {
                    // Preserve the same resource coercions as scalar stores.
                    return ty.0.iter().any(|x| {
                        matches!(x, Alt::Obj(p)
                        if matches!(p.as_str(), "/file" | "/icon" | "/sound" | "/image"))
                    });
                }
                if slot == "list()" {
                    return ty.0.iter().any(|x| matches!(x, Alt::List(..) | Alt::Nested(_) | Alt::Json));
                }
                crate::sem::field_annotation::parse(slot).is_ok_and(|ann| {
                    fits(&ann.ty, ty, &|child, parent| {
                        child == parent || c.subtype(child, parent) == Some(true)
                    })
                })
            })
        };
        if self.unknown_source {
            return false;
        }
        for (positional, child) in &self.nested_appends {
            let slots = match expected.non_null().as_slice() {
                [Alt::Nested(_)] => expected,
                [Alt::List(Some(k), _)] if *positional => k,
                [Alt::List(_, Some(v))] | [Alt::Alist(_, v)] if !positional => v,
                _ => return false,
            };
            if !child.admitted(slots, c) {
                return false;
            }
        }
        if expected.0 == [Alt::Json] {
            return self.keys.iter().all(|key| key == "text")
                && accepts(&self.positions, expected)
                && accepts(&self.values, expected);
        }
        if self.decoded_json {
            return false;
        }
        match expected.non_null().as_slice() {
            [Alt::Nested(leaf)] => {
                let mut value = (**leaf).clone();
                value.0.push(Alt::Nested((*leaf).clone()));
                [&self.keys, &self.positions, &self.values].iter().all(|slots| {
                    (leaf.nullable() || !slots.contains("null")) && accepts(slots, &value)
                })
            }
            [Alt::Tuple(columns)] => {
                !self.tuple_invalid
                    && !self.tuple_rows.is_empty()
                    && self.keys.is_empty()
                    && self.values.is_empty()
                    && self.tuple_rows.iter().all(|row| {
                        row.len() == columns.len()
                            && row.iter().zip(columns).all(|(kinds, ty)| {
                                !kinds.is_empty() && accepts(kinds, ty)
                            })
                    })
            }
            [Alt::Record(fields)] => {
                let open = fields.last().is_some_and(|(k, _)| k == "*");
                !self.opaque_key
                    && self.positions.is_empty()
                    && fields.iter().all(|(key, ty)| {
                        key == "*" || self.record_slots.contains_key(key) || (open && ty.nullable())
                    })
                    && self.record_slots.iter().all(|(key, v)| {
                        fields.iter().find(|(k, _)| key == k || k == "*")
                            .is_some_and(|(_, ty)| accepts(v, ty))
                    })
            }
            [Alt::List(Some(k), None)] => {
                self.keys.is_empty() && self.values.is_empty() && accepts(&self.positions, k)
            }
            [Alt::List(Some(k), Some(v))] | [Alt::Alist(k, v)] => {
                accepts(&self.positions, k) && accepts(&self.keys, k) && accepts(&self.values, v)
            }
            _ => false,
        }
    }

    /// payload_args only returns a map once each literal schema has
    /// accepted the submitted value. Null is also a valid missing slot.
    /// Opaque schemas, overrides and normalized schemas have no such proof.
    fn payload(&mut self, cx: &ProcCx<'_, '_>, args: &[Expression]) -> Option<()> {
        let root = cx.c.sem.objtree.root();
        let global = |name: &str, file: &str| {
            let proc = cx.owner.get_proc(name).or_else(|| root.get_proc(name))?;
            (cx.c.sem.file_of(proc.get().location)? == file).then_some(())
        };
        global("payload_args", "code/engine/parts/inputs.dm")?;
        let [_, _, schemas] = args else { return None };
        let Term::List(entries) = schemas.as_term()? else {
            return None;
        };
        for e in entries {
            let Expression::AssignOp {
                op: AssignOp::Assign,
                lhs,
                rhs,
            } = e
            else {
                return None;
            };
            let Term::String(key) = lhs.as_term()? else {
                return None;
            };
            let Term::Call(name, params) = rhs.as_term()? else {
                return None;
            };
            global(name, "code/engine/declare/schema.dm")?;
            let kind = match name.as_str() {
                "num" | "int" | "bool" => "num".to_string(),
                "schema_text" => "text".to_string(),
                "schema_ref" => {
                    let Term::Prefab(path) = params.first()?.as_term()? else {
                        return None;
                    };
                    prefab_abs(path)?
                }
                _ => return None,
            };
            self.keys.insert("text".into());
            self.values.extend(["null".into(), kind.clone()]);
            self.record_slots
                .entry(key.clone())
                .or_default()
                .extend(["null".into(), kind]);
        }
        Some(())
    }

    pub(super) fn direct(&mut self, cx: &ProcCx<'_, '_>, rhs: &Expression) {
        if let Expression::TernaryOp { if_, else_, .. } = rhs {
            self.direct(cx, if_);
            self.direct(cx, else_);
            return;
        }
        // The left operand determines whether these operators are list
        // operations. Removal cannot introduce a slot. Union and addition
        // flatten the right argument by one level, just like +=.
        if let Expression::BinaryOp { op, lhs, rhs } = rhs {
            if matches!(op, BinaryOp::Add | BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::Sub | BinaryOp::BitAnd)
                && matches!(cx.eval(lhs).as_slice(), [St::List(_)])
            {
                self.tuple_invalid = true;
                self.direct(cx, lhs);
                if matches!(op, BinaryOp::Add | BinaryOp::BitOr | BinaryOp::BitXor) {
                    self.append(cx, rhs);
                }
                return;
            }
        }
        match rhs.as_term() {
            Some(Term::Null) => self.tuple_invalid = true,
            Some(Term::Call(name, args)) if name == "payload_args" => {
                if self.payload(cx, args).is_none() {
                    self.unknown_source = true;
                }
            }
            Some(Term::Call(name, _))
                if name == "json_decode"
                    && cx
                        .owner
                        .get_proc(name)
                        .or_else(|| cx.c.sem.objtree.root().get_proc(name))
                        .is_some_and(|p| p.is_builtin()) =>
            {
                self.decoded_json = true;
            }
            Some(Term::List(items)) => self.literal(cx, items),
            Some(Term::Call(name, items)) if name == "alist" => {
                self.tuple_invalid = true;
                self.literal(cx, items);
            }
            Some(Term::Call(name, _)) if local_types::builtin_elements(cx, name).is_some() => {
                self.tuple_invalid = true;
                self.positions
                    .insert(local_types::builtin_elements(cx, name).unwrap().into());
            }
            Some(Term::NewImplicit { args }) if args.as_deref().is_none_or(|a| a.is_empty()) => self.tuple_invalid = true,
            Some(Term::NewPrefab { prefab, .. })
                if prefab_abs(prefab).as_deref() == Some("/list") => self.tuple_invalid = true,
            _ => {
                if let Some(ty) = local_types::collection_schema(cx, rhs) {
                    self.adopt(ty);
                } else if let [St::List(Some(t))] = cx.eval(rhs).as_slice() {
                    self.tuple_invalid = true;
                    self.positions.insert(t.clone());
                } else {
                    self.unknown_source = true;
                }
            }
        }
    }

    /// Preserve the same element evidence for an alias and a borrowed loop row.
    pub(super) fn adopt(&mut self, ty: &Ty) {
        match ty.non_null().as_slice() {
            // Exact recursive JSON, with no evidence for a narrower list.
            [Alt::Json] => self.decoded_json = true,
            [Alt::Nested(leaf)] => {
                self.tuple_invalid = true;
                self.opaque_key = true;
                for kinds in [&mut self.positions, &mut self.keys, &mut self.values] {
                    inherit(kinds, leaf);
                    inherit(kinds, ty);
                }
            }
            [Alt::Tuple(columns)] => {
                let mut row = Vec::with_capacity(columns.len());
                for column in columns {
                    let mut kinds = BTreeSet::new();
                    inherit(&mut kinds, column);
                    self.positions.extend(kinds.iter().cloned());
                    row.push(kinds);
                }
                self.tuple_rows.push(row);
            }
            [Alt::Record(fields)] => {
                self.keys.insert("text".into());
                for (key, ty) in fields {
                    inherit(&mut self.values, ty);
                    inherit(self.record_slots.entry(key.clone()).or_default(), ty);
                }
            }
            [Alt::List(Some(k), None)] => {
                self.tuple_invalid = true;
                inherit(&mut self.positions, k);
            }
            [Alt::List(Some(k), Some(v))] | [Alt::Alist(k, v)] => {
                self.opaque_key = true;
                inherit(&mut self.keys, k);
                inherit(&mut self.values, v);
            }
            _ => self.unknown_source = true,
        }
    }

    fn keyed_slot(&mut self, key: &Expression, cx: &ProcCx<'_, '_>, value: &Expression) {
        let mut kinds = BTreeSet::new();
        slot(&mut kinds, cx, value);
        self.values.extend(kinds.iter().cloned());
        if let Some(Term::String(key)) = key.as_term() {
            self.record_slots
                .entry(key.clone())
                .or_default()
                .extend(kinds);
        } else {
            self.opaque_key = true;
        }
    }

    pub(super) fn index(
        &mut self,
        cx: &ProcCx<'_, '_>,
        key: &Expression,
        value: &Expression,
        alist: bool,
    ) {
        let ty = cx.eval(key);
        if !alist && matches!(ty.as_slice(), [St::Num]) {
            let mut kinds = BTreeSet::new();
            slot(&mut kinds, cx, value);
            self.positions.extend(kinds.iter().cloned());
            // Only a known position of a complete row preserves tuple shape.
            // Retain the prior values too: each write has to fit its column.
            let position = match key.as_term() {
                Some(Term::Int(n)) => usize::try_from(*n).ok().and_then(|n| n.checked_sub(1)),
                _ => None,
            };
            if !self.write_column(position, &kinds) {
                self.tuple_invalid = true;
            }
        } else {
            self.tuple_invalid = true;
            collect(&mut self.keys, &ty);
            self.keyed_slot(key, cx, value);
        }
    }

    fn write_column(&mut self, position: Option<usize>, kinds: &BTreeSet<String>) -> bool {
        let Some(i) = position else { return false };
        if self.tuple_rows.is_empty() || kinds.is_empty() {
            return false;
        }
        for row in &mut self.tuple_rows {
            let Some(column) = row.get_mut(i) else { return false };
            column.extend(kinds.iter().cloned());
        }
        true
    }

    pub(super) fn index_append(
        &mut self,
        cx: &ProcCx<'_, '_>,
        key: &Expression,
        value: &Expression,
        alist: bool,
    ) {
        let kinds = cx.eval(key);
        let positional = !alist && matches!(kinds.as_slice(), [St::Num]);
        if !positional {
            collect(&mut self.keys, &kinds);
        }
        let mut child = Self::default();
        child.append(cx, value);
        self.nested_appends.push((positional, child));
    }

    pub(super) fn append(&mut self, cx: &ProcCx<'_, '_>, value: &Expression) {
        self.tuple_invalid = true;
        if matches!(value.as_term(), Some(Term::List(_))) {
            return self.direct(cx, value);
        }
        if let Some(schema) = local_types::collection_schema(cx, value) {
            if matches!(schema.non_null().as_slice(), [Alt::List(..)]) {
                return self.direct(cx, value);
            }
            // += flattens a positional list by one level, including when
            // a producer sometimes returns one item and sometimes several.
            // An associative, JSON or unknown arm cannot be read this way.
            if schema.0.iter().any(|a| matches!(a, Alt::List(Some(_), None)))
                && schema.0.iter().all(|a| matches!(a,
                    Alt::List(Some(_), None) | Alt::Path(_) | Alt::Obj(_) |
                    Alt::Null | Alt::Num | Alt::Text | Alt::Int | Alt::Bool))
            {
                for arm in &schema.0 {
                    match arm {
                        Alt::List(Some(items), None) => inherit(&mut self.positions, items),
                        scalar => inherit(&mut self.positions, &Ty(vec![scalar.clone()])),
                    }
                }
                return;
            }
        }
        let kinds = cx.eval(value);
        // ispath(x, /T) bounds the immutable branch-local path itself,
        // not just an immediate constructor using that path.
        if kinds.as_slice() == [St::Path] {
            if let Some(term @ Term::Ident(name)) = value.as_term() {
                if let Some(bound) = instance_flow::checked_path(cx, term, name) {
                    self.positions.insert(format!("path {bound}"));
                    return;
                }
            }
        }
        for k in &kinds {
            match k {
                St::List(Some(t)) => {
                    self.positions.insert(t.clone());
                }
                St::List(None) => self.unknown_source = true,
                _ => collect(&mut self.positions, std::slice::from_ref(k)),
            }
        }
    }

    /// A proposal, not proof. Do not turn positional writes into map keys.
    /// Alists can mix numbers and names as keys. A list cannot.
    pub(super) fn candidate(&self, alist: bool) -> Option<String> {
        if self.unknown_source || self.decoded_json || !self.nested_appends.is_empty() {
            return None;
        }
        let fmt = |set: &BTreeSet<String>| {
            if set.is_empty()
                || set.contains("?")
                || set.contains("list")
                || (set.len() == 1 && set.contains("null"))
            {
                return None;
            }
            // A fresh empty child has no evidence about its slots. It
            // can share an independently established list schema, but
            // cannot make a scalar-only domain or a fixed tuple fit.
            if set.contains("list()")
                && !set.iter().any(|value| value != "list()" && value.starts_with("list("))
            {
                return None;
            }
            Some(set.iter().map(String::as_str).filter(|s| *s != "list()").collect::<Vec<_>>().join("|"))
        };
        let body = if self.keys.is_empty() && !alist {
            fmt(&self.positions)?
        } else if self.positions.is_empty()
            && (self.keys.len() == 1 || self.keys.iter().all(|k| {
                matches!(k.as_str(), "text" | "path" | "null")
                    || k.starts_with('/')
                    || k.starts_with("path /")
                    || (alist && k == "num")
            }))
        {
            format!("{} = {}", fmt(&self.keys)?, fmt(&self.values)?)
        } else {
            return None;
        };
        let proposal = format!("{}list({body})", if alist { "a" } else { "" });
        let ty = crate::sem::field_annotation::parse(&proposal).ok()?.ty;
        complete(&ty).then_some(proposal)
    }

    fn literal(&mut self, cx: &ProcCx<'_, '_>, items: &[Expression]) {
        let mut row = Vec::with_capacity(items.len());
        for item in items {
            if let Expression::AssignOp {
                op: AssignOp::Assign,
                lhs,
                rhs,
            } = item
            {
                // A bare identifier on the left of a list literal is the
                // spelling of a key. Parentheses force expression evaluation.
                if let Some(Term::Ident(name)) = lhs.as_term() {
                    self.keys.insert("text".into());
                    let mut kinds = BTreeSet::new();
                    slot(&mut kinds, cx, rhs);
                    self.values.extend(kinds.iter().cloned());
                    self.record_slots.entry(name.clone()).or_default().extend(kinds);
                } else {
                    collect(&mut self.keys, &cx.eval(lhs));
                    self.keyed_slot(lhs, cx, rhs);
                }
            } else {
                let mut kinds = BTreeSet::new();
                slot(&mut kinds, cx, item);
                self.positions.extend(kinds.iter().cloned());
                row.push(kinds);
            }
        }
        self.tuple_rows.push(row);
    }
}

/// An immutable column table can retain each row's positional schema.
/// Mixed-width and associative rows keep their ordinary list contract.
pub(super) fn table_literal(row: &mut Elements, cx: &ProcCx<'_, '_>, expr: &Expression) {
    let candidate = || -> Option<String> {
        let Term::List(entries) = expr.as_term()? else {
            return None;
        };
        let mut columns: Option<Vec<String>> = None;
        for entry in entries {
            let Term::List(items) = entry.as_term()? else {
                return None;
            };
            if !(2..=32).contains(&items.len()) {
                return None;
            }
            let mut current = Vec::with_capacity(items.len());
            for item in items {
                if matches!(item, Expression::AssignOp { .. }) {
                    return None;
                }
                let mut kinds = BTreeSet::new();
                slot(&mut kinds, cx, item);
                if kinds.len() != 1 {
                    return None;
                }
                current.push(kinds.pop_first()?);
            }
            if current.iter().all(|kind| kind == &current[0])
                || columns.as_ref().is_some_and(|c| c != &current)
            {
                return None;
            }
            columns = Some(current);
        }
        let tuple = format!("tuple({})", columns?.join(","));
        let schema = crate::sem::field_annotation::parse(&tuple).ok()?;
        complete(&schema.ty).then_some(tuple)
    };
    if let Some(tuple) = candidate() {
        row.positions.insert(tuple);
    } else {
        row.direct(cx, expr);
    }
}

/// TYPE_TABLE_GET uses the instance type as a key. Collect *every* override
/// of its zero-argument _tt_ method, including the base case. An empty default
/// has no element evidence and a computed/unrecognized body invalidates the
/// proposal. No assumption is made about caller-managed shared caches.
pub(super) fn type_tables(c: &mut Census<'_>) {
    if c.strict.is_some() {
        return;
    }
    let root = c.sem.objtree.root();
    // Macro-defined caches with an invariant key domain can reuse the
    // declared builder contract directly. Other shared caches accept
    // arbitrary call-site keys and must be audited independently.
    let mut type_tables = BTreeMap::new();
    for slot in root.get().vars.keys() {
        let Some(id) = slot.strip_prefix("_scs_") else {
            continue;
        };
        let key = if id.starts_with("tt_") {
            "path"
        } else if id.starts_with("gt_") {
            "text"
        } else {
            continue;
        };
        let Some(Term::NewPrefab {
            prefab,
            args: Some(args),
        }) = root
            .get()
            .vars
            .get(&format!("_sc_{id}"))
            .and_then(|v| v.value.expression.as_ref())
            .and_then(Expression::as_term)
        else {
            continue;
        };
        if prefab_abs(prefab).as_deref() != Some("/datum/shared_cache") {
            continue;
        }
        if !matches!(args.first().and_then(Expression::as_term), Some(Term::String(actual)) if actual == id)
        {
            continue;
        }
        let Some(Term::Prefab(builder)) = args
            .get(1)
            .map(super::super::ast::strip_parens)
            .and_then(Expression::as_term)
        else {
            continue;
        };
        let [(_, kind), (_, builder_name)] = &builder.path[..] else {
            continue;
        };
        if kind != "proc" {
            continue;
        }
        if key == "path" && builder_name.as_str() != format!("_tt_build_{}", &id[3..]) {
            continue;
        }
        let Some(decl) = root.get_proc_declaration(builder_name) else {
            continue;
        };
        if c.result_params.contains_key(&decl.location) {
            continue;
        }
        if key == "path" {
            type_tables.insert(slot.clone(), decl.location);
        }
        let result = if let Some(schema) = c.result_schemas.get(&decl.location) {
            spelling(schema)
        } else {
            match c.return_contract(decl) {
                Some(Decl::Text) => Some("text".to_owned()),
                Some(Decl::Num) => Some("num".to_owned()),
                Some(Decl::Untyped(Some(InitKind::Path))) => Some("path".to_owned()),
                Some(Decl::Obj(path)) => Some(path),
                Some(Decl::List(Some(path))) => Some(format!("list({path})")),
                _ => None,
            }
        };
        if let Some(result) = result {
            if let Ok(schema) =
                crate::sem::field_annotation::parse(&format!("list({key} = {result})"))
            {
                if complete(&schema.ty) {
                    c.list_schemas
                        .entry(("/".into(), slot.clone()))
                        .or_insert(schema.ty);
                }
            }
        }
    }
    let mut tables: BTreeMap<String, Elements> = BTreeMap::new();
    for t in c.sem.objtree.iter_types() {
        for (name, method) in &t.get().procs {
            let Some(id) = name.strip_prefix("_tt_") else {
                continue;
            };
            let slot = format!("_scs_tt_{id}");
            if !type_tables.contains_key(&slot)
                || c.list_schemas.contains_key(&("/".to_owned(), slot.clone()))
            {
                continue;
            }
            let row = tables.entry(slot).or_default();
            for (ordinal, pv) in method.value.iter().enumerate() {
                let Some(block) = &*pv.code else {
                    row.unknown_source = true;
                    continue;
                };
                let [statement] = &block[..] else {
                    row.unknown_source = true;
                    continue;
                };
                let Statement::Return(Some(expr)) = &statement.elem else {
                    row.unknown_source = true;
                    continue;
                };
                if !pv.parameters.is_empty() {
                    row.unknown_source = true;
                    continue;
                }
                let cx = ProcCx {
                    c,
                    owner: t,
                    proc_name: name.clone(),
                    ordinal,
                    locals: HashMap::new(),
                    memo: Default::default(),
                    busy: Default::default(),
                    narrow: Default::default(), excluded: Default::default(),
                    scopes: Default::default(),
                };
                table_literal(row, &cx, super::super::ast::strip_parens(expr));
            }
        }
    }
    for (name, row) in tables {
        if let Some(result) = row.candidate(false) {
            let spelling = format!("list(path = {result})");
            if let Ok(schema) = crate::sem::field_annotation::parse(&spelling) {
                c.list_schemas
                    .entry(("/".into(), name))
                    .or_insert(schema.ty);
            }
        }
    }

    // A TYPE_TABLE_DECLARE expands into two procs on one source line.
    // Both return the table for a single type, never the outer cache.
    // Match the paired declarations to avoid treating unrelated _tt_
    // methods as cache accessors. Keep explicit return contracts intact.
    for t in c.sem.objtree.iter_types() {
        for (name, method) in &t.get().procs {
            let (Some(id), Some(decl)) = (name.strip_prefix("_tt_"), &method.declaration) else {
                continue;
            };
            let slot = format!("_scs_tt_{id}");
            let Some(builder) = type_tables.get(&slot) else {
                continue;
            };
            if c.sem.file_of(*builder) != c.sem.file_of(decl.location) || builder.line != decl.location.line {
                continue;
            }
            let Some(cache) = c.list_schemas.get(&("/".into(), slot)) else {
                continue;
            };
            let [Alt::List(Some(key), Some(value))] = &cache.0[..] else {
                continue;
            };
            if spelling(key).as_deref() != Some("path") || !complete(value) {
                continue;
            }
            for location in [*builder, decl.location] {
                c.result_schemas.entry(location).or_insert_with(|| (**value).clone());
            }
        }
    }
}

impl Evidence {
    pub(super) fn mutation(
        &mut self,
        cx: &ProcCx<'_, '_>,
        owner: &str,
        proc_name: &str,
        args: &[Expression],
    ) {
        let Some((verb, suffix)) = proc_name.split_once('_') else {
            return;
        };
        let (name, value) = match (verb, args) {
            ("add" | "include", [value]) => (suffix, value),
            ("insert", [_, value]) => (suffix, value),
            ("set", [_, value]) if suffix.ends_with("_at") => (&suffix[..suffix.len() - 3], value),
            _ => return,
        };
        let Some(fi) = cx.field_index(owner, name) else {
            return;
        };
        let row = self.0.entry(fi).or_default();
        if verb == "set" {
            row.index(
                cx,
                &args[0],
                value,
                matches!(cx.c.fields[fi].decl, Decl::Alist),
            );
        } else {
            row.append(cx, value);
        }
    }

    pub(super) fn whole(&mut self, cx: &ProcCx<'_, '_>, fi: usize, expr: &Expression) {
        if !collection(&cx.c.fields[fi].decl) {
            return;
        }
        let row = self.0.entry(fi).or_default();
        row.direct(cx, expr);
    }

    pub(super) fn assignment(
        &mut self,
        cx: &ProcCx<'_, '_>,
        target: &StoreTarget,
        op: AssignOp,
        lhs: &Expression,
        rhs: &Expression,
    ) {
        let &(StoreTarget::Field(fi) | StoreTarget::FieldIndex(fi)) = target else {
            return;
        };
        if !collection(&cx.c.fields[fi].decl) {
            return;
        }
        let row = self.0.entry(fi).or_default();
        if matches!(target, StoreTarget::FieldIndex(_)) {
            let key = cx.index_key(lhs);
            if matches!(key.as_slice(), [St::Num]) && !matches!(cx.c.fields[fi].decl, Decl::Alist) {
                slot(&mut row.positions, cx, rhs);
            } else {
                collect(&mut row.keys, &key);
                slot(&mut row.values, cx, rhs);
            }
        } else if matches!(
            op,
            AssignOp::AddAssign | AssignOp::BitOrAssign | AssignOp::BitXorAssign
        ) {
            row.append(cx, rhs);
        } else if matches!(
            op,
            AssignOp::Assign | AssignOp::AssignInto | AssignOp::OrAssign
        ) {
            self.whole(cx, fi, rhs);
        }
    }

    pub(super) fn report(mut self, c: &Census<'_>) -> (String, usize) {
        let mut out = String::from(
            "file\tline\towner\tname\tmissing\tpositions\tkeys\tvalues\tunknown_source\n",
        );
        let mut count = 0;
        for (fi, field) in c.fields.iter().enumerate() {
            let missing = match &field.decl {
                Decl::Untyped(None) => "type",
                Decl::List(Some(t)) if !matches!(t.as_str(), "/list" | "/alist") => continue,
                d if collection(d)
                    && !c
                        .list_schemas
                        .get(&(field.owner.clone(), field.name.clone()))
                        .is_some_and(complete) =>
                {
                    "elements"
                }
                _ => continue,
            };
            let row = self.0.remove(&fi).unwrap_or_default();
            let join = |s: BTreeSet<String>| s.into_iter().collect::<Vec<_>>().join("|");
            let _ = writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                field.file,
                field.line,
                field.owner,
                field.name,
                missing,
                join(row.positions),
                join(row.keys),
                join(row.values),
                row.unknown_source
            );
            count += 1;
        }
        (out, count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proc_references_are_distinct_from_type_paths() {
        let mut keys = BTreeSet::new();
        collect(&mut keys, &[St::Proc, St::Path]);
        assert_eq!(keys, BTreeSet::from(["/proc".to_owned(), "path".to_owned()]));
    }

    #[test]
    fn empty_children_need_an_independent_list_domain() {
        let mut row = Elements::default();
        row.positions.insert("list()".into());
        assert_eq!(row.candidate(false), None);
        row.positions.insert("num".into());
        assert_eq!(row.candidate(false), None);
        row.positions.insert("list(text)".into());
        assert_eq!(row.candidate(false).as_deref(), Some("list(list(text)|num)"));
        row.positions.insert("list".into());
        assert_eq!(row.candidate(false), None);
    }

    #[test]
    fn key_unions_preserve_the_positional_index_boundary() {
        let mut row = Elements::default();
        row.keys.extend(["path".into(), "text".into()]);
        row.values.insert("num".into());
        assert_eq!(row.candidate(false).as_deref(), Some("list(path|text = num)"));
        row.keys.insert("num".into());
        assert_eq!(row.candidate(false), None);
        assert_eq!(row.candidate(true).as_deref(), Some("alist(num|path|text = num)"));
        row.keys.insert("?".into());
        assert_eq!(row.candidate(true), None);
    }

    #[test]
    fn mixed_maps_preserve_named_keys_and_check_extra_values() {
        let ty = |s| crate::sem::field_annotation::parse(s).unwrap().ty;
        let target = ty("record(command = text|null, * = json)");
        let same = |a: &str, b: &str| a == b;
        assert!(fits(&ty("record(tag = text)"), &target, &same));
        assert!(fits(&ty("record(command = text, id = num)"), &target, &same));
        assert!(!fits(&ty("record(command = num, id = num)"), &target, &same));
        assert!(!fits(&ty("record(tag = /datum)"), &target, &same));
        assert!(!fits(&target, &ty("record(command = text|null)"), &same));
    }

    #[test]
    fn tuple_alias_preserves_order_and_width() {
        let mut evidence = Elements::default();
        evidence.adopt(&crate::sem::field_annotation::parse("tuple(/icon, num, num)").unwrap().ty);
        assert_eq!(evidence.tuple_rows.len(), 1);
        let row = &evidence.tuple_rows[0];
        assert_eq!(row.len(), 3);
        assert!(row[0].contains("/icon"));
        assert!(row[1].contains("num"));
        assert!(row[2].contains("num"));
        let extra = BTreeSet::from(["null".to_owned()]);
        assert!(evidence.write_column(Some(0), &extra));
        assert!(evidence.tuple_rows[0][0].contains("null"));
        assert!(evidence.tuple_rows[0][0].contains("/icon"));
        assert!(!evidence.tuple_rows[0][1].contains("null"));
        assert!(!evidence.write_column(None, &extra));
        assert!(!evidence.write_column(Some(3), &extra));
        assert!(!Elements::default().write_column(Some(0), &extra));
    }
    #[test]
    fn borrowed_loop_rows_keep_nested_elements_and_reject_ambiguous_rows() {
        let parse = |s| crate::sem::field_annotation::parse(s).unwrap().ty;
        let mut row = Elements::default();
        row.adopt(&parse("list(text = list(num))"));
        assert_eq!(row.candidate(false).as_deref(), Some("list(text = list(num))"));
        row.adopt(&parse("list(text)|list(num)"));
        assert!(row.unknown_source);
        assert!(row.candidate(false).is_none());
    }

    #[test]
    fn nested_copy_keeps_the_declared_shapes() {
        let parse = |s| crate::sem::field_annotation::parse(s).unwrap().ty;
        let schema = parse("list(text = alist(num = path /obj|text|null))");
        let rendered = spelling(&schema).unwrap();
        assert_eq!(parse(&rendered), schema);
        assert_eq!(spelling(&parse("list(text = list)")), None);
    }

    #[test]
    fn nested_list_checks_keys_values_and_recursive_aliases() {
        let ty = |s| crate::sem::field_annotation::parse(s).unwrap().ty;
        let same = |a: &str, b: &str| a == b;
        let nodes = ty("nested(num|/turf|null)");
        assert!(complete(&nodes));
        assert!(fits(&ty("tuple(/turf, tuple(/turf, null, num), num)"), &nodes, &same));
        assert!(fits(&ty("list(/turf = nested(num))"), &nodes, &same));
        assert!(!fits(&ty("list(text = list(num))"), &nodes, &same));
        assert!(!fits(&ty("list(/turf = list(text))"), &nodes, &same));
        assert!(!fits(&ty("nested(text)"), &nodes, &same));
        assert!(!fits(&ty("tuple(null, num)"), &ty("nested(num)"), &same));
        assert!(!fits(&ty("list"), &nodes, &same));
        assert!(!fits(&ty("num"), &nodes, &same));
    }

    #[test]
    fn recursive_json_and_positional_rows() {
        let ty = |s| crate::sem::field_annotation::parse(s).unwrap().ty;
        let same = |a: &str, b: &str| a == b;
        assert!(fits(
            &ty("list(text = list(num|text|null))"),
            &ty("json"),
            &same
        ));
        assert!(!fits(&ty("list(text = list(/datum))"), &ty("json"), &same));
        assert!(!fits(&ty("list(/obj = text)"), &ty("json"), &same));
        assert!(!fits(&ty("tuple(text,num)"), &ty("tuple(num,text)"), &same));
        assert!(!fits(&ty("tuple(text,num)"), &ty("tuple(text)"), &same));
        assert!(fits(
            &ty("tuple(text,num)"),
            &ty("tuple(text,num|text)"),
            &same
        ));
    }

    #[test]
    fn nested_slots_validate_both_domains() {
        let ty = |s| crate::sem::field_annotation::parse(s).unwrap().ty;
        let target = ty("list(text = list(/obj|num))");
        let subtype = |child: &str, parent: &str| {
            child == parent || (child == "/obj/item" && parent == "/obj")
        };
        assert!(fits(&ty("list(text = list(/obj/item))"), &target, &subtype));
        assert!(!fits(&ty("list(num = list(/obj/item))"), &target, &subtype));
        assert!(!fits(&ty("list(text = list(/mob))"), &target, &subtype));
        assert!(!fits(&ty("list(text)"), &target, &subtype));
    }
    #[test]
    fn proposals_require_complete_writer_evidence() {
        let mut e = Elements::default();
        assert_eq!(e.candidate(false), None);
        e.keys.insert("text".into());
        e.values.insert("list(num)".into());
        assert_eq!(
            e.candidate(true).as_deref(),
            Some("alist(text = list(num))")
        );
        e.unknown_source = true;
        assert_eq!(e.candidate(true), None);
        e.unknown_source = false;
        e.positions.insert("text".into());
        assert_eq!(e.candidate(false), None);
    }
    #[test]
    fn only_fixed_tuple_padding_can_have_a_null_only_domain() {
        let typed = |s| complete(&crate::sem::field_annotation::parse(s).unwrap().ty);
        assert!(typed("tuple(num, null, text)"));
        assert!(typed("list(text = tuple(num, null)|tuple(num, null, text))"));
        assert!(!typed("tuple(null, null)"));
        assert!(!typed("tuple(num, null, list)"));
        assert!(!typed("tuple(num, list(null))"));
        assert!(!typed("record(flag = num, data = null)"));
        assert!(!typed("null"));
    }
    #[test]
    fn nested_elements_need_concrete_contracts() {
        let typed = |s| complete(&crate::sem::field_annotation::parse(s).unwrap().ty);
        assert!(typed("list(text = list(num|text|null))"));
        assert!(typed("alist(num = /obj/item)"));
        assert!(!typed("list(text = list)"));
        assert!(!typed("list(any)"));
        assert!(!typed("list"));
    }
}

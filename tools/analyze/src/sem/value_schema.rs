//! Value schemas: the field annotations (`//: path /base`, `//: text`, `//: any`, ...; `sem::field_annotation`) read as what the ref lints
//! need to know (doc/rewrite/proposals/typed_values.md section 5; typed_fields.md section 11).
//!
//! DM cannot type a var that holds a path, a refusal reason, a text or a number, so such a var is written `var/x`. The ref lints read an untyped
//! var as "may hold an entity". An annotation is the author's statement that the var holds a value of one kind, and the lints believe it (the
//! runtime `schema_check` and `typed_values_defaults_fit` back it): the var is a value, never an entity. A schema is found down the owner's
//! parent chain, as `schema_of` does at run time. An annotation naming an object type, or a list of objects, holds entities and is not a value
//! schema here.

use std::collections::HashMap;

use crate::sem::Sem;

/// What a value-schema var holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueKind {
    /// `schema_path(base)`: a type path under `base` (empty: any path).
    Path(String),
    /// `schema_msg()`: null, a `/datum/msg` path, or a `msg_text()` list.
    Msg,
    /// `bool()`, `int()`, `num()`, `enum()`, `flags()`, `schema_text()`: a plain value.
    Plain,
    /// `schema_any()`: any value, entities included (a hook's reply, a config entry's value). The lints accept a call's result in it and still
    /// report an atom or datum assigned to it.
    Any,
    /// `list_of(v)` / `map_of(k, v)` whose members are values: a container of values, never of entities.
    Many,
}

/// The schema expression's kind, or None for one that holds entities or containers (and for text that is no schema call).
pub fn kind_of(expr: &str) -> Option<ValueKind> {
    let e = expr.trim();
    let open = e.find('(')?;
    let name = e[..open].trim();
    match name {
        "schema_path" => {
            let inner = &e[open + 1..];
            let first = crate::sem::decls::split_args(inner.strip_suffix(')').unwrap_or(inner)).into_iter().next().unwrap_or_default();
            // `schema_path(null)` (`//: path`): a path under no base, so any path.
            let base = first.trim();
            Some(ValueKind::Path(if base == "null" { String::new() } else { base.to_string() }))
        }
        "schema_msg" => Some(ValueKind::Msg),
        // `//: x|null`: the wrapped schema's kind.
        "schema_nullable" => kind_of(e[open + 1..].strip_suffix(')').unwrap_or(&e[open + 1..])),
        // A union is a value when every alternative is one: a path union keeps the first base only when it is the one alternative kind.
        "schema_one_of" => {
            let inner = &e[open + 1..];
            let args = crate::sem::decls::split_args(inner.strip_suffix(')').unwrap_or(inner));
            // A mixed reference/value union can hold a callback result. Like schema_any,
            // this still requires direct entity stores to use a declared relation.
            let kinds: Vec<ValueKind> = args.iter().map(|arg| {
                if arg.trim().starts_with("schema_ref(") {
                    Some(ValueKind::Any)
                } else {
                    kind_of(arg)
                }
            }).collect::<Option<_>>()?;
            if kinds.iter().any(|k| matches!(k, ValueKind::Any)) {
                return if kinds.iter().any(|k| !matches!(k, ValueKind::Any)) { Some(ValueKind::Any) } else { None };
            }
            if kinds.iter().all(|k| matches!(k, ValueKind::Path(_))) && kinds.len() == 1 {
                kinds.into_iter().next()
            } else if kinds.iter().any(|k| matches!(k, ValueKind::Path(_) | ValueKind::Msg)) {
                // A path among other values: any path literal is taken (the run-time check is the union's).
                Some(ValueKind::Many)
            } else {
                Some(ValueKind::Plain)
            }
        }
        "schema_any" => Some(ValueKind::Any),
        "schema_json" => Some(ValueKind::Many),
        "schema_file" | "schema_callable" | "bool" | "int" | "num" | "enum" | "flags" | "schema_text" => Some(ValueKind::Plain),
        "list_of" | "map_of" => {
            let inner = &e[open + 1..];
            let args = crate::sem::decls::split_args(inner.strip_suffix(')').unwrap_or(inner));
            // The member schema is the last schema argument (`map_of(key, value)`); a named option follows it.
            let member = args.iter().rev().find(|a| !is_named(a))?;
            kind_of(member).map(|_| ValueKind::Many)
        }
        _ => None,
    }
}

/// A `name = value` option argument (not a schema).
fn is_named(arg: &str) -> bool {
    let t = arg.trim_start();
    let ident = t.chars().take_while(|c| c.is_alphanumeric() || *c == '_').count();
    ident > 0 && t[ident..].trim_start().starts_with('=') && !t[ident..].trim_start().starts_with("==")
}

#[derive(Default)]
pub struct ValueSchemas {
    by_type: HashMap<String, HashMap<String, ValueKind>>,
}

impl ValueSchemas {
    pub fn build(tree: &crate::tree::Tree, sem: &Sem) -> ValueSchemas {
        let mut v = ValueSchemas::default();
        let table = crate::sem::field_annotation::table(tree, sem);
        for r in &table.rows {
            if let Some(k) = kind_of(&r.expr) {
                v.by_type.entry(r.owner.clone()).or_default().insert(r.var.clone(), k);
            }
        }
        v
    }

    pub fn is_empty(&self) -> bool {
        self.by_type.is_empty()
    }

    /// The value schema declared on exactly `ty`.
    pub fn declared_on(&self, ty: &str, var: &str) -> Option<&ValueKind> {
        self.by_type.get(ty).and_then(|m| m.get(var))
    }

    /// The value schema of `ty`'s var, found on the type or the nearest ancestor that declares one.
    pub fn find(&self, sem: &Sem, ty: &str, var: &str) -> Option<&ValueKind> {
        let mut cur = Some(ty.to_string());
        let mut guard = 0;
        while let Some(t) = cur {
            if let Some(k) = self.by_type.get(&t).and_then(|m| m.get(var)) {
                return Some(k);
            }
            guard += 1;
            if guard > 64 {
                break;
            }
            cur = sem.parent_of(&t).filter(|p| p != &t);
        }
        None
    }

    /// Whether the path literal `lit` is a legal value of the kind. A kind that is not a path accepts none.
    pub fn accepts_path(&self, sem: &Sem, kind: &ValueKind, lit: &str) -> bool {
        match kind {
            ValueKind::Path(base) => base.is_empty() || sem.is_subtype(lit, base),
            ValueKind::Msg => sem.is_subtype(lit, "/datum/msg"),
            ValueKind::Plain => false,
            ValueKind::Many | ValueKind::Any => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind_of("schema_path(/obj/item/stack)"), Some(ValueKind::Path("/obj/item/stack".into())));
        assert_eq!(kind_of("schema_nullable(schema_path(null))"), Some(ValueKind::Path(String::new())));
        assert_eq!(kind_of("schema_path(/obj/item/fish, /obj/item/fish/koi)"), Some(ValueKind::Path("/obj/item/fish".into())));
        assert_eq!(kind_of(" schema_msg() "), Some(ValueKind::Msg));
        assert_eq!(kind_of("schema_any()"), Some(ValueKind::Any));
        assert_eq!(kind_of("schema_text(40)"), Some(ValueKind::Plain));
        assert_eq!(kind_of("int(0, 5)"), Some(ValueKind::Plain));
        assert_eq!(kind_of("schema_ref(/obj)"), None);
        assert_eq!(kind_of("list_of(schema_path(/obj))"), Some(ValueKind::Many));
        assert_eq!(kind_of("map_of(schema_text(), int())"), Some(ValueKind::Many));
        assert_eq!(kind_of("list_of(schema_ref(/obj))"), None);
    }
}

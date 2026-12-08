//! `entry_signature` and `entry_value_signature` (`code/engine/declare/entries.dm`): the text that tells two declared entries
//! apart. Boot profile B5 (`runtime/docs/boot_profile.md`): about 180 000 calls at boot.
//!
//! Pure for every value the Rust signs: null, numbers, text, type paths, entries (their `sig`), alists, lists and capabilities.
//! Any other value (an atom or a plain datum, which `datum_signature` signs by a uid it may assign and a per-type cache it fills:
//! writes) makes the whole call fall through to the DM body ([`Native::fall_through`]), so the replacement itself never writes and
//! is checked by the pure verify (`BWORLD_REPLACE_VERIFY=1`).

use rustydream_bvm::replace::{Args, FieldDecl, FieldKey, Kind, Native, Replacement, TypeKey};
use rustydream_bvm::{Trap, Value};

const ENTRY_SIG: FieldKey = FieldKey(0);
const CAP_KEY: FieldKey = FieldKey(1);
const CAP_CTOR: FieldKey = FieldKey(2);

const ENTRY: TypeKey = TypeKey(0);
const CAPABILITY: TypeKey = TypeKey(1);

const FIELDS: &[FieldDecl] = &[
    FieldDecl { ty: "/datum/entry", var: "sig", write: false },
    FieldDecl { ty: "/datum/capability", var: "key", write: false },
    FieldDecl { ty: "/datum/capability", var: "ctor", write: false },
];
const TYPES: &[&str] = &["/datum/entry", "/datum/capability"];

pub const ENTRY_SIGNATURE: Replacement = Replacement {
    name: "entry_signature",
    proc: "/proc/entry_signature",
    covers: &["/proc/entry_value_signature"],
    kind: Kind::Pure,
    fields: FIELDS,
    calls: &[],
    types: TYPES,
    procs: &[],
    globals: &[],
    run: run_entry_signature,
};

pub const ENTRY_VALUE_SIGNATURE: Replacement = Replacement {
    name: "entry_value_signature",
    proc: "/proc/entry_value_signature",
    covers: &[],
    kind: Kind::Pure,
    fields: FIELDS,
    calls: &[],
    types: TYPES,
    procs: &[],
    globals: &[],
    run: run_entry_value_signature,
};

/// The Rust does not sign this value: the call falls through to the DM.
struct Unsigned;

type Sig = Result<Result<(), Unsigned>, Trap>;

/// `"t[length(v)]:[v]"`: `length()` of a text is its length in bytes.
fn text_sig(out: &mut Vec<u8>, t: &[u8]) {
    out.push(b't');
    out.extend_from_slice(t.len().to_string().as_bytes());
    out.push(b':');
    out.extend_from_slice(t);
}

/// `/proc/entry_signature(kind, key, list/args, list/children)`.
fn run_entry_signature(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    let mut out = Vec::with_capacity(64);
    // "[kind]|[isnull(key) ? "~" : "k[key]"]"
    let kind = a.get(0).clone();
    out.extend(n.to_text(&kind));
    out.push(b'|');
    let key = a.get(1).clone();
    if key.is_null() {
        out.push(b'~');
    } else {
        out.push(b'k');
        out.extend(n.to_text(&key));
    }
    let ok = (|| -> Sig {
        // for(var/name in args): v = args[name]
        match n.live(a.get(2).clone()) {
            Value::Null => {}
            Value::List(l) => {
                let Some(list) = n.lists().get(l) else { return Ok(Err(Unsigned)) };
                // A key that is a number would index the list (`args[1]`), not look up a value: left to the DM.
                if list.alist || list.items.iter().any(|k| matches!(k, Value::Num(_))) {
                    return Ok(Err(Unsigned));
                }
                // `args[name]`: the value of the first item equal to `name`.
                let pairs: Vec<(Value, Value)> = match &list.assoc {
                    Some(vals) => list
                        .items
                        .iter()
                        .map(|k| (k.clone(), list.items.iter().position(|y| y.dm_eq(k)).map_or(Value::Null, |at| vals[at].clone())))
                        .collect(),
                    None => list.items.iter().cloned().map(|k| (k, Value::Null)).collect(),
                };
                for (name, v) in pairs {
                    let name = n.live(name);
                    let v = n.live(v);
                    out.push(b'|');
                    out.extend(n.to_text(&name));
                    out.push(b'=');
                    match &v {
                        Value::Num(_) => {
                            out.push(b'n');
                            out.extend(n.to_text(&v));
                        }
                        Value::Null => out.push(b'~'),
                        Value::Str(t) => text_sig(&mut out, t),
                        _ => {
                            if value_sig(n, &v, &mut out)?.is_err() {
                                return Ok(Err(Unsigned));
                            }
                        }
                    }
                }
            }
            // `for(x in <not a list>)`: left to the DM.
            _ => return Ok(Err(Unsigned)),
        }
        // for(var/child in children): parts += "|([entry_value_signature(child)])"
        match n.live(a.get(3).clone()) {
            Value::Null => {}
            Value::List(l) => {
                let Some(list) = n.lists().get(l) else { return Ok(Err(Unsigned)) };
                if list.alist {
                    return Ok(Err(Unsigned));
                }
                let items = list.items.clone();
                for child in items {
                    let child = n.live(child);
                    out.extend_from_slice(b"|(");
                    if value_sig(n, &child, &mut out)?.is_err() {
                        return Ok(Err(Unsigned));
                    }
                    out.push(b')');
                }
            }
            _ => return Ok(Err(Unsigned)),
        }
        Ok(Ok(()))
    })()?;
    match ok {
        Ok(()) => Ok(Value::bytes(&out)),
        Err(Unsigned) => n.fall_through(src, usr, a),
    }
}

/// `/proc/entry_value_signature(value)`.
fn run_entry_value_signature(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    let v = n.live(a.get(0).clone());
    let mut out = Vec::with_capacity(32);
    match value_sig(n, &v, &mut out)? {
        Ok(()) => Ok(Value::bytes(&out)),
        Err(Unsigned) => n.fall_through(src, usr, a),
    }
}

/// `entry_value_signature(value)` appended to `out`.
fn value_sig(n: &mut Native<'_>, value: &Value, out: &mut Vec<u8>) -> Sig {
    match value {
        Value::Null => out.push(b'~'),
        Value::Num(_) => {
            out.push(b'n');
            out.extend(n.to_text(value));
        }
        Value::Str(t) => text_sig(out, t),
        Value::Obj(_) if n.is_a(value, ENTRY) => {
            // "e:[E.sig]"
            let sig = n.get(value, ENTRY_SIG)?;
            out.extend_from_slice(b"e:");
            out.extend(n.to_text(&sig));
        }
        Value::List(l) => {
            let Some(list) = n.lists().get(*l) else { return Ok(Err(Unsigned)) };
            if list.alist {
                // "a[k=v,...]" by key and value.
                let pairs: Vec<(Value, Value)> = match &list.assoc {
                    Some(vals) => list.items.iter().cloned().zip(vals.iter().cloned()).collect(),
                    None => list.items.iter().cloned().map(|k| (k, Value::Null)).collect(),
                };
                out.extend_from_slice(b"a[");
                for (i, (k, v)) in pairs.into_iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    let (k, v) = (n.live(k), n.live(v));
                    if value_sig(n, &k, out)?.is_err() {
                        return Ok(Err(Unsigned));
                    }
                    out.push(b'=');
                    if value_sig(n, &v, out)?.is_err() {
                        return Ok(Err(Unsigned));
                    }
                }
                out.push(b']');
            } else {
                // "[part,...]": a key that is not a number, null, datum or list is followed by "=" and its value when that is
                // not null.
                let items = list.items.clone();
                let assoc = list.assoc.clone();
                out.push(b'[');
                for (i, k) in items.into_iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    let k = n.live(k);
                    if value_sig(n, &k, out)?.is_err() {
                        return Ok(Err(Unsigned));
                    }
                    if !matches!(k, Value::Num(_) | Value::Null | Value::Obj(_) | Value::List(_)) {
                        // L[k]: the associated value of the first item equal to `k`.
                        let v = match &assoc {
                            Some(vals) => {
                                let list = n.lists().get(*l);
                                match list.and_then(|x| x.items.iter().position(|y| y.dm_eq(&k))) {
                                    Some(at) => vals[at].clone(),
                                    None => Value::Null,
                                }
                            }
                            None => Value::Null,
                        };
                        let v = n.live(v);
                        if !v.is_null() {
                            out.push(b'=');
                            if value_sig(n, &v, out)?.is_err() {
                                return Ok(Err(Unsigned));
                            }
                        }
                    }
                }
                out.push(b']');
            }
        }
        Value::Obj(_) if n.is_a(value, CAPABILITY) => {
            // "c:[def.type]:[def.key]:[def.ctor ? entry_value_signature(def.ctor) : ""]"
            let ty = n.get_named(value, b"type")?;
            let key = n.get(value, CAP_KEY)?;
            let ctor = n.get(value, CAP_CTOR)?;
            out.extend_from_slice(b"c:");
            out.extend(n.to_text(&ty));
            out.push(b':');
            out.extend(n.to_text(&key));
            out.push(b':');
            if ctor.truthy() && value_sig(n, &ctor, out)?.is_err() {
                return Ok(Err(Unsigned));
            }
        }
        // datum_signature(value): a path is "p[value]"; atoms and plain datums (writes) and anything else go to the DM.
        Value::Type { .. } => {
            out.push(b'p');
            out.extend(n.to_text(value));
        }
        _ => return Ok(Err(Unsigned)),
    }
    Ok(Ok(()))
}

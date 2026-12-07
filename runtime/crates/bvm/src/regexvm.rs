//! `/regex` objects inside the interpreter: `regex()`, `Find()`, `Replace()`, the object's variables, and
//! `findtext()`/`replacetext()` given a regex. The engine and its measured dialect are in [`crate::regex`].
//!
//! The object itself is a host object of the image's `/regex` type; its state lives here, keyed by object id,
//! because a `Replace()` callback has to run DM code, which only the interpreter can do.

use crate::host::Host;
use crate::ids::ObjId;
use crate::regex::{expand, Compiled};
use crate::value::Value;
use crate::vm::{Trap, Vm};

pub(crate) struct RegexObj {
    pattern: Vec<u8>,
    flags: Vec<u8>,
    compiled: Compiled,
    text: Value,
    index: Value,
    next: Value,
    matched: Value,
    group: Value,
    /// A global search has left `next` in force.
    armed: bool,
}

fn regex_trace() -> Option<&'static str> {
    static TRACE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    TRACE.get_or_init(|| std::env::var("BVM_REGEX_TRACE").ok()).as_deref()
}

fn int(v: &Value) -> i64 {
    match v.as_num() {
        Some(n) if n.is_nan() => 0,
        Some(n) => n as i64,
        None => 0,
    }
}

impl Vm {
    /// The object id when `v` is a live `/regex`.
    pub(crate) fn regex_id(&self, v: &Value) -> Option<ObjId> {
        match v {
            Value::Obj(o) if !self.regexes.is_empty() && self.regexes.contains_key(o) => Some(*o),
            _ => None,
        }
    }

    /// `regex(pattern, flags)` / `new /regex(pattern, flags)` / `regex(other)`.
    pub(crate) fn regex_new<H: Host>(&mut self, host: &mut H, args: &[Value]) -> Result<Value, Trap> {
        let wrong = || Trap::Runtime("Wrong number of arguments in regex operation".into());
        let first = args.first().ok_or_else(wrong)?;
        let (pattern, flags): (Vec<u8>, Vec<u8>) = match (self.regex_id(first), first) {
            // `regex(R)` copies; `regex(R, "g")` reads its second argument as the pattern (DreamDaemon 516.1687).
            (Some(o), _) if args.len() == 1 => {
                let r = &self.regexes[&o];
                (r.pattern.clone(), r.flags.clone())
            }
            (Some(_), _) => (self.regex_text_arg(host, &args[1]), Vec::new()),
            (None, Value::Str(s)) => (s.to_vec(), args.get(1).map(|f| self.regex_text_arg(host, f)).unwrap_or_default()),
            (None, Value::Null) => return Err(Trap::Runtime("Invalid regex".into())),
            (None, _) => return Err(wrong()),
        };
        let compiled = Compiled::new(&pattern, &flags).map_err(Trap::Runtime)?;
        let ty = self.regex_ty.ok_or_else(|| Trap::Runtime("this image has no /regex type".into()))?;
        let obj = host.new_object(ty).map_err(Trap::Runtime)?;
        self.regexes.insert(
            obj,
            RegexObj { pattern, flags, compiled, text: Value::Null, index: Value::Null, next: Value::Null, matched: Value::Null, group: Value::Null, armed: false },
        );
        Ok(Value::Obj(obj))
    }

    fn regex_text_arg<H: Host>(&mut self, host: &mut H, v: &Value) -> Vec<u8> {
        match v {
            Value::Null => Vec::new(),
            other => self.to_text(host, other),
        }
    }

    /// A variable of a `/regex`; `None` for names the object does not have.
    pub(crate) fn regex_get(&self, o: ObjId, name: &[u8]) -> Option<Value> {
        let r = self.regexes.get(&o)?;
        Some(match name {
            b"name" => Value::bytes(&r.pattern),
            b"flags" if r.flags.is_empty() => Value::Null,
            b"flags" => Value::bytes(&r.flags),
            b"text" => r.text.clone(),
            b"index" => r.index.clone(),
            b"next" => r.next.clone(),
            b"match" => r.matched.clone(),
            b"group" => r.group.clone(),
            _ => return None,
        })
    }

    pub(crate) fn regex_set<H: Host>(&mut self, host: &mut H, o: ObjId, name: &[u8], v: Value) -> bool {
        let Some(r) = self.regexes.get_mut(&o) else { return false };
        let slot = match name {
            b"text" => &mut r.text,
            b"index" => &mut r.index,
            // Assigning `next` only takes hold once a global search is under way (checked on 516.1687).
            b"next" => &mut r.next,
            b"match" => &mut r.matched,
            b"group" => &mut r.group,
            _ => return false,
        };
        // The regex's vars are places: a list or object stored there is counted like any var.
        let rc = &mut host.lists().rc;
        rc.inc(&v);
        let old = std::mem::replace(slot, v);
        rc.dec(&old);
        true
    }

    /// The regex state of `o` goes (the object is freed or deleted): what its vars held is let go.
    pub(crate) fn drop_regex<H: Host>(&mut self, host: &mut H, o: ObjId) {
        // Most objects freed are no regex: no hash lookup when there is none at all.
        if self.regexes.is_empty() {
            return;
        }
        if let Some(r) = self.regexes.remove(&o) {
            let rc = &mut host.lists().rc;
            for v in [&r.text, &r.index, &r.next, &r.matched, &r.group] {
                rc.dec(v);
            }
        }
    }

    /// The search window of `Find`/`Replace`: 0-based start and exclusive end, or `None` for "no match possible".
    fn regex_window(len: usize, start: Option<&Value>, end: Option<&Value>) -> Option<(usize, usize)> {
        let mut s = match start {
            None | Some(Value::Null) => 1,
            Some(v) => int(v),
        };
        if s < 0 {
            s += len as i64 + 1;
        }
        if s < 1 || s as usize > len + 1 {
            return None;
        }
        let e = match end {
            None | Some(Value::Null) => 0,
            Some(v) => int(v),
        };
        let stop = if e <= 0 { len } else { ((e - 1) as usize).min(len) };
        Some((s as usize - 1, stop))
    }

    /// `R.Find(text, start, end)`; also `findtext(text, R, start, end)`.
    pub(crate) fn regex_find<H: Host>(&mut self, host: &mut H, o: ObjId, args: &[Value]) -> Result<Value, Trap> {
        let Some(Value::Str(t)) = args.first() else { return Ok(Value::Num(0.0)) };
        let r = self.regexes.get(&o).ok_or_else(|| Trap::Runtime("bad regex".into()))?;
        let global = r.compiled.global;
        let window = Self::regex_window(t.len(), args.get(1), args.get(2));
        let from = match (&window, global && r.armed, &r.next) {
            (Some(_), true, Value::Num(n)) if *n >= 1.0 => Some(*n as usize - 1),
            (Some((s, _)), _, _) => Some(*s),
            (None, true, Value::Num(n)) if *n >= 1.0 => Some(*n as usize - 1),
            _ => None,
        };
        let stop = window.map(|w| w.1).unwrap_or(t.len());
        let found = match from {
            Some(f) if f <= stop => r.compiled.find_at(&t[..stop], f),
            _ => None,
        };
        // BVM_REGEX_TRACE=text: every Find() of a pattern containing the text prints its start, the armed state and the result.
        if let Some(pat) = regex_trace() {
            if r.pattern.windows(pat.len().max(1)).any(|w| w == pat.as_bytes()) {
                eprintln!(
                    "[bvm-regex] Find len {} window {:?} armed {} next {:?} from {:?} -> {:?} ({})",
                    t.len(),
                    window,
                    r.armed,
                    r.next,
                    from,
                    found.as_ref().map(|m| (m.start, m.end)),
                    String::from_utf8_lossy(&r.pattern[..r.pattern.len().min(40)])
                );
            }
        }
        let Some(m) = found else {
            let r = self.regexes.get_mut(&o).unwrap();
            if global {
                r.next = Value::Null;
                r.armed = false;
            }
            return Ok(Value::Num(0.0));
        };
        let groups: Vec<Value> = m.groups.iter().map(|g| g.map(|(s, e)| Value::bytes(&t[s..e])).unwrap_or(Value::Null)).collect();
        let group = if groups.is_empty() { Value::Null } else { Value::List(host.lists().alloc_items(groups)) };
        host.lists().rc.inc(&group);
        let r = self.regexes.get_mut(&o).unwrap();
        r.index = Value::Num((m.start + 1) as f32);
        r.matched = Value::bytes(&t[m.start..m.end]);
        let old = std::mem::replace(&mut r.group, group);
        host.lists().rc.dec(&old);
        if global {
            r.next = Value::Num((m.end + 1 + usize::from(m.end == m.start)) as f32);
            r.armed = true;
        } else {
            r.next = Value::Null;
        }
        Ok(Value::Num((m.start + 1) as f32))
    }

    /// `R.Replace(text, replacement, start, end)`; also `replacetext(text, R, replacement, start, end)`.
    pub(crate) fn regex_replace<H: Host>(&mut self, host: &mut H, o: ObjId, args: &[Value]) -> Result<Value, Trap> {
        let Some(Value::Str(t)) = args.first() else { return Ok(Value::text("")) };
        let repl = args.get(1).cloned().unwrap_or(Value::Null);
        let r = self.regexes.get(&o).ok_or_else(|| Trap::Runtime("bad regex".into()))?;
        let global = r.compiled.global;
        let Some((s0, stop)) = Self::regex_window(t.len(), args.get(2), args.get(3)) else { return Ok(Value::Str(t.clone())) };
        let found = if s0 <= stop { r.compiled.find_all(&t[..stop], s0, !global) } else { Vec::new() };
        if found.is_empty() {
            return Ok(Value::Str(t.clone()));
        }
        let template = match &repl {
            Value::Proc(_) => None,
            Value::Null => Some(Vec::new()),
            Value::Str(_) | Value::Num(_) => Some(self.to_text(host, &repl)),
            other => return Err(Trap::Runtime(format!("Replace: bad replacement of type {}", other.kind_name()))),
        };
        let mut out = t[..s0].to_vec();
        let mut cursor = s0;
        let mut first_len = 0;
        for (n, m) in found.iter().enumerate() {
            out.extend_from_slice(&t[cursor..m.start]);
            let piece = match (&template, &repl) {
                (Some(tpl), _) => expand(tpl, t, m),
                (None, Value::Proc(p)) => {
                    let mut cb = vec![Value::bytes(&t[m.start..m.end])];
                    cb.extend(m.groups.iter().map(|g| g.map(|(s, e)| Value::bytes(&t[s..e])).unwrap_or(Value::Null)));
                    let v = self.call_sync(host, *p, Value::Null, cb).map_err(|e| Trap::Runtime(e.message))?;
                    self.regex_text_arg(host, &v)
                }
                _ => Vec::new(),
            };
            if n == 0 {
                first_len = piece.len();
            }
            out.extend_from_slice(&piece);
            cursor = m.end;
        }
        out.extend_from_slice(&t[cursor..]);
        let first_start = found[0].start;
        let result = Value::bytes(&out);
        let r = self.regexes.get_mut(&o).unwrap();
        r.armed = false;
        r.next = Value::Null;
        r.matched = Value::Null;
        let old_group = std::mem::replace(&mut r.group, Value::Null);
        let old_text = if global {
            r.index = Value::Null;
            std::mem::replace(&mut r.text, Value::Null)
        } else {
            // A single replacement leaves the result as `text` and `next` just past the inserted text.
            r.index = Value::Num((first_start + 1) as f32);
            r.next = Value::Num((first_start + 1 + first_len) as f32);
            std::mem::replace(&mut r.text, result.clone())
        };
        host.lists().rc.dec(&old_group);
        host.lists().rc.dec(&old_text);
        Ok(result)
    }

    /// Methods of a `/regex` object. `Ok(None)`: not one of its methods.
    pub(crate) fn regex_method<H: Host>(&mut self, host: &mut H, o: ObjId, name: &[u8], args: &[Value]) -> Result<Option<Value>, Trap> {
        match name {
            b"Find" => self.regex_find(host, o, args).map(Some),
            b"Replace" => self.regex_replace(host, o, args).map(Some),
            _ => Ok(None),
        }
    }
}

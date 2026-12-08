//! Fixed-shape built-in opcodes: math, text, type tests, random numbers and the
//! generic path that forwards host-class opcodes to [`Host::builtin`]; plus the
//! list methods (`Add`, `Remove`, `Find`, ...) and text-macro formatting.

use rustydream_image::{ProcId, ProcOwner, TypeId};
use crate::codec;
use crate::host::Host;
use crate::ids::ListId;
use crate::list::DmList;
use crate::ops::{self, Class, Count};
use crate::text;
use crate::value::{format_sig, Value};
use crate::vm::{Fiber, Step, Trap, Vm};

fn int(v: &Value) -> i64 {
    match v.as_num() {
        Some(n) if n.is_nan() => 0,
        Some(n) => n as i64,
        None => 0,
    }
}

fn bad(what: &str, v: &Value) -> Trap {
    Trap::Runtime(format!("{what}: bad argument of type {}", v.kind_name()))
}

fn roman(mut n: i64, upper: bool) -> Vec<u8> {
    const T: [(i64, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    if n <= 0 || n >= 4000 {
        return n.to_string().into_bytes();
    }
    for (v, r) in T {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    if !upper {
        s = s.to_lowercase();
    }
    s.into_bytes()
}

fn is_vowel(b: Option<&u8>) -> bool {
    matches!(b.map(|c| c.to_ascii_lowercase()), Some(b'a' | b'e' | b'i' | b'o' | b'u'))
}

impl Vm {
    /// Expand a `Format` template: `0xff, marker` pairs are substitution slots
    /// and text macros.
    pub(crate) fn format<H: Host>(&mut self, host: &mut H, template: &[u8], args: &[Value]) -> Vec<u8> {
        let mut out = Vec::with_capacity(template.len() + 16);
        self.format_into(host, template, args, &mut out);
        out
    }

    /// `text` of `v` appended to `out`: as [`Vm::to_text`], without a vector of its own for text and whole numbers.
    #[inline]
    pub(crate) fn append_text<H: Host>(&mut self, host: &mut H, v: &Value, out: &mut Vec<u8>) {
        match v {
            Value::Null => {}
            Value::Str(s) => out.extend_from_slice(s),
            // `format_number`'s integer case, written in place.
            Value::Num(n) if n.is_finite() && n.fract() == 0.0 && n.abs() <= 16_777_216.0 => {
                use std::io::Write;
                let _ = write!(out, "{}", *n as i64);
            }
            other => {
                let t = self.to_text(host, other);
                out.extend_from_slice(&t);
            }
        }
    }

    /// [`Vm::format`] into `out` (appended).
    pub(crate) fn format_into<H: Host>(&mut self, host: &mut H, template: &[u8], args: &[Value], out: &mut Vec<u8>) {
        let mut next = 0usize;
        let mut last: Option<Value> = None;
        let mut i = 0;
        let take = |next: &mut usize| -> Value {
            let v = args.get(*next).cloned().unwrap_or(Value::Null);
            *next += 1;
            v
        };
        while i < template.len() {
            let b = template[i];
            if b != 0xff || i + 1 >= template.len() {
                out.push(b);
                i += 1;
                continue;
            }
            let m = template[i + 1];
            i += 2;
            match m {
                0x01 | 0x02 | 0x03 => {
                    let v = take(&mut next);
                    self.append_text(host, &v, out);
                    last = Some(v);
                }
                0x06..=0x09 => {
                    // Article: the following slot (marker 3) is the noun.
                    let v = if template.get(i) == Some(&0xff) && template.get(i + 1) == Some(&0x03) {
                        i += 2;
                        take(&mut next)
                    } else {
                        Value::Null
                    };
                    if let Some(r) = host.format_marker(m, Some(&v)) {
                        out.extend_from_slice(&r);
                    } else {
                        let noun = self.to_text(host, &v);
                        // A proper noun takes no article: `\proper` (marker 0x15) at its start, or a first character that is not a
                        // lowercase letter ("Alice Test", "1st thing"); `\improper` (0x16) forces one (host corpus `article_proper_names`).
                        let (forced, body) = match noun.as_slice() {
                            [0xff, 0x15, rest @ ..] => (Some(true), rest),
                            [0xff, 0x16, rest @ ..] => (Some(false), rest),
                            rest => (None, rest),
                        };
                        if forced.unwrap_or_else(|| !body.first().is_some_and(|c| c.is_ascii_lowercase())) {
                            out.extend_from_slice(&noun);
                            last = Some(v);
                            continue;
                        }
                        let noun = body.to_vec();
                        let art: &[u8] = match m {
                            0x08 => b"the ",
                            0x09 => b"The ",
                            0x06 => {
                                if is_vowel(noun.first()) {
                                    b"an "
                                } else {
                                    b"a "
                                }
                            }
                            _ => {
                                if is_vowel(noun.first()) {
                                    b"An "
                                } else {
                                    b"A "
                                }
                            }
                        };
                        out.extend_from_slice(art);
                        out.extend_from_slice(&noun);
                    }
                    last = Some(v);
                }
                0x05 => {
                    // `[n]\th`: the slot's number (truncated) followed by its ordinal suffix; a negative number gets `th`.
                    let v = take(&mut next);
                    let k = int(&v);
                    out.extend_from_slice(k.to_string().as_bytes());
                    out.extend_from_slice(match (k % 100, k % 10) {
                        _ if k < 0 => b"th",
                        (11..=13, _) => b"th",
                        (_, 1) => b"st",
                        (_, 2) => b"nd",
                        (_, 3) => b"rd",
                        _ => b"th",
                    });
                    last = Some(v);
                }
                // Style markers (`\proper`, `\bold`, `\red`, ...) print nothing in the log.
                0x15..=0x29 => {}
                0x0a..=0x11 | 0x14 => {
                    let prev = last.clone();
                    if matches!(m, 0x0a..=0x11) && matches!(prev, Some(Value::Obj(_))) && host.format_marker(m, prev.as_ref()).is_none() {
                        // A pronoun for a plain datum is empty (checked against 516.1687).
                        continue;
                    }
                    if let Some(r) = host.format_marker(m, prev.as_ref()) {
                        out.extend_from_slice(&r);
                    } else {
                        let word: &[u8] = match m {
                            0x0a | 0x10 => b"it",
                            0x0b => b"It",
                            0x0c | 0x0e => b"its",
                            0x0d | 0x0f => b"Its",
                            0x11 => b"itself",
                            _ => {
                                // `\s`: plural suffix unless the number is 1.
                                let one = matches!(prev, Some(Value::Num(n)) if n == 1.0);
                                if one {
                                    b""
                                } else {
                                    b"s"
                                }
                            }
                        };
                        out.extend_from_slice(word);
                    }
                }
                0x12 => out.extend_from_slice(b"..."),
                0x2a => {
                    let v = take(&mut next);
                    if let Some(r) = host.format_marker(m, Some(&v)) {
                        out.extend_from_slice(&r);
                    } else {
                        match &v {
                            Value::Obj(o) => out.extend_from_slice(format!("[0x{:x}]", o.0 + 0x2000000).as_bytes()),
                            Value::List(l) => out.extend_from_slice(format!("[0x{:x}]", l.0 + 0xf000000).as_bytes()),
                            _ => out.extend_from_slice(b"[0x0]"),
                        }
                    }
                    last = Some(v);
                }
                0x2c | 0x2d => {
                    let v = take(&mut next);
                    out.extend_from_slice(&roman(int(&v), m == 0x2d));
                    last = Some(v);
                }
                0x2b => {
                    let v = take(&mut next);
                    if let Some(r) = host.format_marker(m, Some(&v)) {
                        out.extend_from_slice(&r);
                    } else {
                        // `\icon[x]` with no icon file behind `x` (checked against 516.1687: null, numbers, text):
                        // the image tag names no resource; text is taken as an icon state.
                        out.extend_from_slice(b"<IMG CLASS=icon SRC=[0x0]");
                        if let Value::Str(st) = &v {
                            out.extend_from_slice(b" ICONSTATE='");
                            out.extend_from_slice(st);
                            out.extend_from_slice(b"'");
                        }
                        out.push(b'>');
                    }
                    last = Some(v);
                }
                _ => match host.format_marker(m, None) {
                    Some(r) => out.extend_from_slice(&r),
                    None => {
                        out.push(0xff);
                        out.push(m);
                    }
                },
            }
        }
    }

    fn text_arg(&mut self, host: &mut impl Host, v: &Value) -> Vec<u8> {
        match v {
            Value::Str(s) => s.to_vec(),
            other => self.to_text(host, other),
        }
    }

    fn list_items(host: &mut impl Host, v: &Value) -> Option<Vec<Value>> {
        match v {
            Value::List(l) => host.lists().get(*l).map(|x| x.items.clone()),
            _ => None,
        }
    }

    /// Methods of a list value. `Ok(None)`: not a list method.
    pub(crate) fn list_proc<H: Host>(&mut self, host: &mut H, l: ListId, name: &[u8], args: &[Value]) -> Result<Option<Value>, Trap> {
        let len = host.lists().get(l).map(|x| x.len()).unwrap_or(0);
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        let Some(_) = host.lists().get(l) else { return Err(Trap::Runtime("bad list".into())) };
        Ok(Some(match name {
            b"Add" => {
                for a in args {
                    match a {
                        Value::List(o) => {
                            let src = host.lists().get(*o).cloned().unwrap_or_default();
                            let mut dst = host.lists().get_mut(l).unwrap();
                            for (i, it) in src.items.into_iter().enumerate() {
                                match &src.assoc {
                                    Some(av) if !av[i].is_null() => dst.push_assoc(it, av[i].clone()),
                                    _ => dst.push(it),
                                }
                            }
                        }
                        other => host.lists().get_mut(l).unwrap().push(other.clone()),
                    }
                }
                Value::Null
            }
            b"Remove" => {
                let mut n = 0;
                for a in args {
                    let targets: Vec<Value> = match a {
                        Value::List(_) => Self::list_items(host, a).unwrap_or_default(),
                        other => vec![other.clone()],
                    };
                    for t in targets {
                        if host.lists().get_mut(l).unwrap().remove_value(&t) {
                            n += 1;
                        }
                    }
                }
                Value::Num((n > 0) as i32 as f32)
            }
            // Not in the BYOND reference but the game calls it (`L.RemoveAll(null)`): removes every
            // occurrence of each argument and returns how many items went. Unverified against DreamDaemon.
            b"RemoveAll" => {
                let mut n = 0;
                for a in args {
                    let targets: Vec<Value> = match a {
                        Value::List(_) => Self::list_items(host, a).unwrap_or_default(),
                        other => vec![other.clone()],
                    };
                    for t in targets {
                        while host.lists().get_mut(l).unwrap().remove_value(&t) {
                            n += 1;
                        }
                    }
                }
                Value::Num(n as f32)
            }
            b"Cut" => {
                let start = if args.is_empty() { 1 } else { int(&arg(0)) };
                let end = int(&arg(1));
                if start < 0 || end < 0 {
                    return Err(Trap::Runtime("list index out of bounds".into()));
                }
                if let Some((s, e)) = text::resolve_range(len, start, end) {
                    host.lists().get_mut(l).unwrap().drain(s, e);
                }
                Value::Num(1.0)
            }
            b"Copy" => {
                // A start of 0 is the first item (`L.Copy(0, m)`: sortAssoc; host corpus `list_and_assoc`).
                let start = if args.is_empty() { 1 } else { match int(&arg(0)) { 0 => 1, n => n } };
                let end = int(&arg(1));
                if start < 0 || end < 0 {
                    return Err(Trap::Runtime("list index out of bounds".into()));
                }
                let src = host.lists().get(l).cloned().unwrap_or_default();
                let mut out = DmList::default();
                // The copy of an alist is an alist, and keeps a key whose value is null (host corpus `census_alist_copy`).
                out.alist = src.alist;
                if let Some((s, e)) = text::resolve_range(len, start, end) {
                    for i in s..e {
                        match &src.assoc {
                            Some(av) if !av[i].is_null() || src.alist => out.push_assoc(src.items[i].clone(), av[i].clone()),
                            _ => out.push(src.items[i].clone()),
                        }
                    }
                }
                Value::List(host.lists().alloc(out))
            }
            b"Find" => {
                let item = arg(0);
                let start = if args.len() < 2 { 1 } else { int(&arg(1)) };
                let end = int(&arg(2));
                let list = host.lists().get(l).unwrap();
                let mut found = 0;
                if let Some((s, e)) = text::resolve_range(len, start, end) {
                    for i in s..e {
                        if list.items[i].dm_eq(&item) {
                            found = i + 1;
                            break;
                        }
                    }
                }
                Value::Num(found as f32)
            }
            b"Insert" => {
                let at = int(&arg(0));
                let idx = if at <= 0 { len } else { (at as usize - 1).min(len) };
                let mut flat = Vec::new();
                for a in &args[1..] {
                    match a {
                        Value::List(_) => flat.extend(Self::list_items(host, a).unwrap_or_default()),
                        other => flat.push(other.clone()),
                    }
                }
                let mut list = host.lists().get_mut(l).unwrap();
                for (k, a) in flat.into_iter().enumerate() {
                    list.insert(idx + k, a);
                }
                Value::Num((idx + 1) as f32)
            }
            b"Swap" => {
                let (a, b) = (int(&arg(0)), int(&arg(1)));
                if a < 1 || b < 1 || a as usize > len || b as usize > len {
                    return Err(Trap::Runtime("Index out of range in list.Swap()".into()));
                }
                let mut guard = host.lists().get_mut(l).unwrap();
                let list = guard.uncounted();
                list.items.swap(a as usize - 1, b as usize - 1);
                list.invalidate();
                if let Some(av) = &mut list.assoc {
                    av.swap(a as usize - 1, b as usize - 1);
                }
                Value::Null
            }
            b"Join" => {
                let glue = self.text_arg(host, &arg(0));
                let start = if args.len() < 2 { 1 } else { int(&arg(1)) };
                let end = int(&arg(2));
                let items = host.lists().get(l).unwrap().items.clone();
                let mut out = Vec::new();
                if let Some((s, e)) = text::resolve_range(len, start, end) {
                    for (k, it) in items[s..e].iter().enumerate() {
                        if k > 0 {
                            out.extend_from_slice(&glue);
                        }
                        out.extend_from_slice(&self.to_text(host, it));
                    }
                }
                Value::bytes(&out)
            }
            _ => return Ok(None),
        }))
    }

    pub(crate) fn exec_simple<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &rustydream_image::Insn) -> Result<Step, Trap> {
        let op = insn.opcode;
        let info = ops::lookup(op).ok_or(Trap::Unimplemented(op))?;
        if matches!(info.pops, Count::Special) || matches!(info.pushes, Count::Special) {
            return Err(Trap::Unimplemented(op));
        }
        // Where a program can see whether something is gone (`refcount()`, `locate()` of a ref text or a tag): the deferred frees
        // happen first (`lifetime.rs`). The arguments are still on the stack, so the pass keeps them.
        if matches!(op, 0x5b | 0x97 | 0x178) && self.nest == 0 && !host.lists().rc.zero.is_empty() {
            self.reclaim(host, fib, &[]);
        }
        let n = Vm::count_of(info.pops, insn);
        // The arguments: up to four popped into an array (no allocation per instruction), more into a vector.
        let icon_op = matches!(op, 0x119 | 0xe1 | 0xe2 | 0xe3 | 0x105 | 0x111 | 0x112);
        let mut small: [Value; 4] = [Value::Null, Value::Null, Value::Null, Value::Null];
        let mut big: Vec<Value>;
        let a: &[Value] = if n <= small.len() && !icon_op {
            let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
            if fib.stack.len() < base + n {
                return Err(Trap::Runtime("value stack underflow".into()));
            }
            let at = fib.stack.len() - n;
            for (slot, v) in small.iter_mut().zip(fib.stack.drain(at..)) {
                *slot = v;
            }
            &small[..n]
        } else {
            big = Vm::popn(fib, n)?;
            // The icon operations that mutate an icon (`Blend`, `SetIntensity`, `SwapColor`, `Shift`, `DrawBox`, `Scale`, `Crop`) name it
            // with a variable operand (the `/icon` proc's `src.icon`), not on the stack: the host gets its value first. (`Insert` and
            // `GetPixel` push `src.icon` with their arguments: operand0 counts it.)
            if icon_op {
                if let Some(var) = insn.operands.iter().find_map(|o| if let rustydream_image::Operand::Var(v) = o { Some(v.clone()) } else { None }) {
                    let target = self.read_var(host, fib, &var)?;
                    big.insert(0, target);
                }
            }
            &big
        };
        let pushes = Vm::count_of(info.pushes, insn);
        let flag_only = pushes == 0 && matches!(op, 0x13..=0x17 | 0x149 | 0x16c | 0x16d | 0x86..=0x8a | 0x11e..=0x122);
        let result: Value = if info.class == Class::Host {
            *self.counters.host_calls.entry(op).or_insert(0) += 1;
            let pre = match (op, a.first()) {
                (0xa7, _) => self.typesof_procs(host, a, &insn.operands)?,
                // `ref(list)`: lists live in the VM's store, so the host cannot name them (same text as `\ref`).
                (0x178, Some(v @ (Value::Obj(_) | Value::List(_)))) => {
                    let n = self.refcount_of(host, fib, v);
                    // BVM_RC_CHECK=1: compare with a walk of the heap and the running fiber (`Vm::count_refs`), which sees no other
                    // fiber and no loop snapshot: a difference beyond those is a place that stores without counting.
                    if std::env::var_os("BVM_RC_CHECK").is_some() {
                        let walked = match v {
                            Value::Obj(o) => self.ref_count(host, fib, *o),
                            Value::List(l) => self.list_ref_count(host, fib, *l),
                            _ => 0,
                        };
                        if walked != n {
                            eprintln!("[rc-check] refcount({v:?}) counted {n}, walked {walked} at {}", fib.frames.last().map(|f| self.proc_label(f.proc)).unwrap_or_default());
                        }
                    }
                    Some(Value::Num(n as f32))
                }
                (0x148, Some(Value::List(l))) => Some(Value::text(&format!("[0x{:x}]", l.0 + 0xf000000))),
                _ => None,
            };
            match pre {
                Some(v) => v,
                None => {
                    self.host_caller = fib.frames.last().map(|f| f.proc);
                    self.host_usr = fib.frames.last().and_then(|f| match f.usr {
                        Value::Obj(o) => Some(o),
                        _ => None,
                    });
                    let r = host.builtin_vm(self, op, a, &insn.operands).map_err(Trap::Runtime);
                    self.host_usr = None;
                    r?
                }
            }
        } else {
            match self.core_op(host, op, a)? {
                Some(v) => v,
                None => return Err(Trap::Unimplemented(op)),
            }
        };
        if flag_only {
            Vm::frame(fib).flag = result.truthy();
        } else if pushes == 1 {
            fib.stack.push(result);
        }
        if info.class == Class::Host {
            if let Some(token) = host.take_park() {
                fib.waiting = Some(token);
                return Ok(Step::Sleep(crate::vm::PARK_POLL_TICKS));
            }
        }
        Ok(Step::Next)
    }

    /// `typesof(/a/proc)`: BYOND spells the procs of a type as a text path ending in `/proc` or `/verb`;
    /// the answer is every proc (verb) declared on that type or a descendant. Other arguments still go
    /// to the host and their types follow. `None` when no argument has that form.
    fn typesof_procs<H: Host>(&mut self, host: &mut H, a: &[Value], operands: &[rustydream_image::Operand]) -> Result<Option<Value>, Trap> {
        let wants = |v: &Value| -> Option<(Vec<u8>, bool)> {
            let Value::Str(t) = v else { return None };
            if let Some(base) = t.strip_suffix(b"/proc") {
                Some((base.to_vec(), false))
            } else {
                t.strip_suffix(b"/verb").map(|base| (base.to_vec(), true))
            }
        };
        if !a.iter().any(|v| wants(v).is_some()) {
            return Ok(None);
        }
        let mut out: Vec<Value> = Vec::new();
        let mut rest: Vec<Value> = Vec::new();
        for v in a {
            let Some((base, verb)) = wants(v) else {
                rest.push(v.clone());
                continue;
            };
            let root = if base.is_empty() {
                None
            } else {
                match self.image.types.iter().position(|t| self.image.string(t.path) == &base[..]) {
                    Some(i) => Some(TypeId(i as u32)),
                    None => continue,
                }
            };
            for (i, def) in self.image.procs.iter().enumerate() {
                let ProcOwner::Type(owner) = def.owner else { continue };
                if def.is_verb != verb {
                    continue;
                }
                let mut cur = Some(owner);
                let mut hit = root.is_none();
                while let (Some(t), false) = (cur, hit) {
                    hit = Some(t) == root;
                    cur = self.image.types[t.index()].parent;
                }
                if hit {
                    out.push(Value::Proc(ProcId(i as u32)));
                }
            }
        }
        if !rest.is_empty() {
            if let Value::List(l) = host.builtin(0xa7, &rest, operands).map_err(Trap::Runtime)? {
                if let Some(list) = host.lists().get(l) {
                    out.extend(list.items.iter().cloned());
                }
            }
        }
        Ok(Some(Value::List(host.lists().alloc_items(out))))
    }

    fn core_op<H: Host>(&mut self, host: &mut H, op: u32, a: &[Value]) -> Result<Option<Value>, Trap> {
        let num = |i: usize| -> Result<f32, Trap> { Ok(a[i].as_num().unwrap_or(0.0)) };
        let b = Value::bool;
        let n = |x: f32| Value::Num(x);
        let deg = std::f32::consts::PI / 180.0;
        Ok(Some(match op {
            0x13a => self.regex_new(host, a)?,
            0x21 => b(self.rand_unit() * 100.0 < num(0)?),
            0x22 => {
                if a[0].is_null() {
                    n(self.rand_unit())
                } else {
                    let hi = num(0)? as i64;
                    n(self.rand_range(0, hi))
                }
            }
            0x23 => n(self.rand_range(int(&a[0]), int(&a[1]))),
            0x43 => n(num(0)?.floor()),
            0x44 => {
                let m = num(1)?;
                if m == 0.0 {
                    if a[1].is_null() {
                        n(num(0)?)
                    } else {
                        return Err(Trap::Runtime("Division by zero".into()));
                    }
                } else {
                    n(((num(0)? / m) + 0.5).floor() * m)
                }
            }
            0x31 => n(num(0)?.ln()),
            0x32 => n(num(1)?.ln() / num(0)?.ln()),
            0x56 => Value::text(&format_sig(num(0)? as f64, int(&a[1]).clamp(1, 17) as usize)),
            0x57 => {
                let (c, s) = (int(&a[0]), int(&a[1]));
                n(self.roll(c, s))
            }
            0x5f => {
                let t = self.text_arg(host, &a[0]);
                n(self.roll_str(&t))
            }
            0x68 => n(num(0)?.abs()),
            0x69 => {
                let x = num(0)?;
                if x < 0.0 {
                    return Err(Trap::Runtime(format!("illegal: sqrt({:.6})", x)));
                }
                n(x.sqrt())
            }
            0x14d => match &a[0] {
                Value::Str(s) => n(String::from_utf8_lossy(s).chars().count() as f32),
                other => n(Self::list_items(host, other).map(|i| i.len()).unwrap_or(0) as f32),
            },
            0x6d => match &a[0] {
                Value::Str(s) => n(s.len() as f32),
                Value::List(l) => n(host.lists().get(*l).map(|x| x.len()).unwrap_or(0) as f32),
                // `length(file(path))` is the file's size (test `template_bounds_from_build_match_parse`; host corpus
                // `file_length`).
                v @ (Value::Obj(_) | Value::Res(_)) => host.file_length(v).unwrap_or(Value::Num(0.0)),
                _ => n(0.0),
            },
            0x14e => match &a[0] {
                // Character positions: the text is read as UTF-8.
                Value::Str(s) => {
                    let chars: Vec<char> = String::from_utf8_lossy(s).chars().collect();
                    match text::resolve_range(chars.len(), int(&a[1]), int(&a[2])) {
                        Some((b, e)) => Value::text(&chars[b..e].iter().collect::<String>()),
                        None => Value::text(""),
                    }
                }
                _ => Value::Null,
            },
            0x6e => match &a[0] {
                Value::Str(s) => Value::bytes(&text::copytext(s, int(&a[1]), int(&a[2]))),
                _ => Value::Null,
            },
            0x6f | 0x70 | 0x14f | 0x150 if self.regex_id(&a[1]).is_some() => {
                let o = self.regex_id(&a[1]).unwrap();
                self.regex_find(host, o, &[a[0].clone(), a[2].clone(), a[3].clone()])?
            }
            0x130 | 0x131 | 0x151 | 0x152 if self.regex_id(&a[1]).is_some() => {
                let o = self.regex_id(&a[1]).unwrap();
                self.regex_replace(host, o, &[a[0].clone(), a[2].clone(), a[3].clone(), a[4].clone()])?
            }
            0x6f | 0x70 | 0x14f | 0x150 => match (&a[0], &a[1]) {
                (Value::Str(_) | Value::Num(_), Value::Str(_) | Value::Num(_)) => {
                    // Numbers are not converted: findtext(12345, 3) is 1 (both read as empty text).
                    let h = if let Value::Str(s) = &a[0] { s.to_vec() } else { Vec::new() };
                    let nd = if let Value::Str(s) = &a[1] { s.to_vec() } else { Vec::new() };
                    n(text::findtext(&h, &nd, int(&a[2]), int(&a[3]), matches!(op, 0x70 | 0x150)) as f32)
                }
                _ => n(0.0),
            },
            0x132 | 0x133 | 0x153 | 0x154 => match (&a[0], &a[1]) {
                (Value::Str(h), Value::Str(nd)) => n(text::findlasttext(h, nd, int(&a[2]), int(&a[3]), matches!(op, 0x133 | 0x154)) as f32),
                _ => n(0.0),
            },
            0x130 | 0x131 | 0x151 | 0x152 => match (&a[0], &a[1], &a[2]) {
                (Value::Str(h), Value::Str(nd), r) => {
                    let rep = self.text_arg(host, r);
                    Value::bytes(&text::replacetext(h, nd, &rep, int(&a[3]), int(&a[4]), matches!(op, 0x131 | 0x152)))
                }
                _ => a[0].clone(),
            },
            0x72 | 0x73 => {
                let x = self.text_arg(host, &a[0]);
                let y = if a.len() > 1 { self.text_arg(host, &a[1]) } else { Vec::new() };
                n(text::sorttext(&x, &y, op == 0x73) as f32)
            }
            0x74 => Value::bytes(&text::upper(&self.text_arg(host, &a[0]))),
            0x75 => Value::bytes(&text::lower(&self.text_arg(host, &a[0]))),
            0x76 => match &a[0] {
                Value::Str(s) => text::text2num(s),
                // A number is returned as it is (a radio signal's "direction" = 0; host corpus `text2num_of_number`).
                Value::Num(n) => Value::Num(*n),
                _ => Value::Null,
            },
            0x77 => match &a[0] {
                Value::Num(x) => Value::bytes(&text::num2text(*x)),
                other => Value::bytes(&self.text_arg(host, other)),
            },
            0x7d => b(self.is_type(host, &a[0], &a[1])),
            0xf6 => b(match (&a[0], &a[1]) {
                (Value::Type { ty: x, .. }, Value::Type { ty: y, .. }) => self.is_subtype(*x, *y),
                _ => false,
            }),
            0x9e => b(a[0].is_null()),
            0x9f => b(matches!(a[0], Value::Num(_))),
            0xa0 => b(matches!(a[0], Value::Str(_))),
            0x147 => b(matches!(a[0], Value::List(_))),
            // A proc path (`/proc/x`, GLOBAL_PROC_REF) is not a path: ispath() is 0 (host corpus `ispath_kinds`; `predicate_clauses`).
            0xf5 => b(matches!(a[0], Value::Type { .. } | Value::Prim(_))),
            // `isfile()`: a compiled resource or a `file("path")` value (a host object).
            0xe4 => b(matches!(a[0], Value::Res(_)) || host.is_file(&a[0])),
            0x28 => b(host.is_icon(&a[0])),
            0x166 => b(false),
            0xa5 | 0xa6 => {
                let items: Vec<Value> = if a.len() == 1 {
                    Self::list_items(host, &a[0]).unwrap_or_else(|| a.to_vec())
                } else {
                    a.to_vec()
                };
                self.extreme(host, &items, op == 0xa5)?
            }
            0xd0 | 0xd1 => {
                let items = Self::list_items(host, &a[0]).unwrap_or_else(|| a.to_vec());
                self.extreme(host, &items, op == 0xd0)?
            }
            0xa8 => Value::bytes(&text::ckey(&self.text_arg(host, &a[0]))),
            0xbb => Value::text(&format!("#{:02x}{:02x}{:02x}", int(&a[0]).clamp(0, 255), int(&a[1]).clamp(0, 255), int(&a[2]).clamp(0, 255))),
            0x113 => Value::text(&format!(
                "#{:02x}{:02x}{:02x}{:02x}",
                int(&a[0]).clamp(0, 255),
                int(&a[1]).clamp(0, 255),
                int(&a[2]).clamp(0, 255),
                int(&a[3]).clamp(0, 255)
            )),
            0xbc => {
                let Value::Obj(o) = &a[0] else { return Ok(Some(b(false))) };
                let (Value::Str(name), Some(ty)) = (&a[1], host.type_of(*o)) else { return Ok(Some(b(false))) };
                b(self.proc_name_id(name).and_then(|id| self.find_proc(ty, id)).is_some())
            }
            0xbe => Value::bytes(&text::html_encode(&self.text_arg(host, &a[0]))),
            0xbf => Value::bytes(&text::html_decode(&self.text_arg(host, &a[0]))),
            0x182 | 0xc2 => n(sin_deg(num(0)?)),
            0x183 | 0xc3 => n(cos_deg(num(0)?)),
            0x184 | 0x144 => n((num(0)? * deg).tan()),
            0xc4 => n(num(0)?.asin() / deg),
            0xc5 => n(num(0)?.acos() / deg),
            0x145 => n(num(0)?.atan() / deg),
            0x146 => n(num(1)?.atan2(num(0)?) / deg),
            // `pick(x)` of one value that is not a list picks it (host corpus `rng_pick_list_single`).
            0xd2 if !matches!(a[0], Value::List(_)) => a[0].clone(),
            0xd2 => {
                let items = Self::list_items(host, &a[0]).unwrap_or_default();
                if items.is_empty() {
                    return Err(Trap::Runtime("pick() from empty list".into()));
                } else {
                    let i = (self.rand_unit() * items.len() as f32) as usize;
                    items[i.min(items.len() - 1)].clone()
                }
            }
            0xda => {
                self.seed(crate::rng::seed_of(num(0).unwrap_or(0.0)));
                Value::Null
            }
            0xdb => match &a[0] {
                // `text2ascii(T)` passes a null position: the first character (host corpus `census_read_rgb`).
                Value::Str(s) => text::text2ascii(s, if a[1].is_null() { 1 } else { int(&a[1]) }),
                _ => Value::Null,
            },
            0x14c => match &a[0] {
                Value::Str(s) => {
                    let chars: Vec<char> = String::from_utf8_lossy(s).chars().collect();
                    let i = if a[1].is_null() { 1 } else { int(&a[1]) };
                    n(if i >= 1 && (i as usize) <= chars.len() { chars[i as usize - 1] as u32 as f32 } else { 0.0 })
                }
                _ => Value::Null,
            },
            0xdc => Value::bytes(&text::ascii2text(num(0)?)),
            0x134 | 0x135 | 0x155 | 0x156 => match (&a[0], &a[1]) {
                (Value::Str(t), Value::Str(set)) => {
                    let start = (int(&a[2]).max(1) - 1) as usize;
                    let inside = matches!(op, 0x134 | 0x155);
                    let mut k = 0;
                    for byte in t.iter().skip(start) {
                        if set.contains(byte) == inside {
                            k += 1;
                        } else {
                            break;
                        }
                    }
                    n(k as f32)
                }
                _ => n(0.0),
            },
            0x136 | 0x157 => match (&a[0], &a[1]) {
                (Value::Str(t), Value::Str(d)) => {
                    let parts = text::splittext(t, d, int(&a[2]), int(&a[3]), a[4].truthy());
                    let items = parts.iter().map(|p| Value::bytes(p)).collect();
                    Value::List(host.lists().alloc_items(items))
                }
                (Value::Null, _) => Value::List(host.lists().alloc_items(Vec::new())),
                _ => Value::Null,
            },
            0x137 => {
                let Some(items) = Self::list_items(host, &a[0]) else {
                    return Ok(Some(match &a[0] {
                        Value::Null => Value::Null,
                        other => Value::bytes(&self.to_text(host, other)),
                    }));
                };
                let glue = self.text_arg(host, &a[1]);
                let len = items.len();
                let mut out = Vec::new();
                if let Some((s, e)) = text::resolve_range(len, int(&a[2]), int(&a[3])) {
                    for (k, it) in items[s..e].iter().enumerate() {
                        if k > 0 {
                            out.extend_from_slice(&glue);
                        }
                        out.extend_from_slice(&self.to_text(host, it));
                    }
                }
                Value::bytes(&out)
            }
            0x16e => Value::bytes(&text::trim(&self.text_arg(host, &a[0]), true, true)),
            0x14a => n(num(0)?.clamp(num(1)?.min(num(2)?), num(2)?.max(num(1)?))),
            0x158 => match &a[0] {
                Value::Str(s) => {
                    let radix = int(&a[1]).clamp(2, 36) as u32;
                    let t = String::from_utf8_lossy(s).into_owned();
                    match i64::from_str_radix(t.trim(), radix) {
                        Ok(v) => n(v as f32),
                        Err(_) => Value::Null,
                    }
                }
                _ => Value::Null,
            },
            0x159 => {
                let radix = int(&a[2]).clamp(2, 36) as u32;
                let mut v = int(&a[0]);
                let neg = v < 0;
                v = v.abs();
                let mut digits = Vec::new();
                if v == 0 {
                    digits.push(b'0');
                }
                while v > 0 {
                    digits.push(std::char::from_digit((v % radix as i64) as u32, radix).unwrap().to_ascii_lowercase() as u8);
                    v /= radix as i64;
                }
                let width = int(&a[1]).clamp(0, 64) as usize;
                while digits.len() < width {
                    digits.push(b'0');
                }
                if neg {
                    digits.push(b'-');
                }
                digits.reverse();
                Value::bytes(&digits)
            }
            0x15f | 0x160 => match &a[0] {
                Value::Str(t) => {
                    let ins = self.text_arg(host, &a[3]);
                    match text::resolve_range(t.len(), int(&a[1]), int(&a[2])) {
                        Some((s, e)) => {
                            let mut out = t[..s].to_vec();
                            out.extend_from_slice(&ins);
                            out.extend_from_slice(&t[e..]);
                            Value::bytes(&out)
                        }
                        None => a[0].clone(),
                    }
                }
                _ => Value::Null,
            },
            0x169 => n(num(0)?.ceil()),
            0x16a => n(num(0)?.trunc()),
            0x16b => n(num(0)?.fract()),
            0x16c => b(num(0)?.is_nan()),
            0x16d => b(num(0)?.is_infinite()),
            0x173 => n(num(0)? * num(0)?),
            0x186 => n(if num(0)? > 0.0 {
                1.0
            } else if num(0)? < 0.0 {
                -1.0
            } else {
                0.0
            }),
            0x187 => n(num(0)? + (num(1)? - num(0)?) * num(2)?),
            0x138 | 0x167 => {
                let mut out = Vec::new();
                self.json_encode(host, &a[0], &mut out, 0)?;
                Value::bytes(&out)
            }
            0x139 => match &a[0] {
                Value::Str(s) => self.json_decode(host, s)?,
                _ => Value::Null,
            },
            0x107 => Value::bytes(&codec::url_encode(&self.text_arg(host, &a[0]), int(&a[1]) != 1)),
            0x108 => Value::bytes(&codec::url_decode(&self.text_arg(host, &a[0]))),
            0x109 => Value::bytes(&codec::hex(&codec::md5(&self.text_arg(host, &a[0])))),
            0x14b => Value::bytes(&codec::hex(&codec::sha1(&self.text_arg(host, &a[0])))),
            0xb8 => {
                let t = self.text_arg(host, &a[0]);
                self.params2list(host, &t)
            }
            0xb7 => Value::bytes(&self.list2params(host, &a[0])),
            0xb9 => Value::bytes(
                &self.text_arg(host, &a[0]).into_iter().filter(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')).collect::<Vec<u8>>(),
            ),
            0x162 => match &a[0] {
                Value::Str(s) => match codec::parse_color(s) {
                    Some(ch) => Value::List(host.lists().alloc_items(ch.iter().map(|c| Value::Num(*c as f32)).collect())),
                    None => Value::Null,
                },
                _ => Value::Null,
            },
            0x161 => {
                let rgb = codec::to_rgb(int(&a[4]), num(0)?, num(1)?, num(2)?);
                let mut t = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                if !a[3].is_null() {
                    t.push_str(&format!("{:02x}", int(&a[3]).clamp(0, 255)));
                }
                Value::text(&t)
            }
            _ => return Ok(None),
        }))
    }

    pub(crate) fn is_type<H: Host>(&mut self, host: &mut H, v: &Value, ty: &Value) -> bool {
        match (v, ty) {
            (Value::Obj(o), Value::Type { ty, .. }) => host.type_of(*o).map(|t| self.is_subtype(t, *ty)).unwrap_or(false),
            // `/client` compiles to primitive 59 (`istype(C)` with `var/client/C`): a /client object is one.
            (Value::Obj(o), Value::Prim(59)) => match (host.type_of(*o), self.type_by_path(b"/client")) {
                (Some(t), Some(c)) => self.is_subtype(t, c),
                _ => false,
            },
            // An alist is not a /list to istype() (islist() is TRUE for both), and is an /alist (host corpus `census_islist_alist`).
            (Value::List(l), Value::Prim(40)) => !host.lists().get(*l).is_some_and(|l| l.alist),
            (Value::List(l), Value::Type { ty, .. }) => {
                host.lists().get(*l).is_some_and(|l| l.alist) && self.type_by_path(b"/alist") == Some(*ty)
            }
            (Value::Prim(x), Value::Prim(y)) => x == y,
            _ => false,
        }
    }

    fn value_less<H: Host>(&mut self, host: &mut H, a: &Value, b: &Value) -> Result<bool, Trap> {
        match (a.is_null(), b.is_null()) {
            (true, true) => Ok(false),
            (true, false) => Ok(true),
            (false, true) => Ok(false),
            _ => self.compare(host, 0x39, a, b),
        }
    }

    /// `min()` / `max()`: numbers and text compare as `<` does, null is below every number.
    fn extreme<H: Host>(&mut self, host: &mut H, items: &[Value], min: bool) -> Result<Value, Trap> {
        let mut best: Option<Value> = None;
        for it in items {
            best = Some(match best {
                None => it.clone(),
                Some(b) => {
                    let replace = if min { self.value_less(host, it, &b)? } else { self.value_less(host, &b, it)? };
                    if replace { it.clone() } else { b }
                }
            });
        }
        Ok(best.unwrap_or(Value::Num(0.0)))
    }

    fn rand_range(&mut self, lo: i64, hi: i64) -> f32 {
        let (lo, hi) = if hi < lo { (hi, lo) } else { (lo, hi) };
        let span = (hi - lo + 1) as f32;
        let r = (self.rand_unit() * span).floor() as i64 + lo;
        r.min(hi) as f32
    }

    fn roll(&mut self, count: i64, sides: i64) -> f32 {
        let mut total = 0.0;
        for _ in 0..count.clamp(0, 100_000) {
            total += self.rand_range(1, sides.max(1));
        }
        total
    }

    fn roll_str(&mut self, t: &[u8]) -> f32 {
        let s = String::from_utf8_lossy(t).to_lowercase();
        let (dice, bonus) = match s.find(['+', '-']) {
            Some(p) => (s[..p].to_string(), s[p..].parse::<i64>().unwrap_or(0)),
            None => (s.clone(), 0),
        };
        let (c, d) = match dice.split_once('d') {
            // `roll("d20")` has no count and rolls nothing (DreamDaemon 516.1687).
            Some((c, d)) => (c.parse::<i64>().unwrap_or(0), d.parse::<i64>().unwrap_or(1)),
            None => (1, dice.parse::<i64>().unwrap_or(1)),
        };
        self.roll(c, d) + bonus as f32
    }
}

fn sin_deg(x: f32) -> f32 {
    let r = x.rem_euclid(360.0);
    // Exact at the quadrant points, where a naive conversion leaves 1e-8 noise.
    match r {
        0.0 | 180.0 => 0.0,
        90.0 => 1.0,
        270.0 => -1.0,
        _ => (x * std::f32::consts::PI / 180.0).sin(),
    }
}

fn cos_deg(x: f32) -> f32 {
    let r = x.rem_euclid(360.0);
    match r {
        90.0 | 270.0 => 0.0,
        0.0 => 1.0,
        180.0 => -1.0,
        _ => (x * std::f32::consts::PI / 180.0).cos(),
    }
}

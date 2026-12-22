//! The `//:` field annotation (doc/rewrite/proposals/typed_fields.md section 11): what DM cannot say about a var, written as a comment on
//! its declaration line and read here. It replaces `SCHEMA(T, V, ...)`.
//!
//! ```text
//! var/desired_blob_type          //: path /datum/blob_type
//! var/list/prices                //: list(text = num)
//! var/alist/worn_by_slot         //: alist(num = /obj/item)
//! var/label = "" as text         //: text max 64
//! var/returnVal                  //: any
//! ```
//!
//! Grammar (section 11a):
//!
//! ```text
//! annotation := "//:" type option*
//! type       := alt ("|" alt)*
//! alt        := num | int | bool | text | msg | null | any | path [abs_path] | abs_path
//!             | json | nested "(" type ")" | tuple "(" type ("," type)* ")"
//!             | list ["(" type [= type] ")"] | alist "(" type "=" type ")" | enum "(" literal ("," literal)* ")"
//! option     := min N | max N | step N | default literal | sanitize (plain | name) | checked     (N: a number or a CONSTANT)
//! ```
//!
//! `parse` reads one annotation; `check_against` compares it with what DM declares on the same line; `schema_expr` is the DM expression the
//! generated table (`gens::field_types`) builds the run-time `/datum/schema` with (the constructors of `code/engine/declare/schema.dm`).

use std::fmt::Write as _;

/// One alternative of a type.
#[derive(Clone, Debug, PartialEq)]
pub enum Alt {
    Num,
    Int,
    Bool,
    Text,
    Msg,
    Null,
    Any,
    /// A type path, below the base when one is given.
    Path(Option<String>),
    /// An instance of the type (or a subtype).
    Obj(String),
    /// A list: no element type, an element type, or key = value.
    List(Option<Box<Ty>>, Option<Box<Ty>>),
    /// A fixed-width DM list, with a distinct type for each position.
    Tuple(Vec<Ty>),
    Record(Vec<(String, Ty)>),
    /// Decoder data: null, number, string, array of JSON or text-keyed object of JSON.
    Json,
    /// A finite, acyclic ordinary list. Every leaf, including keys, fits this domain.
    Nested(Box<Ty>),
    /// An alist with key and value types.
    Alist(Box<Ty>, Box<Ty>),
    /// One of these literal values (numbers or texts, as written).
    Enum(Vec<String>),
}

/// A type: one alternative or a union.
#[derive(Clone, Debug, PartialEq)]
pub struct Ty(pub Vec<Alt>);

/// Keep the nested type when copying a declared list. Reducing a nested
/// element to St::List(None) would lose its key/value domains.
pub(crate) fn spelling(ty: &Ty) -> Option<String> {
    let mut parts = Vec::new();
    for alt in &ty.0 {
        parts.push(match alt {
            Alt::Num => "num".into(),
            Alt::Int => "int".into(),
            Alt::Bool => "bool".into(),
            Alt::Text => "text".into(),
            Alt::Msg => "msg".into(),
            Alt::Json => "json".into(),
            Alt::Nested(leaf) => format!("nested({})", spelling(leaf)?),
            Alt::Record(fields) => format!(
                "record({})",
                fields
                    .iter()
                    .map(|(k, t)| Some(format!("{k} = {}", spelling(t)?)))
                    .collect::<Option<Vec<_>>>()?
                    .join(", ")
            ),
            Alt::Tuple(items) => format!(
                "tuple({})",
                items
                    .iter()
                    .map(spelling)
                    .collect::<Option<Vec<_>>>()?
                    .join(", ")
            ),
            Alt::Null => "null".into(),
            Alt::Path(None) => "path".into(),
            Alt::Path(Some(t)) => format!("path {t}"),
            Alt::Obj(t) => t.clone(),
            Alt::List(Some(k), None) => format!("list({})", spelling(k)?),
            Alt::List(Some(k), Some(v)) => format!("list({} = {})", spelling(k)?, spelling(v)?),
            Alt::Alist(k, v) => format!("alist({} = {})", spelling(k)?, spelling(v)?),
            _ => return None,
        });
    }
    (!parts.is_empty()).then(|| parts.join("|"))
}

impl Ty {
    pub fn nullable(&self) -> bool {
        self.0.contains(&Alt::Null)
    }
    /// The alternatives other than null.
    pub fn non_null(&self) -> Vec<&Alt> {
        self.0.iter().filter(|a| **a != Alt::Null).collect()
    }
    pub fn is_any(&self) -> bool {
        self.0 == [Alt::Any]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub min: Option<String>,
    pub max: Option<String>,
    pub step: Option<String>,
    pub default: Option<String>,
    /// `plain` or `name` (SANITIZE_PLAIN / SANITIZE_NAME).
    pub sanitize: Option<String>,
    /// `checked`: the generated tracked setter checks each write against the schema (`schema_write()`: a number out of range is clamped,
    /// any other misfit refused, both logged), the `TRACKED_CHECKED(T, v)` the `auto_tracked` generator writes.
    pub checked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub ty: Ty,
    pub opts: Options,
}

/// The text after `//:` on a line, when the line's comment is an annotation. A `//` comment whose text starts with `:` is one.
pub fn annotation_text(line: &str) -> Option<&str> {
    let at = comment_start(line)?;
    line[at + 2..].strip_prefix(':').map(str::trim)
}

/// Where a line's `//` comment starts (outside strings), if it has one.
pub fn comment_start(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut embed = 0usize;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(q) if embed == 0 => {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q {
                    quote = None;
                } else if c == b'[' && q == b'"' {
                    embed = 1;
                }
            }
            Some(_) => {
                if c == b'[' {
                    embed += 1;
                } else if c == b']' {
                    embed -= 1;
                }
            }
            None => {
                if c == b'"' || c == b'\'' {
                    quote = Some(c);
                } else if b[i..].starts_with(b"/*") {
                    let mut depth = 1;
                    i += 2;
                    while i < b.len() && depth != 0 {
                        if b[i..].starts_with(b"/*") { depth += 1; i += 2; }
                        else if b[i..].starts_with(b"*/") { depth -= 1; i += 2; }
                        else { i += 1; }
                    }
                    continue;
                } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    Path(String),
    Num(String),
    Str(String),
    Punct(char),
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if "()=|,*".contains(ch) {
            out.push(Tok::Punct(ch));
            i += 1;
        } else if ch == '/' {
            let st = i;
            i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '/') {
                i += 1;
            }
            let p: String = c[st..i].iter().collect();
            if p.len() < 2 || p.ends_with('/') || p.contains("//") {
                return Err(format!("bad type path `{p}`"));
            }
            out.push(Tok::Path(p));
        } else if ch.is_ascii_digit() || (ch == '-' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            i += 1;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(c[st..i].iter().collect()));
        } else if ch == '"' {
            let st = i;
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            if i >= c.len() {
                return Err("unterminated text".into());
            }
            i += 1;
            out.push(Tok::Str(c[st..i].iter().collect()));
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Word(c[st..i].iter().collect()));
        } else {
            return Err(format!("unexpected `{ch}`"));
        }
    }
    Ok(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.t.get(self.i).cloned();
        self.i += 1;
        t
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Punct(c)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.eat(c) {
            Ok(())
        } else {
            Err(format!("expected `{c}`"))
        }
    }
    fn ty(&mut self) -> Result<Ty, String> {
        let mut alts = vec![self.alt()?];
        while self.eat('|') {
            alts.push(self.alt()?);
        }
        if alts.len() > 1 && alts.contains(&Alt::Any) {
            return Err("`any` cannot be part of a union".into());
        }
        let mut seen = Vec::new();
        for a in &alts {
            if seen.contains(&a) {
                return Err("an alternative is listed twice".into());
            }
            seen.push(a);
        }
        Ok(Ty(alts))
    }
    fn literal(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(n),
            Some(Tok::Str(s)) => Ok(s),
            Some(Tok::Path(p)) => Ok(p),
            Some(Tok::Word(w)) if w == "null" || is_constant(&w) => Ok(w),
            _ => Err("expected a literal (a number, a text, a path, null or a CONSTANT)".into()),
        }
    }
    fn alt(&mut self) -> Result<Alt, String> {
        match self.next() {
            Some(Tok::Path(p)) => Ok(Alt::Obj(p)),
            Some(Tok::Word(w)) => match w.as_str() {
                "num" => Ok(Alt::Num),
                "int" => Ok(Alt::Int),
                "bool" => Ok(Alt::Bool),
                "text" => Ok(Alt::Text),
                "msg" => Ok(Alt::Msg),
                "null" => Ok(Alt::Null),
                "any" => Ok(Alt::Any),
                "json" => Ok(Alt::Json),
                "nested" => {
                    self.expect('(')?;
                    let leaf = self.ty()?;
                    self.expect(')')?;
                    if leaf.non_null().is_empty() || !leaf.0.iter().all(|alt| match alt {
                        Alt::Text | Alt::Num | Alt::Null | Alt::Path(_) => true,
                        Alt::Obj(p) => !matches!(p.as_str(), "/list" | "/alist"),
                        _ => false,
                    }) {
                        return Err("nested requires explicit non-container leaf types".into());
                    }
                    Ok(Alt::Nested(Box::new(leaf)))
                }
                "record" => {
                    self.expect('(')?;
                    let mut fields = Vec::new();
                    loop {
                        let key = match self.next() {
                            Some(Tok::Word(key)) => key,
                            // A decimal label denotes the text representation
                            // of an integer, never a positional list index.
                            Some(Tok::Num(key)) if key.parse::<u32>().is_ok_and(|n| n.to_string() == key) => key,
                            Some(Tok::Punct('*')) if !fields.is_empty() => {
                                self.expect('=')?;
                                fields.push(("*".to_owned(), self.ty()?));
                                break;
                            }
                            _ => return Err("expected a record field name".into()),
                        };
                        if fields.iter().any(|(k, _)| k == &key) {
                            return Err(format!("duplicate record field `{key}`"));
                        }
                        self.expect('=')?;
                        fields.push((key, self.ty()?));
                        if !self.eat(',') { break; }
                    }
                    self.expect(')')?;
                    Ok(Alt::Record(fields))
                }
                "tuple" => {
                    self.expect('(')?;
                    let mut items = vec![self.ty()?];
                    while self.eat(',') {
                        items.push(self.ty()?);
                    }
                    self.expect(')')?;
                    Ok(Alt::Tuple(items))
                }
                "path" => {
                    if let Some(Tok::Path(p)) = self.peek().cloned() {
                        self.i += 1;
                        Ok(Alt::Path(Some(p)))
                    } else {
                        Ok(Alt::Path(None))
                    }
                }
                "list" => {
                    if !self.eat('(') {
                        return Ok(Alt::List(None, None));
                    }
                    let a = self.ty()?;
                    let r = if self.eat('=') { Alt::List(Some(Box::new(a)), Some(Box::new(self.ty()?))) } else { Alt::List(Some(Box::new(a)), None) };
                    self.expect(')')?;
                    Ok(r)
                }
                "alist" => {
                    self.expect('(')?;
                    let k = self.ty()?;
                    self.expect('=')?;
                    let v = self.ty()?;
                    self.expect(')')?;
                    Ok(Alt::Alist(Box::new(k), Box::new(v)))
                }
                "enum" => {
                    self.expect('(')?;
                    let mut vals = vec![self.literal()?];
                    while self.eat(',') {
                        vals.push(self.literal()?);
                    }
                    self.expect(')')?;
                    Ok(Alt::Enum(vals))
                }
                other => Err(format!("unknown type `{other}`")),
            },
            Some(t) => Err(format!("expected a type, got {t:?}")),
            None => Err("expected a type".into()),
        }
    }
}

/// A defined constant (`MAX_PUMP_PRESSURE`, `TRUE`): upper case, digits and `_`, starting with a letter.
fn is_constant(w: &str) -> bool {
    w.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Parses the text after `//:`.
pub fn parse(text: &str) -> Result<Annotation, String> {
    let mut p = P { t: lex(text)?, i: 0 };
    let ty = p.ty()?;
    let mut opts = Options::default();
    while let Some(t) = p.next() {
        let Tok::Word(w) = t else { return Err(format!("expected an option, got {t:?}")) };
        if w == "checked" {
            if opts.checked {
                return Err("option `checked` given twice".into());
            }
            opts.checked = true;
            continue;
        }
        let slot = match w.as_str() {
            "min" => &mut opts.min,
            "max" => &mut opts.max,
            "step" => &mut opts.step,
            "default" => &mut opts.default,
            "sanitize" => &mut opts.sanitize,
            other => return Err(format!("unknown option `{other}`")),
        };
        if slot.is_some() {
            return Err(format!("option `{w}` given twice"));
        }
        let v = if w == "sanitize" {
            match p.next() {
                Some(Tok::Word(s)) if s == "plain" || s == "name" => s,
                _ => return Err("sanitize takes `plain` or `name`".into()),
            }
        } else if w == "default" {
            p.literal()?
        } else {
            match p.next() {
                Some(Tok::Num(n)) => n,
                Some(Tok::Word(c)) if is_constant(&c) => c,
                _ => return Err(format!("`{w}` takes a number or a CONSTANT")),
            }
        };
        *slot = Some(v);
    }
    let a = Annotation { ty, opts };
    a.check_options()?;
    Ok(a)
}

impl Annotation {
    fn check_options(&self) -> Result<(), String> {
        let alts = self.ty.non_null();
        let one = if alts.len() == 1 { Some(alts[0]) } else { None };
        let ranged = matches!(one, Some(Alt::Num | Alt::Int | Alt::Text | Alt::List(..)));
        if (self.opts.min.is_some() || self.opts.max.is_some()) && !ranged {
            return Err("min/max apply to one num, int, text or list".into());
        }
        if self.opts.step.is_some() && !matches!(one, Some(Alt::Num)) {
            return Err("step applies to num".into());
        }
        if self.opts.sanitize.is_some() && !matches!(one, Some(Alt::Text)) {
            return Err("sanitize applies to text".into());
        }
        if self.opts.checked && self.ty.non_null().iter().any(|a| matches!(a, Alt::List(..) | Alt::Alist(..) | Alt::Tuple(..) | Alt::Record(..) | Alt::Nested(_) | Alt::Json)) {
            return Err("checked applies to a field that is not a list (a list's mutators are not checked)".into());
        }
        if self.opts.checked && self.ty.is_any() {
            return Err("checked has nothing to check on `any`".into());
        }
        Ok(())
    }
}

/// What DM itself declares on a var line: the type path (`/list`, `/alist`, `/obj/item`, none) and the `as` input kinds.
#[derive(Debug, Default, PartialEq)]
pub struct DmDecl {
    pub path: Option<String>,
    pub as_kinds: Vec<String>,
}

/// The DM declaration of a `var/...` line's code part, or None when the code is not a var declaration.
pub fn dm_decl(code: &str) -> Option<(String, DmDecl)> {
    let t = code.trim();
    let rest = t.strip_prefix("var/").or_else(|| t.find("/var/").map(|i| &t[i + 5..]))?;
    let (lhs, as_part) = match as_clause_at(rest) {
        Some(at) => (&rest[..at], Some(&rest[at + 4..])),
        None => (rest, None),
    };
    let lhs = lhs.split('=').next()?.trim();
    let mut parts: Vec<&str> = lhs.split('/').map(str::trim).collect();
    let name = parts.pop()?.split('[').next()?.trim().to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let ty: Vec<&str> = parts.into_iter().filter(|p| !matches!(*p, "static" | "global" | "tmp" | "const" | "final" | "")).collect();
    let path = if lhs.contains('[') { Some("/list".to_string()) } else if ty.is_empty() { None } else if ty[0] == "list" { Some("/list".into()) } else { Some(format!("/{}", ty.join("/"))) };
    let as_kinds = as_part.map(|a| a.split(|c: char| c == '|' || c.is_whitespace()).filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default();
    Some((name, DmDecl { path, as_kinds }))
}

/// Whether the annotation agrees with what DM declares: an error text when it contradicts it. `is_subtype` answers object paths.
pub fn check_against(a: &Annotation, d: &DmDecl, is_subtype: &dyn Fn(&str, &str) -> bool) -> Result<(), String> {
    let alts = a.ty.non_null();
    if let Some(p) = &d.path {
        match p.as_str() {
            "/list" => {
                if !alts.iter().all(|x| matches!(x, Alt::List(..) | Alt::Tuple(_) | Alt::Record(_) | Alt::Nested(_))) {
                    return Err("the var is a DM list: the annotation must be `list(...)`".into());
                }
            }
            "/alist" => {
                if !alts.iter().all(|x| matches!(x, Alt::Alist(..))) {
                    return Err("the var is a DM alist: the annotation must be `alist(...)`".into());
                }
            }
            base => {
                for x in &alts {
                    match x {
                        Alt::Obj(q) if q == base || is_subtype(q, base) => {}
                        _ => return Err(format!("the var is declared {base}: the annotation may only narrow it to a subtype (or add null)")),
                    }
                }
            }
        }
    }
    if !d.as_kinds.is_empty() {
        let null_ok = d.as_kinds.iter().any(|k| k == "null");
        if a.ty.nullable() && !null_ok {
            return Err("the `as` clause does not allow null".into());
        }
        let kinds: Vec<&str> = d.as_kinds.iter().map(String::as_str).filter(|k| *k != "null").collect();
        for x in &alts {
            let ok = match x {
                Alt::Num | Alt::Int | Alt::Bool => kinds.contains(&"num"),
                Alt::Text | Alt::Msg => kinds.contains(&"text") || kinds.contains(&"message"),
                Alt::Enum(v) => v.iter().all(|l| if l.starts_with('"') { kinds.contains(&"text") } else { kinds.contains(&"num") }),
                _ => false,
            };
            if !ok {
                return Err(format!("the annotation contradicts the `as {}` clause", d.as_kinds.join("|")));
            }
        }
    }
    Ok(())
}

fn alt_expr(a: &Alt, out: &mut String) {
    match a {
        Alt::Num => out.push_str("num()"),
        Alt::Int => out.push_str("int()"),
        Alt::Bool => out.push_str("bool()"),
        Alt::Text => out.push_str("schema_text()"),
        Alt::Msg => out.push_str("schema_msg()"),
        Alt::Json => out.push_str("schema_json()"),
        Alt::Nested(leaf) => {
            out.push_str("schema_nested(");
            ty_expr(leaf, out);
            out.push(')');
        }
        Alt::Tuple(items) => {
            out.push_str("schema_tuple(");
            for (i, item) in items.iter().enumerate() {
                if i > 0 { out.push_str(", "); }
                ty_expr(item, out);
            }
            out.push(')');
        }
        Alt::Record(fields) => {
            out.push_str("schema_record(list(");
            for (i, (key, ty)) in fields.iter().enumerate() {
                if key == "*" {
                    out.push_str("), ");
                    ty_expr(ty, out);
                    out.push(')');
                    return;
                }
                if i > 0 { out.push_str(", "); }
                let _ = write!(out, "\"{key}\" = ");
                ty_expr(ty, out);
            }
            out.push_str("))");
        }
        Alt::Null | Alt::Any => out.push_str("schema_any()"),
        Alt::Path(None) => out.push_str("schema_path(null)"),
        Alt::Path(Some(p)) => {
            let _ = write!(out, "schema_path({p})");
        }
        Alt::Obj(p) if p == "/proc" => out.push_str("schema_callable()"),
        Alt::Obj(p) if p == "/file" => out.push_str("schema_file()"),
        Alt::Obj(p) => {
            let _ = write!(out, "schema_ref({p})");
        }
        Alt::List(None, _) => out.push_str("list_of(schema_any())"),
        Alt::List(Some(e), None) => {
            out.push_str("list_of(");
            ty_expr(e, out);
            out.push(')');
        }
        Alt::List(Some(k), Some(v)) | Alt::Alist(k, v) => {
            out.push_str("map_of(");
            ty_expr(k, out);
            out.push_str(", ");
            ty_expr(v, out);
            out.push(')');
        }
        Alt::Enum(vals) => {
            let _ = write!(out, "enum(list({}))", vals.join(", "));
        }
    }
}

fn ty_expr(t: &Ty, out: &mut String) {
    let alts = t.non_null();
    let mut inner = String::new();
    if alts.len() == 1 {
        alt_expr(alts[0], &mut inner);
    } else {
        inner.push_str("schema_one_of(");
        for (i, a) in alts.iter().enumerate() {
            if i > 0 {
                inner.push_str(", ");
            }
            alt_expr(a, &mut inner);
        }
        inner.push(')');
    }
    if t.nullable() && !t.is_any() {
        let _ = write!(out, "schema_nullable({inner})");
    } else {
        out.push_str(&inner);
    }
}

/// The DM expression that builds the run-time schema (the constructors of `code/engine/declare/schema.dm`), the range options applied to
/// the top level: `num(min, max, step)`, `int(min, max)`, `schema_text(max_len, sanitize)`. A `default` is not part of it: the generated
/// row carries it as an option, which `schema_apply_options()` checks against the schema.
pub fn schema_expr(a: &Annotation) -> String {
    let alts = a.ty.non_null();
    let o = &a.opts;
    let named = |pairs: &[(&str, &Option<String>)]| -> String {
        pairs.iter().filter_map(|(k, v)| v.as_ref().map(|v| format!("{k} = {v}"))).collect::<Vec<_>>().join(", ")
    };
    let mut out = String::new();
    let top = if alts.len() == 1 && matches!(alts[0], Alt::Num | Alt::Int | Alt::Text) { Some(alts[0]) } else { None };
    match top {
        Some(Alt::Num) => {
            let _ = write!(out, "num({})", named(&[("min", &o.min), ("max", &o.max), ("step", &o.step)]));
        }
        Some(Alt::Int) => {
            let _ = write!(out, "int({})", named(&[("min", &o.min), ("max", &o.max)]));
        }
        Some(Alt::Text) => {
            let san = o.sanitize.as_ref().map(|s| if s == "plain" { "SANITIZE_PLAIN".to_string() } else { "SANITIZE_NAME".to_string() });
            let _ = write!(out, "schema_text({})", named(&[("max_len", &o.max), ("sanitize", &san)]));
        }
        _ => {
            ty_expr(&a.ty, &mut out);
            return out;
        }
    }
    if a.ty.nullable() {
        out = format!("schema_nullable({out})");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_lists_have_concrete_leaves() {
        let ann = parse("nested(num|/turf|null)").unwrap();
        assert_eq!(spelling(&ann.ty).as_deref(), Some("nested(num|/turf|null)"));
        assert_eq!(schema_expr(&ann), "schema_nested(schema_nullable(schema_one_of(num(), schema_ref(/turf))))");
        for bad in ["any", "null", "list", "/list", "/alist", "list(num)", "json", "nested(text)"] {
            assert!(parse(&format!("nested({bad})")).is_err(), "{bad}");
        }
    }

    #[test]
    fn as_clause_skips_literals() {
        assert_eq!(as_kinds("var/x = \"known as Bob\" as text"), vec!["text".to_string()]);
        assert!(as_kinds("var/full = \"You feel as though it is full.\"").is_empty());
        assert!(as_kinds("var/f = 'a as b.ogg'").is_empty());
        assert_eq!(annotation_text("var/list/jobs /* group's // as above */ //: list(num)"), Some("list(num)"));
        assert!(as_kinds("var/list/jobs /* as above */").is_empty());
        assert_eq!(as_kinds("var/n = 0 as num /* as above */"), vec!["num".to_string()]);
        assert_eq!(as_kinds("var/n = 0 as num|null"), vec!["num".to_string(), "null".to_string()]);
        assert_eq!(dm_decl("var/full = \"as though\"").map(|(n, d)| (n, d.as_kinds.len())), Some(("full".to_string(), 0)));
    }

    #[test]
    fn grammar() {
        let a = parse("path /datum/blob_type").unwrap();
        assert_eq!(a.ty.0, vec![Alt::Path(Some("/datum/blob_type".into()))]);
        assert_eq!(schema_expr(&a), "schema_path(/datum/blob_type)");
        let a = parse("list(text = num)").unwrap();
        assert_eq!(schema_expr(&a), "map_of(schema_text(), num())");
        let a = parse("alist(num = /obj/item)").unwrap();
        assert_eq!(schema_expr(&a), "map_of(num(), schema_ref(/obj/item))");
        assert_eq!(schema_expr(&parse("text max 64").unwrap()), "schema_text(max_len = 64)");
        assert_eq!(schema_expr(&parse("num min 0 max 10 step 0.5").unwrap()), "num(min = 0, max = 10, step = 0.5)");
        assert_eq!(schema_expr(&parse("path|text|null").unwrap()), "schema_nullable(schema_one_of(schema_path(null), schema_text()))");
        assert_eq!(schema_expr(&parse("num min 0 max MAX_PUMP_PRESSURE step 1 default 101 checked").unwrap()), "num(min = 0, max = MAX_PUMP_PRESSURE, step = 1)");
        assert_eq!(schema_expr(&parse("enum(\"a\", \"b\")").unwrap()), "enum(list(\"a\", \"b\"))");
        assert_eq!(schema_expr(&parse("list(tuple(text, json, num))").unwrap()), "list_of(schema_tuple(schema_text(), schema_json(), num()))");
        assert_eq!(schema_expr(&parse("record(rows = list(num), total = num)").unwrap()), "schema_record(list(\"rows\" = list_of(num()), \"total\" = num()))");
        assert_eq!(schema_expr(&parse("record(35 = text)").unwrap()), "schema_record(list(\"35\" = schema_text()))");
        assert!(parse("record(035 = text)").is_err());
        assert!(parse("record()").is_err());
        assert!(parse("record(x = num, x = text)").is_err());
        assert!(parse("record(x = list(num),)").is_err());
        let open = parse("record(command = text|null, * = json)").unwrap();
        assert_eq!(spelling(&open.ty).unwrap(), "record(command = text|null, * = json)");
        assert_eq!(schema_expr(&open), "schema_record(list(\"command\" = schema_nullable(schema_text())), schema_json())");
        assert!(parse("record(* = json)").is_err());
        assert!(parse("record(x = text, * = json, y = num)").is_err());
        assert!(parse("tuple()").is_err());
        assert!(parse("tuple(text,)").is_err());
        assert!(parse("txt").is_err());
        assert!(parse("any|null").is_err());
        assert!(parse("path step 2").is_err());
        assert!(parse("text sanitize html").is_err());
        assert_eq!(annotation_text("\tvar/x = \"a//b\" //: text"), Some("text"));
        assert_eq!(annotation_text("\tvar/x // plain"), None);
    }

    #[test]
    fn against_dm() {
        let sub = |a: &str, b: &str| a.starts_with(&format!("{b}/"));
        let (_, d) = dm_decl("var/list/prices").unwrap();
        assert!(check_against(&parse("list(text = num)").unwrap(), &d, &sub).is_ok());
        assert!(check_against(&parse("text").unwrap(), &d, &sub).is_err());
        let (_, d) = dm_decl("var/obj/item/x").unwrap();
        assert!(check_against(&parse("/obj/item/stack|null").unwrap(), &d, &sub).is_ok());
        assert!(check_against(&parse("text").unwrap(), &d, &sub).is_err());
        let (_, d) = dm_decl("var/n = 0 as num").unwrap();
        assert!(check_against(&parse("int min 0").unwrap(), &d, &sub).is_ok());
        assert!(check_against(&parse("num|null").unwrap(), &d, &sub).is_err());
        assert!(check_against(&parse("text").unwrap(), &d, &sub).is_err());
        assert!(dm_decl("x = 5").is_none());
    }
}

// ---- the table: every annotated field of the tree ----

/// One annotated field.
#[derive(Clone, Debug)]
pub struct Row {
    pub owner: String,
    pub var: String,
    pub file: String,
    pub line: u32,
    pub ann: Annotation,
    /// The run-time schema expression (`schema_expr`).
    pub expr: String,
}

/// A problem with one `//:` annotation (the `annotations` lint reports these).
#[derive(Clone, Debug)]
pub struct Problem {
    pub file: String,
    pub line: u32,
    pub rule: &'static str,
    pub msg: String,
}

#[derive(Default)]
pub struct Table {
    /// owner type -> var -> row (the type that declares the var).
    pub by_type: std::collections::HashMap<String, std::collections::HashMap<String, Row>>,
    pub rows: Vec<Row>,
    pub problems: Vec<Problem>,
}

impl Table {
    /// The row of `ty`'s var, on the type or the nearest ancestor that declares it.
    pub fn find(&self, sem: &crate::sem::Sem, ty: &str, var: &str) -> Option<&Row> {
        let mut cur = Some(ty.to_string());
        let mut guard = 0;
        while let Some(t) = cur {
            if let Some(r) = self.by_type.get(&t).and_then(|m| m.get(var)) {
                return Some(r);
            }
            guard += 1;
            if guard > 64 {
                break;
            }
            cur = sem.parent_of(&t).filter(|p| p != &t);
        }
        None
    }

    pub fn declared_on(&self, ty: &str, var: &str) -> Option<&Row> {
        self.by_type.get(ty).and_then(|m| m.get(var))
    }

    /// How many fields are annotated `any` (the ratchet count of section 11d).
    pub fn any_count(&self) -> usize {
        self.rows.iter().filter(|r| r.ann.ty.is_any()).count()
    }
}

/// Where a declaration's ` as ` clause starts: the last ` as ` outside a text or file literal (`= "known as Bob" as text` is one clause, the
/// second), or None.
pub fn as_clause_at(code: &str) -> Option<usize> {
    let bytes = code.as_bytes();
    let mut quote: Option<u8> = None;
    let mut last = None;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        match quote {
            Some(q) => {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q {
                    quote = None;
                }
            }
            None => {
                if c == b'"' || c == b'\'' {
                    quote = Some(c);
                } else if bytes[i..].starts_with(b" as ") {
                    last = Some(i);
                }
            }
        }
        i += 1;
    }
    last
}

/// The code part of a line (before its `//` comment).
pub fn code_part(line: &str) -> &str {
    comment_start(line).map_or(line, |at| &line[..at])
}

/// The `as` kinds written on a declaration's code (`= 0 as num|null` -> ["num", "null"]).
fn as_kinds(code: &str) -> Vec<String> {
    if code.contains("/*") {
        return as_kinds_clean(&super::decls::strip_comments_keep_strings(code));
    }
    as_kinds_clean(code)
}

fn as_kinds_clean(code: &str) -> Vec<String> {
    match as_clause_at(code).map(|at| (&code[..at], &code[at + 4..])) {
        Some((_, a)) => a.split(|c: char| c == '|' || c.is_whitespace()).filter(|s| !s.is_empty()).map(str::to_string).collect(),
        None => Vec::new(),
    }
}

/// Inherited field overrides can narrow a reference type, including one
/// arm of a heterogeneous request-answer union. The nearest declared
/// schema takes precedence over a wider native type on the root field.
pub(super) fn refinement_allowed(
    sem: &crate::sem::Sem, owner: &str, name: &str, narrow: &str,
    mut schema_at: impl FnMut(&str, dreammaker::Location) -> Option<Annotation>,
) -> bool {
    let mut at = sem.ty(owner).and_then(|t|t.parent_type());
    let accepts = |base:&str| base == narrow || sem.is_subtype(narrow, base);
    while let Some(parent) = at {
        if let Some(v) = parent.get().vars.get(name) {
            let location = v.declaration.as_ref().map_or(v.value.location, |d| d.location);
            if let Some(a) = schema_at(&parent.get().path,location) {
                return a.ty.non_null().iter().any(|alt| matches!(alt, Alt::Obj(p) if accepts(p)));
            }
            if let Some(d) = &v.declaration {
                return !d.var_type.type_path.is_empty() && accepts(&format!("/{}",d.var_type.type_path.join("/")));
            }
        }
        at = parent.parent_type();
    }
    false
}

/// Builds the table once per tree: every field declaration whose line carries a `//:` annotation, parsed and checked against what DM
/// declares; then every other `//:` comment in the tree is a problem (it is not on a field declaration).
pub fn table(tree: &crate::tree::Tree, sem: &crate::sem::Sem) -> std::sync::Arc<Table> {
    tree.memo("field_annotation_table", || build(tree, sem))
}

fn build(tree: &crate::tree::Tree, sem: &crate::sem::Sem) -> Table {
    let mut t = Table::default();
    let mut seen: std::collections::HashSet<(String, u32)> = std::collections::HashSet::new();
    for ty in sem.objtree.iter_types() {
        let owner = ty.get().path.clone();
        for (name, v) in &ty.get().vars {
            let (decl, location) = match v.declaration.as_ref() {
                Some(d) => (d, d.location),
                None if v.value.expression.as_ref().is_some_and(super::field_census::is_null_expr) => {
                    let Some(d) = ty.get_var_declaration(name) else {continue};
                    (d, v.value.location)
                }
                _ => continue,
            };
            if location.is_builtins() {
                continue;
            }
            let Some(file) = sem.file_of(location) else { continue };
            let Some(sf) = tree.get(file) else { continue };
            let line = sf.line(location.line as usize);
            // Cache macros declare a store, hit counter and owner together. The
            // element annotation belongs to the store only.
            if (name.starts_with("_sch_") || name.starts_with("_sc_")) && decl.var_type.type_path.first().is_none_or(|t| t != "list") {
                continue;
            }
            let Some(text) = annotation_text(line) else { continue };
            seen.insert((file.to_string(), location.line));
            let problem = |rule: &'static str, msg: String| Problem { file: file.to_string(), line: location.line, rule, msg };
            let ann = match parse(text) {
                Ok(a) => a,
                Err(e) => {
                    t.problems.push(problem("malformed", format!("`//: {text}` on {owner}.{name}: {e}")));
                    continue;
                }
            };
            let path = if decl.var_type.type_path.is_empty() { None } else { Some(format!("/{}", decl.var_type.type_path.join("/"))) };
            let path = path.map(|p| if p.starts_with("/list") { "/list".to_string() } else { p });
            if v.declaration.is_none() && (!ann.ty.nullable()
                || !matches!(ann.ty.non_null().as_slice(), [Alt::Obj(narrow)] if refinement_allowed(sem, &owner, name, narrow, |_,loc| {
                    let line = tree.get(sem.file_of(loc)?)?.line(loc.line as usize);
                    parse(annotation_text(line)?).ok()
                }))
                || decl.var_type.flags.intersects(dreammaker::ast::VarTypeFlags::STATIC | dreammaker::ast::VarTypeFlags::CONST)) {
                t.problems.push(problem("contradicts", format!("a null override must refine an instance field to a single nullable object subtype: {owner}.{name}")));
                continue;
            }
            let d = DmDecl { path, as_kinds: as_kinds(code_part(line)) };
            if let Err(e) = check_against(&ann, &d, &|a, b| sem.is_subtype(a, b)) {
                t.problems.push(problem("contradicts", format!("`//: {text}` on {owner}.{name}: {e}")));
                continue;
            }
            for p in paths_of(&ann.ty) {
                if !matches!(p.as_str(), "/proc" | "/file") && sem.ty(&p).is_none() {
                    t.problems.push(problem("malformed", format!("`//: {text}` on {owner}.{name}: no type {p}")));
                }
            }
            let expr = schema_expr(&ann);
            let row = Row { owner: owner.clone(), var: name.clone(), file: file.to_string(), line: location.line, ann, expr };
            t.by_type.entry(owner.clone()).or_default().insert(name.clone(), row.clone());
            t.rows.push(row);
        }
    }
    // Every `//:` comment that is not on a field declaration.
    for f in tree.select(&crate::tree::CODE_DM) {
        if !f.text().contains("//:") {
            continue;
        }
        for (n, line) in f.raw().numbered() {
            if annotation_text(line).is_some() && !seen.contains(&(f.rel.clone(), n as u32)) {
                t.problems.push(Problem {
                    file: f.rel.clone(),
                    line: n as u32,
                    rule: "not_a_field",
                    msg: "a `//:` annotation must sit on a field declaration (a type var, a static or a global): this line declares none".into(),
                });
            }
        }
    }
    t.rows.sort_by(|a, b| (&a.owner, &a.var).cmp(&(&b.owner, &b.var)));
    t
}

/// The type paths an annotation names (each must exist).
fn paths_of(t: &Ty) -> Vec<String> {
    let mut out = Vec::new();
    for a in &t.0 {
        match a {
            Alt::Path(Some(p)) | Alt::Obj(p) => out.push(p.clone()),
            Alt::Record(fields) => {
                for (_, item) in fields { out.extend(paths_of(item)); }
            }
            Alt::Tuple(items) => {
                for item in items { out.extend(paths_of(item)); }
            }
            Alt::List(k, v) => {
                for x in [k, v].into_iter().flatten() {
                    out.extend(paths_of(x));
                }
            }
            Alt::Alist(k, v) => {
                out.extend(paths_of(k));
                out.extend(paths_of(v));
            }
            _ => {}
        }
    }
    out
}

/// A key over every `//:` line of the tree (file, line, text), for generators whose cache must follow the annotations.
pub fn annotations_key(tree: &crate::tree::Tree) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for f in tree.select(&crate::tree::CODE_DM) {
        if !f.text().contains("//:") {
            continue;
        }
        for (n, line) in f.raw().numbered() {
            if annotation_text(line).is_some() {
                (&f.rel, n, line).hash(&mut h);
            }
        }
    }
    format!("{:016x}", h.finish())
}

// ---- the one-time conversion of SCHEMA(T, v, ...) lines ----

/// The annotation text of a `SCHEMA(T, v, EXPR, opts...)` declaration (`TRACKED_SCHEMA` adds `checked`), or why it cannot be converted.
pub fn annotation_of_schema(expr: &str, opts: &[String], tracked: bool) -> Result<String, String> {
    let e = expr.trim();
    let open = e.find('(').ok_or("not a schema call")?;
    let head = e[..open].trim();
    let inner = e[open + 1..].strip_suffix(')').ok_or("unbalanced schema call")?;
    let args = crate::sem::decls::split_args(inner);
    let positional: &[&str] = match head {
        "schema_text" => &["max", "sanitize", "default"],
        "num" => &["min", "max", "step", "default"],
        "int" => &["min", "max", "default"],
        "bool" | "schema_any" => &["default"],
        "schema_path" => &["type", "default"],
        "enum" => &["choices", "default"],
        "schema_msg" => &[],
        other => return Err(format!("no annotation form for `{other}(...)`")),
    };
    let mut vals: Vec<(String, String)> = Vec::new();
    for (i, a) in args.iter().map(|a| a.trim()).filter(|a| !a.is_empty()).enumerate() {
        let (k, v) = match a.split_once('=').filter(|(k, v)| k.trim().chars().all(|c| c.is_alphanumeric() || c == '_') && !v.starts_with('=')) {
            Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
            None => (positional.get(i).ok_or_else(|| format!("too many arguments to {head}()"))?.to_string(), a.to_string()),
        };
        let k = if k == "max_len" { "max".to_string() } else { k };
        vals.push((k, v));
    }
    for o in opts {
        let (k, v) = o.split_once('=').ok_or_else(|| format!("option `{o}` is not name = value"))?;
        let k = k.trim();
        if k != "default" {
            return Err(format!("option `{k}` has no annotation form"));
        }
        vals.push((k.to_string(), v.trim().to_string()));
    }
    let get = |k: &str| vals.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let mut out = match head {
        "schema_text" => "text".to_string(),
        "num" => "num".to_string(),
        "int" => "int".to_string(),
        "bool" => "bool".to_string(),
        "schema_any" => "any".to_string(),
        "schema_msg" => "msg".to_string(),
        "schema_path" => match get("type").filter(|t| t != "null") {
            Some(t) => format!("path {t}"),
            None => "path".to_string(),
        },
        "enum" => {
            let c = get("choices").ok_or("enum() without choices")?;
            let list = c.trim().strip_prefix("list(").and_then(|r| r.strip_suffix(')')).ok_or("enum() choices are not a list(...) literal")?;
            let items: Vec<String> = crate::sem::decls::split_args(list).into_iter().map(|s| s.trim().to_string()).collect();
            format!("enum({})", items.join(", "))
        }
        _ => unreachable!(),
    };
    for k in ["min", "max", "step"] {
        if let Some(v) = get(k) {
            out.push_str(&format!(" {k} {v}"));
        }
    }
    if let Some(s) = get("sanitize") {
        match s.as_str() {
            "SANITIZE_NONE" => {}
            "SANITIZE_PLAIN" => out.push_str(" sanitize plain"),
            "SANITIZE_NAME" => out.push_str(" sanitize name"),
            other => return Err(format!("sanitize {other} has no annotation form")),
        }
    }
    if let Some(d) = get("default") {
        out.push_str(&format!(" default {d}"));
    }
    if tracked {
        out.push_str(" checked");
    }
    parse(&out).map_err(|e| format!("`{out}` does not parse: {e}"))?;
    Ok(out)
}

/// `analyze sem annotate-schema [--apply]`: rewrites every `SCHEMA(T, v, ...)` / `TRACKED_SCHEMA(T, v, ...)` line into a `//:` annotation on
/// `v`'s declaration line (the `///` doc lines just above the SCHEMA line move with it; a plain `//` comment on the declaration line moves to
/// a `///` line above it) and deletes the SCHEMA line. Prints every site it cannot convert; changes nothing without `--apply`.
pub fn convert_run(sem: &crate::sem::Sem, root: &std::path::Path, args: &[String]) -> std::process::ExitCode {
    let apply = args.iter().any(|a| a == "--apply");
    let head = crate::pat!(r"^\s*(TRACKED_SCHEMA|SCHEMA)\((.*)\)\s*(//.*)?$");
    // file -> line -> replacement lines (an empty Vec deletes the line).
    let mut edits: std::collections::BTreeMap<String, std::collections::BTreeMap<usize, Vec<String>>> = Default::default();
    let mut converted = 0usize;
    let mut refused = 0usize;
    let mut texts: std::collections::HashMap<String, Vec<String>> = Default::default();
    let load = |rel: &str, texts: &mut std::collections::HashMap<String, Vec<String>>| -> Vec<String> {
        texts.entry(rel.to_string()).or_insert_with(|| std::fs::read_to_string(root.join(rel)).unwrap_or_default().split('\n').map(str::to_string).collect()).clone()
    };
    let mut files: Vec<String> = Vec::new();
    for dir in ["code", "maps"] {
        for e in walkdir_dm(&root.join(dir)) {
            files.push(e.strip_prefix(root).unwrap_or(&e).to_string_lossy().replace('\\', "/"));
        }
    }
    files.sort();
    for rel in &files {
        let lines = load(rel.as_str(), &mut texts);
        for (i, line) in lines.iter().enumerate() {
            let l = line.trim_end_matches('\r');
            let Some(c) = head.captures(l) else { continue };
            if l.trim_start().starts_with("#define") {
                continue;
            }
            let tracked = c.s(1) == "TRACKED_SCHEMA";
            let args = crate::sem::decls::split_args(c.s(2));
            let fail = |why: String| println!("{}:{}: not converted: {}", rel, i + 1, why);
            if args.len() < 3 {
                fail("fewer than three arguments".into());
                refused += 1;
                continue;
            }
            let (ty, var, expr) = (args[0].trim(), args[1].trim(), args[2].trim());
            let ann = match annotation_of_schema(expr, &args[3..].iter().map(|s| s.trim().to_string()).collect::<Vec<_>>(), tracked) {
                Ok(a) => a,
                Err(e) => {
                    fail(e);
                    refused += 1;
                    continue;
                }
            };
            let Some(decl) = sem.ty(ty).and_then(|t| t.get().vars.get(var).and_then(|v| v.declaration.clone())) else {
                fail(format!("{var} is not declared on {ty} itself (an ancestor declares it, or nothing does)"));
                refused += 1;
                continue;
            };
            let Some(dfile) = sem.file_of(decl.location).map(str::to_string) else {
                fail("the declaration has no file".into());
                refused += 1;
                continue;
            };
            let dlines = load(&dfile, &mut texts);
            let dn = decl.location.line as usize;
            let dline = dlines.get(dn - 1).cloned().unwrap_or_default();
            let cr = if dline.ends_with('\r') { "\r" } else { "" };
            let dline = dline.trim_end_matches('\r').to_string();
            if annotation_text(&dline).is_some() {
                fail(format!("{dfile}:{dn} already carries an annotation"));
                refused += 1;
                continue;
            }
            let indent: String = dline.chars().take_while(|c| c.is_whitespace()).collect();
            let mut above: Vec<String> = Vec::new();
            // The `///` lines just above the SCHEMA line document it: they move to the declaration.
            let mut j = i;
            while j > 0 && lines[j - 1].trim_start().starts_with("///") {
                j -= 1;
            }
            for k in j..i {
                above.push(format!("{indent}{}{cr}", lines[k].trim().trim_end_matches('\r')));
                edits.entry(rel.clone()).or_default().insert(k + 1, Vec::new());
            }
            let code = code_part(&dline).trim_end().to_string();
            if code.len() < dline.trim_end().len() {
                let comment = dline[code_part(&dline).len()..].trim();
                let body = comment.trim_start_matches('/').trim();
                above.push(format!("{indent}/// {body}{cr}"));
            }
            above.push(format!("{code} //: {ann}{cr}"));
            let e = edits.entry(dfile.clone()).or_default();
            if e.contains_key(&dn) {
                fail(format!("{dfile}:{dn} is edited twice"));
                refused += 1;
                continue;
            }
            e.insert(dn, above);
            edits.entry(rel.clone()).or_default().insert(i + 1, Vec::new());
            println!("{}:{} -> {}:{}: //: {}", rel, i + 1, dfile, dn, ann);
            converted += 1;
        }
    }
    println!("annotate-schema: {converted} converted, {refused} not converted");
    if apply {
        for (rel, by_line) in &edits {
            let lines = &texts[rel];
            let mut out: Vec<String> = Vec::with_capacity(lines.len());
            for (i, l) in lines.iter().enumerate() {
                match by_line.get(&(i + 1)) {
                    Some(rep) => out.extend(rep.iter().cloned()),
                    None => out.push(l.clone()),
                }
            }
            if let Err(e) = std::fs::write(root.join(rel), out.join("\n")) {
                eprintln!("annotate-schema: cannot write {rel}: {e}");
                return std::process::ExitCode::from(1);
            }
        }
        println!("annotate-schema: wrote {} files", edits.len());
    }
    std::process::ExitCode::from(u8::from(refused > 0))
}

fn walkdir_dm(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walkdir_dm(&p));
        } else if p.extension().is_some_and(|x| x == "dm") {
            out.push(p);
        }
    }
    out
}

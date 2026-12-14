//! `analyze sem fields`: the typed-fields census (doc/rewrite/proposals/typed_fields.md).
//!
//! Report only; nothing reads its output. On the parsed model (the same dreammaker tree the generators use) it counts:
//!
//! 1. every declared field (type vars, `var/static` and `var/global` on types, root globals, the `GLOB` holder's vars) by its
//!    declaration: a path type, `var/list` with or without an element type, `alist`, `as num`/`as text`, a `//:` annotation, or untyped with
//!    the kind its initializer fixes;
//! 2. every store into a field (proc-body assignments, the declaring initializer, subtype overrides) judged against that field's
//!    declaration with the rule a compile-time check would use: a store is **proven** when every value the right-hand side can be,
//!    by declared types alone, fits; **refused** when the value is of another kind; **unproven** with the root reason otherwise;
//! 3. the same judgement for call arguments into typed parameters, returns from `as`-typed procs and stores into typed locals (the
//!    later stages);
//! 4. null facts (object fields never assigned null, null by default) and keyed-list facts (key and value kinds per field).
//!
//! The rule trusts every declared type on a read (a typed local, parameter, field, proc return or `var/list/T` element is taken as its
//! declaration): that is the modular check, where each store is judged once at its own site. Untyped locals are inferred inside the
//! proc (flow-insensitive: the union of everything assigned to them). `src` is taken as the proc's owner type (DM's own reading).
//!
//! `analyze sem fields [--sites FILE] [--fields FILE] [--examples N] [--with-tests] [--assume-init-kinds]`: tables on stdout; `--sites` writes one
//! TSV row per judged store, `--fields` one per field. `--assume-init-kinds` reads an untyped field whose initializer fixes a kind as that
//! kind (the projection after stage 2 of the proposal declares them).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use dreammaker::ast::{AssignOp, BinaryOp, Block, Expression, Follow, InputType, Parameter, PathOp, ProcReturnType, PropertyAccessKind, Statement, Term, UnaryOp, VarType, VarTypeFlags};
use dreammaker::objtree::TypeRef;

use super::Sem;

pub mod by_name;
mod list_elements;
mod params;
mod annotate_returns;
mod typed_locations;

use list_elements::{ElemLoc, Why};
pub use annotate_returns::run as annotate_returns;
pub use typed_locations::{typed_locations, Sidecar};

/// Why a value's type is not known from declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reason {
    UntypedProcReturn,
    BuiltinReturn,
    UntypedParam,
    UntypedFieldRead,
    UntypedGlobalRead,
    ListElement,
    LocateRef,
    Input,
    DynamicCall,
    CallExt,
    NewComputed,
    Decode,
    OperatorOnUnknown,
    Colon,
    UnresolvedName,
    DotVar,
    /// The strict pass: a typed field, global, local or return the previous pass did not prove.
    Distrusted,
    /// The strict pass: a typed parameter some call may give a value nobody proved (`typed_locations::ParamStatic`).
    DistrustedParam,
    Other,
}

impl Reason {
    fn label(self) -> &'static str {
        match self {
            Reason::UntypedProcReturn => "untyped proc return",
            Reason::BuiltinReturn => "built-in proc result",
            Reason::UntypedParam => "untyped parameter",
            Reason::UntypedFieldRead => "untyped field read",
            Reason::UntypedGlobalRead => "untyped global read",
            Reason::ListElement => "list element read",
            Reason::LocateRef => "locate() by ref or in a list",
            Reason::Input => "input()",
            Reason::DynamicCall => "call()()",
            Reason::CallExt => "call_ext()",
            Reason::NewComputed => "new of a computed type",
            Reason::Decode => "json_decode/params2list/file read",
            Reason::OperatorOnUnknown => "operator on an unknown operand",
            Reason::Colon => "`:` access",
            Reason::UnresolvedName => "unresolved name",
            Reason::DotVar => "the `.` return var",
            Reason::Distrusted => "a typed location not proven",
            Reason::DistrustedParam => "a typed parameter not proven",
            Reason::Other => "other",
        }
    }
}

/// One alternative a value can be.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum St {
    Null,
    Num,
    Text,
    Res,
    Path,
    Proc,
    /// A list, with its declared element type when it has one.
    List(Option<String>),
    /// An object of at least this class (may also be null when read from a location).
    Obj(String),
    /// A fresh `new T`: never null.
    New(String),
    /// `new()` with the type implied by the target.
    NewImplied,
    Unk(Reason),
}

/// What a location declares.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Decl {
    Obj(String),
    List(Option<String>),
    Alist,
    Num,
    Text,
    /// Untyped; `Some(kind)` when the initializer fixes a primitive kind.
    Untyped(Option<InitKind>),
    /// The union a `//:` annotation declares on an untyped var (`//: num|text`): a value fits when it fits one alternative.
    OneOf(Vec<Decl>),
}

/// What a `//:` annotation declares, as the census judges stores (None: it names no kind, so the initializer decides).
fn decl_of_annotation(text: &str) -> Option<Decl> {
    use super::field_annotation::Alt;
    let ann = super::field_annotation::parse(text).ok()?;
    let mut out: Vec<Decl> = Vec::new();
    for a in &ann.ty.0 {
        let d = match a {
            Alt::Num | Alt::Int | Alt::Bool => Decl::Num,
            Alt::Text => Decl::Text,
            Alt::Msg => {
                // A message is its text or a /datum/msg path.
                for d in [Decl::Text, Decl::Untyped(Some(InitKind::Path))] {
                    if !out.contains(&d) {
                        out.push(d);
                    }
                }
                continue;
            }
            Alt::Null => continue,
            Alt::Any => return Some(Decl::Untyped(None)),
            Alt::Path(_) => Decl::Untyped(Some(InitKind::Path)),
            Alt::Obj(p) => Decl::Obj(p.clone()),
            Alt::List(..) => Decl::List(None),
            Alt::Alist(..) => Decl::Alist,
            Alt::Enum(vals) => {
                if !vals.iter().all(|v| v.starts_with('"')) {
                    out.push(Decl::Num);
                }
                Decl::Text
            }
        };
        if !out.contains(&d) {
            out.push(d);
        }
    }
    match out.len() {
        0 => None,
        1 => out.pop(),
        _ => Some(Decl::OneOf(out)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum InitKind {
    Num,
    Text,
    Path,
    List,
    Res,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Verdict {
    Proven,
    Refused,
    Unproven(Reason),
    WiderClass,
    /// A list compound op (`L += x`): fine on a non-null list, makes `x` itself out of a null one.
    ListOpNullable,
    /// No contract to judge against (an untyped location with no informative initializer).
    NoContract,
}

/// Field scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Scope {
    Instance,
    Static,
    RootGlobal,
    Glob,
}

impl Scope {
    fn label(self) -> &'static str {
        match self {
            Scope::Instance => "type var",
            Scope::Static => "static/global on a type",
            Scope::RootGlobal => "root global",
            Scope::Glob => "GLOB holder var",
        }
    }
}

/// The declared shape of a field, for the census table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Shape {
    PathObj,
    PathValueType,
    ListNoElem,
    ListElem,
    Alist,
    AsNum,
    AsText,
    Schema,
    InitNum,
    InitText,
    InitNullOnly,
    InitList,
    InitPath,
    InitRes,
    InitOther,
    Bare,
}

impl Shape {
    fn label(self) -> &'static str {
        match self {
            Shape::PathObj => "path type (object class)",
            Shape::PathValueType => "path type (built-in value: /icon, /matrix, ...)",
            Shape::ListNoElem => "var/list, no element type",
            Shape::ListElem => "var/list/T (element type)",
            Shape::Alist => "var/alist",
            Shape::AsNum => "untyped, `as num`",
            Shape::AsText => "untyped, `as text`",
            Shape::Schema => "untyped, `//:` annotation",
            Shape::InitNum => "untyped, number initializer",
            Shape::InitText => "untyped, text initializer",
            Shape::InitNullOnly => "untyped, `= null` initializer",
            Shape::InitList => "untyped, list literal initializer",
            Shape::InitPath => "untyped, type path initializer",
            Shape::InitRes => "untyped, resource ('file') initializer",
            Shape::InitOther => "untyped, other initializer (call, new, expression)",
            Shape::Bare => "untyped, no initializer",
        }
    }
}

const BYNAME_SETTERS: &str = "code/engine/_generated/var_setters.dm";
const TRACKED_SETTERS: &str = "code/engine/_generated/auto_tracked.dm";

const AREAS: &[&str] = &["engine", "generated", "library", "domains", "content", "world", "host", "defines", "other", "tests"];

fn area(file: &str) -> &'static str {
    if file.starts_with("code/engine/_generated/") || file.starts_with("code/_generated/") {
        "generated"
    } else if file.starts_with("code/engine/") {
        "engine"
    } else if file.starts_with("code/library/") {
        "library"
    } else if file.starts_with("code/domains/") {
        "domains"
    } else if file.starts_with("code/content/") {
        "content"
    } else if file.starts_with("code/world/") {
        "world"
    } else if file.starts_with("code/host/") {
        "host"
    } else if file.starts_with("code/tests/") {
        "tests"
    } else if file.starts_with("code/defines/") {
        "defines"
    } else {
        "other"
    }
}

const VALUE_TYPES: &[&str] = &["/icon", "/matrix", "/image", "/mutable_appearance", "/sound", "/regex", "/savefile", "/database", "/generator", "/vector", "/pixloc", "/callee", "/exception", "/filter", "/particles", "/client", "/world", "/appearance", "/dm_filter"];

struct Field {
    owner: String,
    name: String,
    file: String,
    /// The declaring line.
    line: u32,
    scope: Scope,
    decl: Decl,
    /// For a field whose `//:` annotation gives `decl`: what the initializer alone declares. A store whose value the rule cannot type is
    /// judged against it, as before the annotation was read; the annotation only adds refusals (a value of a kind it does not list).
    init_decl: Option<Decl>,
    shape: Shape,
    init_null_explicit: bool,
    init_none: bool,
    init_new: bool,
    keyed_init: bool,
    stores: usize,
    store_null: usize,
    /// Stores (the initializer and overrides included) whose value is not a list made right there (`fresh_list`): with none, and an
    /// initializer, the var is never null, so a compound list op on it keeps it the same list.
    store_not_fresh: usize,
    /// The first store that may leave the var null (not a fresh list, or null), as `file:line`: why a list op on it is not proven.
    nullable_at: Option<String>,
    store_new_only: bool,
    /// Kinds the right-hand sides of compound ops (`x += v`, `x |= v`) took: the sweep declares a kind only when each is that kind.
    compound_kinds: BTreeSet<&'static str>,
    verdicts: BTreeMap<Verdict, usize>,
    /// Kinds every store's alternatives took (for untyped fields: could one declaration cover them?).
    kinds: BTreeSet<&'static str>,
    key_kinds: BTreeSet<&'static str>,
    value_kinds: BTreeSet<&'static str>,
    keyed_stores: usize,
    /// The generated by-name and tracked setter bodies proved their store (`src.v = value`) into this field. A by-name write is the
    /// boundary: when its check does not prove the value, the field is not proven whatever its callers store.
    boundary_ok: bool,
}

struct Site {
    file: String,
    line: u32,
    stage: &'static str,
    target: String,
    op: &'static str,
    verdict: Verdict,
}

struct Census<'s> {
    sem: &'s Sem,
    fields: Vec<Field>,
    /// (declaring type, name) -> index into `fields`.
    index: HashMap<(String, String), usize>,
    sites: Vec<Site>,
    with_tests: bool,
    assume_init: bool,
    calls_arglist: usize,
    calls_unresolved: usize,
    colon_stores: usize,
    unresolved_receiver_stores: BTreeMap<Reason, usize>,
    params: BTreeMap<(&'static str, &'static str), usize>,
    locals: BTreeMap<(&'static str, &'static str), usize>,
    returns_declared: usize,
    procs_seen: usize,
    schema_kinds: BTreeMap<String, usize>,
    /// Set by the typed-locations pass (`typed_locations.rs`): reads trust only the locations the previous pass proved.
    strict: Option<typed_locations::Strict>,
    /// What each walked definition's locals and return came to: (owner, proc, ordinal among the type's definitions of the name).
    proc_facts: HashMap<(String, String, usize), typed_locations::ProcFacts>,
    /// Field names stored where the census cannot tell which field: a `:` store, a store through an unknown receiver.
    blind_store_names: HashSet<String>,
    /// Stores of a field name through a receiver the census cannot resolve (an unknown or mixed receiver, a `:`), with the value and op:
    /// whichever field of the name the store lands in, it holds if the value fits that field (`blind_bad`). Each with its first site.
    blind_stores: HashMap<String, Vec<(Vec<St>, AssignOp, String, u32)>>,
    /// The fields some blind store of their name may break: a value that does not fit them (`settle_blind_stores`).
    blind_bad: HashMap<usize, (String, u32)>,
    /// Field names a blind store gives a value that may not be a fresh list (`fresh_list`): any field of the name may be left null.
    blind_loose: HashMap<String, String>,
    /// Fields read from a savefile (`F["x"] >> field`): the host writes them, so no store is judged.
    blind_fields: HashSet<usize>,
    /// The strict pass's parameter trust (`typed_locations::ParamStatic`), and what this pass found against it: a (proc name, parameter)
    /// given a value it did not prove, a proc name called in a way no argument can be bound (`arglist()`, `..(args)`), a built name's
    /// literal beginning (`call(x, "set_[v]")`).
    param_static: Option<std::rc::Rc<typed_locations::ParamStatic>>,
    /// The capabilities' callback fields and the procs they name (`sem::cap_callbacks`).
    callbacks: std::rc::Rc<super::cap_callbacks::CallbackFields>,
    param_bad: HashSet<(String, String)>,
    /// Where each `param_bad` entry was first found (file, line), for the `--why` report.
    param_bad_at: HashMap<(String, String), (String, u32)>,
    procs_bad: HashSet<String>,
    prefix_bad: Vec<String>,
    /// List locations this pass found an element store it did not prove, or a read that lets the list escape (`list_elements.rs`).
    elem_bad: HashSet<ElemLoc>,
    /// Why each location in `elem_bad` is there (the sidecar's `#elements blocked` counts).
    elem_why: HashMap<ElemLoc, BTreeSet<Why>>,
    /// Where each reason was first found (file, line), for the `--why` report.
    elem_at: HashMap<(ElemLoc, Why), (String, u32)>,
}

fn path_of(tp: &[String]) -> String {
    format!("/{}", tp.join("/"))
}

fn type_path(t: TypeRef<'_>) -> String {
    let p = &t.get().path;
    if p.is_empty() { "/".to_string() } else { p.clone() }
}

fn decl_of_vartype(vt: &VarType, input: InputType) -> Decl {
    if !vt.type_path.is_empty() {
        let p = path_of(&vt.type_path);
        if p == "/list" {
            return Decl::List(None);
        }
        if let Some(rest) = p.strip_prefix("/list/") {
            return Decl::List(Some(format!("/{rest}")));
        }
        if p == "/alist" || p.starts_with("/alist/") {
            return Decl::Alist;
        }
        return Decl::Obj(p);
    }
    if input.contains(InputType::NUM) && !input.contains(InputType::TEXT) {
        return Decl::Num;
    }
    if (input.contains(InputType::TEXT) || input.contains(InputType::MESSAGE)) && !input.contains(InputType::NUM) {
        return Decl::Text;
    }
    Decl::Untyped(None)
}

fn st_of_decl(d: &Decl, reason: Reason) -> St {
    match d {
        Decl::Untyped(Some(InitKind::Num)) => St::Num,
        Decl::Untyped(Some(InitKind::Text)) => St::Text,
        Decl::Untyped(Some(InitKind::Path)) => St::Path,
        Decl::Untyped(Some(InitKind::List)) => St::List(None),
        Decl::Untyped(Some(InitKind::Res)) => St::Res,
        Decl::Obj(p) => St::Obj(p.clone()),
        Decl::List(e) => St::List(e.clone()),
        Decl::Alist => St::List(None),
        Decl::Num => St::Num,
        Decl::Text => St::Text,
        Decl::Untyped(_) | Decl::OneOf(_) => St::Unk(reason),
    }
}

/// What a read of a location declared `d` can be: one kind, or each kind of a union (`//: num|list`).
fn sts_of_decl(d: &Decl, reason: Reason) -> Vec<St> {
    match d {
        Decl::OneOf(ds) => {
            let mut out: Vec<St> = Vec::new();
            for d in ds {
                let s = st_of_decl(d, reason);
                if !out.contains(&s) {
                    out.push(s);
                }
            }
            out
        }
        d => vec![st_of_decl(d, reason)],
    }
}

fn kind_name(s: &St) -> &'static str {
    match s {
        St::Null => "null",
        St::Num => "num",
        St::Text => "text",
        St::Res => "resource",
        St::Path => "path",
        St::Proc => "proc",
        St::List(_) => "list",
        St::Obj(_) | St::New(_) | St::NewImplied => "object",
        St::Unk(_) => "unknown",
    }
}

fn is_null_expr(e: &Expression) -> bool {
    matches!(e, Expression::Base { term, follow } if follow.is_empty() && matches!(term.elem, Term::Null))
}

fn prefab_abs(p: &dreammaker::ast::Prefab) -> Option<String> {
    if p.path.first().map(|(op, _)| *op != PathOp::Slash).unwrap_or(true) {
        return None;
    }
    Some(format!("/{}", p.path.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join("/")))
}

fn builtin_result(name: &str, args: &[St]) -> Vec<St> {
    const NUM: &[&str] = &[
        "length", "round", "floor", "ceil", "trunc", "fract", "rand", "prob", "abs", "sqrt", "sin", "cos", "tan", "arcsin", "arccos", "arctan", "log", "isnull", "istype",
        "ispath", "istext", "isnum", "islist", "isfile", "isicon", "ismob", "isobj", "isturf", "isarea", "isloc", "ismovable", "isatom", "findtext", "findtextEx",
        "findlasttext", "findlasttextEx", "text2ascii", "text2asciiEx", "get_dist", "sign", "isinf", "isnan", "hascall", "fexists", "fdel", "fcopy", "winexists",
        "text2num", "clamp", "sorttext", "sorttextEx", "cmptext", "cmptextEx", "get_dir", "lentext", "length_char", "rand_seed", "isloc", "issaved", "get_dist_euclidean",
        "step", "step_to", "step_away", "step_towards", "step_rand", "walk", "walk_to", "lerp", "bounds_dist", "gradient_num", "world.Export", "shell", "refcount", "values_dot",
    ];
    const TEXT: &[&str] = &[
        "text", "num2text", "copytext", "copytext_char", "replacetext", "replacetextEx", "replacetext_char", "uppertext", "lowertext", "jointext", "html_encode",
        "html_decode", "url_encode", "url_decode", "ckey", "ckeyEx", "ascii2text", "time2text", "md5", "sha1", "json_encode", "list2params", "ref", "nameof", "file2text",
        "rgb", "addtext", "winget", "splicetext", "splicetext_char", "trimtext", "spantext", "nonspantext", "spantext_char", "nonspantext_char", "gradient", "ftime",
        "load_ext", "generate_uuid",
    ];
    const LIST: &[&str] = &["typesof", "splittext", "splittext_char", "flist", "icon_states", "alist", "list", "rgb2num", "get_steps_to"];
    // Fresh lists the host fills with objects of one class.
    match name {
        "view" | "oview" | "range" | "orange" | "hearers" | "ohearers" | "bounds" | "obounds" => return vec![St::List(Some("/atom".into()))],
        "viewers" | "oviewers" => return vec![St::List(Some("/mob".into()))],
        "block" => return vec![St::List(Some("/turf".into()))],
        _ => {}
    }
    if NUM.contains(&name) {
        return vec![St::Num];
    }
    if TEXT.contains(&name) {
        return vec![St::Text];
    }
    if LIST.contains(&name) {
        return vec![St::List(None)];
    }
    match name {
        "get_step" | "get_step_to" | "get_step_away" | "get_step_rand" | "get_step_towards" => vec![St::Obj("/turf".into())],
        "icon" | "file" => vec![St::Obj("/icon".into())],
        "sound" => vec![St::Obj("/sound".into())],
        "image" => vec![St::Obj("/image".into())],
        "matrix" => vec![St::Obj("/matrix".into())],
        "regex" => vec![St::Obj("/regex".into())],
        "text2path" => vec![St::Path, St::Null],
        // `turn(dir, angle)` of numbers is a direction; of an icon or matrix it is that object.
        "turn" if !args.is_empty() && args.iter().all(|a| matches!(a, St::Num)) => vec![St::Num],
        "json_decode" | "params2list" | "file2list" => vec![St::Unk(Reason::Decode)],
        "max" | "min" => {
            if args.iter().any(|a| matches!(a, St::List(_))) || args.len() == 1 {
                vec![St::Unk(Reason::ListElement)]
            } else {
                args.to_vec()
            }
        }
        _ => vec![St::Unk(Reason::BuiltinReturn)],
    }
}

fn return_st(rt: &ProcReturnType) -> Option<St> {
    match rt {
        ProcReturnType::TypePath(p) if !p.is_empty() => {
            let path = format!("/{}", p.join("/"));
            Some(if path == "/list" || path.starts_with("/list/") {
                St::List(path.strip_prefix("/list/").map(|r| format!("/{r}")))
            } else {
                St::Obj(path)
            })
        }
        ProcReturnType::InputType(it) if !it.is_empty() => {
            if it.contains(InputType::NUM) && !it.contains(InputType::TEXT) {
                Some(St::Num)
            } else if it.contains(InputType::TEXT) && !it.contains(InputType::NUM) {
                Some(St::Text)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// One local variable of the proc being walked.
#[derive(Clone)]
struct Local<'a> {
    declared: Option<Decl>,
    param: bool,
    assigns: Vec<&'a Expression>,
    /// Filled by a `for (x in L)` loop: the element read.
    loop_elem: Option<Vec<St>>,
    /// Declared more than once in the proc with different types (two blocks), or a parameter's name declared as a local: one entry
    /// stands for several locations of different types, so the strict pass (typed_locations.rs) trusts none of them.
    redeclared: bool,
}

struct ProcCx<'a, 's> {
    c: &'a Census<'s>,
    owner: TypeRef<'s>,
    proc_name: String,
    /// Which of the type's definitions of `proc_name` (0 outside a proc).
    ordinal: usize,
    locals: HashMap<String, Local<'a>>,
    memo: std::cell::RefCell<HashMap<String, Vec<St>>>,
    busy: std::cell::RefCell<HashSet<String>>,
    /// `istype(x, T)` narrowings in force at the statement being walked (innermost last).
    narrow: std::cell::RefCell<Vec<(String, St)>>,
}

impl<'s> Census<'s> {
    fn lookup_var(&self, ty: &str, name: &str) -> Option<(String, Decl)> {
        let t = self.sem.ty(ty)?;
        let d = t.get_var_declaration(name)?;
        let owner = self.sem.var_owner(ty, name).unwrap_or_else(|| ty.to_string());
        let decl = decl_of_vartype(&d.var_type, d.var_type.input_type);
        // An untyped field keeps the kind its initializer fixes (from the census) for judging stores; reads still treat it as unknown.
        let decl = match decl {
            Decl::Untyped(_) => self.index.get(&(owner.clone(), name.to_string())).map(|&i| self.fields[i].decl.clone()).unwrap_or(Decl::Untyped(None)),
            d => d,
        };
        Some((owner, decl))
    }

    /// Whether a verb of `owner` may land on every value `holder` can be: proven when each is an object of `owner` or a subtype, a wider
    /// class when the declared type is a supertype (the value may still be one), refused when it is unrelated or not an object.
    fn holder_verdict(&self, holder: &[St], owner: &str) -> Verdict {
        let rank = |v: &Verdict| match v {
            Verdict::Proven => 0,
            Verdict::NoContract => 1,
            Verdict::ListOpNullable => 2,
            Verdict::WiderClass => 3,
            Verdict::Unproven(_) => 4,
            Verdict::Refused => 5,
        };
        let mut worst = Verdict::Proven;
        for h in holder {
            let v = match h {
                St::Null => Verdict::Proven,
                St::Unk(r) => Verdict::Unproven(*r),
                St::NewImplied => Verdict::Unproven(Reason::Other),
                St::Obj(t) | St::New(t) => match self.subtype(t, owner) {
                    Some(true) => Verdict::Proven,
                    _ => match self.subtype(owner, t) {
                        Some(true) => Verdict::WiderClass,
                        Some(false) => Verdict::Refused,
                        None => Verdict::Unproven(Reason::UnresolvedName),
                    },
                },
                _ => Verdict::Refused,
            };
            if rank(&v) > rank(&worst) {
                worst = v;
            }
        }
        worst
    }

    fn subtype(&self, child: &str, parent: &str) -> Option<bool> {
        if child == parent {
            return Some(true);
        }
        let c = self.sem.ty(child)?;
        let p = self.sem.ty(parent)?;
        Some(c.is_subtype_of(p.get()))
    }

    fn judge(&self, decl: &Decl, alts: &[St]) -> Verdict {
        let mut worst = Verdict::Proven;
        let rank = |v: &Verdict| match v {
            Verdict::Proven => 0,
            Verdict::NoContract => 1,
            Verdict::ListOpNullable => 2,
            Verdict::WiderClass => 3,
            Verdict::Unproven(_) => 4,
            Verdict::Refused => 5,
        };
        if let Decl::Untyped(None) = decl {
            return Verdict::NoContract;
        }
        if let Decl::OneOf(ds) = decl {
            // Each value takes the alternative it fits best; the store is as good as its worst value.
            for a in alts {
                let v = ds.iter().map(|d| self.judge(d, std::slice::from_ref(a))).min_by_key(|v| rank(v)).unwrap_or(Verdict::Refused);
                if rank(&v) > rank(&worst) {
                    worst = v;
                }
            }
            return worst;
        }
        for a in alts {
            let v = match (decl, a) {
                (_, St::Null) => Verdict::Proven,
                (_, St::Unk(r)) => Verdict::Unproven(*r),
                (Decl::Obj(t), St::Obj(s) | St::New(s)) => {
                    let s = if s.starts_with("/list") { "/list" } else { s.as_str() };
                    match self.subtype(s, t) {
                        Some(true) => Verdict::Proven,
                        _ => match self.subtype(t, s) {
                            Some(true) => Verdict::WiderClass,
                            _ => Verdict::Refused,
                        },
                    }
                }
                (Decl::Obj(_), St::NewImplied) => Verdict::Proven,
                (Decl::Obj(t), St::Res) if t == "/icon" || t == "/sound" || t == "/image" => Verdict::Proven,
                (Decl::Obj(t), St::List(_)) if t == "/list" => Verdict::Proven,
                (Decl::Obj(_), _) => Verdict::Refused,
                (Decl::List(_) | Decl::Alist | Decl::Untyped(Some(InitKind::List)), St::List(_)) => Verdict::Proven,
                (Decl::List(_) | Decl::Alist | Decl::Untyped(Some(InitKind::List)), St::Obj(s)) if s == "/list" || s == "/alist" => Verdict::Proven,
                (Decl::List(_) | Decl::Alist | Decl::Untyped(Some(InitKind::List)), St::Obj(s) | St::New(s)) => match self.subtype("/list", s) {
                    Some(true) => Verdict::WiderClass,
                    _ => Verdict::Refused,
                },
                (Decl::Num | Decl::Untyped(Some(InitKind::Num)), St::Num) => Verdict::Proven,
                (Decl::Text | Decl::Untyped(Some(InitKind::Text)), St::Text) => Verdict::Proven,
                (Decl::Untyped(Some(InitKind::Path)), St::Path) => Verdict::Proven,
                (Decl::Untyped(Some(InitKind::Res)), St::Res) => Verdict::Proven,
                (Decl::Untyped(Some(_)), St::Obj(s) | St::New(s)) if s == "/datum" || s == "/atom" => Verdict::WiderClass,
                _ => Verdict::Refused,
            };
            if rank(&v) > rank(&worst) {
                worst = v;
            }
        }
        worst
    }
}

impl<'a, 's> ProcCx<'a, 's> {
    fn owner_path(&self) -> String {
        type_path(self.owner)
    }

    /// Only a direct constructor gets its type from this assignment. A declared
    /// var/list/T constructs /list too. A schema or inferred kind alone cannot
    /// supply that type, and a nested new may have a different target.
    fn eval_field_rhs(&self, fi: usize, rhs: &Expression) -> Vec<St> {
        if matches!(self.c.fields[fi].shape, Shape::ListNoElem | Shape::ListElem)
            && matches!(rhs.as_term(), Some(Term::NewImplicit { .. }))
        {
            return vec![St::List(None)];
        }
        self.eval(rhs)
    }

    fn eval<'e>(&self, e: &'e Expression) -> Vec<St> {
        match e {
            Expression::Base { term, follow } => {
                let mut cur = self.eval_term(&term.elem);
                let mut global = matches!(&term.elem, Term::Ident(n) if n == "global");
                let prefab = match &term.elem {
                    Term::Prefab(p) => prefab_abs(p),
                    _ => None,
                };
                for (i, f) in follow.iter().enumerate() {
                    cur = match &f.elem {
                        Follow::Field(kind, name) => {
                            if matches!(kind, PropertyAccessKind::Colon | PropertyAccessKind::SafeColon) {
                                vec![St::Unk(Reason::Colon)]
                            } else if global {
                                global = false;
                                self.global_st(name.as_str())
                            } else {
                                self.field_read(&cur, name.as_str())
                            }
                        }
                        Follow::Call(kind, name, args) => {
                            if matches!(kind, PropertyAccessKind::Colon | PropertyAccessKind::SafeColon) {
                                vec![St::Unk(Reason::Colon)]
                            } else {
                                self.method_call(&cur, name.as_str(), args)
                            }
                        }
                        Follow::Index(_, ix) => self.index_read(&cur, ix),
                        Follow::Unary(op) => match op {
                            UnaryOp::Not => vec![St::Num],
                            UnaryOp::Reference | UnaryOp::Dereference => vec![St::Unk(Reason::Other)],
                            _ => {
                                if cur.iter().all(|s| matches!(s, St::Num | St::Null)) {
                                    vec![St::Num]
                                } else {
                                    vec![St::Unk(Reason::OperatorOnUnknown)]
                                }
                            }
                        },
                        Follow::StaticField(name) => {
                            if i == 0 {
                                if let Some(p) = &prefab {
                                    match self.c.lookup_var(p, name.as_str()) {
                                        Some((_, d)) => self.strict_list(sts_of_decl(&d, Reason::UntypedFieldRead)),
                                        None => vec![St::Unk(Reason::UnresolvedName)],
                                    }
                                } else {
                                    vec![St::Unk(Reason::Other)]
                                }
                            } else {
                                vec![St::Unk(Reason::Other)]
                            }
                        }
                        Follow::ProcReference(_) => vec![St::Proc],
                    };
                }
                cur
            }
            Expression::BinaryOp { op, lhs, rhs } => {
                use BinaryOp::*;
                match op {
                    Eq | NotEq | Less | Greater | LessEq | GreaterEq | LessOrGreater | Equiv | NotEquiv | In | To => vec![St::Num],
                    And | Or => {
                        let mut v = self.eval(lhs);
                        for s in self.eval(rhs) {
                            if !v.contains(&s) {
                                v.push(s);
                            }
                        }
                        v
                    }
                    Add => {
                        let l = self.eval(lhs);
                        let r = self.eval(rhs);
                        let all = |v: &[St], f: &dyn Fn(&St) -> bool| !v.is_empty() && v.iter().all(f);
                        if all(&l, &|s| matches!(s, St::Num)) && all(&r, &|s| matches!(s, St::Num | St::Null)) {
                            vec![St::Num]
                        } else if all(&l, &|s| matches!(s, St::Text)) || (all(&r, &|s| matches!(s, St::Text)) && all(&l, &|s| matches!(s, St::Text | St::Null))) {
                            vec![St::Text]
                        } else if all(&l, &|s| matches!(s, St::List(_))) {
                            vec![self.list_result(&l, Some(&r))]
                        } else if l.is_empty() && !r.is_empty() && all(&r, &|s| matches!(s, St::Num | St::Text)) {
                            r
                        } else {
                            vec![first_unk(&l, &r)]
                        }
                    }
                    Sub | BitAnd | BitOr | BitXor => {
                        let l = self.eval(lhs);
                        if !l.is_empty() && l.iter().all(|s| matches!(s, St::Num | St::Null)) {
                            vec![St::Num]
                        } else if !l.is_empty() && l.iter().all(|s| matches!(s, St::List(_))) {
                            let added = (self.c.strict.is_some() && matches!(op, BitOr | BitXor)).then(|| self.eval(rhs));
                            vec![self.list_result(&l, added.as_deref())]
                        } else if l.is_empty() {
                            vec![St::Num]
                        } else {
                            vec![first_unk(&l, &[])]
                        }
                    }
                    Mul | Div | Pow | Mod | FloatMod | LShift | RShift => {
                        let l = self.eval(lhs);
                        if l.iter().all(|s| matches!(s, St::Num | St::Null)) {
                            vec![St::Num]
                        } else {
                            vec![first_unk(&l, &[])]
                        }
                    }
                }
            }
            Expression::AssignOp { op, lhs, rhs } => match op {
                AssignOp::Assign | AssignOp::AssignInto => self.eval(rhs),
                _ => self.eval(lhs),
            },
            Expression::TernaryOp { if_, else_, .. } => {
                let mut v = self.eval(if_);
                for s in self.eval(else_) {
                    if !v.contains(&s) {
                        v.push(s);
                    }
                }
                v
            }
        }
    }

    fn eval_term<'e>(&self, t: &'e Term) -> Vec<St> {
        match t {
            Term::Null => vec![St::Null],
            Term::Int(_) | Term::Float(_) => vec![St::Num],
            Term::String(_) | Term::InterpString(..) => vec![St::Text],
            Term::Resource(_) => vec![St::Res],
            Term::As(_) => vec![St::Unk(Reason::Other)],
            Term::__PROC__ => vec![St::Proc],
            Term::__TYPE__ => vec![St::Path],
            Term::__IMPLIED_TYPE__ => vec![St::Path],
            Term::Expr(e) => self.eval(e),
            Term::Prefab(p) => {
                if p.path.iter().any(|(_, n)| n == "proc" || n == "verb") {
                    vec![St::Proc]
                } else {
                    vec![St::Path]
                }
            }
            Term::Ident(name) => self.ident(name),
            Term::GlobalIdent(name) => self.global_st(name.as_str()),
            Term::Call(name, args) => self.call(Some(self.owner), name.as_str(), args),
            Term::GlobalCall(name, args) => self.call(None, name.as_str(), args),
            // `.()` dispatches on src like any call of the name; `..()` runs a definition this one overrides. Either returns what that
            // definition's declaration says only once its returns are proven.
            Term::SelfCall(_) | Term::ParentCall(_) => match self.owner.get_proc_declaration(&self.proc_name).and_then(|d| return_st(&d.return_type)) {
                Some(_)
                    if self.c.strict.as_ref().is_some_and(|st| match t {
                        Term::ParentCall(_) => st.parent_return_distrusted(self.c, self.owner, &self.proc_name, self.ordinal),
                        _ => st.return_distrusted(self.c, self.owner, &self.proc_name),
                    }) =>
                {
                    vec![St::Unk(Reason::Distrusted)]
                }
                Some(s) => self.strict_list(vec![s]),
                None => vec![St::Unk(Reason::UntypedProcReturn)],
            },
            Term::NewImplicit { .. } => vec![St::NewImplied],
            Term::NewPrefab { prefab, .. } => match prefab_abs(prefab) {
                Some(p) if p == "/list" => vec![St::List(None)],
                Some(p) => vec![St::New(p)],
                None => vec![St::Unk(Reason::NewComputed)],
            },
            Term::NewMiniExpr { .. } => vec![St::Unk(Reason::NewComputed)],
            Term::List(_) => vec![St::List(None)],
            Term::Input { input_type, in_list, .. } => {
                if in_list.is_some() {
                    return vec![St::Unk(Reason::Input)];
                }
                match input_type {
                    Some(it) if it.contains(InputType::NUM) && !it.contains(InputType::TEXT) => vec![St::Num, St::Null],
                    Some(it) if (it.contains(InputType::TEXT) || it.contains(InputType::MESSAGE)) && !it.contains(InputType::NUM) => vec![St::Text, St::Null],
                    _ => vec![St::Unk(Reason::Input)],
                }
            }
            Term::Locate { args, in_list } => {
                if args.len() == 1 {
                    if let Some(Term::Prefab(p)) = args[0].as_term() {
                        if let Some(path) = prefab_abs(p) {
                            let _ = in_list;
                            return vec![St::Obj(path), St::Null];
                        }
                    }
                }
                if args.len() == 3 && in_list.is_none() {
                    return vec![St::Obj("/turf".into()), St::Null];
                }
                vec![St::Unk(Reason::LocateRef)]
            }
            Term::Pick(p) => {
                if p.len() >= 2 {
                    let mut v = Vec::new();
                    for (_, e) in p.iter() {
                        for s in self.eval(e) {
                            if !v.contains(&s) {
                                v.push(s);
                            }
                        }
                    }
                    v
                } else {
                    vec![St::Unk(Reason::ListElement)]
                }
            }
            Term::DynamicCall(..) => vec![St::Unk(Reason::DynamicCall)],
            Term::ExternalCall { .. } => vec![St::Unk(Reason::CallExt)],
        }
    }

    fn ident(&self, name: &str) -> Vec<St> {
        match name {
            "src" => {
                return if self.owner.is_root() { vec![St::Unk(Reason::UnresolvedName)] } else { vec![St::Obj(self.owner_path())] };
            }
            "usr" => return vec![St::Obj("/mob".into())],
            "world" => return vec![St::Obj("/world".into())],
            "args" => return vec![St::List(None)],
            "." => return vec![St::Unk(Reason::DotVar)],
            _ => {}
        }
        if let Some((_, st)) = self.narrow.borrow().iter().rev().find(|(n, _)| n == name) {
            return vec![st.clone()];
        }
        if let Some(l) = self.locals.get(name) {
            return self.local_st(name, l);
        }
        if !self.owner.is_root() {
            if let Some((owner, d)) = self.c.lookup_var(&self.owner_path(), name) {
                return self.field_sts(&owner, name, &d, Reason::UntypedFieldRead);
            }
        }
        self.global_st(name)
    }

    fn global_st(&self, name: &str) -> Vec<St> {
        if let Some((owner, d)) = self.c.lookup_var("/", name) {
            return self.field_sts(&owner, name, &d, Reason::UntypedGlobalRead);
        }
        vec![St::Unk(Reason::UnresolvedName)]
    }

    fn local_st(&self, name: &str, l: &Local<'a>) -> Vec<St> {
        if l.redeclared && self.c.strict.is_some() {
            return vec![St::Unk(Reason::Other)];
        }
        if let Some(d) = &l.declared {
            if let Some(st) = &self.c.strict {
                // Parameters take what any caller passes, the open calls included (typed_fields.md section 7b): never trusted. A local is
                // trusted when the last pass proved every store into it.
                if l.param && self.c.param_trusted(&self.proc_name, name) {
                    let v = sts_of_decl(d, Reason::Other);
                    let loc = ElemLoc::Param(self.proc_name.clone(), name.to_string());
                    return if l.redeclared || st.elems.contains(&loc) { typed_locations::without_elements(v) } else { v };
                }
                if l.param || st.locals.contains(&(self.owner_path(), self.proc_name.clone(), self.ordinal, name.to_string())) {
                    return vec![St::Unk(if l.param { Reason::DistrustedParam } else { Reason::Distrusted })];
                }
                let v = sts_of_decl(d, Reason::Other);
                let loc = ElemLoc::Local(self.owner_path(), self.proc_name.clone(), self.ordinal, name.to_string());
                return if l.redeclared || st.elems.contains(&loc) { typed_locations::without_elements(v) } else { v };
            }
            return sts_of_decl(d, if l.param { Reason::UntypedParam } else { Reason::Other });
        }
        if l.param {
            return vec![St::Unk(Reason::UntypedParam)];
        }
        if let Some(v) = self.memo.borrow().get(name) {
            return v.clone();
        }
        if !self.busy.borrow_mut().insert(name.to_string()) {
            return Vec::new();
        }
        let mut v: Vec<St> = Vec::new();
        if let Some(le) = &l.loop_elem {
            v.extend(le.iter().cloned());
        }
        for e in &l.assigns {
            for s in self.eval(e) {
                if !v.contains(&s) {
                    v.push(s);
                }
            }
        }
        if v.is_empty() {
            v.push(St::Null);
        }
        // An unknown alternative makes the whole local unknown, with its first root reason.
        if let Some(u) = v.iter().find(|s| matches!(s, St::Unk(_))).cloned() {
            v = vec![u];
        }
        self.busy.borrow_mut().remove(name);
        // Untyped locals have no element-store audit. A copied list may have been
        // mutated since the assignment, even if its source remains trusted.
        let v = self.strict_list(v);
        self.memo.borrow_mut().insert(name.to_string(), v.clone());
        v
    }

    fn field_read(&self, recv: &[St], name: &str) -> Vec<St> {
        let mut out = Vec::new();
        for r in recv {
            let s = match r {
                St::Obj(t) | St::New(t) => match self.c.lookup_var(t, name) {
                    Some((owner, d)) => {
                        for s in self.field_sts(&owner, name, &d, Reason::UntypedFieldRead) {
                            if !out.contains(&s) {
                                out.push(s);
                            }
                        }
                        continue;
                    }
                    None => St::Unk(Reason::UnresolvedName),
                },
                St::List(_) if name == "len" => St::Num,
                St::Null => continue,
                St::Unk(r) => St::Unk(*r),
                _ => St::Unk(Reason::OperatorOnUnknown),
            };
            if !out.contains(&s) {
                out.push(s);
            }
        }
        if out.is_empty() {
            out.push(St::Unk(Reason::Other));
        }
        out
    }

    fn index_read(&self, recv: &[St], ix: &Expression) -> Vec<St> {
        // A `var/list/T` element read is its declared element type (DM itself types `L[i].x` by it). In the strict pass a read keeps the
        // element type only from a location whose element stores were all judged (`list_elements.rs`), and only a number index reads an
        // element: another index reads the key's association, which no rule judges.
        if let [St::List(Some(e))] = recv {
            if self.c.strict.is_none() || self.eval(ix).iter().all(|s| matches!(s, St::Num)) {
                return vec![St::Obj(e.clone())];
            }
        }
        if let Some(St::Unk(r)) = recv.iter().find(|s| matches!(s, St::Unk(_))) {
            if *r != Reason::ListElement {
                return vec![St::Unk(Reason::ListElement)];
            }
        }
        vec![St::Unk(Reason::ListElement)]
    }

    fn method_call(&self, recv: &[St], name: &str, args: &[Expression]) -> Vec<St> {
        let mut out = Vec::new();
        for r in recv {
            let s = match r {
                St::List(_) => match name {
                    "Copy" if self.c.strict.is_some() => r.clone(),
                    "Copy" => St::List(None),
                    "Join" => St::Text,
                    "Find" | "Remove" | "RemoveAll" | "Cut" | "Insert" | "Swap" | "Splice" => St::Num,
                    "Add" | "Clear" => St::Null,
                    _ => St::Unk(Reason::BuiltinReturn),
                },
                St::Obj(t) | St::New(t) => {
                    let ty = if t.starts_with("/list") { "/list" } else { t.as_str() };
                    match self.c.sem.ty(ty) {
                        Some(tr) => return self.resolved_call(tr, name, args),
                        None => St::Unk(Reason::UnresolvedName),
                    }
                }
                St::Unk(r) => St::Unk(*r),
                St::Null => continue,
                _ => St::Unk(Reason::OperatorOnUnknown),
            };
            if !out.contains(&s) {
                out.push(s);
            }
        }
        if out.is_empty() {
            out.push(St::Unk(Reason::Other));
        }
        out
    }

    fn call(&self, scope: Option<TypeRef<'s>>, name: &str, args: &[Expression]) -> Vec<St> {
        if name == "call_named" || name == "call_named_list" {
            if let Some(v) = self.callback_return(args) {
                return v;
            }
        }
        if let Some(t) = scope {
            if !t.is_root() && t.get_proc(name).is_some() {
                return self.resolved_call(t, name, args);
            }
        }
        let root = self.c.sem.objtree.root();
        match root.get_proc(name) {
            Some(p) if p.is_builtin() => {
                let a: Vec<St> = args.iter().flat_map(|e| self.eval(e)).collect();
                match name {
                    "initial" => args.first().map(|e| self.initial_of(e)).unwrap_or_else(|| vec![St::Unk(Reason::Other)]),
                    _ => builtin_result(name, &a),
                }
            }
            Some(_) => self.resolved_call(root, name, args),
            None => vec![St::Unk(Reason::UnresolvedName)],
        }
    }

    /// `initial(v)` of a field: the compile-time value of its declaration, so what the declaration (or, untyped, its initializer) fixes,
    /// whatever later stores put in the var; the field need not be trusted. Anything else reads as the expression does.
    fn initial_of(&self, e: &Expression) -> Vec<St> {
        let found = match e {
            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                Term::Ident(n) if !self.locals.contains_key(n.as_str()) && !self.owner.is_root() => self.c.lookup_var(&self.owner_path(), n).map(|(_, d)| vec![d]),
                _ => None,
            },
            Expression::Base { term, follow } => match follow.last().map(|f| &f.elem) {
                Some(Follow::Field(_, n)) => {
                    let prefix = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                    let recv = self.eval(&prefix);
                    let mut ds = Vec::new();
                    for r in &recv {
                        match r {
                            St::Obj(t) | St::New(t) => match self.c.lookup_var(t, n.as_str()) {
                                Some((_, d)) => ds.push(d),
                                None => return vec![St::Unk(Reason::UnresolvedName)],
                            },
                            St::Null => {}
                            _ => return vec![St::Unk(Reason::BuiltinReturn)],
                        }
                    }
                    (!ds.is_empty()).then_some(ds)
                }
                _ => None,
            },
            _ => None,
        };
        let Some(ds) = found else { return self.eval(e) };
        let ds: Vec<Decl> = ds.into_iter().map(|d| if self.c.strict.is_some() { if let Decl::List(_) = d { Decl::List(None) } else { d } } else { d }).collect();
        let mut out = vec![St::Null];
        for d in &ds {
            for s in sts_of_decl(d, Reason::BuiltinReturn) {
                if let St::Unk(_) = s {
                    return vec![s];
                }
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        out
    }

    /// A guarded call whose name is a callback field of the capability running it (`call_named(M, build_time, D)`): the field holds only
    /// the names its constructor calls give it (the by-name boundary refuses any other: `sem::cap_callbacks`), and the guard runs the proc of
    /// that name the receiver has (none: refused, no value). So the call returns what the definitions of those names declare, whatever the
    /// receiver is: every definition in the program is a bound, the receiver's own among them.
    fn callback_return(&self, args: &[Expression]) -> Option<Vec<St>> {
        let f = super::ast::as_ident(args.get(1)?)?;
        if self.locals.contains_key(f) || self.owner.is_root() {
            return None;
        }
        let owner = self.c.sem.var_owner(&self.owner_path(), f)?;
        let names = self.c.callbacks.get(&(owner, f.to_string()))?;
        let mut out = vec![St::Null];
        for n in names {
            for t in self.c.sem.objtree.iter_types().filter(|t| t.get().procs.contains_key(n.as_str())) {
                let st = match t.get_proc_declaration(n).and_then(|d| return_st(&d.return_type)) {
                    Some(_) if self.c.strict.as_ref().is_some_and(|st| st.return_distrusted(self.c, t, n)) => St::Unk(Reason::Distrusted),
                    Some(s) => self.strict_list(vec![s]).remove(0),
                    None => St::Unk(Reason::UntypedProcReturn),
                };
                if let St::Unk(_) = st {
                    return Some(vec![st]);
                }
                if !out.contains(&st) {
                    out.push(st);
                }
            }
        }
        Some(out)
    }

    fn resolved_call(&self, t: TypeRef<'s>, name: &str, _args: &[Expression]) -> Vec<St> {
        let Some(p) = t.get_proc(name) else { return vec![St::Unk(Reason::UnresolvedName)] };
        if p.is_builtin() {
            return builtin_result(name, &[]);
        }
        // `text2type()` (code/host/helpers/text2type.dm) is the one caller of `text2path()` and returns its result or null: a path, as
        // `text2path()` reads above (runtime/docs/typed_contracts.md section 8). DM has no `as` return that spells a path. Only the global proc has the name, so a call from a type proc's scope is it too.
        if name == "text2type" {
            return vec![St::Path, St::Null];
        }
        match t.get_proc_declaration(name).and_then(|d| return_st(&d.return_type)) {
            Some(_) if self.c.strict.as_ref().is_some_and(|st| st.return_distrusted(self.c, t, name)) => vec![St::Unk(Reason::Distrusted)],
            Some(s) => self.strict_list(vec![s, St::Null]),
            None => vec![St::Unk(Reason::UntypedProcReturn)],
        }
    }

    /// In the strict pass a list keeps its element type only when read from a list location whose elements were judged
    /// (`list_elements.rs`); a declared return or parameter, a static read and an `initial()` give a list of unknown elements.
    fn strict_list(&self, v: Vec<St>) -> Vec<St> {
        if self.c.strict.is_some() { typed_locations::without_elements(v) } else { v }
    }

    /// The proc that a call names, for judging its arguments.
    fn call_target<'e>(&self, e: &'e Expression) -> Option<(TypeRef<'s>, String, &'e [Expression])> {
        match e {
            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                Term::Call(name, args) => {
                    let n = name.as_str();
                    if !self.owner.is_root() && self.owner.get_proc(n).is_some() {
                        Some((self.owner, n.to_string(), args))
                    } else {
                        let root = self.c.sem.objtree.root();
                        root.get_proc(n).filter(|p| !p.is_builtin()).map(|_| (root, n.to_string(), &args[..]))
                    }
                }
                Term::Expr(e) => self.call_target(e),
                _ => None,
            },
            Expression::Base { term, follow } => {
                let Some(last) = follow.last() else { return None };
                let Follow::Call(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, name, args) = &last.elem else { return None };
                let prefix = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                let recv = self.eval(&prefix);
                let [St::Obj(t) | St::New(t)] = &recv[..] else { return None };
                let tr = self.c.sem.ty(t)?;
                tr.get_proc(name.as_str()).filter(|p| !p.is_builtin())?;
                Some((tr, name.as_str().to_string(), args))
            }
            _ => None,
        }
    }

}

impl<'a, 's> ProcCx<'a, 's> {
    /// A read through a declaration: an untyped field reads as unknown even when its initializer fixes a kind (nothing declares it), unless
    /// the run assumes stage 2 (`--assume-init-kinds`: every such field declared with its initializer's kind).
    /// A field or global read through its declaration; in the strict pass only a field the last pass proved reads as its kind.
    fn field_sts(&self, owner: &str, name: &str, d: &Decl, reason: Reason) -> Vec<St> {
        if let Some(k) = host_kind(owner, name) {
            return vec![k];
        }
        let v = sts_of_decl(&self.read_decl(d), reason);
        match &self.c.strict {
            None => v,
            Some(st) if st.field_trusted(self.c, owner, name) => {
                if st.elems.contains(&ElemLoc::Field(owner.to_string(), name.to_string())) { typed_locations::without_elements(v) } else { v }
            }
            Some(_) if matches!(v[..], [St::Unk(_)]) => v,
            Some(_) => vec![St::Unk(Reason::Distrusted)],
        }
    }

    fn read_decl(&self, d: &Decl) -> Decl {
        match d {
            Decl::Untyped(_) if !self.c.assume_init => Decl::Untyped(None),
            d => d.clone(),
        }
    }
}

/// The built-in vars the host keeps of one kind whatever code stores (it refuses or converts another value), by the type that declares
/// them: read as that kind, trusted or not. The one table of host-kept vars; any other built-in var reads as unknown in the strict pass.
fn host_kind(owner: &str, name: &str) -> Option<St> {
    match (owner, name) {
        ("/world", "time" | "timeofday" | "realtime" | "tick_usage" | "cpu" | "map_cpu" | "tick_lag" | "fps" | "maxx" | "maxy" | "maxz") => Some(St::Num),
        ("/atom", "x" | "y" | "z") => Some(St::Num),
        ("/atom", "loc") => Some(St::Obj("/atom".into())),
        // The host refuses a non-atom element (an area's contents hold turfs too).
        ("/atom", "contents") => Some(St::List(Some("/atom".into()))),
        ("/mob", "client") => Some(St::Obj("/client".into())),
        ("/datum", "type" | "parent_type") => Some(St::Path),
        ("/datum", "vars") => Some(St::List(None)),
        _ => None,
    }
}

fn first_unk(l: &[St], r: &[St]) -> St {
    l.iter().chain(r.iter()).find(|s| matches!(s, St::Unk(_))).cloned().unwrap_or(St::Unk(Reason::OperatorOnUnknown))
}

fn collect_locals<'a>(b: &'a Block, locals: &mut HashMap<String, Local<'a>>) {
    for st in b.iter() {
        collect_stmt(&st.elem, locals);
    }
}

fn add_var<'a>(locals: &mut HashMap<String, Local<'a>>, vt: &VarType, name: &str, value: Option<&'a Expression>) {
    let declared = match decl_of_vartype(vt, vt.input_type) {
        Decl::Untyped(_) => None,
        d => Some(d),
    };
    // A second declaration of the same type (`for (var/obj/item/I in a)` then `for (var/obj/item/I in b)`) is another location of the
    // same declared type, judged and read alike: only a different type, or a parameter's name declared again, is redeclared.
    let differs = locals.get(name).is_some_and(|l| l.param || l.declared != declared);
    let e = locals.entry(name.to_string()).or_insert(Local { declared, param: false, assigns: Vec::new(), loop_elem: None, redeclared: false });
    e.redeclared |= differs;
    if let Some(v) = value {
        e.assigns.push(v);
    }
}

fn collect_stmt<'a>(s: &'a Statement, locals: &mut HashMap<String, Local<'a>>) {
    match s {
        Statement::Var(v) => add_var(locals, &v.var_type, &v.name, v.value.as_ref()),
        Statement::Vars(vs) => {
            for v in vs {
                add_var(locals, &v.var_type, &v.name, v.value.as_ref());
            }
        }
        Statement::ForLoop { init, inc, .. } => {
            for x in [init, inc].into_iter().flatten() {
                collect_stmt(x, locals);
            }
        }
        Statement::ForList(fl) => {
            if let Some(vt) = &fl.var_type {
                add_var(locals, vt, fl.name.as_str(), None);
            }
        }
        Statement::ForKeyValue(fk) => {
            if let Some(vt) = &fk.var_type {
                add_var(locals, vt, fk.key.as_str(), None);
                add_var(locals, &VarType::default(), fk.value.as_str(), None);
            }
        }
        Statement::ForRange(fr) => {
            if let Some(vt) = &fr.var_type {
                add_var(locals, vt, fr.name.as_str(), None);
            }
        }
        _ => {}
    }
    for nb in super::ast::stmt_blocks(s) {
        collect_locals(nb, locals);
    }
}

/// Second pass: assignments into untyped locals and loop variables (after every declaration is known).
fn collect_assigns<'a>(b: &'a Block, locals: &mut HashMap<String, Local<'a>>, list_elem: &dyn Fn(&'a Expression, &HashMap<String, Local<'a>>) -> Vec<St>) {
    for st in b.iter() {
        let s = &st.elem;
        let mut exprs = super::ast::stmt_exprs(s);
        if let Statement::ForLoop { init, inc, .. } = s {
            for x in [init, inc].into_iter().flatten() {
                exprs.extend(super::ast::stmt_exprs(x));
            }
        }
        for e in exprs {
            walk_stores(e, &mut |x| {
                if let Expression::AssignOp { op, lhs, rhs } = x {
                    if let Some(Term::Ident(n)) = lhs.as_term() {
                        if let Some(l) = locals.get_mut(n.as_str()) {
                            if l.declared.is_none() && !l.param {
                                l.assigns.push(if matches!(op, AssignOp::Assign | AssignOp::AssignInto) { rhs } else { x });
                            }
                        }
                    }
                }
            });
        }
        let loopvar = match s {
            Statement::ForList(fl) => Some((fl.name.as_str(), fl.in_list.as_ref(), fl.var_type.as_ref(), fl.input_type)),
            _ => None,
        };
        if let Some((name, in_list, vt, input)) = loopvar {
            let elem = match in_list {
                Some(l) => list_elem(l, locals),
                None => vec![St::Unk(Reason::ListElement)],
            };
            if let Some(l) = locals.get_mut(name) {
                // A typed loop without `as anything` filters by istype: its variable holds the declared type, proven.
                let filtered = vt.is_some_and(|v| !v.type_path.is_empty()) && !input.is_some_and(|i| i.contains(InputType::ANYTHING));
                if !filtered && l.declared.is_none() {
                    l.loop_elem.get_or_insert_with(Vec::new).extend(elem);
                }
            }
        }
        if let Statement::ForKeyValue(fk) = s {
            if let Some(l) = locals.get_mut(fk.key.as_str()) {
                if l.declared.is_none() {
                    l.loop_elem.get_or_insert_with(Vec::new).push(St::Unk(Reason::ListElement));
                }
            }
            if let Some(l) = locals.get_mut(fk.value.as_str()) {
                l.loop_elem.get_or_insert_with(Vec::new).push(St::Unk(Reason::ListElement));
            }
        }
        if let Statement::ForRange(fr) = s {
            if let Some(l) = locals.get_mut(fr.name.as_str()) {
                l.loop_elem.get_or_insert_with(Vec::new).push(St::Num);
            }
        }
        for nb in super::ast::stmt_blocks(s) {
            collect_assigns(nb, locals, list_elem);
        }
    }
}

fn init_kind(alts: &[St]) -> Option<InitKind> {
    match alts {
        [St::Num] => Some(InitKind::Num),
        [St::Text] => Some(InitKind::Text),
        [St::Path] => Some(InitKind::Path),
        [St::List(_)] => Some(InitKind::List),
        [St::Res] => Some(InitKind::Res),
        _ => None,
    }
}

fn is_keyed_list_literal(e: &Expression) -> bool {
    match e.as_term() {
        Some(Term::List(items)) => items.iter().any(|i| matches!(i, Expression::AssignOp { op: AssignOp::Assign, .. })),
        Some(Term::Call(n, _)) => n.as_str() == "alist",
        _ => false,
    }
}

impl<'s> Census<'s> {
    /// Distrusts list locations' elements, keeping why.
    pub(in crate::sem) fn note_elem_bad(&mut self, bad: impl IntoIterator<Item = (ElemLoc, Why)>, at: Option<(&str, u32)>) {
        for (loc, why) in bad {
            if let Some((file, line)) = at {
                self.elem_at.entry((loc.clone(), why)).or_insert_with(|| (file.to_string(), line));
            }
            self.elem_why.entry(loc.clone()).or_default().insert(why);
            self.elem_bad.insert(loc);
        }
    }

    fn new(sem: &'s Sem, with_tests: bool, assume_init: bool) -> Self {
        Census {
            sem,
            fields: Vec::new(),
            index: HashMap::new(),
            sites: Vec::new(),
            with_tests,
            assume_init,
            calls_arglist: 0,
            calls_unresolved: 0,
            colon_stores: 0,
            unresolved_receiver_stores: BTreeMap::new(),
            params: BTreeMap::new(),
            locals: BTreeMap::new(),
            returns_declared: 0,
            procs_seen: 0,
            schema_kinds: BTreeMap::new(),
            strict: None,
            proc_facts: HashMap::new(),
            blind_store_names: HashSet::new(),
            blind_stores: HashMap::new(),
            blind_loose: HashMap::new(),
            blind_bad: HashMap::new(),
            blind_fields: HashSet::new(),
            param_static: None,
            callbacks: std::rc::Rc::new(super::cap_callbacks::callback_fields(sem)),
            param_bad: HashSet::new(),
            param_bad_at: HashMap::new(),
            procs_bad: HashSet::new(),
            prefix_bad: Vec::new(),
            elem_bad: HashSet::new(),
            elem_why: HashMap::new(),
            elem_at: HashMap::new(),
        }
    }

    /// Whether the strict pass reads parameter `param` of the procs named `proc_name` as its declaration: no definition's caller, store
    /// or default gave it a value the last pass did not prove (`typed_locations::ParamStatic`).
    fn param_trusted(&self, proc_name: &str, param: &str) -> bool {
        let (Some(st), Some(ps)) = (&self.strict, &self.param_static) else { return false };
        let key = (proc_name.to_string(), param.to_string());
        !ps.never.contains(proc_name) && ps.decl.contains_key(&key) && !st.procs.contains(proc_name) && !st.params.contains(&key)
    }

    /// The strict pass's judgement of a call by `name` (a proc, a method, a global proc): each argument against the one declaration of the
    /// parameter it lands in (`ParamStatic::decl`), by name or by its place in the name's parameter list. A call of a slot dispatcher
    /// (`call_output()`) is also a call of each proc its slot names here, with the arguments the dispatcher forwards.
    fn param_votes(&self, cx: &ProcCx<'_, 's>, name: &str, args: &[Expression], bad: &mut Vec<(String, String)>, procs: &mut Vec<String>) {
        let Some(ps) = &self.param_static else { return };
        let arglist = args.iter().any(|a| matches!(a.as_term(), Some(Term::Call(n, _)) if n.as_str() == "arglist"));
        if let (Some((si, fwd)), Some(order)) = (ps.forwards.get(name), ps.order.get(name)) {
            let slot = order.get(*si).and_then(|sp| typed_locations::arg_for(args, *si, sp));
            // The slot holds a proc name here, or the calling proc's own slot (every name passed into it), or nothing the lint allows else.
            let targets: Vec<String> = match slot.map(typed_locations::literal_proc_names) {
                Some(Some(found)) => found,
                Some(None) => {
                    let own = slot.and_then(crate::sem::ast::as_ident).and_then(|q| ps.slots.get(&cx.proc_name).and_then(|s| s.iter().find(|(_, n)| n == q)));
                    match own {
                        Some((ci, _)) => ps.slot_names.get(&(cx.proc_name.clone(), *ci)).map(|s| s.iter().cloned().collect()).unwrap_or_default(),
                        None => ps.slot_names.get(&(name.to_string(), *si)).map(|s| s.iter().cloned().collect()).unwrap_or_default(),
                    }
                }
                None => Vec::new(),
            };
            for t in &targets {
                if arglist {
                    procs.push(t.clone());
                    continue;
                }
                for (ti, q) in fwd {
                    let Some(qi) = order.iter().position(|x| x == q) else { continue };
                    if let Some(v) = typed_locations::arg_for(args, qi, q) {
                        self.param_vote_at(cx, t, *ti, v, bad, procs);
                    }
                }
            }
        }
        if ps.never.contains(name) || !ps.order.contains_key(name) {
            return;
        }
        if arglist {
            procs.push(name.to_string());
            return;
        }
        for (i, a) in args.iter().enumerate() {
            self.param_vote_at(cx, name, i, a, bad, procs);
        }
    }

    /// One argument of a call by `name` at place `i` (or naming its parameter) against the parameter's one declaration.
    fn param_vote_at(&self, cx: &ProcCx<'_, 's>, name: &str, i: usize, a: &Expression, bad: &mut Vec<(String, String)>, procs: &mut Vec<String>) {
        let Some(ps) = &self.param_static else { return };
        if ps.never.contains(name) || !ps.order.contains_key(name) {
            return;
        }
        let (param, value) = match a {
            Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => match lhs.as_term() {
                Some(Term::Ident(n)) => (Some(n.to_string()), &**rhs),
                Some(Term::String(n)) => (Some(n.to_string()), &**rhs),
                // A computed argument key cannot be assigned to just one parameter.
                _ => {
                    procs.push(name.to_string());
                    return;
                }
            },
            _ if ps.unordered.contains(name) => {
                // There may be several possible recipients, but no other position
                // receives this argument. Evaluate once, judging each declaration.
                let mut value = None;
                for param in ps.unordered.at(name, i) {
                    let key = (name.to_string(), param.clone());
                    let Some(d) = ps.decl.get(&key) else { continue };
                    // The element pass cannot bind ambiguous positional lists.
                    if matches!(d, Decl::List(Some(_))) || self.judge(d, value.get_or_insert_with(|| cx.eval(a))) != Verdict::Proven {
                        bad.push(key);
                    }
                }
                return;
            }
            _ => (ps.order[name].get(i).cloned(), a),
        };
        let Some(param) = param else { return };
        let key = (name.to_string(), param);
        let Some(d) = ps.decl.get(&key) else { return };
        if self.judge(d, &cx.eval(value)) != Verdict::Proven {
            bad.push(key);
        }
    }

    /// A `call()` in a proc: a plan dispatcher's `PLANNED_CALL()` is a call of every name its plan rows can hold (a slot dispatcher's
    /// forwarded parameters are judged at its callers instead); a literal proc is a call of that proc (`ParamStatic`).
    fn dynamic_call_votes(&self, cx: &ProcCx<'_, 's>, a: &[Expression], b: &[Expression], bad: &mut Vec<(String, String)>, procs: &mut Vec<String>) {
        let Some(ps) = &self.param_static else { return };
        let arglist = b.iter().any(|x| matches!(x.as_term(), Some(Term::Call(n, _)) if n.as_str() == "arglist"));
        if let Some(names) = ps.dispatch.get(&(type_path(cx.owner), cx.proc_name.clone())) {
            let fwd: Vec<usize> = match (ps.forwards.get(&cx.proc_name), ps.order.get(&cx.proc_name)) {
                (Some((si, f)), Some(order)) if a.last().and_then(crate::sem::ast::as_ident) == order.get(*si).map(|s| s.as_str()) => f.iter().map(|(i, _)| *i).collect(),
                _ => Vec::new(),
            };
            for n in names {
                if arglist {
                    procs.push(n.clone());
                    continue;
                }
                for (i, x) in b.iter().enumerate() {
                    if !fwd.contains(&i) {
                        self.param_vote_at(cx, n, i, x, bad, procs);
                    }
                }
            }
        } else if let Some(names) = a.last().and_then(typed_locations::literal_proc_names) {
            for n in names {
                self.param_votes(cx, &n, b, bad, procs);
            }
        }
    }

    /// Every pass of the census in order.
    fn run_passes(&mut self) {
        self.declare_fields();
        self.type_body_stores();
        self.proc_stores();
        self.settle_list_ops();
        self.settle_blind_stores();
    }

    /// A store through a receiver the census cannot resolve lands in some field of its name, or in none: each field of the name holds
    /// when the value fits it as a resolved store would (its declaration, or the initializer's kind it is judged by), so only the
    /// fields a value may not fit are broken. A compound list op is never known to run on a non-null list there.
    fn settle_blind_stores(&mut self) {
        let mut bad = HashMap::new();
        for (i, f) in self.fields.iter().enumerate() {
            let Some(stores) = self.blind_stores.get(&f.name) else { continue };
            for (alts, op, file, line) in stores {
                let v = match self.field_verdict(&f.decl, alts, op) {
                    Verdict::Unproven(r) => match &f.init_decl {
                        Some(d) => self.field_verdict(d, alts, op),
                        None => Verdict::Unproven(r),
                    },
                    v => v,
                };
                if v != Verdict::Proven {
                    bad.insert(i, (file.clone(), *line));
                    break;
                }
            }
        }
        self.blind_bad = bad;
    }

    fn skip_file(&self, file: &str) -> bool {
        file.is_empty() || (!self.with_tests && (file.starts_with("code/tests/") || file.starts_with("code/tests\\")))
    }

    /// Pass 1: every declared field.
    fn declare_fields(&mut self) {
        let schema = self.schema_vars();
        let sem = self.sem;
        let mut fields = Vec::new();
        for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
            let tpath = type_path(t);
            for (name, v) in &t.get().vars {
                let Some(d) = &v.declaration else { continue };
                if d.location.is_builtins() {
                    continue;
                }
                let Some(file) = sem.file_of(d.location).map(|s| s.to_string()) else { continue };
                if self.skip_file(&file) {
                    continue;
                }
                let flags = d.var_type.flags;
                if flags.contains(VarTypeFlags::CONST) {
                    continue;
                }
                let scope = if t.is_root() {
                    Scope::RootGlobal
                } else if tpath == "/datum/controller/global_vars" {
                    Scope::Glob
                } else if flags.contains(VarTypeFlags::STATIC) {
                    Scope::Static
                } else {
                    Scope::Instance
                };
                let mut decl = decl_of_vartype(&d.var_type, d.var_type.input_type);
                let expr = v.value.expression.as_ref();
                let cx = ProcCx { c: self, owner: t, proc_name: String::new(), ordinal: 0, locals: HashMap::new(), memo: Default::default(), busy: Default::default(), narrow: Default::default() };
                let alts = expr.map(|e| cx.eval(e));
                let init_none = expr.is_none();
                let init_null = expr.is_some_and(is_null_expr);
                let init_new = alts.as_ref().is_some_and(|a| a.iter().all(|s| matches!(s, St::New(_) | St::NewImplied | St::List(_))) && !a.is_empty());
                let keyed_init = expr.is_some_and(is_keyed_list_literal) || matches!(decl, Decl::Alist);
                let annotation = schema.get(&(tpath.clone(), name.clone()));
                let has_schema = annotation.is_some();
                let shape = match &decl {
                    Decl::Obj(p) => {
                        if VALUE_TYPES.iter().any(|v| p == v || p.starts_with(&format!("{v}/"))) {
                            Shape::PathValueType
                        } else {
                            Shape::PathObj
                        }
                    }
                    Decl::List(None) => Shape::ListNoElem,
                    Decl::List(Some(_)) => Shape::ListElem,
                    Decl::Alist => Shape::Alist,
                    Decl::Num => Shape::AsNum,
                    Decl::Text => Shape::AsText,
                    Decl::OneOf(_) => Shape::Schema,
                    Decl::Untyped(_) => {
                        if has_schema {
                            Shape::Schema
                        } else if init_none {
                            Shape::Bare
                        } else if init_null {
                            Shape::InitNullOnly
                        } else {
                            match alts.as_deref().and_then(init_kind) {
                                Some(InitKind::Num) => Shape::InitNum,
                                Some(InitKind::Text) => Shape::InitText,
                                Some(InitKind::Path) => Shape::InitPath,
                                Some(InitKind::List) => Shape::InitList,
                                Some(InitKind::Res) => Shape::InitRes,
                                None => Shape::InitOther,
                            }
                        }
                    }
                };
                let mut init_decl = None;
                if let Decl::Untyped(_) = decl {
                    let by_init = Decl::Untyped(alts.as_deref().and_then(init_kind));
                    match annotation.and_then(|a| decl_of_annotation(a)) {
                        Some(d) => {
                            init_decl = Some(by_init);
                            decl = d;
                        }
                        None => decl = by_init,
                    }
                }
                fields.push(Field {
                    owner: tpath.clone(),
                    name: name.clone(),
                    file,
                    line: d.location.line,
                    scope,
                    decl,
                    init_decl,
                    shape,
                    init_null_explicit: init_null,
                    init_none,
                    init_new,
                    keyed_init,
                    stores: 0,
                    store_null: 0,
                    store_not_fresh: 0,
                    nullable_at: None,
                    store_new_only: true,
                    compound_kinds: BTreeSet::new(),
                    verdicts: BTreeMap::new(),
                    kinds: BTreeSet::new(),
                    key_kinds: BTreeSet::new(),
                    value_kinds: BTreeSet::new(),
                    keyed_stores: 0,
                    boundary_ok: true,
                });
            }
        }
        for (i, f) in fields.iter().enumerate() {
            self.index.insert((f.owner.clone(), f.name.clone()), i);
        }
        self.fields = fields;
    }

    /// The fields whose declaration line carries a `//:` annotation (`sem::field_annotation`): (declaring type, var), and the annotation's
    /// first word per field.
    fn schema_vars(&mut self) -> HashMap<(String, String), String> {
        let sem = self.sem;
        let mut out = HashMap::new();
        let mut texts: HashMap<String, Vec<String>> = HashMap::new();
        for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
            let tpath = type_path(t);
            for (name, v) in &t.get().vars {
                let Some(d) = &v.declaration else { continue };
                if d.location.is_builtins() {
                    continue;
                }
                let Some(file) = sem.file_of(d.location) else { continue };
                let lines = texts.entry(file.to_string()).or_insert_with(|| {
                    let text = std::fs::read_to_string(sem.root.join(file)).unwrap_or_default();
                    if text.contains("//:") { text.lines().map(str::to_string).collect() } else { Vec::new() }
                });
                let Some(ann) = lines.get((d.location.line as usize).wrapping_sub(1)).and_then(|l| super::field_annotation::annotation_text(l)) else { continue };
                out.insert((tpath.clone(), name.clone()), ann.to_string());
                let head: String = ann.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '/').collect();
                *self.schema_kinds.entry(head).or_default() += 1;
            }
        }
        out
    }

    fn record(&mut self, file: &str, line: u32, stage: &'static str, target: String, op: &'static str, verdict: Verdict) {
        self.sites.push(Site { file: file.to_string(), line, stage, target, op, verdict });
    }

    /// `fresh`: the value is a list made right there (`ProcCx::fresh_list`), or the op keeps a non-null list one.
    #[allow(clippy::too_many_arguments)]
    fn field_store(&mut self, fi: usize, alts: &[St], op: &AssignOp, file: &str, line: u32, origin: &'static str, fresh: bool) {
        let decl = self.fields[fi].decl.clone();
        let init_decl = self.fields[fi].init_decl.clone();
        let verdict = self.field_verdict(&decl, alts, op);
        let verdict = match (verdict, init_decl) {
            (Verdict::Unproven(_), Some(d)) => self.field_verdict(&d, alts, op),
            (v, _) => v,
        };
        self.field_store_judged(fi, alts, op, file, line, origin, verdict, fresh);
    }

    fn field_verdict(&self, decl: &Decl, alts: &[St], op: &AssignOp) -> Verdict {
        let decl = decl.clone();
        match op {
            AssignOp::Assign | AssignOp::AssignInto => self.judge(&decl, alts),
            AssignOp::AndAssign | AssignOp::OrAssign => self.judge(&decl, alts),
            _ => match &decl {
                Decl::List(_) | Decl::Alist | Decl::Untyped(Some(InitKind::List)) => Verdict::ListOpNullable,
                Decl::Num | Decl::Untyped(Some(InitKind::Num)) => {
                    if alts.iter().all(|s| matches!(s, St::Num | St::Null)) {
                        Verdict::Proven
                    } else {
                        self.judge(&Decl::Num, alts)
                    }
                }
                Decl::Text | Decl::Untyped(Some(InitKind::Text)) => {
                    if matches!(op, AssignOp::AddAssign) {
                        Verdict::Proven
                    } else {
                        Verdict::Refused
                    }
                }
                Decl::Untyped(_) => Verdict::NoContract,
                _ => self.judge(&decl, alts),
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn field_store_judged(&mut self, fi: usize, alts: &[St], op: &AssignOp, file: &str, line: u32, origin: &'static str, verdict: Verdict, fresh: bool) {
        let opname = match op {
            AssignOp::Assign | AssignOp::AssignInto => "=",
            _ => "op=",
        };
        let f = &mut self.fields[fi];
        f.stores += 1;
        if !fresh {
            f.store_not_fresh += 1;
        }
        if (!fresh || (matches!(op, AssignOp::Assign | AssignOp::AssignInto) && alts.iter().any(|s| matches!(s, St::Null)))) && f.nullable_at.is_none() {
            f.nullable_at = Some(format!("{file}:{line}"));
        }
        *f.verdicts.entry(verdict).or_default() += 1;
        if matches!(op, AssignOp::Assign | AssignOp::AssignInto) {
            for a in alts {
                f.kinds.insert(kind_name(a));
            }
            if alts.iter().any(|s| matches!(s, St::Null)) {
                f.store_null += 1;
            }
            if !alts.iter().all(|s| matches!(s, St::New(_) | St::NewImplied)) {
                f.store_new_only = false;
            }
        } else {
            f.kinds.insert("compound");
            for a in alts {
                f.compound_kinds.insert(kind_name(a));
            }
        }
        let target = format!("{}.{}", f.owner, f.name);
        self.record(file, line, origin, target, opname, verdict);
    }

    /// After every store is seen: a compound op (`L += x`) on a list field is proven when the field starts as a list (`= list()`,
    /// `= new /list`) and no store anywhere writes anything but a fresh list into it (the by-name writer's included: its branch refuses
    /// null), no store through an unresolved receiver gives its name another value and the host never writes it, so the list is never
    /// null when the op runs.
    fn settle_list_ops(&mut self) {
        let never_null: HashSet<String> = self
            .fields
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                f.init_new
                    && !f.init_none
                    && !f.init_null_explicit
                    && f.store_null == 0
                    && f.store_not_fresh == 0
                    && !self.blind_loose.contains_key(&f.name)
                    && !self.blind_store_names.contains(&f.name)
                    && !self.blind_fields.contains(i)
            })
            .map(|(_, f)| f)
            .map(|f| format!("{}.{}", f.owner, f.name))
            .collect();
        for site in &mut self.sites {
            if site.verdict == Verdict::ListOpNullable && never_null.contains(&site.target) {
                site.verdict = Verdict::Proven;
                if let Some((owner, name)) = site.target.rsplit_once('.') {
                    if let Some(&fi) = self.index.get(&(owner.to_string(), name.to_string())) {
                        let v = &mut self.fields[fi].verdicts;
                        if let Some(n) = v.get_mut(&Verdict::ListOpNullable) {
                            *n -= 1;
                            if *n == 0 {
                                v.remove(&Verdict::ListOpNullable);
                            }
                        }
                        *v.entry(Verdict::Proven).or_default() += 1;
                    }
                }
            }
        }
    }

    /// Why a list op on field `fi` is not proven ([`Census::settle_list_ops`]): the first way the field may be null.
    fn null_cause(&self, fi: usize) -> String {
        let f = &self.fields[fi];
        if !f.init_new || f.init_none || f.init_null_explicit {
            "it does not start as a fresh list".into()
        } else if let Some(at) = &f.nullable_at {
            format!("a store at {at} may leave it null")
        } else if let Some(at) = self.blind_loose.get(&f.name) {
            format!("a store of its name through an unresolved receiver at {at} may leave it null")
        } else if self.blind_store_names.contains(&f.name) {
            "the host writes its name through an unresolved receiver (`>>`, `&`)".into()
        } else if self.blind_fields.contains(&fi) {
            "the host writes it (`>>`, `&`)".into()
        } else {
            "it may be null".into()
        }
    }

    /// Pass 2: initializers and overrides (type-body stores).
    fn type_body_stores(&mut self) {
        let sem = self.sem;
        for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
            let tpath = type_path(t);
            for (name, v) in &t.get().vars {
                let Some(expr) = v.value.expression.as_ref() else { continue };
                if v.value.location.is_builtins() {
                    continue;
                }
                let Some(file) = sem.file_of(v.value.location).map(|s| s.to_string()) else { continue };
                if self.skip_file(&file) {
                    continue;
                }
                let owner = if v.declaration.is_some() { tpath.clone() } else { sem.var_owner(&tpath, name).unwrap_or_default() };
                let Some(&fi) = self.index.get(&(owner, name.clone())) else { continue };
                let cx = ProcCx { c: self, owner: t, proc_name: String::new(), ordinal: 0, locals: HashMap::new(), memo: Default::default(), busy: Default::default(), narrow: Default::default() };
                let alts = cx.eval_field_rhs(fi, expr);
                let fresh = cx.fresh_list(expr);
                let origin = if v.declaration.is_some() { "initializer" } else { "override" };
                let mut elem_bad = Vec::new();
                if self.strict.is_some() {
                    cx.elem_field_init(fi, expr, &mut elem_bad);
                }
                if is_keyed_list_literal(expr) {
                    self.fields[fi].keyed_init = true;
                    if let Some(Term::List(items)) = expr.as_term() {
                        for it in items.iter() {
                            if let Expression::AssignOp { lhs, rhs, .. } = it {
                                let k = cx_kind(&cx_eval_static(self, t, lhs));
                                let val = cx_kind(&cx_eval_static(self, t, rhs));
                                self.fields[fi].key_kinds.insert(k);
                                self.fields[fi].value_kinds.insert(val);
                            }
                        }
                    }
                }
                self.note_elem_bad(elem_bad, Some((&file, v.value.location.line)));
                self.field_store(fi, &alts, &AssignOp::Assign, &file, v.value.location.line, origin, fresh);
            }
        }
    }

    /// Pass 3: every proc body.
    fn proc_stores(&mut self) {
        let sem = self.sem;
        let mut work: Vec<(TypeRef<'s>, String, usize)> = Vec::new();
        for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
            for (pname, tp) in &t.get().procs {
                for (i, pv) in tp.value.iter().enumerate() {
                    if pv.location.is_builtins() {
                        continue;
                    }
                    work.push((t, pname.clone(), i));
                }
            }
        }
        for (t, pname, i) in work {
            let pv = &t.get().procs[&pname].value[i];
            let Some(file) = sem.file_of(pv.location).map(|s| s.to_string()) else { continue };
            if self.skip_file(&file) {
                continue;
            }
            self.procs_seen += 1;
            let ar = area(&file);
            for p in pv.parameters.iter() {
                let k = param_kind(p);
                *self.params.entry((ar, k)).or_default() += 1;
            }
            let declared_ret = t.get_proc_declaration(&pname).and_then(|d| return_st(&d.return_type));
            if declared_ret.is_some() {
                self.returns_declared += 1;
            }
            let Some(code) = pv.code.as_ref() else { continue };
            self.walk_proc(t, &pname, i, &pv.parameters, code, &file, declared_ret);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_proc(&mut self, t: TypeRef<'s>, pname: &str, ordinal: usize, params: &[Parameter], code: &Block, file: &str, declared_ret: Option<St>) {
        let mut locals: HashMap<String, Local<'_>> = HashMap::new();
        for p in params {
            let declared = match decl_of_vartype(&p.var_type, p.input_type.unwrap_or_default()) {
                Decl::Untyped(_) => None,
                d => Some(d),
            };
            locals.insert(p.name.clone(), Local { declared, param: true, assigns: Vec::new(), loop_elem: None, redeclared: false });
        }
        collect_locals(code, &mut locals);
        // The declared locals (not parameters), for the typed-locations sidecar.
        let declared_locals: Vec<(String, Decl)> = locals.iter().filter(|(_, l)| !l.param).filter_map(|(n, l)| l.declared.clone().map(|d| (n.clone(), d))).collect();
        let redeclared: Vec<String> = locals.iter().filter(|(_, l)| l.redeclared).map(|(n, _)| n.clone()).collect();
        // Stores the walk cannot judge: into `.` other than `. = v` (judged as a return), through an unknown field, by the host (a
        // savefile `>>`, a pointer `&x`), or `x++` into a non-number.
        let mut dot_stored = false;
        let mut blind_names: Vec<String> = Vec::new();
        let mut blind_valued: Vec<(String, Vec<St>, AssignOp, u32)> = Vec::new();
        let mut blind_loose: Vec<(String, u32)> = Vec::new();
        let mut host_fields: Vec<usize> = Vec::new();
        let mut host_locals: Vec<String> = Vec::new();
        let mut filtered_locals: Vec<String> = Vec::new();
        let ar = area(file);
        for l in locals.values() {
            if !l.param {
                let k = if l.declared.is_some() { "typed" } else { "untyped" };
                *self.locals.entry((ar, k)).or_default() += 1;
            }
        }
        // Loop element types need the locals' declarations; evaluate them with a context that has those.
        let snapshot = locals.clone();
        let this: &Census<'s> = self;
        let list_elem = |l: &Expression, _locals: &HashMap<String, Local<'_>>| -> Vec<St> {
            let cx = ProcCx { c: this, owner: t, proc_name: pname.to_string(), ordinal, locals: snapshot.clone(), memo: Default::default(), busy: Default::default(), narrow: Default::default() };
            let v = cx.eval(l);
            match &v[..] {
                [St::List(Some(e))] => vec![St::Obj(e.clone()), St::Null],
                _ => vec![St::Unk(Reason::ListElement)],
            }
        };
        collect_assigns(code, &mut locals, &list_elem);
        // Collect the stores first (immutable walk), then record them.
        // (target, value, op, line, key and value of an index store, fresh: see `field_store`, a compound list op on a list known non-null).
        #[allow(clippy::type_complexity)]
        let mut stores: Vec<(StoreTarget, Vec<St>, AssignOp, u32, Option<(Vec<St>, Vec<St>)>, bool, bool)> = Vec::new();
        let mut args_judged: Vec<(Verdict, u32, String)> = Vec::new();
        // The two ways into a proc with a `src` outside its owner type (typed_fields.md section 7a): (stage, verdict, line, target).
        let mut src_judged: Vec<(&'static str, Verdict, u32, String)> = Vec::new();
        let in_block = pname == "__capabilities" || pname.starts_with("__capabilities_part_");
        let mut rets: Vec<(Vec<St>, u32)> = Vec::new();
        let mut setter_stores: Vec<(usize, Vec<St>, u32, bool)> = Vec::new();
        // The strict pass's parameter trust: (proc name, parameter) given an unproven value, names called unbindably, built-name beginnings.
        let mut p_bad: Vec<(String, String)> = Vec::new();
        // The line of each `p_bad` entry the walk found (a store into the parameter found after it: line 0).
        let mut p_lines: Vec<u32> = Vec::new();
        let mut p_procs: Vec<String> = Vec::new();
        let mut p_prefix: Vec<String> = Vec::new();
        let votes = self.param_static.is_some();
        let mut elem_bad: Vec<(ElemLoc, Why, u32)> = Vec::new();
        {
            let cx = ProcCx { c: self, owner: t, proc_name: pname.to_string(), ordinal, locals, memo: Default::default(), busy: Default::default(), narrow: Default::default() };
            let mut local_judged: Vec<(Verdict, u32, String)> = Vec::new();
            let nonnull = cx.nonnull_list_ops(code);
            walk_narrowed(code, &cx, &mut |st, line| {
                // A verb a type's own block lists (a top-level verb_entry(), not one inside a scope that hands it to another holder).
                if in_block {
                    if let Statement::Expr(Expression::Base { term, follow }) = st {
                        if follow.is_empty() {
                            if let Term::Call(n, args) = &term.elem {
                                if n.as_str() == "verb_entry" {
                                    if let Some(owner) = args.first().and_then(verb_path_owner) {
                                        let v = cx.c.holder_verdict(&[St::Obj(type_path(t))], &owner);
                                        src_judged.push(("src verb_entry", v, line, format!("verb_entry({owner}/...) on {}", type_path(t))));
                                    }
                                }
                            }
                        }
                    }
                }
                // `return .` returns what the stores into `.` put there, judged at each store. An untyped proc's returns are kept
                // too: what they all are is its inferred return (`annotate_returns.rs`).
                {
                    if let Statement::Return(Some(e)) = st {
                        if super::ast::as_ident(e) != Some(".") {
                            rets.push((cx.eval(e), line));
                        }
                    }
                }
                local_stores_of_stmt(st, line, &cx, &nonnull, &mut local_judged);
                if cx.c.strict.is_some() {
                    let mut bad = Vec::new();
                    cx.elem_stmt(st, &mut bad);
                    elem_bad.extend(bad.into_iter().map(|(l, w)| (l, w, line)));
                }
                if let Statement::ForList(fl) = st {
                    let filtering = fl.var_type.as_ref().is_some_and(|v| !v.type_path.is_empty()) && !fl.input_type.is_some_and(|i| i.contains(InputType::ANYTHING));
                    if filtering {
                        filtered_locals.push(fl.name.as_str().to_string());
                    }
                }
                for top in stmt_all_exprs(st) {
                    walk_stores(top, &mut |e| {
                if votes {
                    if let Expression::Base { term, follow } = e {
                        match &term.elem {
                            Term::Call(n, args) | Term::GlobalCall(n, args) => cx.c.param_votes(&cx, n.as_str(), args, &mut p_bad, &mut p_procs),
                            Term::SelfCall(args) | Term::ParentCall(args) if !args.is_empty() => {
                                cx.c.param_votes(&cx, pname, args, &mut p_bad, &mut p_procs);
                            }
                            // Implicit forwarding across renamed positions has no expression to judge.
                            Term::ParentCall(_) if cx.c.param_static.as_ref().is_some_and(|ps| ps.unordered.contains(pname)) => {
                                p_procs.push(pname.to_string());
                            }
                            Term::DynamicCall(a, b) => {
                                cx.c.dynamic_call_votes(&cx, a, b, &mut p_bad, &mut p_procs);
                                if let Some(Expression::Base { term: nt, .. }) = a.last() {
                                    if let Term::InterpString(lead, _) = &nt.elem {
                                        let pre = lead.rsplit('/').next().unwrap_or("");
                                        p_prefix.push(pre.to_string());
                                    }
                                }
                            }
                            _ => {}
                        }
                        for f in follow.iter() {
                            if let Follow::Call(_, n, args) = &f.elem {
                                cx.c.param_votes(&cx, n.as_str(), args, &mut p_bad, &mut p_procs);
                            }
                        }
                    }
                }
                if let Expression::Base { term, .. } = e {
                    match &term.elem {
                        // call(object, P): P must be a proc name (text); a proc path runs its definition with any object as src.
                        Term::DynamicCall(a, _) if a.len() >= 2 => {
                            src_judged.push(("src call", src_call_verdict(&cx.eval(&a[1])), line, "call(object, proc)".to_string()));
                        }
                        // grant(holder, granted_verb(/T/proc/x), ...): the holder must be a T.
                        Term::Call(n, args) | Term::GlobalCall(n, args) if n.as_str() == "grant" && args.len() >= 2 => {
                            if let Some(owner) = granted_verb_owner(&args[1]) {
                                let v = cx.c.holder_verdict(&cx.eval(&args[0]), &owner);
                                src_judged.push(("src grant", v, line, format!("grant(_, granted_verb({owner}/...))")));
                            }
                        }
                        _ => {}
                    }
                }
                // A location the host writes: `F["x"] >> v` (a savefile read; `>>` is also a shift, judged the same way), `&v` (a pointer
                // that `*p = x` writes through), `v++` / `v--` (null becomes 1).
                let mut host_store = |x: &Expression, incr: bool| {
                    if let Some(Term::Ident(n)) = x.as_term() {
                        if n.as_str() == "." {
                            dot_stored = true;
                            return;
                        }
                        if let Some(l) = cx.locals.get(n.as_str()) {
                            if !(incr && matches!(l.declared, Some(Decl::Num))) {
                                host_locals.push(n.to_string());
                            }
                            return;
                        }
                    }
                    match cx.store_target(x) {
                        StoreTarget::Field(fi) => {
                            if !(incr && matches!(cx.c.fields[fi].decl, Decl::Num)) {
                                host_fields.push(fi);
                            }
                        }
                        _ => {
                            if let Expression::Base { follow, .. } = x {
                                if let Some(Follow::Field(_, n)) = follow.last().map(|f| &f.elem) {
                                    blind_names.push(n.as_str().to_string());
                                }
                            }
                        }
                    }
                };
                match e {
                    Expression::BinaryOp { op: BinaryOp::RShift, rhs, .. } => host_store(rhs, false),
                    Expression::Base { term, follow } => {
                        for (i, f) in follow.iter().enumerate() {
                            if let Follow::Unary(op @ (UnaryOp::Reference | UnaryOp::PreIncr | UnaryOp::PostIncr | UnaryOp::PreDecr | UnaryOp::PostDecr)) = f.elem {
                                let prefix = Expression::Base { term: term.clone(), follow: follow[..i].to_vec().into_boxed_slice() };
                                host_store(&prefix, op != UnaryOp::Reference);
                            }
                        }
                    }
                    _ => {}
                }
                if let Expression::AssignOp { op, lhs, rhs } = e {
                    if let Some(Term::Ident(n)) = lhs.as_term() {
                        // The return value: a bare `return` and the end of the proc return what `. = v` stored, so each is judged as a
                        // return; a compound op keeps a number a number and text text.
                        if n.as_str() == "." {
                            let v = cx.eval(rhs);
                            match op {
                                AssignOp::Assign | AssignOp::AssignInto => rets.push((v, line)),
                                _ if v.iter().all(|s| matches!(s, St::Num)) && matches!(declared_ret, Some(St::Num)) => rets.push((vec![St::Num], line)),
                                AssignOp::AddAssign if v.iter().all(|s| matches!(s, St::Text)) && matches!(declared_ret, Some(St::Text)) => rets.push((vec![St::Text], line)),
                                _ => dot_stored = true,
                            }
                        }
                    }
                    let target = cx.store_target(lhs);
                    let alts = match (&target, op) {
                        (StoreTarget::Field(fi), AssignOp::Assign) => cx.eval_field_rhs(*fi, rhs),
                        _ => cx.eval(rhs),
                    };
                    if matches!(target, StoreTarget::Colon | StoreTarget::UnknownReceiver(_) | StoreTarget::Other) {
                        if let Expression::Base { follow, .. } = &**lhs {
                            if let Some(Follow::Field(_, n)) = follow.last().map(|f| &f.elem) {
                                blind_valued.push((n.as_str().to_string(), alts.clone(), *op, line));
                                if matches!(op, AssignOp::Assign | AssignOp::AssignInto | AssignOp::AndAssign) && !cx.fresh_list(rhs) {
                                    blind_loose.push((n.as_str().to_string(), line));
                                }
                            }
                        }
                    }
                    let keyed = match &target {
                        StoreTarget::FieldIndex(_) => Some((cx.index_key(lhs), alts.clone())),
                        _ => None,
                    };
                    let fresh = match op {
                        AssignOp::Assign | AssignOp::AssignInto | AssignOp::AndAssign => cx.fresh_list(rhs),
                        // `L ||= v` keeps a non-null L; on a null one it stores v.
                        AssignOp::OrAssign => true,
                        _ => true,
                    };
                    let on_nonnull = nonnull.contains(&(e as *const Expression));
                    stores.push((target, alts, *op, line, keyed, fresh, on_nonnull));
                }
                if let Some((pt, pn, args)) = cx.call_target(e) {
                    if let Some(p) = pt.get_proc(&pn) {
                        let params = &p.get().parameters;
                        if args.iter().any(|a| matches!(a.as_term(), Some(Term::Call(n, _)) if n.as_str() == "arglist")) {
                            args_judged.push((Verdict::NoContract, line, "arglist".into()));
                        } else {
                            let setter_field = if cx.c.sem.file_of(p.get().location) == Some(TRACKED_SETTERS) {
                                pn.strip_prefix("set_").and_then(|v| cx.field_index(&type_path(pt), v))
                            } else {
                                None
                            };
                            if let (Some(fi), Some(a)) = (setter_field, args.first()) {
                                setter_stores.push((fi, cx.eval(a), line, cx.fresh_list(a)));
                                return;
                            }
                            for (ai, a) in args.iter().enumerate() {
                                let (param, value) = match a {
                                    Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => match lhs.as_term() {
                                        Some(Term::Ident(n)) => (params.iter().find(|p| &p.name == n), &**rhs),
                                        Some(Term::String(n)) => (params.iter().find(|p| &p.name == n), &**rhs),
                                        _ => (None, a),
                                    },
                                    _ => (params.get(ai), a),
                                };
                                let Some(param) = param else { continue };
                                let d = decl_of_vartype(&param.var_type, param.input_type.unwrap_or_default());
                                if let Decl::Untyped(_) = d {
                                    args_judged.push((Verdict::NoContract, line, String::new()));
                                    continue;
                                }
                                let v = cx.eval(value);
                                args_judged.push((cx.c.judge(&d, &v), line, format!("{}/proc/{}({})", type_path(pt), pn, param.name)));
                            }
                        }
                    }
                }
                    });
                }
                p_lines.resize(p_bad.len(), line);
            });
            // A parameter the body stores into, loops over or the host writes holds more than its callers' arguments.
            if votes {
                for (n, l) in cx.locals.iter().filter(|(_, l)| l.param) {
                    let key = (pname.to_string(), n.clone());
                    let Some(d) = cx.c.param_static.as_ref().and_then(|ps| ps.decl.get(&key)) else { continue };
                    let stored_ok = l.assigns.iter().all(|e| cx.c.judge(d, &cx.eval(e)) == Verdict::Proven);
                    if !stored_ok || l.loop_elem.is_some() || l.redeclared || host_locals.contains(n) {
                        p_bad.push(key);
                    }
                }
            }
            let mut local_ok: HashMap<String, bool> = declared_locals.iter().map(|(n, _)| (n.clone(), true)).collect();
            let mut local_why: BTreeMap<String, (u32, String)> = BTreeMap::new();
            for (v, line, name) in &local_judged {
                let n = name.strip_prefix("local ").unwrap_or(name).split(' ').next().unwrap_or("");
                if *v != Verdict::Proven {
                    local_ok.insert(n.to_string(), false);
                    local_why.entry(n.to_string()).or_insert_with(|| (*line, verdict_label(*v)));
                }
            }
            for n in &host_locals {
                local_ok.insert(n.clone(), false);
                local_why.entry(n.clone()).or_insert_with(|| (0, "written by the host (`>>`, `&`, `++`)".into()));
            }
            for n in &redeclared {
                local_ok.insert(n.clone(), false);
                local_why.entry(n.clone()).or_insert_with(|| (0, "declared twice".into()));
            }
            let facts = self.proc_facts.entry((type_path(t), pname.to_string(), ordinal)).or_default();
            facts.file = file.to_string();
            for (n, d) in &declared_locals {
                facts.locals.insert(n.clone(), (d.clone(), local_ok.get(n).copied().unwrap_or(false)));
            }
            facts.local_why = local_why;
            facts.filtered.extend(filtered_locals.iter().cloned());
            for (v, line, name) in local_judged {
                self.sites.push(Site { file: file.to_string(), line, stage: "local", target: name, op: "=", verdict: v });
            }
        }
        self.blind_store_names.extend(blind_names);
        for (n, line) in blind_loose {
            self.blind_loose.entry(n).or_insert_with(|| format!("{file}:{line}"));
        }
        for (n, alts, op, line) in blind_valued {
            self.blind_stores.entry(n).or_default().push((alts, op, file.to_string(), line));
        }
        self.blind_fields.extend(host_fields);
        for (i, key) in p_bad.iter().enumerate() {
            let line = p_lines.get(i).copied().unwrap_or(0);
            self.param_bad_at.entry(key.clone()).or_insert_with(|| (file.to_string(), line));
        }
        self.param_bad.extend(p_bad);
        self.procs_bad.extend(p_procs);
        self.prefix_bad.extend(p_prefix);
        for (loc, why, line) in elem_bad {
            self.note_elem_bad([(loc, why)], Some((file, line)));
        }
        for (target, alts, op, line, keyed, fresh, on_nonnull) in stores {
            match target {
                StoreTarget::Field(fi) => {
                    if file == BYNAME_SETTERS || file == TRACKED_SETTERS {
                        // The generated by-name setter and tracked setter bodies: `src.v = value`. Their callers are judged instead (the
                        // tracked setter's argument below; a by-name write is the boundary check of set_var_by_name).
                        let v = self.judge(&self.fields[fi].decl.clone(), &alts);
                        if v != Verdict::Proven {
                            self.fields[fi].boundary_ok = false;
                        }
                        if file == BYNAME_SETTERS && alts.iter().any(|s| matches!(s, St::Null | St::Unk(_))) {
                            // The by-name writer stores null into this field: its branch takes null (or an unchecked value), unless
                            // the generator refused it (`gens::var_setters`, `by_name::NameFacts::refuses_null`), and then no store here is.
                            self.fields[fi].store_null += 1;
                            if self.fields[fi].nullable_at.is_none() {
                                self.fields[fi].nullable_at = Some(format!("{file}:{line} (the by-name writer takes null)"));
                            }
                        }
                        let target = format!("{}.{}", self.fields[fi].owner, self.fields[fi].name);
                        self.record(file, line, if file == BYNAME_SETTERS { "by-name setter" } else { "tracked setter body" }, target, "=", v);
                    } else if on_nonnull && is_list_op(op) && matches!(self.fields[fi].decl, Decl::List(_) | Decl::Alist | Decl::Untyped(Some(InitKind::List))) {
                        // A compound list op on a list the statement before made non-null (`if (!L) L = list()`, `if (L) L -= x`): the
                        // same list, so the same kind.
                        self.field_store_judged(fi, &alts, &op, file, line, "proc", Verdict::Proven, true);
                    } else {
                        self.field_store(fi, &alts, &op, file, line, "proc", fresh);
                    }
                }
                StoreTarget::FieldIndex(fi) => {
                    if let Some((k, v)) = keyed {
                        let f = &mut self.fields[fi];
                        let kk = cx_kind(&k);
                        if kk != "num" {
                            f.keyed_stores += 1;
                            f.key_kinds.insert(kk);
                            f.value_kinds.insert(cx_kind(&v));
                        }
                    }
                }
                StoreTarget::Colon => self.colon_stores += 1,
                StoreTarget::UnknownReceiver(r) => *self.unresolved_receiver_stores.entry(r).or_default() += 1,
                StoreTarget::Other => {}
            }
        }
        for (stage, v, line, target) in src_judged {
            self.sites.push(Site { file: file.to_string(), line, stage, target, op: "src", verdict: v });
        }
        for (fi, alts, line, fresh) in setter_stores {
            self.field_store(fi, &alts, &AssignOp::Assign, file, line, "proc (tracked setter)", fresh);
        }
        for (v, line, target) in args_judged {
            if target == "arglist" {
                self.calls_arglist += 1;
                continue;
            }
            if v == Verdict::NoContract {
                continue;
            }
            self.sites.push(Site { file: file.to_string(), line, stage: "argument", target, op: "arg", verdict: v });
        }
        if declared_ret.is_none() {
            let mut all: Vec<St> = Vec::new();
            let mut known = !dot_stored;
            for (alts, _) in &rets {
                for a in alts {
                    if matches!(a, St::Unk(_) | St::NewImplied) {
                        known = false;
                    }
                    if !all.contains(a) {
                        all.push(a.clone());
                    }
                }
            }
            self.proc_facts.entry((type_path(t), pname.to_string(), ordinal)).or_default().inferred = known.then_some(all);
        }
        if let Some(r) = declared_ret {
            let d = match &r {
                St::Obj(p) => Decl::Obj(p.clone()),
                St::List(e) => Decl::List(e.clone()),
                St::Num => Decl::Num,
                St::Text => Decl::Text,
                _ => Decl::Untyped(None),
            };
            let mut ok = !dot_stored;
            let mut why = dot_stored.then(|| (0, "stores into `.`".to_string()));
            for (alts, line) in rets {
                let v = self.judge(&d, &alts);
                ok &= v == Verdict::Proven;
                if v != Verdict::Proven && why.is_none() {
                    why = Some((line, verdict_label(v)));
                }
                self.sites.push(Site { file: file.to_string(), line, stage: "return", target: format!("{}/proc/{}", type_path(t), pname), op: "return", verdict: v });
            }
            let facts = self.proc_facts.entry((type_path(t), pname.to_string(), ordinal)).or_default();
            facts.ret = Some((d, ok));
            facts.ret_why = why;
            facts.file = file.to_string();
        }
    }
}

/// The verdict on the proc argument of `call(object, P)`: proven when every value is text (a proc name; `PROC_REF` is `nameof()`) or null,
/// refused when one is a proc path or a type path.
fn src_call_verdict(alts: &[St]) -> Verdict {
    if alts.iter().any(|s| matches!(s, St::Proc | St::Path)) {
        return Verdict::Refused;
    }
    if let Some(St::Unk(r)) = alts.iter().find(|s| matches!(s, St::Unk(_))) {
        return Verdict::Unproven(*r);
    }
    if alts.iter().all(|s| matches!(s, St::Text | St::Null)) {
        Verdict::Proven
    } else {
        Verdict::Refused
    }
}

/// The owner type of a verb or proc path literal (`/mob/living/proc/x` -> `/mob/living`).
fn verb_path_owner(e: &Expression) -> Option<String> {
    let e = match e {
        Expression::AssignOp { op: AssignOp::Assign, rhs, .. } => &**rhs,
        e => e,
    };
    let Some(Term::Prefab(p)) = e.as_term() else { return None };
    let names: Vec<&str> = p.path.iter().map(|(_, n)| n.as_str()).collect();
    let at = names.iter().position(|n| *n == "proc" || *n == "verb")?;
    if at == 0 || at + 2 != names.len() {
        return None;
    }
    Some(format!("/{}", names[..at].join("/")))
}

/// The owner type of the verb in `granted_verb(/T/proc/x, ...)`.
fn granted_verb_owner(e: &Expression) -> Option<String> {
    let Expression::Base { term, follow } = e else { return None };
    if !follow.is_empty() {
        return None;
    }
    match &term.elem {
        Term::Call(n, args) | Term::GlobalCall(n, args) if n.as_str() == "granted_verb" => args.first().and_then(verb_path_owner),
        _ => None,
    }
}

fn cx_kind(v: &[St]) -> &'static str {
    let ks: BTreeSet<&'static str> = v.iter().filter(|s| !matches!(s, St::Null)).map(kind_name).collect();
    match ks.len() {
        0 => "null",
        1 => ks.into_iter().next().unwrap(),
        _ => "mixed",
    }
}

fn cx_eval_static<'s>(c: &Census<'s>, t: TypeRef<'s>, e: &Expression) -> Vec<St> {
    let cx = ProcCx { c, owner: t, proc_name: String::new(), ordinal: 0, locals: HashMap::new(), memo: Default::default(), busy: Default::default(), narrow: Default::default() };
    cx.eval(e)
}

fn param_kind(p: &Parameter) -> &'static str {
    match decl_of_vartype(&p.var_type, p.input_type.unwrap_or_default()) {
        Decl::Obj(_) => "path type",
        Decl::List(None) | Decl::Alist => "list",
        Decl::List(Some(_)) => "list/T",
        Decl::Num => "as num",
        Decl::Text => "as text",
        Decl::OneOf(_) => "untyped",
        Decl::Untyped(_) => {
            if p.input_type.is_some_and(|i| !i.is_empty()) {
                "as other"
            } else {
                "untyped"
            }
        }
    }
}

enum StoreTarget {
    Field(usize),
    FieldIndex(usize),
    Colon,
    UnknownReceiver(Reason),
    Other,
}

impl<'a, 's> ProcCx<'a, 's> {
    fn field_index(&self, owner: &str, name: &str) -> Option<usize> {
        let (decl_owner, _) = self.c.lookup_var(owner, name)?;
        self.c.index.get(&(decl_owner, name.to_string())).copied()
    }

    /// The field a bare name or a `.field` chain resolves to.
    fn resolve_field<'e>(&self, e: &'e Expression) -> Option<usize> {
        match e {
            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                Term::Ident(n) => {
                    if self.locals.contains_key(n.as_str()) {
                        return None;
                    }
                    if !self.owner.is_root() {
                        if let Some(i) = self.field_index(&self.owner_path(), n) {
                            return Some(i);
                        }
                    }
                    self.field_index("/", n)
                }
                Term::GlobalIdent(n) => self.field_index("/", n.as_str()),
                Term::Expr(e) => self.resolve_field(e),
                _ => None,
            },
            Expression::Base { term, follow } => {
                let last = follow.last()?;
                let Follow::Field(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, name) = &last.elem else { return None };
                if follow.len() == 1 && matches!(&term.elem, Term::Ident(n) if n == "global") {
                    return self.field_index("/", name.as_str());
                }
                let prefix = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                let recv = self.eval(&prefix);
                for r in recv {
                    if let St::Obj(t) | St::New(t) = r {
                        return self.field_index(&t, name.as_str());
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn store_target<'e>(&self, lhs: &'e Expression) -> StoreTarget {
        match lhs {
            Expression::Base { term, follow } if !follow.is_empty() => {
                let last = &follow.last().unwrap().elem;
                match last {
                    Follow::Field(PropertyAccessKind::Colon | PropertyAccessKind::SafeColon, _) => StoreTarget::Colon,
                    Follow::Field(..) => match self.resolve_field(lhs) {
                        Some(i) => StoreTarget::Field(i),
                        None => {
                            let prefix = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                            let recv = self.eval(&prefix);
                            match recv.iter().find_map(|s| if let St::Unk(r) = s { Some(*r) } else { None }) {
                                Some(r) => StoreTarget::UnknownReceiver(r),
                                None => StoreTarget::Other,
                            }
                        }
                    },
                    Follow::Index(..) => {
                        let prefix = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                        match self.resolve_field(&prefix) {
                            Some(i) => StoreTarget::FieldIndex(i),
                            None => StoreTarget::Other,
                        }
                    }
                    _ => StoreTarget::Other,
                }
            }
            _ => match self.resolve_field(lhs) {
                Some(i) => StoreTarget::Field(i),
                None => StoreTarget::Other,
            },
        }
    }


    fn index_key<'e>(&self, lhs: &'e Expression) -> Vec<St> {
        if let Expression::Base { follow, .. } = lhs {
            if let Some(Follow::Index(_, ix)) = follow.last().map(|f| &f.elem) {
                return self.eval(ix);
            }
        }
        vec![St::Unk(Reason::Other)]
    }
}




fn verdict_label(v: Verdict) -> String {
    match v {
        Verdict::Proven => "proven".into(),
        Verdict::Refused => "refused".into(),
        Verdict::WiderClass => "unproven: wider class".into(),
        Verdict::ListOpNullable => "list op (null-sensitive)".into(),
        Verdict::NoContract => "no contract".into(),
        Verdict::Unproven(r) => format!("unproven: {}", r.label()),
    }
}

fn spread<'x>(v: &[&'x Site], n: usize) -> Vec<&'x Site> {
    if v.len() <= n {
        return v.to_vec();
    }
    (0..n).map(|i| v[i * v.len() / n]).collect()
}

/// One store into a field with a contract that the rule cannot prove fits (the `typed_stores` lint's sites).
pub struct StoreFinding {
    pub file: String,
    pub line: u32,
    /// `refused`, `unproven` or `list_op`.
    pub rule: &'static str,
    /// `initializer`, `override`, `proc` or `proc (tracked setter)`.
    pub stage: &'static str,
    /// `/owner.var` of the field stored into.
    pub target: String,
    /// The verdict with its root cause (`unproven: untyped proc return`).
    pub why: String,
}

/// The stages that are stores into a field written by hand: the generated by-name and tracked setter bodies are the boundary, not stores.
const FIELD_STAGES: &[&str] = &["initializer", "override", "proc", "proc (tracked setter)"];

/// Every store into a field with a contract (a declared type, or an initializer that fixes a kind) that is refused or unproven, outside
/// the generated files and the tests. The judgement is the census's (section 2 of doc/rewrite/proposals/typed_fields.md).
pub fn field_store_findings(sem: &Sem) -> Vec<StoreFinding> {
    let mut c = Census::new(sem, false, false);
    c.declare_fields();
    c.type_body_stores();
    c.proc_stores();
    c.settle_list_ops();
    let mut out = Vec::new();
    let sites = std::mem::take(&mut c.sites);
    for x in sites {
        if !FIELD_STAGES.contains(&x.stage) || x.file.starts_with("code/engine/_generated/") || x.file.starts_with("code/_generated/") {
            continue;
        }
        if x.verdict == Verdict::ListOpNullable {
            let cause = x.target.rsplit_once('.').and_then(|(o, n)| c.index.get(&(o.to_string(), n.to_string()))).map(|&fi| c.null_cause(fi));
            out.push(StoreFinding {
                why: format!("{}: {}", verdict_label(x.verdict), cause.unwrap_or_else(|| "it may be null".into())),
                file: x.file,
                line: x.line,
                rule: "list_op",
                stage: x.stage,
                target: x.target,
            });
            continue;
        }
        let rule = match x.verdict {
            Verdict::Refused => "refused",
            Verdict::Unproven(_) | Verdict::WiderClass => "unproven",
            Verdict::ListOpNullable => "list_op",
            Verdict::Proven | Verdict::NoContract => continue,
        };
        out.push(StoreFinding { why: verdict_label(x.verdict), file: x.file, line: x.line, rule, stage: x.stage, target: x.target });
    }
    out
}

/// The `src_entry` lint's sites (typed_fields.md section 7a): every `call(object, P)` whose `P` is proven a proc path or type path, every
/// `grant(holder, granted_verb(/T/proc/x))` whose holder is proven not a `T`, and every verb a type's own block lists from a type it is not
/// a subtype of. A site the rule cannot prove either way is counted, not reported (`.1`: unproven call sites, `.2`: unproven grants).
pub fn src_entry_findings(sem: &Sem) -> (Vec<StoreFinding>, usize, usize) {
    let mut c = Census::new(sem, false, false);
    c.declare_fields();
    c.proc_stores();
    let (mut calls, mut grants) = (0usize, 0usize);
    let mut out = Vec::new();
    for x in c.sites {
        if !x.stage.starts_with("src ") || x.file.starts_with("code/engine/_generated/") || x.file.starts_with("code/_generated/") {
            continue;
        }
        match x.verdict {
            Verdict::Refused => {
                let rule = match x.stage {
                    "src call" => "call_path",
                    _ => "verb_holder",
                };
                out.push(StoreFinding { why: verdict_label(x.verdict), file: x.file, line: x.line, rule, stage: x.stage, target: x.target });
            }
            Verdict::Proven | Verdict::NoContract => {}
            _ => {
                if x.stage == "src call" {
                    calls += 1;
                } else {
                    grants += 1;
                }
            }
        }
    }
    (out, calls, grants)
}

/// A field the stage-2 codemod can type with an `as` clause: untyped, its initializer fixes a number or a text.
pub struct AsCandidate {
    pub owner: String,
    pub name: String,
    pub file: String,
    pub line: u32,
    /// ` as num`, ` as num|null`, ` as text` or ` as text|null` (`|null` when some store writes null).
    pub clause: &'static str,
    /// The initializer is a proc call (`= rgb(0, 0, 0)`): DreamMaker reads `rgb(0, 0, 0) as text` as a return type on the call ("proc
    /// return type cannot be redefined from parent"), so the clause cannot follow it.
    pub call_init: bool,
}

/// Every stage-2 candidate outside the generated files and the tests.
pub fn as_candidates(sem: &Sem) -> Vec<AsCandidate> {
    let mut c = Census::new(sem, false, false);
    c.declare_fields();
    c.type_body_stores();
    c.proc_stores();
    c.fields
        .into_iter()
        .filter(|f| !f.file.starts_with("code/engine/_generated/") && !f.file.starts_with("code/_generated/"))
        // A field some store already gives another kind (a refused store: text into a number-initialized field) has no one kind to
        // declare: it is left untyped for the census to settle (a split or a union annotation), never declared what it is not.
        // The same for a store whose value may be of another known kind beside unknown ones (`depth = "fur"` then `depth = T.depth`):
        // unproven today, refused once the unknown source is typed.
        .filter(|f| f.verdicts.get(&Verdict::Refused).copied().unwrap_or(0) == 0)
        .filter_map(|f| {
            let null = f.store_null > 0;
            let (clause, own) = match f.decl {
                Decl::Untyped(Some(InitKind::Num)) => (if null { " as num|null" } else { " as num" }, "num"),
                Decl::Untyped(Some(InitKind::Text)) => (if null { " as text|null" } else { " as text" }, "text"),
                _ => return None,
            };
            if f.kinds.iter().any(|k| !matches!(*k, "null" | "unknown" | "compound") && *k != own) {
                return None;
            }
            let call_init = sem
                .ty(&f.owner)
                .and_then(|t| t.get().vars.get(&f.name).and_then(|v| v.value.expression.clone()))
                .is_some_and(|e| matches!(&e, Expression::Base { term, .. } if matches!(term.elem, Term::Call(..))));
            Some(AsCandidate { owner: f.owner, name: f.name, file: f.file, line: f.line, clause, call_init })
        })
        .collect()
}

/// A hand-written untyped field the sweep can declare (`analyze sem annotate-kinds`): every store is of one known kind, or of a small union
/// of known kinds, beside null.
pub struct KindCandidate {
    pub owner: String,
    pub name: String,
    pub file: String,
    pub line: u32,
    /// ` as num`, ` as num|null`, ` as text`, ` as text|null` (DM, after the initializer or the name), or a `//:` annotation (`//: path|null`).
    pub clause: String,
    /// The clause is a `//:` comment at the end of the line, not a DM `as` clause.
    pub annotation: bool,
    pub call_init: bool,
}

/// Every hand-written untyped field (no `as`, no `//:`) with no initializer, a number, `= null` or a type path initializer whose stores
/// (type bodies and procs) are all of known kinds: one of number, text, type path, or a union of those; null allowed. A field whose
/// stores include an unknown value, an object, a list, a resource or a proc is left for a later step, as is one with no store and no
/// initializer to read a kind from.
/// The kind of every value the maps write into a var by name (`/obj/x{var = value}`), as (placed type, kind) per var name: `num`,
/// `text`, `path`, `null`, or `other` (a resource, a list, anything else). The map loader writes these through `set_var_by_name()`, which
/// refuses a value that does not fit the var's declared kind, so a kind the sweep declares must take every one of them.
pub fn map_edit_kinds(root: &Path) -> HashMap<String, Vec<(String, &'static str)>> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "dmm") {
                out.push(p);
            }
        }
    }
    fn kind_of(v: &str) -> &'static str {
        let v = v.trim();
        match v.as_bytes().first() {
            _ if v == "null" => "null",
            Some(b'"') | Some(b'{') => "text",
            Some(b'/') => "path",
            Some(c) if c.is_ascii_digit() || *c == b'-' || *c == b'.' => {
                if v.parse::<f64>().is_ok() || v.contains("e+") || v.contains("e-") {
                    "num"
                } else {
                    "other"
                }
            }
            _ => "other",
        }
    }
    let mut files = Vec::new();
    walk(&root.join("maps"), &mut files);
    let mut out: HashMap<String, Vec<(String, &'static str)>> = HashMap::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let b = text.as_bytes();
        let mut i = 0;
        while i < b.len() {
            // A placed type with edits: `/path{` ... `}`.
            if b[i] != b'{' {
                i += 1;
                continue;
            }
            let mut j = i;
            while j > 0 && (b[j - 1].is_ascii_alphanumeric() || b[j - 1] == b'/' || b[j - 1] == b'_') {
                j -= 1;
            }
            let ty = &text[j..i];
            i += 1;
            if !ty.starts_with('/') {
                continue;
            }
            // Split the body on `;` outside quotes and brackets, up to the closing brace.
            let (mut parts, mut cur, mut quote, mut depth) = (Vec::new(), String::new(), None::<u8>, 0i32);
            while i < b.len() {
                let c = b[i];
                if let Some(q) = quote {
                    if c == b'\\' && i + 1 < b.len() {
                        cur.push(c as char);
                        cur.push(b[i + 1] as char);
                        i += 2;
                        continue;
                    }
                    if c == q {
                        quote = None;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = Some(c);
                } else if c == b'(' {
                    depth += 1;
                } else if c == b')' {
                    depth -= 1;
                } else if c == b'}' && depth == 0 {
                    break;
                } else if c == b';' && depth == 0 {
                    parts.push(std::mem::take(&mut cur));
                    i += 1;
                    continue;
                }
                cur.push(c as char);
                i += 1;
            }
            parts.push(cur);
            for part in parts {
                let Some((name, value)) = part.split_once('=') else { continue };
                let name = name.trim();
                if !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                    out.entry(name.to_string()).or_default().push((ty.to_string(), kind_of(value)));
                }
            }
        }
    }
    out
}

pub fn kind_candidates(sem: &Sem, root: &Path) -> Vec<KindCandidate> {
    let maps = map_edit_kinds(root);
    let mut seen: HashSet<(String, u32, String)> = HashSet::new();
    let mut c = Census::new(sem, false, false);
    c.declare_fields();
    c.type_body_stores();
    c.proc_stores();
    let mut out = Vec::new();
    for f in c.fields {
        if f.file.starts_with("code/engine/_generated/") || f.file.starts_with("code/_generated/") || f.file.starts_with("code/tests/") {
            continue;
        }
        if f.init_decl.is_some() {
            continue;
        }
        let init = match &f.decl {
            Decl::Untyped(None) => None,
            Decl::Untyped(Some(InitKind::Num)) => Some("num"),
            Decl::Untyped(Some(InitKind::Path)) => Some("path"),
            _ => continue,
        };
        if f.verdicts.get(&Verdict::Refused).copied().unwrap_or(0) > 0 {
            continue;
        }
        let mut kinds: BTreeSet<&str> = BTreeSet::new();
        let mut compound = false;
        for k in &f.kinds {
            match *k {
                "null" => {}
                "compound" => compound = true,
                "num" | "text" | "path" => {
                    kinds.insert(k);
                }
                _ => {
                    kinds.clear();
                    kinds.insert("other");
                    break;
                }
            }
        }
        if kinds.contains("other") {
            continue;
        }
        // The maps' edits of the var on this type or a subtype are stores too (through the by-name setter).
        let mut map_null = false;
        let mut map_other = false;
        for (ty, k) in maps.get(&f.name).map(|v| v.as_slice()).unwrap_or(&[]) {
            if f.owner != "/" && (ty == &f.owner || ty.starts_with(&format!("{}/", f.owner))) {
                match *k {
                    "null" => map_null = true,
                    "other" => map_other = true,
                    k => {
                        kinds.insert(k);
                    }
                }
            }
        }
        if map_other {
            continue;
        }
        if let Some(i) = init {
            kinds.insert(i);
        }
        if kinds.is_empty() {
            continue;
        }
        // A compound store (`x += n`) keeps a number a number and text text when its operand is of that kind; on a path or a union, or
        // with an operand of another or unknown kind, it is not judged.
        if compound && !(kinds.len() == 1 && (kinds.contains("num") || kinds.contains("text")) && f.compound_kinds.iter().all(|k| kinds.contains(k))) {
            continue;
        }
        let nullable = f.store_null > 0 || f.init_none || f.init_null_explicit || map_null;
        let null = if nullable { "|null" } else { "" };
        let (clause, annotation) = match kinds.iter().copied().collect::<Vec<_>>()[..] {
            ["num"] => (format!(" as num{null}"), false),
            ["text"] => (format!(" as text{null}"), false),
            ref ks => (format!("//: {}{null}", ks.join("|")), true),
        };
        let call_init = sem
            .ty(&f.owner)
            .and_then(|t| t.get().vars.get(&f.name).and_then(|v| v.value.expression.clone()))
            .is_some_and(|e| matches!(&e, Expression::Base { term, .. } if matches!(term.elem, Term::Call(..))));
        // A field the census lists twice (a declaration the model reaches by two paths) is edited once.
        if !seen.insert((f.file.clone(), f.line, f.name.clone())) {
            continue;
        }
        out.push(KindCandidate { owner: f.owner, name: f.name, file: f.file, line: f.line, clause, annotation, call_init });
    }
    out
}

pub fn run(sem: &Sem, _root: &Path, args: &[String]) -> ExitCode {
    let flag = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let examples: usize = flag("--examples").and_then(|s| s.parse().ok()).unwrap_or(3);
    let sites_out = flag("--sites");
    let mut c = Census::new(sem, args.iter().any(|a| a == "--with-tests"), args.iter().any(|a| a == "--assume-init-kinds"));
    let t = std::time::Instant::now();
    c.declare_fields();
    c.type_body_stores();
    c.proc_stores();
    c.settle_list_ops();
    eprintln!("census: {:.2?}, {} fields, {} procs, {} judged sites", t.elapsed(), c.fields.len(), c.procs_seen, c.sites.len());
    let mut o = String::new();
    report(&c, examples, &mut o);
    print!("{o}");
    if let Some(p) = flag("--fields") {
        let mut s = String::from("owner\tname\tfile\tscope\tshape\tstores\tproven\trefused\tunproven\tnull_default\tnull_stored\tkinds\n");
        for f in &c.fields {
            let n = |pred: &dyn Fn(&Verdict) -> bool| f.verdicts.iter().filter(|(v, _)| pred(v)).map(|(_, n)| n).sum::<usize>();
            let _ = writeln!(
                s,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                f.owner,
                f.name,
                f.file,
                f.scope.label(),
                f.shape.label(),
                f.stores,
                n(&|v| *v == Verdict::Proven),
                n(&|v| *v == Verdict::Refused),
                n(&|v| matches!(v, Verdict::Unproven(_) | Verdict::WiderClass | Verdict::ListOpNullable)),
                f.init_none || f.init_null_explicit,
                f.store_null,
                f.kinds.iter().cloned().collect::<Vec<_>>().join("|")
            );
        }
        if let Err(e) = std::fs::write(&p, s) {
            eprintln!("census: cannot write {p}: {e}");
            return ExitCode::from(2);
        }
    }
    if let Some(p) = sites_out {
        let mut s = String::from("file\tline\tstage\ttarget\top\tverdict\n");
        for x in &c.sites {
            let _ = writeln!(s, "{}\t{}\t{}\t{}\t{}\t{}", x.file, x.line, x.stage, x.target, x.op, verdict_label(x.verdict));
        }
        if let Err(e) = std::fs::write(&p, s) {
            eprintln!("census: cannot write {p}: {e}");
            return ExitCode::from(2);
        }
    }
    let _ = c.calls_unresolved;
    ExitCode::SUCCESS
}

fn report(c: &Census, examples: usize, o: &mut String) {
    // 1. Declared fields by shape and area.
    let _ = writeln!(o, "## 1. Declared fields\n");
    let mut by_scope: BTreeMap<Scope, usize> = BTreeMap::new();
    for f in &c.fields {
        *by_scope.entry(f.scope).or_default() += 1;
    }
    let _ = writeln!(o, "| scope | fields |\n|---|---:|");
    for (s, n) in &by_scope {
        let _ = writeln!(o, "| {} | {} |", s.label(), n);
    }
    let _ = writeln!(o, "| total | {} |\n", c.fields.len());
    let areas: Vec<&str> = AREAS.iter().copied().filter(|a| c.fields.iter().any(|f| area(&f.file) == *a)).collect();
    let _ = write!(o, "| shape | all |");
    for a in &areas {
        let _ = write!(o, " {a} |");
    }
    let _ = write!(o, "\n|---|---:|");
    for _ in &areas {
        let _ = write!(o, "---:|");
    }
    let _ = writeln!(o);
    let mut shapes: BTreeMap<Shape, BTreeMap<&str, usize>> = BTreeMap::new();
    for f in &c.fields {
        *shapes.entry(f.shape).or_default().entry(area(&f.file)).or_default() += 1;
    }
    let mut col_tot: BTreeMap<&str, usize> = BTreeMap::new();
    for (s, m) in &shapes {
        let tot: usize = m.values().sum();
        let _ = write!(o, "| {} | {} |", s.label(), tot);
        for a in &areas {
            let n = m.get(a).copied().unwrap_or(0);
            *col_tot.entry(a).or_default() += n;
            let _ = write!(o, " {n} |");
        }
        let _ = writeln!(o);
    }
    let _ = write!(o, "| total | {} |", c.fields.len());
    for a in &areas {
        let _ = write!(o, " {} |", col_tot.get(a).copied().unwrap_or(0));
    }
    let _ = writeln!(o, "\n");
    // Shape by scope.
    let _ = writeln!(o, "| shape | type var | static on type | root global | GLOB |\n|---|---:|---:|---:|---:|");
    let mut ss: BTreeMap<Shape, [usize; 4]> = BTreeMap::new();
    for f in &c.fields {
        let i = match f.scope {
            Scope::Instance => 0,
            Scope::Static => 1,
            Scope::RootGlobal => 2,
            Scope::Glob => 3,
        };
        ss.entry(f.shape).or_default()[i] += 1;
    }
    for (s, v) in &ss {
        let _ = writeln!(o, "| {} | {} | {} | {} | {} |", s.label(), v[0], v[1], v[2], v[3]);
    }
    let _ = writeln!(o, "\n`//:` annotations by first word: {:?}\n", c.schema_kinds);

    // 2. Stores by verdict.
    let _ = writeln!(o, "## 2. Stores judged against declarations\n");
    let stages = ["initializer", "override", "proc", "proc (tracked setter)", "by-name setter", "tracked setter body", "argument", "return", "local"];
    let mut vt: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    for s in &c.sites {
        let k = match s.verdict {
            Verdict::Unproven(_) => "unproven".to_string(),
            v => verdict_label(v),
        };
        *vt.entry(s.stage).or_default().entry(k).or_default() += 1;
    }
    let cols = ["proven", "refused", "unproven", "unproven: wider class", "list op (null-sensitive)", "no contract"];
    let _ = write!(o, "| stage |");
    for cname in cols {
        let _ = write!(o, " {cname} |");
    }
    let _ = writeln!(o, " total |\n|---|---:|---:|---:|---:|---:|---:|---:|");
    for st in stages {
        let m = vt.get(st).cloned().unwrap_or_default();
        let _ = write!(o, "| {st} |");
        for cname in cols {
            let _ = write!(o, " {} |", m.get(cname).copied().unwrap_or(0));
        }
        let _ = writeln!(o, " {} |", m.values().sum::<usize>());
    }
    // Field stores (all origins) by field shape.
    let _ = writeln!(o, "\nField stores by the field's declared shape (initializers, overrides and proc stores together):\n");
    let _ = write!(o, "| shape | fields | stores |");
    for cname in cols {
        let _ = write!(o, " {cname} |");
    }
    let _ = writeln!(o, " never stored | stored, every store proven |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    let mut by_shape: BTreeMap<Shape, (usize, usize, BTreeMap<String, usize>, usize, usize)> = BTreeMap::new();
    for f in &c.fields {
        let e = by_shape.entry(f.shape).or_default();
        e.0 += 1;
        e.1 += f.stores;
        for (v, n) in &f.verdicts {
            let k = match v {
                Verdict::Unproven(_) => "unproven".to_string(),
                v => verdict_label(*v),
            };
            *e.2.entry(k).or_default() += n;
        }
        if f.stores == 0 {
            e.4 += 1;
        } else if f.verdicts.keys().all(|v| *v == Verdict::Proven) {
            e.3 += 1;
        }
    }
    for (s, (nf, ns, m, all, never)) in &by_shape {
        let _ = write!(o, "| {} | {} | {} |", s.label(), nf, ns);
        for cname in cols {
            let _ = write!(o, " {} |", m.get(cname).copied().unwrap_or(0));
        }
        let _ = writeln!(o, " {never} | {all} |");
    }
    // Untyped fields with no contract: how many have stores of one kind (declarable from the stores).
    let mut nc_one: BTreeMap<&str, usize> = BTreeMap::new();
    let mut nc_total = 0;
    for f in c.fields.iter().filter(|f| matches!(f.decl, Decl::Untyped(None))) {
        nc_total += 1;
        let ks: Vec<&&str> = f.kinds.iter().filter(|k| **k != "null").collect();
        let label = match ks.len() {
            0 => {
                if f.stores == 0 {
                    "never stored"
                } else {
                    "only null stored"
                }
            }
            1 => ks[0],
            _ => {
                if ks.iter().any(|k| **k == "unknown") {
                    "includes an unknown value"
                } else {
                    "several kinds"
                }
            }
        };
        *nc_one.entry(label).or_default() += 1;
    }
    let _ = writeln!(o, "\nUntyped fields with no informative initializer ({nc_total}), by the kinds their stores take:\n\n| stores | fields |\n|---|---:|");
    for (k, n) in &nc_one {
        let _ = writeln!(o, "| {k} | {n} |");
    }
    // Reasons.
    let _ = writeln!(o, "\nUnproven stores by root reason (field stores = initializer, override and proc):\n");
    let _ = writeln!(o, "| reason | field stores | argument | return | local |\n|---|---:|---:|---:|---:|");
    let mut rs: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    for s in &c.sites {
        let k = match s.verdict {
            Verdict::Unproven(r) => r.label().to_string(),
            Verdict::WiderClass => "wider class (needs istype narrowing)".to_string(),
            _ => continue,
        };
        let i = match s.stage {
            "argument" => 1,
            "return" => 2,
            "local" => 3,
            "by-name setter" | "tracked setter body" => continue,
            _ => 0,
        };
        rs.entry(k).or_default()[i] += 1;
    }
    let mut rsv: Vec<_> = rs.into_iter().collect();
    rsv.sort_by(|a, b| b.1[0].cmp(&a.1[0]).then(a.0.cmp(&b.0)));
    for (k, v) in &rsv {
        let _ = writeln!(o, "| {k} | {} | {} | {} | {} |", v[0], v[1], v[2], v[3]);
    }
    let _ = writeln!(o, "\nExamples (field stores):\n");
    for (k, _) in &rsv {
        let mut v: Vec<&Site> = c
            .sites
            .iter()
            .filter(|s| matches!(s.stage, "proc" | "proc (tracked setter)" | "initializer" | "override"))
            .filter(|s| match s.verdict {
                Verdict::Unproven(r) => r.label() == k,
                Verdict::WiderClass => k.starts_with("wider class"),
                _ => false,
            })
            .collect();
        v.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        let ex: Vec<String> = spread(&v, examples).iter().map(|s| format!("`{}:{}` ({})", s.file, s.line, s.target)).collect();
        let _ = writeln!(o, "- {k}: {}", ex.join(", "));
    }
    let mut refused: Vec<&Site> = c.sites.iter().filter(|s| s.verdict == Verdict::Refused && matches!(s.stage, "proc" | "proc (tracked setter)" | "initializer" | "override")).collect();
    refused.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    let ex: Vec<String> = spread(&refused, examples * 3).iter().map(|s| format!("`{}:{}` ({})", s.file, s.line, s.target)).collect();
    let _ = writeln!(o, "- refused: {}", ex.join(", "));
    let _ = writeln!(o, "\nStores not attributed to a field: `:` access {}; receiver of unknown type {:?}; calls through arglist {}.\n", c.colon_stores, c.unresolved_receiver_stores, c.calls_arglist);

    // 3. Null.
    let _ = writeln!(o, "## 3. Null\n");
    let _ = writeln!(o, "| object-typed fields | count |\n|---|---:|");
    let objs: Vec<&Field> = c.fields.iter().filter(|f| matches!(f.shape, Shape::PathObj | Shape::PathValueType)).collect();
    let no_init = objs.iter().filter(|f| f.init_none || f.init_null_explicit).count();
    let null_store = objs.iter().filter(|f| f.store_null > 0).count();
    let init_new = objs.iter().filter(|f| f.init_new).count();
    let init_new_no_null = objs.iter().filter(|f| f.init_new && f.store_null == 0).count();
    let never_null = objs.iter().filter(|f| f.init_new && f.store_new_only).count();
    let null_default_no_null_store = objs.iter().filter(|f| (f.init_none || f.init_null_explicit) && f.store_null == 0).count();
    let _ = writeln!(o, "| all | {} |", objs.len());
    let _ = writeln!(o, "| null by default (no initializer or `= null`) | {no_init} |");
    let _ = writeln!(o, "| ... and never assigned a literal null | {null_default_no_null_store} |");
    let _ = writeln!(o, "| assigned a literal null somewhere (incl. QDEL_NULL) | {null_store} |");
    let _ = writeln!(o, "| `= new` initializer | {init_new} |");
    let _ = writeln!(o, "| ... and never assigned a literal null | {init_new_no_null} |");
    let _ = writeln!(o, "| ... and every store is a `new` (provably never null) | {never_null} |");
    let lists: Vec<&Field> = c.fields.iter().filter(|f| matches!(f.shape, Shape::ListNoElem | Shape::ListElem | Shape::Alist | Shape::InitList)).collect();
    let _ = writeln!(o, "\n| list fields (declared or list-initialized) | count |\n|---|---:|");
    let _ = writeln!(o, "| all | {} |", lists.len());
    let _ = writeln!(o, "| null by default | {} |", lists.iter().filter(|f| f.init_none || f.init_null_explicit).count());
    let _ = writeln!(o, "| assigned a literal null somewhere | {} |", lists.iter().filter(|f| f.store_null > 0).count());
    let _ = writeln!(o, "| with a compound op (`+=`, `|=`, `-=`) | {} |", lists.iter().filter(|f| f.verdicts.contains_key(&Verdict::ListOpNullable)).count());
    let _ = writeln!(o, "| list initializer and never assigned null | {} |", lists.iter().filter(|f| !(f.init_none || f.init_null_explicit) && f.store_null == 0).count());
    // Numbers and text with a null initializer: untyped fields with no / null initializer whose non-null stores are all num (or all text).
    let mut prim: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &c.fields {
        let nonnull: Vec<&&str> = f.kinds.iter().filter(|k| **k != "null").collect();
        let only = |k: &str| nonnull.len() == 1 && *nonnull[0] == k;
        match f.shape {
            Shape::Bare | Shape::InitNullOnly => {
                if only("num") {
                    *prim.entry("null default, every other store a number").or_default() += 1;
                }
                if only("text") {
                    *prim.entry("null default, every other store text").or_default() += 1;
                }
            }
            Shape::InitNum => {
                *prim.entry("number initializer").or_default() += 1;
                if f.store_null > 0 {
                    *prim.entry("number initializer, also assigned null").or_default() += 1;
                }
            }
            Shape::InitText => {
                *prim.entry("text initializer").or_default() += 1;
                if f.store_null > 0 {
                    *prim.entry("text initializer, also assigned null").or_default() += 1;
                }
            }
            _ => {}
        }
    }
    let _ = writeln!(o, "\n| numbers and text | fields |\n|---|---:|");
    for (k, n) in &prim {
        let _ = writeln!(o, "| {k} | {n} |");
    }

    // 4. Keyed lists.
    let _ = writeln!(o, "\n## 4. Keyed lists\n");
    let keyed: Vec<&Field> = c.fields.iter().filter(|f| f.keyed_init || f.keyed_stores > 0 || matches!(f.decl, Decl::Alist)).collect();
    let _ = writeln!(o, "| keyed list fields | count |\n|---|---:|");
    let _ = writeln!(o, "| all (alist, keyed literal, or a non-number key store) | {} |", keyed.len());
    let _ = writeln!(o, "| declared `var/alist` | {} |", keyed.iter().filter(|f| matches!(f.decl, Decl::Alist)).count());
    let _ = writeln!(o, "| keyed literal initializer | {} |", keyed.iter().filter(|f| f.keyed_init).count());
    let _ = writeln!(o, "| stored into by a non-number key | {} |", keyed.iter().filter(|f| f.keyed_stores > 0).count());
    let one_k = keyed.iter().filter(|f| f.key_kinds.len() == 1 && !f.key_kinds.contains("unknown") && !f.key_kinds.contains("mixed")).count();
    let one_kv = keyed
        .iter()
        .filter(|f| f.key_kinds.len() == 1 && f.value_kinds.len() == 1 && !f.key_kinds.iter().chain(f.value_kinds.iter()).any(|k| *k == "unknown" || *k == "mixed"))
        .count();
    let _ = writeln!(o, "| one known key kind | {one_k} |");
    let _ = writeln!(o, "| one known key kind and one known value kind | {one_kv} |");
    let mut kk: BTreeMap<String, usize> = BTreeMap::new();
    for f in &keyed {
        let k = format!("{} -> {}", f.key_kinds.iter().cloned().collect::<Vec<_>>().join("|"), f.value_kinds.iter().cloned().collect::<Vec<_>>().join("|"));
        *kk.entry(k).or_default() += 1;
    }
    let mut kkv: Vec<_> = kk.into_iter().collect();
    kkv.sort_by(|a, b| b.1.cmp(&a.1));
    let _ = writeln!(o, "\n| key -> value kinds | fields |\n|---|---:|");
    for (k, n) in kkv.iter().take(15) {
        let _ = writeln!(o, "| {k} | {n} |");
    }

    // Parameters and locals.
    let _ = writeln!(o, "\n## 5. Parameters, locals, returns\n");
    let mut pk: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for ((a, k), n) in &c.params {
        let e = pk.entry(k).or_default();
        e.0 += n;
        if *a != "generated" {
            e.1 += n;
        }
    }
    let _ = writeln!(o, "| parameters | all | hand-written (not code/engine/_generated) |\n|---|---:|---:|");
    for (k, (n, h)) in &pk {
        let _ = writeln!(o, "| {k} | {n} | {h} |");
    }
    let mut lk: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for ((a, k), n) in &c.locals {
        let e = lk.entry(k).or_default();
        e.0 += n;
        if *a != "generated" {
            e.1 += n;
        }
    }
    let _ = writeln!(o, "\n| locals (per proc, by name) | all | hand-written |\n|---|---:|---:|");
    for (k, (n, h)) in &lk {
        let _ = writeln!(o, "| {k} | {n} | {h} |");
    }
    let _ = writeln!(o, "\nProc definitions walked: {}; with an `as` return type (own or inherited declaration): {}.", c.procs_seen, c.returns_declared);
}

/// The expressions a statement holds directly, `var` values and `for (init; ; inc)` parts included.
fn stmt_all_exprs(st: &Statement) -> Vec<&Expression> {
    let mut exprs = super::ast::stmt_exprs(st);
    match st {
        Statement::Var(v) => exprs.extend(v.value.as_ref()),
        Statement::Vars(vs) => exprs.extend(vs.iter().filter_map(|v| v.value.as_ref())),
        Statement::ForLoop { init, inc, .. } => {
            for x in [init, inc].into_iter().flatten() {
                exprs.extend(stmt_all_exprs(x));
            }
        }
        _ => {}
    }
    exprs
}

/// What a condition proves about local names when it holds (`positive`) or when it fails (`!positive`):
/// `istype(x, /T)`, the `is*()` built-ins, `islist`/`isnum`/`istext`/`ispath`, joined by `&&` (holds) or `||` of negations (fails).
fn narrowings(cond: &Expression, positive: bool, out: &mut Vec<(String, St)>) {
    match cond {
        Expression::BinaryOp { op: BinaryOp::And, lhs, rhs } if positive => {
            narrowings(lhs, true, out);
            narrowings(rhs, true, out);
        }
        Expression::BinaryOp { op: BinaryOp::Or, lhs, rhs } if !positive => {
            narrowings(lhs, false, out);
            narrowings(rhs, false, out);
        }
        Expression::Base { term, follow } => {
            let nots = follow.iter().filter(|f| matches!(f.elem, Follow::Unary(UnaryOp::Not))).count();
            if nots != follow.len() {
                return;
            }
            let pos = if nots % 2 == 1 { !positive } else { positive };
            match &term.elem {
                Term::Expr(e) => narrowings(e, pos, out),
                Term::Call(name, args) if pos => {
                    let Some(Term::Ident(x)) = args.first().and_then(|a| a.as_term()) else { return };
                    let st = match (name.as_str(), args.len()) {
                        ("istype", 2) => match args[1].as_term() {
                            Some(Term::Prefab(p)) => match prefab_abs(p) {
                                Some(t) if t == "/list" => St::List(None),
                                Some(t) => St::Obj(t),
                                None => return,
                            },
                            _ => return,
                        },
                        ("ispath", 2) => St::Path,
                        // The by-name boundary's element test (`code/host/helpers/_lists.dm`): a list whose every element is the type or
                        // null. It is still the caller's list, so the by-name setter stores its `.Copy()` (`gens::var_setters`).
                        ("list_elements_are", 2) => match args[1].as_term() {
                            Some(Term::Prefab(p)) => match prefab_abs(p) {
                                Some(t) => St::List(Some(t)),
                                None => return,
                            },
                            _ => return,
                        },
                        ("ismob", 1) => St::Obj("/mob".into()),
                        ("isobj", 1) => St::Obj("/obj".into()),
                        ("isturf", 1) => St::Obj("/turf".into()),
                        ("isarea", 1) => St::Obj("/area".into()),
                        ("ismovable", 1) => St::Obj("/atom/movable".into()),
                        ("isatom", 1) | ("isloc", 1) => St::Obj("/atom".into()),
                        ("islist", 1) => St::List(None),
                        ("isnum", 1) => St::Num,
                        ("istext", 1) => St::Text,
                        ("ispath", 1) => St::Path,
                        ("isicon", 1) => St::Obj("/icon".into()),
                        _ => return,
                    };
                    out.push((x.clone(), st));
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn exits(b: &Block) -> bool {
    matches!(b.last().map(|s| &s.elem), Some(Statement::Return(_) | Statement::Continue(_) | Statement::Break(_) | Statement::Crash(_) | Statement::Throw(_) | Statement::Goto(_)))
}

/// The compound ops that keep a list the same list when it is not null: `L += x`, `L -= x`, `L |= x`, `L &= x`, `L ^= x`.
fn is_list_op(op: AssignOp) -> bool {
    matches!(op, AssignOp::AddAssign | AssignOp::SubAssign | AssignOp::BitOrAssign | AssignOp::BitAndAssign | AssignOp::BitXorAssign)
}

/// The built-ins that always return a new list.
const LIST_BUILTINS: &[&str] = &["view", "oview", "range", "orange", "hearers", "ohearers", "viewers", "oviewers", "splittext", "typesof", "flist", "params2list", "icon_states", "bounds", "obounds", "block"];

/// An expression that reads no proc and runs no code: a name, a literal, a type path, a chain of `.` field reads (DM has no field
/// accessors), `!`. Evaluating it cannot change any var.
fn quiet(e: &Expression) -> bool {
    match e {
        Expression::Base { term, follow } => {
            let t = match &term.elem {
                Term::Ident(_) | Term::Null | Term::Int(_) | Term::Float(_) | Term::String(_) | Term::Prefab(_) | Term::Resource(_) => true,
                Term::Expr(x) => quiet(x),
                _ => false,
            };
            t && follow.iter().all(|f| matches!(f.elem, Follow::Field(PropertyAccessKind::Dot, _) | Follow::Unary(UnaryOp::Not)))
        }
        _ => false,
    }
}

/// Whether `e` is always a list made right there, never null: a list literal, `new /list`, `new()` (into a list location), a
/// `.Copy()` of a receiver `copy_of_list` proves a list, a built-in (`builtin`) that makes a list, `a || <fresh>`, or a ternary of two.
/// The one definition of a fresh list: the census's stores (`ProcCx::fresh_list`, the receiver typed) and the by-name setter's null
/// refusal (`by_name::NameFacts::refuses_null`, no receiver proven) both read it.
pub(crate) fn fresh_list_expr(e: &Expression, builtin: &dyn Fn(&str) -> bool, copy_of_list: &dyn Fn(&Expression) -> bool) -> bool {
    match e {
        Expression::TernaryOp { if_, else_, .. } => fresh_list_expr(if_, builtin, copy_of_list) && fresh_list_expr(else_, builtin, copy_of_list),
        Expression::BinaryOp { op: BinaryOp::Or, rhs, .. } => fresh_list_expr(rhs, builtin, copy_of_list),
        Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
            Term::Expr(x) => fresh_list_expr(x, builtin, copy_of_list),
            Term::List(_) | Term::NewImplicit { .. } => true,
            Term::NewPrefab { prefab, .. } => prefab_abs(prefab).is_some_and(|p| p == "/list"),
            Term::Call(n, _) | Term::GlobalCall(n, _) => LIST_BUILTINS.contains(&n.as_str()) && builtin(n.as_str()),
            _ => false,
        },
        Expression::Base { term, follow } => match follow.last().map(|f| &f.elem) {
            Some(Follow::Call(PropertyAccessKind::Dot, m, _)) if m.as_str() == "Copy" => {
                copy_of_list(&Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() })
            }
            _ => false,
        },
        _ => false,
    }
}

impl<'a, 's> ProcCx<'a, 's> {
    /// [`fresh_list_expr`] with the `.Copy()` receiver typed by this proc's reads.
    pub(super) fn fresh_list(&self, e: &Expression) -> bool {
        let root = self.c.sem.objtree.root();
        fresh_list_expr(e, &|n| root.get_proc(n).is_some_and(|p| p.is_builtin()), &|recv| {
            let v = self.eval(recv);
            !v.is_empty() && v.iter().all(|s| matches!(s, St::List(_)))
        })
    }

    /// The compound list ops (`is_list_op`) of a body that run on a list known not to be null, so they keep it the same list:
    ///
    /// - right after `if (!L) { L = <fresh> }` (the `LAZYADD`/`LAZYOR` shape), when `L` and the added value are `quiet`;
    /// - first in the arm of `if (L)` (the `LAZYREMOVE` shape), with a `quiet` value;
    /// - on a declared local whose every store is a fresh list (`fresh_list`), its declaration's included: it is never null.
    pub(super) fn nonnull_list_ops(&self, code: &'a Block) -> HashSet<*const Expression> {
        let mut out = HashSet::new();
        let mut never_null: HashMap<&'a str, bool> = HashMap::new();
        let mut ops: Vec<(&'a str, *const Expression)> = Vec::new();
        self.nonnull_scan(code, &mut out, &mut never_null, &mut ops);
        for (n, p) in ops {
            if never_null.get(n).copied().unwrap_or(false) && self.locals.get(n).is_some_and(|l| !l.param && !l.redeclared && matches!(l.declared, Some(Decl::List(_) | Decl::Alist))) {
                out.insert(p);
            }
        }
        out
    }

    fn nonnull_scan(&self, b: &'a Block, out: &mut HashSet<*const Expression>, never_null: &mut HashMap<&'a str, bool>, ops: &mut Vec<(&'a str, *const Expression)>) {
        let list_op_on = |st: &'a Statement, target: &Expression| -> Option<*const Expression> {
            let Statement::Expr(x @ Expression::AssignOp { op, lhs, rhs }) = st else { return None };
            (is_list_op(*op) && **lhs == *target && quiet(rhs)).then_some(x as *const Expression)
        };
        for (i, st) in b.iter().enumerate() {
            match &st.elem {
                Statement::If { arms, else_arm } if arms.len() == 1 => {
                    let (cond, body) = &arms[0];
                    // `if (!L) { L = <fresh> }` then `L op= v`.
                    if let Expression::Base { term, follow } = &cond.elem {
                        if else_arm.is_none() && matches!(follow.last().map(|f| &f.elem), Some(Follow::Unary(UnaryOp::Not))) {
                            let target = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                            let made = matches!(&body[..], [only] if matches!(&only.elem, Statement::Expr(Expression::AssignOp { op: AssignOp::Assign, lhs, rhs }) if **lhs == target && self.fresh_list(rhs)));
                            if made && quiet(&target) {
                                if let Some(p) = b.get(i + 1).and_then(|next| list_op_on(&next.elem, &target)) {
                                    out.insert(p);
                                }
                            }
                        }
                    }
                    // `if (L) { L op= v; ... }`.
                    if quiet(&cond.elem) && !matches!(&cond.elem, Expression::Base { follow, .. } if matches!(follow.last().map(|f| &f.elem), Some(Follow::Unary(_)))) {
                        if let Some(p) = body.first().and_then(|first| list_op_on(&first.elem, &cond.elem)) {
                            out.insert(p);
                        }
                    }
                }
                _ => {}
            }
            // Declared locals that are never null.
            let mut note = |n: &'a str, ok: bool| {
                let e = never_null.entry(n).or_insert(true);
                *e &= ok;
            };
            match &st.elem {
                Statement::Var(v) => note(v.name.as_str(), v.value.as_ref().is_some_and(|x| self.fresh_list(x))),
                Statement::Vars(vs) => {
                    for v in vs.iter() {
                        note(v.name.as_str(), v.value.as_ref().is_some_and(|x| self.fresh_list(x)));
                    }
                }
                Statement::ForList(fl) => note(fl.name.as_str(), false),
                Statement::ForKeyValue(fk) => {
                    note(fk.key.as_str(), false);
                    note(fk.value.as_str(), false);
                }
                Statement::ForRange(fr) => note(fr.name.as_str(), false),
                // `for (var/list/L = x; ...)`: its declaration.
                Statement::ForLoop { init: Some(init), .. } => {
                    if let Statement::Var(v) = &**init {
                        note(v.name.as_str(), v.value.as_ref().is_some_and(|x| self.fresh_list(x)));
                    }
                }
                _ => {}
            }
            for top in stmt_all_exprs(&st.elem) {
                walk_stores(top, &mut |x| match x {
                    Expression::AssignOp { op, lhs, rhs } => {
                        if let Some(Term::Ident(n)) = lhs.as_term() {
                            match op {
                                AssignOp::Assign | AssignOp::AssignInto | AssignOp::AndAssign => note(n.as_str(), self.fresh_list(rhs)),
                                AssignOp::OrAssign => {}
                                o if is_list_op(*o) => ops.push((n.as_str(), x as *const Expression)),
                                _ => note(n.as_str(), false),
                            }
                        }
                    }
                    // `&L` hands the local to code that may store anything; `>>` stores into it.
                    Expression::Base { term, follow } if follow.iter().any(|f| matches!(f.elem, Follow::Unary(UnaryOp::Reference))) => {
                        if let Term::Ident(n) = &term.elem {
                            note(n.as_str(), false);
                        }
                    }
                    Expression::BinaryOp { op: BinaryOp::RShift, rhs, .. } => {
                        if let Some(Term::Ident(n)) = rhs.as_term() {
                            note(n.as_str(), false);
                        }
                    }
                    _ => {}
                });
            }
            for nb in super::ast::stmt_blocks(&st.elem) {
                self.nonnull_scan(nb, out, never_null, ops);
            }
        }
    }
}

/// Every statement of a block (recursively) with the `istype` narrowings in force: inside an `if (istype(x, T))` arm, and after an
/// `if (!istype(x, T)) return` (or `continue`, `break`, `CRASH`) for the rest of the block. No check is added: the test is already there.
fn walk_narrowed<'a, 's>(b: &'a Block, cx: &ProcCx<'a, 's>, f: &mut dyn FnMut(&'a Statement, u32)) {
    let depth = cx.narrow.borrow().len();
    for st in b.iter() {
        let line = st.location.line;
        f(&st.elem, line);
        match &st.elem {
            Statement::If { arms, else_arm } => {
                for (cond, block) in arms {
                    let mut n = Vec::new();
                    narrowings(&cond.elem, true, &mut n);
                    let k = cx.narrow.borrow().len();
                    cx.narrow.borrow_mut().extend(n);
                    walk_narrowed(block, cx, f);
                    cx.narrow.borrow_mut().truncate(k);
                }
                if let Some(e) = else_arm {
                    walk_narrowed(e, cx, f);
                }
                if arms.len() == 1 && else_arm.is_none() && exits(&arms[0].1) {
                    let mut n = Vec::new();
                    narrowings(&arms[0].0.elem, false, &mut n);
                    cx.narrow.borrow_mut().extend(n);
                }
            }
            other => {
                for nb in super::ast::stmt_blocks(other) {
                    walk_narrowed(nb, cx, f);
                }
            }
        }
    }
    cx.narrow.borrow_mut().truncate(depth);
}

/// Stores into typed locals made by one statement (not its nested blocks): `var/T/x = v`, `x = v`, `for (var/T/x as anything in L)`.
/// `nonnull`: the compound list ops on a list known non-null there (`ProcCx::nonnull_list_ops`).
fn local_stores_of_stmt<'a, 's>(st: &'a Statement, line: u32, cx: &ProcCx<'a, 's>, nonnull: &HashSet<*const Expression>, out: &mut Vec<(Verdict, u32, String)>) {
    let judge_into = |name: &str, e: &'a Expression, out: &mut Vec<(Verdict, u32, String)>| {
        if let Some(l) = cx.locals.get(name) {
            if l.param {
                return;
            }
            if let Some(d) = &l.declared {
                out.push((cx.c.judge(d, &cx.eval(e)), line, format!("local {name}")));
            }
        }
    };
    match st {
        Statement::Var(v) => {
            if let Some(e) = &v.value {
                judge_into(&v.name, e, out);
            }
        }
        Statement::Vars(vs) => {
            for v in vs {
                if let Some(e) = &v.value {
                    judge_into(&v.name, e, out);
                }
            }
        }
        Statement::ForList(fl) => {
            if let (Some(vt), Some(l)) = (&fl.var_type, cx.locals.get(fl.name.as_str())) {
                if l.declared.is_some() && fl.input_type.is_some_and(|i| i.contains(InputType::ANYTHING)) && !vt.type_path.is_empty() {
                    let elem = fl.in_list.as_ref().map(|il| cx.eval(il));
                    let v = match elem.as_deref() {
                        Some([St::List(Some(e))]) => cx.c.judge(l.declared.as_ref().unwrap(), &[St::Obj(e.clone())]),
                        _ => Verdict::Unproven(Reason::ListElement),
                    };
                    out.push((v, line, format!("local {} (for as anything)", fl.name.as_str())));
                }
            }
        }
        // `for (var/T k, v in L)`: the key is an element read; `for (var/n in 1 to 10)`: a number.
        Statement::ForKeyValue(fk) => {
            if cx.locals.get(fk.key.as_str()).is_some_and(|l| l.declared.is_some() && !l.param) {
                out.push((Verdict::Unproven(Reason::ListElement), line, format!("local {} (for key)", fk.key.as_str())));
            }
        }
        Statement::ForRange(fr) => {
            if let Some(d) = cx.locals.get(fr.name.as_str()).filter(|l| !l.param).and_then(|l| l.declared.as_ref()) {
                out.push((cx.c.judge(d, &[St::Num]), line, format!("local {} (for range)", fr.name.as_str())));
            }
        }
        _ => {}
    }
    for e in super::ast::stmt_exprs(st) {
        walk_stores(e, &mut |x| {
            if let Expression::AssignOp { op, lhs, rhs } = x {
                if let Some(Term::Ident(n)) = lhs.as_term() {
                    match op {
                        AssignOp::Assign => judge_into(n, rhs, out),
                        // A compound op keeps a number a number and text text (`+=`); anything else is not proven.
                        _ => {
                            if let Some(d) = cx.locals.get(n.as_str()).filter(|l| !l.param).and_then(|l| l.declared.as_ref()) {
                                let alts = cx.eval(rhs);
                                let v = match d {
                                    Decl::List(_) | Decl::Alist if is_list_op(*op) && nonnull.contains(&(x as *const Expression)) => Verdict::Proven,
                                    Decl::Num if alts.iter().all(|s| matches!(s, St::Num)) => Verdict::Proven,
                                    Decl::Text if matches!(op, AssignOp::AddAssign) && alts.iter().all(|s| matches!(s, St::Text)) => Verdict::Proven,
                                    _ => Verdict::Unproven(Reason::OperatorOnUnknown),
                                };
                                out.push((v, line, format!("local {n} (compound)")));
                            }
                        }
                    }
                }
            }
        });
    }
}

/// The `name = value` arguments of calls and list literals inside `e`: named arguments and keyed entries, not stores.
fn named_args(e: &Expression) -> HashSet<*const Expression> {
    let mut set = HashSet::new();
    let mut add = |args: &[Expression]| {
        for a in args {
            if matches!(a, Expression::AssignOp { op: AssignOp::Assign, .. }) {
                set.insert(a as *const Expression);
            }
        }
    };
    super::ast::walk_expr(e, &mut |x| {
        if let Expression::Base { term, follow } = x {
            match &term.elem {
                Term::Call(_, a) | Term::SelfCall(a) | Term::ParentCall(a) | Term::List(a) | Term::GlobalCall(_, a) => add(a),
                Term::NewImplicit { args: Some(a) } | Term::NewPrefab { args: Some(a), .. } | Term::NewMiniExpr { args: Some(a), .. } => add(a),
                Term::Input { args, .. } | Term::Locate { args, .. } => add(args),
                Term::DynamicCall(a, b) => {
                    add(a);
                    add(b);
                }
                Term::ExternalCall { args, .. } => add(args),
                Term::Prefab(_) => {}
                _ => {}
            }
            for f in follow.iter() {
                if let Follow::Call(_, _, a) = &f.elem {
                    add(a);
                }
            }
        }
    });
    set
}

/// `ast::walk_expr`, minus the named arguments and keyed list entries (which look like assignments).
fn walk_stores<'a>(e: &'a Expression, f: &mut dyn FnMut(&'a Expression)) {
    let named = named_args(e);
    super::ast::walk_expr(e, &mut |x| {
        if !named.contains(&(x as *const Expression)) {
            f(x)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_unions_become_one_of() {
        assert_eq!(decl_of_annotation("num"), Some(Decl::Num));
        assert_eq!(decl_of_annotation("text|null"), Some(Decl::Text));
        assert_eq!(decl_of_annotation("num|text"), Some(Decl::OneOf(vec![Decl::Num, Decl::Text])));
        assert_eq!(
            decl_of_annotation("path /obj/mecha|list(path /obj/mecha)"),
            Some(Decl::OneOf(vec![Decl::Untyped(Some(InitKind::Path)), Decl::List(None)]))
        );
        assert_eq!(decl_of_annotation("msg"), Some(Decl::OneOf(vec![Decl::Text, Decl::Untyped(Some(InitKind::Path))])));
        assert_eq!(decl_of_annotation("any"), Some(Decl::Untyped(None)));
        assert_eq!(decl_of_annotation("not a type ("), None);
    }

    #[test]
    fn a_union_read_is_each_kind() {
        let d = Decl::OneOf(vec![Decl::Num, Decl::List(None)]);
        assert_eq!(sts_of_decl(&d, Reason::Other), vec![St::Num, St::List(None)]);
        assert_eq!(sts_of_decl(&Decl::Text, Reason::Other), vec![St::Text]);
    }
}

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
mod field_contracts;
mod instance_flow;
mod local_types;
mod params;
mod parameter_contracts;
mod annotate_returns;
mod op_returns;
mod entry_args;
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
    decl_of_ty(&super::field_annotation::parse(text).ok()?.ty)
}

fn decl_of_ty(ty: &super::field_annotation::Ty) -> Option<Decl> {
    use super::field_annotation::Alt;
    let mut out: Vec<Decl> = Vec::new();
    for a in &ty.0 {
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
            Alt::List(..) | Alt::Tuple(..) | Alt::Record(..) | Alt::Nested(_) => Decl::List(None),
            Alt::Json => {
                for d in [Decl::Num, Decl::Text, Decl::List(None)] {
                    if !out.contains(&d) { out.push(d); }
                }
                continue;
            }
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
    unique_methods: std::cell::OnceCell<HashSet<String>>,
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
    local_contracts: Option<std::cell::RefCell<String>>,
    return_elements: Option<std::cell::RefCell<BTreeMap<dreammaker::Location, (String, bool, field_contracts::Elements)>>>,
    collection_evidence: Option<std::cell::RefCell<field_contracts::Evidence>>,
    parameter_contracts: Option<std::cell::RefCell<String>>,
    parameter_annotations: parameter_contracts::Annotations,
    result_annotations: BTreeMap<dreammaker::Location, Decl>,
    result_generics: BTreeMap<dreammaker::Location, usize>,
    result_schemas: BTreeMap<dreammaker::Location, super::field_annotation::Ty>,
    // A prefilter for alias inference. Actual evidence comes from the resolved
    // declaration location, never a same-named method on another receiver.
    collection_results: HashSet<String>,
    collection_fields: HashSet<String>,
    op_inputs: op_returns::OpInputs,
    entry_args: entry_args::EntryArgs,
    result_params: BTreeMap<dreammaker::Location, annotate_returns::Projection<usize>>,
    locals: BTreeMap<(&'static str, &'static str), usize>,
    returns_declared: usize,
    procs_seen: usize,
    schema_kinds: BTreeMap<String, usize>,
    ready_returns_receiver: bool,
    field_path_scopes: HashMap<(String, String), String>,
    refined_fields: HashSet<String>,
    list_schemas: HashMap<(String, String), super::field_annotation::Ty>,
    record_setters: HashSet<(String, String)>,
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
        Decl::Obj(p) if p == "/proc" => St::Proc,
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

pub(super) fn is_null_expr(e: &Expression) -> bool {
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
        // runtime/crates/bworld/src/ext.rs: ext_load returns a one-based handle.
        "load_ext",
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
        "generate_uuid",
    ];
    const LIST: &[&str] = &["newlist", "typesof", "splittext", "splittext_char", "flist", "icon_states", "alist", "list", "rgb2num", "get_steps_to"];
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
        "icon" => vec![St::Obj("/icon".into())],
        "file" => vec![St::Res],
        "filter" => vec![St::Obj("/dm_filter".into())],
        "sound" => vec![St::Obj("/sound".into())],
        "image" => vec![St::Obj("/image".into())],
        "matrix" => vec![St::Obj("/matrix".into())],
        "regex" => vec![St::Obj("/regex".into())],
        "text2path" => vec![St::Path, St::Null],
        // `turn(dir, angle)` of numbers is a direction; of an icon or matrix it is that object.
        "turn" if !args.is_empty() && args.iter().all(|a| matches!(a, St::Num)) => vec![St::Num],
        // RustyDream bvm/src/codec.rs: JSON scalars, arrays and maps. The
        // list element contract still has to be established by the caller.
        "json_decode" => vec![St::Num, St::Text, St::List(None), St::Null],
        "params2list" => vec![St::List(None)],
        "fcopy_rsc" => vec![St::Res, St::Null],
        "REGEX_QUOTE" | "REGEX_QUOTE_REPLACEMENT" => vec![St::Text],
        "roll" => vec![St::Num],
        "file2list" => vec![St::Unk(Reason::Decode)],
        "max" | "min" => {
            if args.iter().any(|a| matches!(a, St::List(_))) {
                vec![St::Unk(Reason::ListElement)]
            } else {
                args.to_vec()
            }
        }
        _ => vec![St::Unk(Reason::BuiltinReturn)],
    }
}

/// A null-only procedure has no non-null alternative. Native DM input
/// restrictions can express a union and must never be narrowed to its first arm.
fn return_st(rt: &ProcReturnType) -> Option<Decl> {
    match rt {
        ProcReturnType::TypePath(p) if !p.is_empty() => {
            let path = format!("/{}", p.join("/"));
            Some(if path == "/list" || path.starts_with("/list/") {
                Decl::List(path.strip_prefix("/list/").map(|r| format!("/{r}")))
            } else {
                Decl::Obj(path)
            })
        }
        ProcReturnType::InputType(it) if !it.is_empty() => {
            let mut pending = *it;
            pending.remove(InputType::NULL);
            let mut kinds = Vec::new();
            for (flag, kind) in [
                (InputType::NUM, Decl::Num),
                (InputType::TEXT, Decl::Text),
                (InputType::FILE, Decl::Untyped(Some(InitKind::Res))),
            ] {
                if pending.contains(flag) {
                    pending.remove(flag);
                    kinds.push(kind);
                }
            }
            if !pending.is_empty() {
                return None;
            }
            if kinds.len() == 1 { kinds.pop() } else { Some(Decl::OneOf(kinds)) }
        }
        _ => None,
    }
}

fn result_values(contract: &Decl) -> Vec<St> {
    let mut values = sts_of_decl(contract, Reason::UntypedProcReturn);
    values.push(St::Null);
    values
}

/// One local variable of the proc being walked.
#[derive(Clone, Default)]
struct Local<'a> {
    /// Exact AST nodes where the branch's literal index test still holds.
    tested_slots: Option<Box<HashMap<usize, Vec<St>>>>,
    // Assignment inference deliberately ignores typed locals and parameters.
    // Guard stability must nevertheless account for writes to either.
    written: bool,
    scope_annotations: Option<Box<HashMap<u32, Decl>>>,
    // Separate contracts for same-name list locals in disjoint blocks.
    collection_scopes: Option<Box<HashMap<u32, super::field_annotation::Ty>>>,
    // An explicitly annotated type path still has a static scope for initial(T.field).
    path_scope: Option<String>,
    schema: Option<super::field_annotation::Ty>,
    declared: Option<Decl>,
    param: bool,
    assigns: Vec<&'a Expression>,
    /// Filled by a `for (x in L)` loop: the element read.
    loop_elem: Option<Vec<St>>,
    // Independent untyped loop bindings can share a spelling. Keep the
    // aggregate for reads that cannot be assigned to a lexical scope.
    loop_scopes: Option<Box<HashMap<u32, Vec<St>>>>,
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
    excluded: std::cell::RefCell<Vec<(String, String)>>,
    // Unlike a temporary istype() narrowing this is the declared write domain.
    scopes: std::cell::RefCell<Vec<(String, Decl, u32)>>,
}

impl<'s> Census<'s> {
    fn lookup_var(&self, ty: &str, name: &str) -> Option<(String, Decl)> {
        let t = self.sem.ty(ty)?;
        let d = t.get_var_declaration(name)?;
        let owner = self.sem.var_owner(ty, name).unwrap_or_else(|| ty.to_string());
        // A subtype can refine an inherited nullable reference by spelling
        // the narrower contract on its null override. Preserve the base
        // contract when the receiver's static type is not refined.
        if self.strict.is_none() && self.refined_fields.contains(name) {
            let mut at = Some(t);
            while let Some(parent) = at {
                let scope = type_path(parent);
                if scope == owner { break; }
                if let Some(&idx) = self.index.get(&(scope.clone(), name.to_owned())) {
                    return Some((scope, self.fields[idx].decl.clone()));
                }
                at = parent.parent_type();
            }
        }
        // Constants are excluded from the mutable field census. Read their
        // evaluated values, including host constants such as NORTH.
        if d.var_type.flags.contains(VarTypeFlags::CONST) {
            use dreammaker::constants::Constant;
            match t.get_value(name).and_then(|v| v.constant.as_ref()) {
                Some(Constant::Float(_)) => return Some((owner, Decl::Num)),
                Some(Constant::String(_)) => return Some((owner, Decl::Text)),
                _ => {}
            }
        }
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
                if matches!(a, St::Null) {
                    continue;
                }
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
                (Decl::Obj(_) | Decl::List(_) | Decl::Alist, St::NewImplied) => Verdict::Proven,
                (Decl::Obj(t), St::Proc) if t == "/proc" => Verdict::Proven,
                (Decl::Obj(t), St::Res) if t == "/file" || t == "/icon" || t == "/sound" || t == "/image" => Verdict::Proven,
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
                (Decl::Untyped(Some(InitKind::Res)), St::Obj(path)) if path == "/file" => Verdict::Proven,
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

    /// Only the right operand can be a truthy result of A && B.
    /// This matters for conventional (guard && value) || fallback expressions.
    fn truthy_value(&self, expr: &Expression) -> Vec<St> {
        match expr {
            Expression::BinaryOp { op: BinaryOp::And, rhs, .. } => self.truthy_value(rhs),
            Expression::Base { term, follow } if follow.is_empty() => {
                if let Term::Expr(inner) = &term.elem { return self.truthy_value(inner); }
                self.eval(expr)
            }
            _ => self.eval(expr),
        }
    }

    fn eval<'e>(&self, e: &'e Expression) -> Vec<St> {
        match e {
            Expression::Base { term, follow } => {
                if let Term::Ident(name) = &term.elem {
                    if let Some(kinds) = self.locals.get(name)
                        .and_then(|local| local.tested_slots.as_ref())
                        .and_then(|slots| slots.get(&(e as *const Expression as usize))) {
                        return kinds.clone();
                    }
                }
                let mut cur = self.eval_term(&term.elem);
                let mut global = matches!(&term.elem, Term::Ident(n) if n == "global");
                let prefab = match &term.elem {
                    Term::Prefab(p) => prefab_abs(p),
                    _ => None,
                };
                for (i, f) in follow.iter().enumerate() {
                    if i == 0 {
                        if let Some(result) = self.cached_result(&term.elem, &f.elem) {
                            cur = result;
                            continue;
                        }
                    }
                    cur = match &f.elem {
                        Follow::Field(kind, name) => {
                            if matches!(kind, PropertyAccessKind::Colon | PropertyAccessKind::SafeColon) {
                                vec![St::Unk(Reason::Colon)]
                            } else if global {
                                global = false;
                                self.global_st(name.as_str())
                            } else {
                                let request = if i == 0 && matches!(name.as_str(), "request" | "answer")
                                    && matches!(&term.elem, Term::Ident(n) if self.locals.get(n.as_str()).is_some_and(|local| local.param))
                                    && matches!(&cur[..], [St::Obj(t)] if t == "/datum/act/request") {
                                    self.c.op_inputs.request_type(&self.owner_path(), &self.proc_name)
                                        .filter(|t| self.c.subtype(t, "/datum/request") == Some(true))
                                } else { None };
                                match request {
                                    Some(t) if name == "answer" => vec![St::Obj(t.into()), St::Null],
                                    Some(t) => vec![St::Obj(t.into())],
                                    None => self.field_read(&cur, name.as_str()),
                                }
                            }
                        }
                        Follow::Call(kind, name, args) => {
                            if matches!(kind, PropertyAccessKind::Colon | PropertyAccessKind::SafeColon) {
                                vec![St::Unk(Reason::Colon)]
                            } else if global {
                                global = false;
                                self.call(None, name.as_str(), args)
                            } else {
                                let step = if i == 0 && self.c.strict.is_none() && name == "step_value"
                                    && matches!(&term.elem, Term::Ident(id) if self.locals.get(id.as_str()).is_some_and(|l| l.param && !l.redeclared && !l.written && l.loop_elem.is_none())
                                        && self.owner.get().procs.get(self.proc_name.as_str()).and_then(|p| p.value.get(self.ordinal))
                                            .and_then(|v| v.parameters.first()).is_some_and(|first| first.name == id.as_str()))
                                    && matches!(&cur[..], [St::Obj(t)] if t == "/datum/act/op") {
                                    self.c.op_inputs.step_result(self,args)
                                } else {None};
                                step.unwrap_or_else(||self.method_call(&cur, name.as_str(), args))
                            }
                        }
                        Follow::Index(_, ix) => {
                            if self.c.strict.is_none() && matches!(cur.as_slice(), [St::List(None)] | [St::List(None), St::Null] | [St::Null, St::List(None)]) {
                                self.schema_element(term, follow, i).unwrap_or_else(|| self.index_read(&cur, ix))
                            } else {
                                self.index_read(&cur, ix)
                            }
                        },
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
                                // A path-annotated local has the same declaration scope
                                // for T::field as for initial(T.field).
                                let scope = prefab.as_ref().or_else(|| {
                                    let Term::Ident(id) = &term.elem else { return None };
                                    let local = self.locals.get(id.as_str())?;
                                    if local.redeclared { return None; }
                                    local.path_scope.as_ref()
                                });
                                if let Some(p) = scope {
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
                        let mut v = if *op == Or { self.truthy_value(lhs) } else { self.eval(lhs) };
                        // DM returns the short-circuit operand. Only a falsy
                        // left value escapes &&. A datum or list reference can
                        // short circuit only when null (reads omit null in
                        // some contexts), and a fresh allocation cannot.
                        if *op == And {
                            let nullable = v.iter().any(|s| matches!(s, St::Obj(_) | St::List(_) | St::Proc | St::Path | St::Res));
                            v.retain(|s| matches!(s, St::Null | St::Num | St::Text | St::Unk(_)));
                            if nullable && !v.contains(&St::Null) {
                                v.push(St::Null);
                            }
                        } else {
                            v.retain(|s| !matches!(s, St::Null));
                        }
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
                        if numeric_sum(&l, &r) {
                            vec![St::Num]
                        } else if l.contains(&St::Num) && r.contains(&St::Num)
                            && l.iter().chain(&r).all(|s| matches!(s, St::Num | St::Null)) {
                            // Either call may return null. Keep the null + null case.
                            vec![St::Num, St::Null]
                        } else if all(&l, &|s| matches!(s, St::Text)) || (all(&r, &|s| matches!(s, St::Text)) && all(&l, &|s| matches!(s, St::Text | St::Null))) {
                            vec![St::Text]
                        } else if self.list_operand(lhs, &l) {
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
                        } else if self.list_operand(lhs, &l) {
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
            Expression::TernaryOp { cond, if_, else_ } => {
                let mut yes = Vec::new();
                narrowings(cond, true, &mut yes);
                let mut v = if let Some((_, narrowed)) = yes.iter().rev().find(|(n, _)| super::ast::as_ident(if_) == Some(n.as_str())) {
                    vec![narrowed.clone()]
                } else if let Some(s) = tested_field(cond, if_) {
                    vec![s]
                } else if let Some(values) = self.guarded_tuple_column(cond, if_) {
                    values
                } else {
                    self.eval(if_)
                };
                for s in self.eval(else_) {
                    if !v.contains(&s) {
                        v.push(s);
                    }
                }
                v
            }
        }
    }

    /// A positional lookup reads a list key, even on an associative DM list.
    fn picked_values(&self, list: &Expression) -> Vec<St> {
        // Subtracting items from a literal can only remove possible keys.
        // Do not strip addition or symmetric difference, which can add keys.
        let mut source = super::ast::strip_parens(list);
        while let Expression::BinaryOp { op: BinaryOp::Sub, lhs, .. } = source {
            source = super::ast::strip_parens(lhs);
        }
        if let Some(Term::List(items)) = source.as_term() {
            let mut out = Vec::new();
            for item in items.iter() {
                let key = match item {
                    Expression::AssignOp { op: AssignOp::Assign, lhs, .. } if matches!(lhs.as_term(), Some(Term::Ident(_))) => {
                        if !out.contains(&St::Text) { out.push(St::Text); }
                        continue;
                    }
                    Expression::AssignOp { op: AssignOp::Assign, lhs, .. } => lhs.as_ref(),
                    _ => item,
                };
                for value in self.eval(key) {
                    if !out.contains(&value) { out.push(value); }
                }
            }
            return if out.is_empty() { vec![St::Null] } else { out };
        }
        // The single-list pick walks the same positions as a for-loop,
        // including the keys of an associative list and copied collections.
        if self.c.strict.is_none() {
            return local_types::iteration(self, list, false)
                .unwrap_or_else(|| vec![St::Unk(Reason::ListElement)]);
        }
        match self.eval(list).as_slice() {
            [St::List(Some(t))] | [St::List(Some(t)), St::Null] => vec![St::Obj(t.clone())],
            _ => vec![St::Unk(Reason::ListElement)],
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
            Term::SelfCall(_) | Term::ParentCall(_) if self.owner.get_proc_declaration(&self.proc_name).is_some_and(|d| self.c.result_params.contains_key(&d.location)) => {
                vec![St::Unk(Reason::UntypedParam)]
            }
            Term::SelfCall(_) | Term::ParentCall(_) => match self.owner.get_proc_declaration(&self.proc_name).and_then(|d| self.c.return_contract(d)) {
                Some(_)
                    if self.c.strict.as_ref().is_some_and(|st| match t {
                        Term::ParentCall(_) => st.parent_return_distrusted(self.c, self.owner, &self.proc_name, self.ordinal),
                        _ => st.return_distrusted(self.c, self.owner, &self.proc_name),
                    }) =>
                {
                    vec![St::Unk(Reason::Distrusted)]
                }
                Some(s) => self.strict_list(result_values(&s)),
                None => vec![St::Unk(Reason::UntypedProcReturn)],
            },
            Term::NewImplicit { .. } => vec![St::NewImplied],
            Term::NewPrefab { prefab, .. } => match prefab_abs(prefab) {
                Some(p) if p == "/list" => vec![St::List(None)],
                Some(p) => vec![St::New(p)],
                None => vec![St::Unk(Reason::NewComputed)],
            },
            Term::NewMiniExpr { expr, .. } => {
                if expr.fields.is_empty() {
                    if let Some(l) = self.locals.get(expr.ident.as_str()) {
                        if let Some(path) = instance_flow::checked_path(self, t, expr.ident.as_str()) {
                            return vec![St::New(path)];
                        }
                        if !l.redeclared && (l.assigns.is_empty() || matches!(l.declared, Some(Decl::Untyped(Some(InitKind::Path))))) {
                            if let Some(path) = &l.path_scope {
                                return vec![St::New(path.clone())];
                            }
                        }
                    } else if expr.ident.as_str() == "type" && !self.owner.is_root() {
                        return vec![St::New(self.owner_path())];
                    }
                } else if matches!(&expr.fields[..], [f] if f.ident.as_str() == "type") {
                    let recv = self.ident(expr.ident.as_str());
                    if recv.iter().any(|s| matches!(s, St::Obj(_) | St::New(_)))
                        && recv.iter().all(|s| matches!(s, St::Obj(_) | St::New(_) | St::Null)) {
                        return recv;
                    }
                }
                // A projected type path has the declared lower bound on
                // its instances, unlike an unconstrained text or path.
                if self.c.strict.is_none() {
                    let scope = |owner: &str, field: &str| {
                        let key = (self.c.sem.var_owner(owner, field)?, field.to_owned());
                        self.c.field_path_scopes.get(&key).cloned().map(St::New)
                    };
                    if expr.fields.is_empty() && !self.locals.contains_key(expr.ident.as_str()) {
                        if let Some(s) = scope(&self.owner_path(), expr.ident.as_str()) {
                            return vec![s];
                        }
                    } else if let [field] = &expr.fields[..] {
                        let recv = self.ident(expr.ident.as_str());
                        let mut out = vec![];
                        for value in recv {
                            if matches!(value, St::Null) { continue; }
                            let (St::Obj(owner) | St::New(owner)) = value else { return vec![St::Unk(Reason::NewComputed)] };
                            let Some(s) = scope(&owner, field.ident.as_str()) else { return vec![St::Unk(Reason::NewComputed)] };
                            out.push(s);
                        }
                        if !out.is_empty() { return out; }
                    }
                }
                vec![St::Unk(Reason::NewComputed)]
            }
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
                if args.len() == 1 || (args.len() == 2 && in_list.is_none()) {
                    if let Some(Term::Prefab(p)) = crate::sem::ast::strip_parens(&args[0]).as_term() {
                        if let Some(path) = prefab_abs(p) {
                            let _ = in_list;
                            return vec![St::Obj(path), St::Null];
                        }
                    }
                }
                if args.len() == 3 && in_list.is_none() {
                    return vec![St::Obj("/turf".into()), St::Null];
                }
                if let Some(container) = in_list.as_deref() {
                    let recv = self.eval(container);
                    let mut found = vec![];
                    for item in recv {
                        let ty = match item {
                            St::Obj(t) | St::New(t) if t == "/area" || t.starts_with("/area/") => "/atom".into(),
                            St::Obj(t) | St::New(t) if t == "/turf" || t.starts_with("/turf/") => "/atom/movable".into(),
                            St::List(Some(t)) => t,
                            St::Null => continue,
                            _ => return vec![St::Unk(Reason::LocateRef)],
                        };
                        found.push(St::Obj(ty));
                    }
                    if !found.is_empty() { found.push(St::Null); return found; }
                }
                vec![St::Unk(Reason::LocateRef)]
            }
            Term::Pick(p) => {
                if let [(None, list)] = &p[..] {
                    self.picked_values(list)
                } else if p.len() >= 2 {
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
            Term::DynamicCall(target, args) if target.len() == 2 && args.is_empty() => {
                // TYPE_PROC_REF can resolve a zero-argument dispatch on a known receiver.
                // Never project a computed name or an unknown receiver.
                let unknown = || vec![St::Unk(Reason::DynamicCall)];
                let Some(name) = crate::sem::cap_callbacks::proc_ref_name(&target[1]) else {
                    return unknown();
                };
                let recv = self.eval(&target[0]);
                match &recv[..] {
                    [St::Obj(path)] | [St::New(path)] => self.c.sem.ty(path)
                        .filter(|t| t.get_proc_declaration(&name).is_some())
                        .map(|t| self.resolved_call(t, &name, args))
                        .unwrap_or_else(unknown),
                    _ => unknown(),
                }
            }
            Term::DynamicCall(..) => vec![St::Unk(Reason::DynamicCall)],
            Term::ExternalCall { library: None, function, args } => self.external_result(function, args).unwrap_or_else(|| vec![St::Unk(Reason::CallExt)]),
            Term::ExternalCall { library: Some(library), function, .. } => annotate_returns::rust_g_result(library, function).unwrap_or_else(|| vec![St::Unk(Reason::CallExt)]),
        }
    }

    fn ident(&self, name: &str) -> Vec<St> {
        match name {
            "src" => {
                // A method inherited from a base type can first check its
                // receiver. A broader guard must not erase the owner type.
                if let Some((_, St::Obj(path))) = self.narrow.borrow().iter().rev().find(|(n, _)| n == name) {
                    if !self.owner.is_root() && self.c.subtype(path, &self.owner_path()) == Some(true) {
                        return vec![St::Obj(path.clone())];
                    }
                }
                return if self.owner.is_root() { vec![St::Unk(Reason::UnresolvedName)] } else { vec![St::Obj(self.owner_path())] };
            }
            "usr" => return vec![St::Obj("/mob".into())],
            "world" => return vec![St::Obj("/world".into())],
            "args" => return vec![St::List(None)],
            "." => {
                // A compound expression may read the implicit result. Every
                // assignment to it is itself checked against the contract.
                if self.c.strict.is_none() {
                    if let Some(d @ (Decl::Num | Decl::Text | Decl::List(_))) =
                        self.owner.get_proc_declaration(&self.proc_name).and_then(|d| self.c.return_contract(d))
                    {
                        return result_values(&d);
                    }
                }
                if let Some((_, st)) = self.narrow.borrow().iter().find(|(n, _)| n == ".") {
                    return vec![st.clone(), St::Null];
                }
                return vec![St::Unk(Reason::DotVar)];
            }
            _ => {}
        }
        if let Some((_, st)) = self.narrow.borrow().iter().rev().find(|(n, _)| n == name) {
            return vec![st.clone()];
        }
        if let Some(l) = self.locals.get(name) {
            if l.loop_scopes.is_some() && self.c.strict.is_none() && self.busy.borrow().is_empty() {
                if let Some(kinds) = self.scopes.borrow().iter().rev().find(|(n, _, _)| n == name)
                    .and_then(|(_, _, line)| l.iteration_at(*line))
                {
                    return kinds.to_vec();
                }
            }
            let mut values = self.local_st(name, l);
            // Facts for a direct read in a later arm cannot be used to infer
            // another local's initializer, which may precede this branch.
            if self.busy.borrow().is_empty() {
                for (_, path) in self.excluded.borrow().iter().filter(|(local, _)| local == name) {
                    values.retain(|v| !matches!(v, St::Obj(p) | St::New(p) if p == path));
                }
            }
            return values;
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
                // A turf is contained by its area, even though the common
                // atom.loc declaration must also cover movable containers.
                St::Obj(t) | St::New(t) if name == "loc" && (t == "/turf" || t.starts_with("/turf/")) => St::Obj("/area".into()),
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
                St::Path if name == "parent_type" => St::Path,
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

    // A numeric list index reads a position (the key for a DM association).
    // Only a key matching the declared domain reads the associated value.
    fn schema_element(&self, term: &dreammaker::ast::Spanned<Term>, follow: &[dreammaker::ast::Spanned<Follow>], i: usize) -> Option<Vec<St>> {
        if let (0, Term::List(entries), Follow::Index(_, ix)) = (i, &term.elem, &follow[i].elem) {
            // A numeric subscript enumerates the keys instead. Only literal
            // text keys and a text index prove a read of the associated values.
            if self.eval(ix).iter().all(|t| matches!(t, St::Text | St::Null)) {
                let mut result = vec![St::Null];
                for item in entries {
                    let Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } = item else { return None };
                    if !matches!(lhs.as_term(), Some(Term::String(_) | Term::Ident(_))) { return None; }
                    for value in self.eval(rhs) {
                        if !result.contains(&value) { result.push(value); }
                    }
                }
                return Some(result);
            }
        }
        if let (1, Term::Ident(name), Follow::Index(_, ix)) = (i, &term.elem, &follow[i].elem) {
            if matches!(&follow[0].elem, Follow::Field(_, field) if field == "args")
                && self.locals.get(name.as_str()).is_some_and(|local| local.param
                    && matches!(&self.local_st(name, local)[..], [St::Obj(t)] if t == "/datum/act/op"))
            {
                if let Some(result) = self.c.op_inputs.ui_result(&self.owner_path(), &self.proc_name, ix) {
                    return Some(result);
                }
            }
        }
        if let (0, Term::Ident(name), Follow::Index(_, ix)) = (i, &term.elem, &follow[i].elem) {
            if let Some(kind) = self.sight_head(name, ix) {
                return Some(vec![kind]);
            }
        }
        if let Some(ty) = local_types::chain_schema(self, term, &follow[..=i]) {
            return Self::schema_values(ty);
        }
        let parent = local_types::chain_schema(self, term, &follow[..i])?;
        // A computed text key can denote any declared field or the open
        // record's fallback. Numeric indices enumerate keys instead.
        if let [super::field_annotation::Alt::Record(fields)] = parent.non_null()[..] {
            let Follow::Index(_, ix) = &follow[i].elem else { return None };
            let kinds = self.eval(ix);
            if kinds.contains(&St::Text) && kinds.iter().all(|k| matches!(k, St::Text | St::Null)) {
                let mut values = local_types::union_of_values(fields.iter().map(|(_, ty)| ty))?;
                if !values.contains(&St::Null) { values.push(St::Null); }
                return Some(values);
            }
        }
        let [super::field_annotation::Alt::Nested(leaf)] = parent.non_null()[..] else {
            return None;
        };
        let mut values = Self::schema_values(leaf)?;
        values.push(St::List(None));
        Some(values)
    }

    /// A shorter tuple cannot reach L[n] in length(L) >= n ? L[n] : fallback.
    /// Require the same unmodified parameter on both sides and retain every
    /// possible value of that position across all remaining tuple variants.
    fn guarded_tuple_column(&self, cond: &Expression, arm: &Expression) -> Option<Vec<St>> {
        use super::ast::{as_ident, strip_parens};
        use super::field_annotation::Alt;
        if self.c.strict.is_some() { return None; }
        let Expression::BinaryOp { op: BinaryOp::GreaterEq, lhs, rhs } = strip_parens(cond) else { return None };
        let Term::Call(name, args) = strip_parens(lhs).as_term()? else { return None };
        if name != "length" || !self.owner.get_proc(name).or_else(|| self.c.sem.objtree.root().get_proc(name))?.is_builtin() {
            return None;
        }
        let [value] = &args[..] else { return None };
        let id = as_ident(strip_parens(value))?;
        let local = self.locals.get(id)?;
        if !local.param || local.redeclared || local.written || local.loop_elem.is_some() { return None; }
        let Term::Int(bound) = strip_parens(rhs).as_term()? else { return None };
        let Expression::Base { term, follow } = strip_parens(arm) else { return None };
        if !matches!(&term.elem, Term::Ident(n) if n == id) { return None; }
        let [step] = &follow[..] else { return None };
        let Follow::Index(_, key) = &step.elem else { return None };
        if !matches!(strip_parens(key).as_term(), Some(Term::Int(i)) if i == bound) { return None; }
        let slot = usize::try_from(*bound).ok()?.checked_sub(1)?;
        let mut result = Vec::new();
        for variant in local.schema.as_ref()?.non_null() {
            let Alt::Tuple(row) = variant else { return None };
            if let Some(column) = row.get(slot) {
                for kind in Self::schema_values(column)? {
                    if !result.contains(&kind) { result.push(kind); }
                }
            }
        }
        (!result.is_empty()).then_some(result)
    }

    fn schema_values(ty: &super::field_annotation::Ty) -> Option<Vec<St>> {
        let decl = decl_of_ty(ty)?;
        if matches!(decl, Decl::Untyped(None)) { return None; }
        let mut values = sts_of_decl(&decl, Reason::ListElement);
        if ty.nullable() || ty.0.iter().any(|a| matches!(a, super::field_annotation::Alt::Json)) {
            values.push(St::Null);
        }
        Some(values)
    }

    fn index_read(&self, recv: &[St], ix: &Expression) -> Vec<St> {
        // BVM index_value returns a one-byte string on a successful text read.
        // A string key, unlike a numeric position, is never a text subscript.
        if matches!(recv, [St::Text] | [St::Text, St::Null])
            && matches!(self.eval(ix).as_slice(), [St::Num])
        {
            return vec![St::Text];
        }
        // A `var/list/T` element read is its declared element type (DM itself types `L[i].x` by it). In the strict pass a read keeps the
        // element type only from a location whose element stores were all judged (`list_elements.rs`), and only a number index reads an
        // element: another index reads the key's association, which no rule judges.
        if let [St::List(Some(e))] | [St::List(Some(e)), St::Null] = recv {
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
                    "Copy" => r.clone(),
                    "Join" => St::Text,
                    "Find" | "Remove" | "RemoveAll" | "Cut" | "Insert" | "Swap" | "Splice" => St::Num,
                    "Add" | "Clear" => St::Null,
                    _ => St::Unk(Reason::BuiltinReturn),
                },
                St::Obj(t) | St::New(t) => {
                    if t == "/regex" && matches!(name, "Replace" | "Replace_char") {
                        return vec![St::Text];
                    }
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
        self.resolved_call(root, name, args)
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
                    // A scoped type path has no instance to read, but initial()
                    // resolves the path's field just as it does an instance's.
                    let path_scope = match prefix.as_term() {
                        Some(Term::Ident(id)) => self.locals.get(id.as_str()).and_then(|l| l.path_scope.as_ref()),
                        _ => None,
                    };
                    let recv = path_scope.map_or_else(|| self.eval(&prefix), |p| vec![St::Obj(p.clone())]);
                    let mut ds = Vec::new();
                    for r in &recv {
                        match r {
                            St::Obj(t) | St::New(t) => match self.c.lookup_var(t, n.as_str()) {
                                Some((owner, d)) => ds.push(match host_kind(&owner, n.as_str()) {
                                    Some(St::Text) => Decl::Text,
                                    Some(St::Num) => Decl::Num,
                                    Some(St::Path) => Decl::Untyped(Some(InitKind::Path)),
                                    Some(St::Obj(p)) => Decl::Obj(p),
                                    Some(St::List(e)) => Decl::List(e),
                                    _ => d,
                                }),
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
                    return self.eval(e);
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
                if t.get_proc_declaration(n).is_some_and(|d| self.c.result_params.contains_key(&d.location)) {
                    return Some(vec![St::Unk(Reason::UntypedParam)]);
                }
                let Some(contract) = t.get_proc_declaration(n).and_then(|d| self.c.return_contract(d)) else {
                    return Some(vec![St::Unk(Reason::UntypedProcReturn)]);
                };
                if self.c.strict.as_ref().is_some_and(|st| st.return_distrusted(self.c, t, n)) {
                    return Some(vec![St::Unk(Reason::Distrusted)]);
                }
                for st in self.strict_list(result_values(&contract)) {
                    if !out.contains(&st) {
                        out.push(st);
                    }
                }
            }
        }
        Some(out)
    }

    fn resolved_call(&self, t: TypeRef<'s>, name: &str, args: &[Expression]) -> Vec<St> {
        let Some(p) = t.get_proc(name) else { return vec![St::Unk(Reason::UnresolvedName)] };
        if name == "ready" && args.is_empty() && self.c.strict.is_none()
            && self.c.ready_returns_receiver && self.c.sem.is_subtype(&type_path(t), "/datum/system")
        {
            return vec![St::Obj(type_path(t))];
        }
        // STATE_PEEK reads the same field on the feature row and on its
        // prototype. A computed feature, different fallback or shadowing
        // implementation has no such guarantee.
        if name == "lazy_state_get" && p.ty().is_root() && self.c.strict.is_none()
            && self.c.sem.file_of(p.get().location) == Some("code/engine/declare/lazy_state.dm")
        {
            if let Some((owner, key)) = local_types::lazy_state_slot(args) {
                if self.c.lookup_var(&owner, key).is_some() {
                    return self.field_read(&[St::Obj(owner)], key);
                }
            }
        }
        // A single-statement getter indexing a record by an interpolated
        // integer preserves the declared type of that specific text key.
        // Check the implementation before projecting a caller's literal.
        if self.c.strict.is_none() && !t.is_root() && args.len() == 1 {
            if let Some(Term::Int(n)) = args[0].as_term() {
                if let Some(values) = self.record_getter(t, name, *n) {
                    return values;
                }
            }
        }
        if p.is_builtin() {
            match (type_path(t).as_str(), name) {
                ("/regex", "Find" | "Find_char") | ("/icon", "Width" | "Height") => return vec![St::Num],
                ("/matrix", "Add" | "Subtract" | "Multiply" | "Invert" | "Scale" | "Translate" | "Turn") => return vec![St::Obj("/matrix".into())],
                _ => {}
            }
            // Global builtins inherited by a type must see the same arguments as root calls.
            if name == "initial" {
                return args.first().map(|e| self.initial_of(e)).unwrap_or_else(|| vec![St::Unk(Reason::Other)]);
            }
            if name == "turn" && args.len() == 2 {
                let source = self.eval(&args[0]);
                if source.iter().any(|s| matches!(s, St::Obj(t) if t == "/matrix" || t == "/icon"))
                    && source.iter().all(|s| matches!(s, St::Null) || matches!(s, St::Obj(t) if t == "/matrix" || t == "/icon")) {
                    return source;
                }
            }
            if matches!(name, "max" | "min" | "turn") {
                // Recursive accumulator reads contribute no new alternatives.
                // Only syntax distinguishes min(list) from min(best, value).
                if name != "turn" && args.len() == 1 {
                    return vec![St::Unk(Reason::ListElement)];
                }
                let kinds: Vec<St> = args.iter().flat_map(|e| self.eval(e)).collect();
                return builtin_result(name, &kinds);
            }
            return builtin_result(name, &[]);
        }
        // SYSTEM_ACCESSOR emits a direct global field read. Share its
        // declaration with the expression evaluator as well as list indexing.
        if self.c.strict.is_none() && args.is_empty() && p.ty().is_root()
            && self.c.sem.file_of(p.get().location) == Some("code/engine/_generated/system_accessors.dm")
        {
            if let Some((global, key)) = annotate_returns::system_accessor(p) {
                return self.field_read(&self.global_st(global), key);
            }
        }
        // A lazy system initializes once, then returns its receiver. Keep the
        // concrete type for calls chained through ready(), provided this is
        // still the inherited implementation and only returns src.
        if name == "ready" && !t.is_root() && self.c.sem.ty("/datum/system").and_then(|s| s.get_proc(name)).is_some_and(|root| root.get().location == p.get().location) {
            if let Some(block) = &*p.get().code {
                fn returns_src(block: &Block) -> bool {
                    block.iter().all(|s| {
                        match &s.elem {
                            Statement::Return(value) => value.as_ref().and_then(super::ast::as_ident) == Some("src"),
                            _ => super::ast::stmt_blocks(&s.elem).into_iter().all(returns_src),
                        }
                    })
                }
                if matches!(block.last().map(|s| &s.elem), Some(Statement::Return(_))) && returns_src(block) {
                    return vec![St::Obj(type_path(t))];
                }
            }
        }
        // The generated make() forwards its first positional argument to make_build().
        // A VARIANT reference is text, so only narrow an actual type path here.
        if name == "make" && self.c.strict.is_none() && p.ty().is_root()
            && self.c.sem.file_of(p.get().location) == Some("code/engine/_generated/declare.dm")
            && self.c.sem.objtree.root().get_proc("make_build").is_some_and(|builder|
                self.c.sem.file_of(builder.get().location) == Some("code/engine/lifeforms/params.dm"))
        {
            if let Some(scope) = args.first().and_then(|e| instance_flow::construction_scope(self, e)) {
                return vec![St::Obj(scope), St::Null];
            }
        }
        // part_make interns by part_type and constructs exactly the requested
        // subtype on a miss. A literal path therefore gives a more specific
        // result than the common /datum/entry/part return declaration.
        if name == "part_make" && self.c.sem.file_of(p.get().location) == Some("code/engine/parts/part.dm") {
            if let Some(Term::Prefab(prefab)) = args.first().and_then(Expression::as_term) {
                if let Some(path) = prefab_abs(prefab).filter(|ty| self.c.sem.is_subtype(ty, "/datum/entry/part")) {
                    return vec![St::Obj(path)];
                }
            }
        }
        // `text2type()` (code/host/helpers/text2type.dm) is the one caller of `text2path()` and returns its result or null: a path, as
        // `text2path()` reads above (runtime/docs/typed_contracts.md section 8). DM has no `as` return that spells a path. Only the global proc has the name, so a call from a type proc's scope is it too.
        if name == "text2type" {
            return vec![St::Path, St::Null];
        }
        let Some(d) = t.get_proc_declaration(name) else { return vec![St::Unk(Reason::UntypedProcReturn)] };
        match self.c.return_contract(d) {
            Some(_) if self.c.strict.as_ref().is_some_and(|st| st.return_distrusted(self.c, t, name)) => vec![St::Unk(Reason::Distrusted)],
            Some(s) if name == "link_get" && matches!(&s, Decl::Obj(path) if path == "/datum")
                && self.c.sem.objtree.root().get_proc_declaration(name).is_some_and(|root| root.location == d.location) =>
                self.c.op_inputs.link_result(args).unwrap_or_else(|| self.at_call(d, &s, args)),
            Some(s) if matches!(name, "type_trait_of" | "type_trait_of_type")
                && self.c.sem.objtree.root().get_proc_declaration(name).is_some_and(|root| root.location == d.location)
                && matches!(&s, Decl::Obj(path) if path == "/datum/type_trait") =>
                    self.trait_result(args).unwrap_or_else(|| self.at_call(d, &s, args)),
            Some(s) if matches!(name, "read_preference" | "read_preference_raw" | "preference_or_default")
                && matches!(s,Decl::OneOf(_))
                && self.c.sem.file_of(d.location) == Some("code/content/client/preferences/_preference.dm") =>
                    self.preference_value(name,args).unwrap_or_else(||self.at_call(d, &s,args)),
            Some(s) => self.at_method(t, d, &s, args),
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
        if name == "color" && matches!(owner, "/atom" | "/image" | "/mutable_appearance" | "/appearance") {
            // A colour string or a colour-transform matrix.
            return vec![St::Text, St::List(None), St::Null];
        }
        if owner == "/world" && name == "view" {
            // A tile radius or a WIDTHxHEIGHT view rectangle.
            return vec![St::Num, St::Text];
        }
        if let Some(k) = host_kind(owner, name) {
            return vec![k];
        }
        // An explicit path annotation is a declaration, unlike a path
        // inferred only from the field's initial value.
        let annotated_path = matches!(d, Decl::Untyped(Some(InitKind::Path)))
            && self.c.index.get(&(owner.to_owned(), name.to_owned())).is_some_and(|&i| self.c.fields[i].init_decl.is_some());
        let v = if annotated_path { vec![St::Path] } else { sts_of_decl(&self.read_decl(d), reason) };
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
        ("/regex", "next" | "index") => Some(St::Num),
        ("/regex", "match") => Some(St::Text),
        ("/atom" | "/image" | "/mutable_appearance", "appearance") => Some(St::Obj("/appearance".into())),
        ("/world", "area" | "mob" | "turf") => Some(St::Path),
        ("/world", "icon_size" | "time" | "timeofday" | "realtime" | "tick_usage" | "cpu" | "map_cpu" | "tick_lag" | "fps" | "maxx" | "maxy" | "maxz") => Some(St::Num),
        ("/atom", "x" | "y" | "z" | "opacity" | "density" | "luminosity" | "invisibility" | "mouse_opacity") => Some(St::Num),
        ("/atom" | "/image" | "/mutable_appearance" | "/appearance", "dir" | "pixel_x" | "pixel_y" | "pixel_w" | "pixel_z" | "alpha" | "layer" | "plane" | "vis_flags" | "appearance_flags" | "blend_mode") => Some(St::Num),
        ("/atom" | "/image" | "/mutable_appearance" | "/appearance", "name" | "icon_state") => Some(St::Text),
        ("/client", "inactivity") => Some(St::Num),
        ("/atom", "desc" | "gender") => Some(St::Text),
        ("/matrix", "a" | "b" | "c" | "d" | "e" | "f") => Some(St::Num),
        ("/atom" | "/image" | "/mutable_appearance" | "/appearance", "maptext_width" | "maptext_height" | "maptext_x" | "maptext_y") => Some(St::Num),
        ("/mob" | "/client", "ckey" | "key") => Some(St::Text),
        ("/mob", "sight" | "see_in_dark" | "see_invisible") => Some(St::Num),
        ("/atom", "loc") => Some(St::Obj("/atom".into())),
        // The host refuses a non-atom element (an area's contents hold turfs too).
        ("/atom", "contents") => Some(St::List(Some("/atom".into()))),
        ("/mob", "client") => Some(St::Obj("/client".into())),
        ("/datum", "type" | "parent_type") => Some(St::Path),
        ("/datum", "vars") => Some(St::List(None)),
        _ => None,
    }
}

// A typed proc result includes null. DM treats null as zero on either side of a number
// (vm-semantics: coerce.null.plus). Keep null + null and overloaded additions separate.
fn numeric_sum(l: &[St], r: &[St]) -> bool {
    let numeric = |v: &[St]| !v.is_empty() && v.iter().all(|s| matches!(s, St::Num));
    (numeric(l) || numeric(r)) && !l.is_empty() && !r.is_empty() && l.iter().chain(r).all(|s| matches!(s, St::Num | St::Null))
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
    let duplicate_untyped = locals.contains_key(name) && declared.is_none();
    let duplicate_list = locals.contains_key(name) && matches!(declared, Some(Decl::List(None) | Decl::Alist));
    let differs = locals.get(name).is_some_and(|l| l.param || l.declared != declared);
    let e = locals.entry(name.to_string()).or_insert(Local { written: false, tested_slots: None, collection_scopes: None, scope_annotations: None, schema: None, path_scope: None, declared, param: false, assigns: Vec::new(), loop_elem: None, loop_scopes: None, redeclared: false });
    e.redeclared |= differs;
    if duplicate_untyped && !e.redeclared {
        e.loop_scopes.get_or_insert_with(Default::default);
    }
    if duplicate_list && !e.redeclared {
        e.collection_scopes.get_or_insert_with(Default::default);
    }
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

impl Local<'_> {
    fn record_iteration(&mut self, line: u32, declares: bool, kinds: Vec<St>) {
        if let Some(scopes) = &mut self.loop_scopes {
            if declares {
                scopes.entry(line).or_default().extend(kinds.iter().cloned());
            } else {
                // A loop reusing an existing binding can overwrite its enclosing value.
                self.loop_scopes = None;
            }
        }
        self.loop_elem.get_or_insert_with(Vec::new).extend(kinds);
    }

    fn iteration_at(&self, line: u32) -> Option<&[St]> {
        // A sibling var declaration may have an initializer. Rebinding an
        // existing name, including by reference, sets written separately.
        if self.written || self.redeclared || self.param || self.declared.is_some()
            || self.schema.is_some() {
            return None;
        }
        self.loop_scopes.as_deref()?.get(&line).map(Vec::as_slice)
    }
}

/// Second pass: assignments into untyped locals and loop variables (after every declaration is known).
fn collect_assigns<'a>(b: &'a Block, locals: &mut HashMap<String, Local<'a>>, list_elem: &dyn Fn(&'a Expression, bool) -> Vec<St>) {
    for (i, st) in b.iter().enumerate() {
        let s = &st.elem;
        if let Statement::If { arms, .. } = s {
            if let Some((name, read, kinds)) = b.get(i + 1)
                .and_then(|next| local_types::checked_append(s, &next.elem))
            {
                if let Some(local) = locals.get_mut(name).filter(|l| !l.redeclared) {
                    local.tested_slots.get_or_insert_with(Default::default)
                        .insert(read as *const Expression as usize, kinds);
                }
            }
            let mut initializer = |condition: &Expression, positive: bool, first: &Statement| {
                if let Some((name, read, kind)) = local_types::tested_initializer(condition, positive, first) {
                    if let Some(local) = locals.get_mut(name) {
                        local.tested_slots.get_or_insert_with(Default::default)
                            .insert(read as *const Expression as usize, vec![kind]);
                    }
                }
            };
            for (guard, branch) in arms {
                if let Some(first) = branch.first() {
                    initializer(&guard.elem, true, &first.elem);
                }
            }
            if matches!(s, Statement::If { else_arm: None, .. }) {
                if let ([(guard, branch)], Some(next)) = (arms.as_slice(), b.get(i + 1)) {
                    if matches!(branch.last().map(|s| &s.elem), Some(Statement::Return(_) | Statement::Crash(_) | Statement::Throw(_))) {
                        initializer(&guard.elem, false, &next.elem);
                    }
                }
            }
            for (guard, branch) in arms {
                let Some((name, read, kind)) = parameter_contracts::tested_slot(&guard.elem, branch) else { continue };
                let Some(local) = locals.get_mut(name) else { continue };
                if !local.redeclared && matches!(local.declared, Some(Decl::List(_))) {
                    local.tested_slots.get_or_insert_with(Default::default)
                        .insert(read as *const Expression as usize, vec![kind]);
                }
            }
        }
        for e in stmt_all_exprs(s) {
            walk_stores(e, &mut |x| {
                let written = match x {
                    Expression::AssignOp { lhs, .. } => super::ast::as_ident(lhs),
                    Expression::BinaryOp { op: BinaryOp::RShift, rhs, .. } => super::ast::as_ident(rhs),
                    Expression::Base { term, follow } if matches!(follow.first().map(|f| &f.elem),
                        Some(Follow::Unary(UnaryOp::Reference | UnaryOp::PreIncr | UnaryOp::PostIncr | UnaryOp::PreDecr | UnaryOp::PostDecr))) => {
                        if let Term::Ident(n) = &term.elem { Some(n.as_str()) } else { None }
                    }
                    _ => None,
                };
                if let Some(l) = written.and_then(|n| locals.get_mut(n)) {
                    l.written = true;
                }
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
                Some(l) => list_elem(l, false),
                None => vec![St::Unk(Reason::ListElement)],
            };
            if let Some(l) = locals.get_mut(name) {
                // A typed loop without `as anything` filters by istype: its variable holds the declared type, proven.
                let filtered = vt.is_some_and(|v| !v.type_path.is_empty()) && !input.is_some_and(|i| i.contains(InputType::ANYTHING));
                if !filtered && l.declared.is_none() {
                    l.record_iteration(st.location.line, vt.is_some(), elem);
                }
            }
        }
        if let Statement::ForKeyValue(fk) = s {
            for (name, associated) in [(fk.key.as_str(), false), (fk.value.as_str(), true)] {
                if let Some(l) = locals.get_mut(name).filter(|l| l.declared.is_none()) {
                    let kinds = fk.in_list.as_ref().map(|e| list_elem(e, associated))
                        .unwrap_or_else(|| vec![St::Unk(Reason::ListElement)]);
                    l.record_iteration(st.location.line, fk.var_type.is_some(), kinds);
                }
            }
        }
        if let Statement::ForRange(fr) = s {
            if let Some(l) = locals.get_mut(fr.name.as_str()) {
                l.record_iteration(st.location.line, fr.var_type.is_some(), vec![St::Num]);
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
            unique_methods: Default::default(),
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
            local_contracts: None,
            return_elements: None,
            collection_evidence: None,
            parameter_contracts: None,
            parameter_annotations: Default::default(),
            result_annotations: BTreeMap::new(),
            result_generics: BTreeMap::new(),
            result_schemas: BTreeMap::new(),
            collection_results: HashSet::new(),
            collection_fields: HashSet::new(),
            op_inputs: Default::default(),
            entry_args: Default::default(),
            result_params: BTreeMap::new(),
            locals: BTreeMap::new(),
            returns_declared: 0,
            procs_seen: 0,
            schema_kinds: BTreeMap::new(),
            ready_returns_receiver: instance_flow::ready_returns_receiver(sem),
            field_path_scopes: HashMap::new(),
            refined_fields: HashSet::new(),
            list_schemas: HashMap::new(),
            record_setters: HashSet::new(),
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

    fn return_contract(&self, decl: &dreammaker::objtree::ProcDeclaration) -> Option<Decl> {
        if decl.return_type.is_empty() {
            self.result_annotations.get(&decl.location).cloned()
        } else {
            return_st(&decl.return_type)
        }
    }

    /// Pass 1: every declared field.
    fn declare_fields(&mut self) {
        let schema = self.schema_vars();
        for (key, text) in &schema {
            if let Ok(a) = super::field_annotation::parse(text) {
                if let [super::field_annotation::Alt::Path(Some(scope))] = a.ty.non_null().as_slice() {
                    self.field_path_scopes.insert(key.clone(), scope.clone());
                }
                if a.ty.0.iter().any(|alt| matches!(alt, super::field_annotation::Alt::List(..) | super::field_annotation::Alt::Alist(..) | super::field_annotation::Alt::Tuple(..) | super::field_annotation::Alt::Record(..) | super::field_annotation::Alt::Nested(_) | super::field_annotation::Alt::Json)) {
                    self.collection_fields.insert(key.1.clone());
                    self.list_schemas.insert(key.clone(), a.ty);
                }
            }
        }
        let sem = self.sem;
        let mut fields = Vec::new();
        // iter_types() includes node zero (the global scope) exactly once.
        for t in sem.objtree.iter_types() {
            let tpath = type_path(t);
            for (name, v) in &t.get().vars {
                let annotation = schema.get(&(tpath.clone(), name.clone()));
                let Some(d) = v.declaration.as_ref().or_else(|| annotation.and_then(|_| t.get_var_declaration(name))) else {continue};
                let location = if v.declaration.is_some() { d.location } else { v.value.location };
                if location.is_builtins() {
                    continue;
                }
                let Some(file) = sem.file_of(location).map(|s| s.to_string()) else { continue };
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
                let cx = ProcCx { c: self, owner: t, proc_name: String::new(), ordinal: 0, locals: HashMap::new(), memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() };
                let alts = expr.map(|e| cx.eval(e));
                let init_none = expr.is_none();
                let init_null = expr.is_some_and(is_null_expr);
                let init_new = alts.as_ref().is_some_and(|a| a.iter().all(|s| matches!(s, St::New(_) | St::NewImplied | St::List(_))) && !a.is_empty());
                let keyed_init = expr.is_some_and(is_keyed_list_literal) || matches!(decl, Decl::Alist);
                if v.declaration.is_none() {
                    let Some(Decl::Obj(narrow)) = annotation.and_then(|a|decl_of_annotation(a)) else {continue};
                    if init_null && !flags.contains(VarTypeFlags::STATIC)
                        && super::field_annotation::refinement_allowed(sem, &tpath, name, &narrow, |scope,_| {
                            super::field_annotation::parse(schema.get(&(scope.into(),name.clone()))?).ok()
                        }) {
                        self.refined_fields.insert(name.clone());
                        decl = Decl::Obj(narrow);
                    } else { continue; }
                }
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
                    line: location.line,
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
        for t in sem.objtree.iter_types() {
            let tpath = type_path(t);
            for (name, v) in &t.get().vars {
                let location = match &v.declaration {
                    Some(d) => d.location,
                    None if v.value.expression.as_ref().is_some_and(is_null_expr) => v.value.location,
                    None => continue,
                };
                if location.is_builtins() {
                    continue;
                }
                let Some(file) = sem.file_of(location) else { continue };
                let lines = texts.entry(file.to_string()).or_insert_with(|| {
                    let text = std::fs::read_to_string(sem.root.join(file)).unwrap_or_default();
                    if text.contains("//:") { text.lines().map(str::to_string).collect() } else { Vec::new() }
                });
                if (name.starts_with("_sch_") || name.starts_with("_sc_")) && v.declaration.as_ref().and_then(|d| d.var_type.type_path.first()).is_none_or(|t| t != "list") {
                    continue;
                }
                let Some(ann) = lines.get((location.line as usize).wrapping_sub(1)).and_then(|l| super::field_annotation::annotation_text(l)) else { continue };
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
                // Icon += color blends the color into the icon. The RHS
                // isn't a replacement for the icon stored in this field.
                Decl::Obj(t) if t == "/icon" && matches!(op, AssignOp::AddAssign) && alts.iter().all(|s| matches!(s, St::Text)) => Verdict::Proven,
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
        for t in sem.objtree.iter_types() {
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
                let owner = if v.declaration.is_some() { tpath.clone() } else { self.lookup_var(&tpath, name).map(|(o,_)|o).unwrap_or_default() };
                let Some(&fi) = self.index.get(&(owner, name.clone())) else { continue };
                let cx = ProcCx { c: self, owner: t, proc_name: String::new(), ordinal: 0, locals: HashMap::new(), memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() };
                let alts = cx.eval_field_rhs(fi, expr);
                if let Some(rows) = &self.collection_evidence {
                    rows.borrow_mut().whole(&cx, fi, expr);
                }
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
        let mut parameter_lines = HashMap::new();
        // TRACKED_DATA expands in the record's own file. Judge the typed
        // field at every setter call just like an auto-generated setter.
        let mut sources = HashMap::new();
        let mut work: Vec<(TypeRef<'s>, String, usize)> = Vec::new();
        for t in sem.objtree.iter_types() {
            for (pname, tp) in &t.get().procs {
                for (i, pv) in tp.value.iter().enumerate() {
                    if pv.location.is_builtins() {
                        continue;
                    }
                    if pname.starts_with("set_") && type_path(t).starts_with("/datum/record/") {
                        if let Some(file) = sem.file_of(pv.location) {
                            let lines = sources.entry(file).or_insert_with(|| {
                                std::fs::read_to_string(sem.root.join(file)).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>()
                            });
                            if lines.get((pv.location.line as usize).wrapping_sub(1)).is_some_and(|s| s.trim_start().starts_with("TRACKED_DATA(")) {
                                self.record_setters.insert((type_path(t), pname.clone()));
                                if let Some((_, decl)) = self.lookup_var(&type_path(t), &pname[4..]) {
                                    if let [p] = pv.parameters.as_ref() {
                                        self.parameter_annotations.record_setter(p, decl);
                                    }
                                }
                            }
                        }
                    }
                    if !pv.parameters.is_empty() || pv.code.is_some() {
                        if let Some(file) = sem.file_of(pv.location) {
                            let lines = parameter_lines.entry(file).or_insert_with(|| {
                                std::fs::read_to_string(sem.root.join(file)).unwrap_or_default().lines().enumerate()
                                    .filter(|(_, s)| s.contains("/*:") || s.contains("/*returns:"))
                                    .map(|(i, s)| (i as u32 + 1, s.to_owned())).collect::<HashMap<_, _>>()
                            });
                            if !lines.is_empty() {
                                self.parameter_annotations.record(&pv.parameters, lines);
                                if let Some(decl) = &tp.declaration {
                                    if let Some((contract, param)) = lines.get(&decl.location.line).and_then(|line| annotate_returns::inline_contract(line)) {
                                        if let Some(projection) = param {
                                            if let Some(idx) = projection.bind(|name| pv.parameters.iter().position(|p| p.name == name && p.default.is_none())) {
                                                self.result_params.insert(decl.location, idx);
                                                self.result_annotations.insert(decl.location, contract);
                                            }
                                        } else {
                                            if (decl.return_type.is_empty() || matches!(return_st(&decl.return_type), Some(Decl::List(_)))) && decl.location == pv.location {
                                                if lines[&decl.location.line].split_once("/*returns:")
                                                    .and_then(|(_, tail)| tail.split_once("*/"))
                                                    .is_some_and(|(body, _)| body.trim() == "list(T)") {
                                                    if let Some(idx) = pv.parameters.iter().position(|p| {
                                                        lines.get(&p.location.line).and_then(|line| parameter_contracts::inline_annotation(line, &p.name)) == Some("list(T)")
                                                    }) {
                                                        self.result_generics.insert(decl.location, idx);
                                                    }
                                                } else if let Some(schema) = lines[&decl.location.line].split_once("/*returns:")
                                                    .and_then(|(_, tail)| tail.split_once("*/"))
                                                    .and_then(|(body, _)| super::field_annotation::parse(body.trim()).ok())
                                                    .filter(|ann| field_contracts::complete(&ann.ty)) {
                                                    if field_contracts::collection(&contract) {
                                                        self.collection_results.insert(pname.to_string());
                                                    }
                                                    self.result_schemas.insert(decl.location, schema.ty);
                                                }
                                            }
                                            self.result_annotations.insert(decl.location, contract);
                                        }
                                    }
                                }
                            }
                            if file == TRACKED_SETTERS {
                                self.record_generated_setter(t, pname, &pv.parameters);
                            }
                        }
                    }
                    work.push((t, pname.clone(), i));
                }
            }
        }
        self.parameter_annotations.inherit(sem);
        field_contracts::type_tables(self);
        if self.strict.is_none() {
            self.op_inputs = op_returns::OpInputs::gather(self, &work);
            self.entry_args = entry_args::EntryArgs::gather(self, &work);
        }
        for (t, pname, i) in work {
            let pv = &t.get().procs[&pname].value[i];
            let Some(file) = sem.file_of(pv.location).map(|s| s.to_string()) else { continue };
            if self.skip_file(&file) {
                continue;
            }
            self.procs_seen += 1;
            if let Some(rows) = &self.parameter_contracts {
                parameter_contracts::parameters(rows, t, &pname, &file, pv.location.line, &pv.parameters, &self.parameter_annotations);
            }
            let ar = area(&file);
            for p in pv.parameters.iter() {
                let k = param_kind(p, self.parameter_annotations.get(p));
                *self.params.entry((ar, k)).or_default() += 1;
            }
            let declared_ret = t.get_proc_declaration(&pname).and_then(|d| self.return_contract(d));
            if declared_ret.is_some() {
                self.returns_declared += 1;
            }
            let Some(code) = pv.code.as_ref() else { continue };
            self.walk_proc(t, &pname, i, &pv.parameters, code, &file, declared_ret, parameter_lines.get(file.as_str()));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_proc(&mut self, t: TypeRef<'s>, pname: &str, ordinal: usize, params: &[Parameter], code: &Block, file: &str, declared_ret: Option<Decl>, lines: Option<&HashMap<u32, String>>) {
        let mut locals: HashMap<String, Local<'_>> = HashMap::new();
        for p in params {
            let declared = match self.parameter_annotations.get(p) {
                Decl::Untyped(None) => None,
                d => Some(d),
            };
            let schema = lines.and_then(|l| l.get(&p.location.line))
                .and_then(|line| parameter_contracts::inline_annotation(line, &p.name))
                .and_then(parameter_contracts::schema).filter(field_contracts::complete)
                .or_else(|| self.parameter_annotations.collection(p));
            let path_scope = schema.as_ref().and_then(|ty| match ty.non_null().as_slice() {
                [super::field_annotation::Alt::Path(Some(path))] => Some(path.clone()),
                _ => None,
            });
            let schema = schema.filter(|ty| ty.0.iter().any(|alt| matches!(alt, super::field_annotation::Alt::List(..) | super::field_annotation::Alt::Alist(..) | super::field_annotation::Alt::Tuple(..) | super::field_annotation::Alt::Record(..) | super::field_annotation::Alt::Nested(_) | super::field_annotation::Alt::Json)));
            locals.insert(p.name.clone(), Local { written: false, tested_slots: None, collection_scopes: None, scope_annotations: None, schema, path_scope, declared, param: true, assigns: Vec::new(), loop_elem: None, loop_scopes: None, redeclared: false });
        }
        collect_locals(code, &mut locals);
        if let Some(lines) = lines.filter(|l| !l.is_empty()) { local_types::apply_annotations(code, lines, &mut locals); }
        // The declared locals (not parameters), for the typed-locations sidecar.
        let declared_locals: Vec<(String, Decl)> = locals.iter().filter(|(_, l)| !l.param).filter_map(|(n, l)| l.declared.clone().map(|d| (n.clone(), d))).collect();
        let redeclared: Vec<String> = locals.iter().filter(|(_, l)| l.redeclared).map(|(n, _)| n.clone()).collect();
        // Stores the walk cannot judge: into `.` other than `. = v` (judged as a return), through an unknown field, by the host (a
        // savefile `>>`, a pointer `&x`), or `x++` into a non-number.
        let generic = t.get_proc_declaration(pname).and_then(|d| self.result_params.get(&d.location)).copied();
        let mut dot_stored = false;
        let mut projection_mutated = false;
        let mut accumulator = None;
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
        let list_elem = |snapshot: &HashMap<String, Local<'_>>, l: &Expression, associated: bool| -> Vec<St> {
            let cx = ProcCx { c: this, owner: t, proc_name: pname.to_string(), ordinal, locals: snapshot.clone(), memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() };
            local_types::iteration(&cx, l, associated).unwrap_or_else(|| vec![St::Unk(Reason::ListElement)])
        };
        collect_assigns(code, &mut locals, &|l, assoc| list_elem(&snapshot, l, assoc));
        // A nested loop may index an associative table with an outer loop's
        // key. Re-evaluate using every assignment to that key, including
        // later assignments, before trusting a non-numeric index domain.
        if this.strict.is_none() && locals.values().any(|l| l.loop_elem.as_ref()
            .is_some_and(|kinds| kinds.contains(&St::Unk(Reason::ListElement)))) {
            let complete = std::mem::replace(&mut locals, snapshot.clone());
            collect_assigns(code, &mut locals, &|l, assoc| list_elem(&complete, l, assoc));
        }
        // Recompute dependent loop reads after each new collection schema.
        // Only already established source types participate in a round.
        if this.strict.is_none() && locals.values().any(|local| local_types::needs_inference(local, this)) {
            let mut template = snapshot;
            loop {
                let mut cx = ProcCx { c: this, owner: t, proc_name: pname.to_string(), ordinal, locals, memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() };
                let changed = local_types::infer(&mut cx, code);
                locals = cx.locals;
                if !changed {break;}
                for (n, l) in &locals {
                    let dst = template.get_mut(n).unwrap();
                    dst.schema.clone_from(&l.schema);
                    dst.collection_scopes.clone_from(&l.collection_scopes);
                }
                if locals.values().any(|l| l.loop_elem.is_some()) {
                    let complete = std::mem::replace(&mut locals, template.clone());
                    collect_assigns(code, &mut locals, &|l, assoc| list_elem(&complete, l, assoc));
                }
            }
        }
        let binding = generic.and_then(|projection| projection.bind(|i| params.get(i)
            .filter(|p| p.default.is_none() && locals.get(&p.name).is_some_and(|l| l.param && !l.redeclared && l.assigns.is_empty() && l.loop_elem.is_none()))
            .map(|p| p.name.as_str())));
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
            let cx = ProcCx { c: self, owner: t, proc_name: pname.to_string(), ordinal, locals, memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() };
            let mut local_judged: Vec<(Verdict, u32, String)> = Vec::new();
            let nonnull = cx.nonnull_list_ops(code);
            // Seed the same primitive-result inference available on a declared
            // proc. Every replacement and every compound update is checked.
            if declared_ret.is_none() && cx.c.strict.is_none() {
                if let Some(i) = annotate_returns::result_init(code, |_|true) {
                    if let Statement::Expr(Expression::AssignOp { rhs, .. }) = &code[i].elem {
                        let seed = cx.eval(rhs);
                        let kind = seed.iter().find(|v| matches!(v, St::Num | St::Text));
                        if let Some(kind) = kind.filter(|k|seed.iter().all(|v|matches!(v, St::Null) || v == *k)) {
                            cx.narrow.borrow_mut().push((".".into(), kind.clone()));
                            accumulator = Some(kind.clone());
                        }
                    }
                }
            }
            // Merge every override into one proposal at its declaration.
            let collection = cx.c.return_elements.as_ref()
                .zip(t.get_proc_declaration(pname))
                .filter(|(_, decl)| (matches!(declared_ret, Some(Decl::List(None) | Decl::Alist))
                    || matches!(&declared_ret, Some(Decl::OneOf(alts)) if alts.iter().any(|a| matches!(a, Decl::List(None) | Decl::Alist))))
                    && !cx.c.result_generics.contains_key(&decl.location)
                    && !decl.location.is_builtins() && !cx.c.result_schemas.contains_key(&decl.location)
                    && !cx.c.result_params.contains_key(&decl.location));
            walk_narrowed(code, &cx, &mut |st, line| {
                if let Some((rows, decl)) = collection {
                    let mut rows = rows.borrow_mut();
                    let row = rows.entry(decl.location).or_insert_with(|| (pname.to_string(), matches!(declared_ret, Some(Decl::Alist)), Default::default()));
                    let elements = &mut row.2;
                    if let Statement::Return(Some(e)) = st {
                        if super::ast::as_ident(e) != Some(".") {
                            elements.direct(&cx, e);
                        }
                    }
                    for top in stmt_all_exprs(st) {
                        walk_stores(top, &mut |e| match e {
                            Expression::AssignOp { op, lhs, rhs } if super::ast::as_ident(lhs) == Some(".") => match op {
                                AssignOp::Assign | AssignOp::AssignInto | AssignOp::OrAssign => elements.direct(&cx, rhs),
                                AssignOp::AddAssign | AssignOp::BitOrAssign | AssignOp::BitXorAssign => elements.append(&cx, rhs),
                                AssignOp::SubAssign | AssignOp::BitAndAssign => (),
                                _ => elements.unknown_source = true,
                            },
                            Expression::AssignOp { op, lhs, rhs } => {
                                if let Expression::Base { term, follow } = &**lhs {
                                    if matches!(&term.elem, Term::Ident(n) if n == ".") {
                                        match &follow[..] {
                                            [key] if matches!(op, AssignOp::Assign) => {
                                                if let Follow::Index(_, k) = &key.elem {
                                                    elements.index(&cx, k, rhs, row.1);
                                                } else { elements.unknown_source = true; }
                                            }
                                            _ => elements.unknown_source = true,
                                        }
                                    }
                                }
                            }
                            Expression::Base { term, follow } if matches!(&term.elem, Term::Ident(n) if n == ".") => {
                                if follow.iter().any(|f| matches!(&f.elem, Follow::Call(..))) {
                                    elements.unknown_source = true;
                                }
                            }
                            _ => (),
                        });
                    }
                }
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
                        // A direct parent/self pass-through adds no value to the family union.
                        // Only do this when inferring the declaration; once written, validate
                        // the call through its inherited contract like every other value.
                        if super::ast::as_ident(e) != Some(".")
                            && !(declared_ret.is_none() && matches!(e.as_term(), Some(Term::ParentCall(_) | Term::SelfCall(_))))
                        {
                            rets.push((cx.result_expr(e, binding), line));
                        }
                    }
                }
                local_stores_of_stmt(st, line, &cx, lines.and_then(|rows| rows.get(&line)).map(String::as_str), &nonnull, &mut local_judged);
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
                            if incr {
                                if matches!(accumulator, Some(St::Text)) { dot_stored = true; }
                                accumulator = Some(St::Num);
                            } else {
                                dot_stored = true;
                            }
                            return;
                        }
                        if let Some(l) = cx.locals.get(n.as_str()) {
                            if !(incr && (matches!(l.declared, Some(Decl::Num)) ||
                                (!l.param && l.declared.is_none() && local_types::single_kind(&cx.local_st(n, l)) == Some(Decl::Num)))) {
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
                        if !matches!((binding, op), (Some(annotate_returns::Projection::Element(_)), AssignOp::SubAssign))
                            && binding.is_some_and(|projection|projection.bind(|name| (name != n.as_str()).then_some(())).is_none()) {
                            // A parameter overwritten with one of the fixed
                            // alternatives remains within param(x)|... .
                            // Judge every replacement. A computed dispatch
                            // name must always remain the original value.
                            if matches!(binding, Some(annotate_returns::Projection::Param(_))) {
                                match op {
                                    AssignOp::Assign => rets.push((cx.result_expr(rhs, binding), line)),
                                    _ if is_list_op(*op) && matches!(cx.locals.get(n.as_str()).and_then(|l| l.declared.as_ref()), Some(Decl::List(_))) => {
                                        rets.push((vec![St::List(None)], line))
                                    }
                                    _ => projection_mutated = true,
                                }
                            } else {
                                projection_mutated = true;
                            }
                        }
                        // The return value: a bare `return` and the end of the proc return what `. = v` stored, so each is judged as a
                        // return; a compound op keeps a number a number and text text.
                        if n.as_str() == "." {
                            let v = cx.eval(rhs);
                            match op {
                                AssignOp::Assign if declared_ret.is_none() && matches!(rhs.as_term(), Some(Term::ParentCall(_) | Term::SelfCall(_))) => {}
                                AssignOp::Assign | AssignOp::AssignInto => rets.push((if binding.is_some() { cx.result_expr(rhs, binding) } else { v }, line)),
                                op if is_list_op(*op) && nonnull.contains(&(e as *const Expression)) => rets.push((vec![St::List(None)], line)),
                                _ if v.contains(&St::Num) && v.iter().all(|s| matches!(s, St::Num | St::Null)) => {
                                    if matches!(accumulator, Some(St::Text)) { dot_stored = true; }
                                    accumulator = Some(St::Num);
                                }
                                AssignOp::AddAssign if v.contains(&St::Text) && v.iter().all(|s| matches!(s, St::Text | St::Null)) => {
                                    if matches!(accumulator, Some(St::Num)) { dot_stored = true; }
                                    accumulator = Some(St::Text);
                                }
                                _ => dot_stored = true,
                            }
                        }
                    }
                    let target = cx.store_target(lhs);
                    if let Some(rows) = &cx.c.collection_evidence {
                        // Generated setters forward an argument. Use the value at its
                        // calling site, not the forwarding formal, as source evidence.
                        if !matches!(file, BYNAME_SETTERS | TRACKED_SETTERS | "code/engine/_generated/tracked_lists.dm") {
                            rows.borrow_mut().assignment(&cx, &target, *op, lhs, rhs);
                        }
                    }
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
                // walk_expr visits the inner call separately from its parentheses.
                if matches!(e.as_term(), Some(Term::Expr(_))) { return; }
                if let Some((pt, pn, args)) = cx.call_target(e) {
                    if let Some(p) = pt.get_proc(&pn) {
                        let params = &p.get().parameters;
                        if args.iter().any(|a| matches!(a.as_term(), Some(Term::Call(n, _)) if n.as_str() == "arglist")) {
                            args_judged.push((Verdict::NoContract, line, "arglist".into()));
                        } else {
                            if cx.c.sem.file_of(p.get().location) == Some("code/engine/_generated/tracked_lists.dm") {
                                if let Some(rows) = &cx.c.collection_evidence {
                                    rows.borrow_mut().mutation(&cx, &type_path(pt), &pn, args);
                                }
                            }
                            let setter_field = if cx.c.sem.file_of(p.get().location) == Some(TRACKED_SETTERS)
                                || cx.c.record_setters.contains(&(type_path(pt), pn.clone())) {
                                pn.strip_prefix("set_").and_then(|v| cx.field_index(&type_path(pt), v))
                            } else {
                                None
                            };
                            if let (Some(fi), Some(a)) = (setter_field, args.first()) {
                                if !matches!(file, BYNAME_SETTERS | TRACKED_SETTERS | "code/engine/_generated/tracked_lists.dm") {
                                    if let Some(rows) = &cx.c.collection_evidence {
                                        rows.borrow_mut().whole(&cx, fi, a);
                                    }
                                }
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
                                    _ => (params.get(ai).or_else(|| params.last().filter(|p| p.name == "...")), a),
                                };
                                let Some(param) = param else { continue };
                                let actual = if ai == 0 {
                                    parameter_contracts::guarded_first(&cx, top, e, value)
                                } else { None }.unwrap_or_else(|| cx.eval(value));
                                if let Some(rows) = &cx.c.parameter_contracts {
                                    parameter_contracts::call(&cx, rows, cx.c.sem.file_of(p.get().location).unwrap_or_default(), p.get().location.line,
                                        param, &actual, file, line, value);
                                }
                                if let Some(v) = cx.c.parameter_annotations.bound_argument(&cx, param, args, value) {
                                    args_judged.push((v, line, format!("{}/proc/{}({})", type_path(pt), pn, param.name)));
                                    continue;
                                }
                                let d = if let Some((formal, index, owner)) = cx.c.parameter_annotations.field_value(param, cx.c.sem.file_of(p.get().location).unwrap_or_default()) {
                                    let owner = if owner.is_empty() { type_path(pt) } else { owner.clone() };
                                    parameter_contracts::field_name(args, formal, *index)
                                        .and_then(|key| cx.c.lookup_var(&owner, key))
                                        .map_or(Decl::Untyped(None), |(_, decl)| decl)
                                } else {
                                    cx.c.parameter_annotations.get(param)
                                };
                                if let Decl::Untyped(None) = d {
                                    args_judged.push((Verdict::NoContract, line, String::new()));
                                    continue;
                                }
                                args_judged.push((cx.c.judge(&d, &actual), line, format!("{}/proc/{}({})", type_path(pt), pn, param.name)));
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
            if let Some(rows) = &cx.c.local_contracts {
                local_types::collect(&cx, code, file, &host_locals, rows);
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
                    if file == BYNAME_SETTERS || file == TRACKED_SETTERS
                        || (pname.strip_prefix("set_") == Some(self.fields[fi].name.as_str())
                            && self.record_setters.contains(&(type_path(t), pname.to_string()))) {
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
        if let Some(kind) = accumulator {
            // Adding text also preserves an existing list. Keep that alternative
            // in rets so a text-only or list-only contract still fails.
            dot_stored |= rets.iter().any(|(v, _)| v.iter().any(|s| {
                s != &kind && !matches!(s, St::Null)
                    && !(kind == St::Text && matches!(s, St::List(_)))
            }));
            rets.push((vec![kind], 0));
        }
        if generic.is_some() && (projection_mutated || binding.is_none() || binding.is_some_and(|proj| proj.bind(|n| (!host_locals.iter().any(|x| x == n)).then_some(())).is_none())) {
            rets.push((vec![St::Unk(Reason::UntypedParam)], 0));
        }
        if declared_ret.is_none() {
            let mut all: Vec<St> = Vec::new();
            let mut known = !dot_stored;
            let mut why = dot_stored.then(|| (0, "stores into `.`".to_string()));
            for (alts, line) in &rets {
                for a in alts {
                    if matches!(a, St::Unk(_) | St::NewImplied) {
                        known = false;
                        why.get_or_insert_with(|| (*line, format!("{a:?}")));
                    }
                    if !all.contains(a) {
                        all.push(a.clone());
                    }
                }
            }
            let facts = self.proc_facts.entry((type_path(t), pname.to_string(), ordinal)).or_default();
            facts.inferred = known.then_some(all);
            facts.ret_why = why;
        }
        if let Some(d) = declared_ret {
            let mut ok = !dot_stored;
            let mut why = dot_stored.then(|| (0, "stores into `.`".to_string()));
            for (alts, line) in rets {
                let v = self.judge(&d, &alts);
                ok &= v == Verdict::Proven;
                if v != Verdict::Proven && why.is_none() {
                    why = Some((line, format!("[{alts:?} into {d:?}] {}", verdict_label(v))));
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
    let cx = ProcCx { c, owner: t, proc_name: String::new(), ordinal: 0, locals: HashMap::new(), memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() };
    cx.eval(e)
}

fn param_kind(p: &Parameter, decl: Decl) -> &'static str {
    match decl {
        Decl::Obj(_) => "path type",
        Decl::List(None) | Decl::Alist => "list",
        Decl::List(Some(_)) => "list/T",
        Decl::Num => "as num",
        Decl::Text => "as text",
        Decl::OneOf(_) => "union",
        Decl::Untyped(Some(_)) => "annotated kind",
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
    let require_all = args.iter().any(|a| a == "--require-contracts");
    let require_locals = require_all || args.iter().any(|a| a == "--require-local-contracts");
    if flag("--locals").is_some() || require_locals {
        c.local_contracts = Some(Default::default());
    }
    if flag("--parameters").is_some() {
        c.parameter_contracts = Some(Default::default());
    }
    let return_path = flag("--return-collections");
    let require_returns = require_all || args.iter().any(|a| a == "--require-return-contracts");
    if return_path.is_some() || require_returns {
        c.return_elements = Some(Default::default());
    }
    let contracts = flag("--field-contracts");
    let require_contracts = require_all || args.iter().any(|a| a == "--require-field-contracts");
    if contracts.is_some() || require_contracts {
        c.collection_evidence = Some(Default::default());
    }
    let t = std::time::Instant::now();
    c.declare_fields();
    c.type_body_stores();
    c.proc_stores();
    c.settle_list_ops();
    eprintln!("census: {:.2?}, {} fields, {} procs, {} judged sites", t.elapsed(), c.fields.len(), c.procs_seen, c.sites.len());
    let mut field_failure = false;
    if let Some(rows) = c.return_elements.take() {
        let mut report = String::new();
        for (loc, (name, alist, elements)) in rows.into_inner() {
            let Some(file) = c.sem.file_of(loc) else { continue };
            if file.contains("_generated/") || file.starts_with("code/__defines/verdigris/") || file.starts_with("code/tests/") { continue; }
            let suggestion = elements.candidate(alist).unwrap_or_default();
            report.push_str(&format!("{file}:{}\t{name}\t{suggestion}\n", loc.line));
        }
        eprintln!("return collections: {} incomplete declarations", report.lines().count());
        if let Some(path) = return_path {
            if let Err(e) = std::fs::write(path, &report) {
                eprintln!("return collections: {e}");
                return ExitCode::FAILURE;
            }
        }
        if require_returns && !report.is_empty() {
            eprint!("{report}");
            field_failure = true;
        }
    }
    if let Some(rows) = c.collection_evidence.take() {
        let (report, missing) = rows.into_inner().report(&c);
        if let Some(path) = contracts {
            if let Err(e) = std::fs::write(path, &report) {
                eprintln!("field contracts: {e}");
                return ExitCode::FAILURE;
            }
        }
        eprintln!("field contracts: {missing} incomplete declarations");
        if require_contracts && missing != 0 {
            eprint!("{report}");
            field_failure = true;
        }
    }
    let parameter_failure = (require_all || args.iter().any(|a| a == "--require-parameter-contracts")) && parameter_contracts::check(&c) != 0;
    let return_failure = require_returns
        && annotate_returns::check(&c, c.with_tests) != ExitCode::SUCCESS;
    let local_failure = require_locals && local_types::check(&c) != 0;
    if let (Some(path), Some(rows)) = (flag("--locals"), c.local_contracts.take()) {
        if let Err(e) = std::fs::write(path, rows.into_inner()) {
            eprintln!("local contracts: {e}");
            return ExitCode::FAILURE;
        }
    }
    if let (Some(path), Some(rows)) = (flag("--parameters"), c.parameter_contracts.take()) {
        if let Err(e) = std::fs::write(path, rows.into_inner()) {
            eprintln!("parameter contracts: {e}");
            return ExitCode::FAILURE;
        }
    }
    let mut o = String::new();
    report(&c, examples, &mut o);
    print!("{o}");
    if let Some(p) = flag("--fields") {
        let mut s = String::from("owner\tname\tfile\tscope\tshape\tstores\tproven\trefused\tunproven\tnull_default\tnull_stored\tkinds\tdecl\tline\n");
        for f in &c.fields {
            let n = |pred: &dyn Fn(&Verdict) -> bool| f.verdicts.iter().filter(|(v, _)| pred(v)).map(|(_, n)| n).sum::<usize>();
            let _ = writeln!(
                s,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}",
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
                f.kinds.iter().cloned().collect::<Vec<_>>().join("|"),
                f.decl, f.line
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
    if local_failure || parameter_failure || field_failure || return_failure { ExitCode::FAILURE } else { ExitCode::SUCCESS }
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
    // stmt_exprs already includes both single and grouped var initializers.
    let mut exprs = super::ast::stmt_exprs(st);
    if let Statement::ForLoop { init, inc, .. } = st {
        for x in [init, inc].into_iter().flatten() {
            exprs.extend(stmt_all_exprs(x));
        }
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
                        ("isfile", 1) => St::Obj("/file".into()),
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

impl ProcCx<'_, '_> {
    // No intervening writes between the lazy-list guard and its operation.
    // A call must resolve to the host builtin, never a user override.
    fn quiet(&self, e: &Expression) -> bool {
        match e {
            Expression::Base { term, follow } => {
                let ok = match &term.elem {
                    Term::Ident(_) | Term::Null | Term::Int(_) | Term::Float(_) | Term::String(_) | Term::Prefab(_) | Term::Resource(_) => true,
                    Term::Expr(x) => self.quiet(x),
                    Term::List(items) => items.iter().all(|x| match x {
                        Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => self.quiet(lhs) && self.quiet(rhs),
                        _ => self.quiet(x),
                    }),
                    Term::InterpString(_, parts) => parts.iter().all(|(x, _)| x.as_ref().is_none_or(|v| self.quiet(v))),
                    Term::Call(name, args) => matches!(name.as_str(), "islist" | "length" | "round" | "num2text" | "text2num" | "splittext" | "copytext")
                        && self.owner.get_proc(name).or_else(|| self.c.sem.objtree.root().get_proc(name)).is_some_and(|p| p.is_builtin())
                        && args.iter().all(|v| self.quiet(v)),
                    _ => false,
                };
                ok && follow.iter().enumerate().all(|(i, f)| match &f.elem {
                    Follow::Field(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, _) | Follow::Unary(UnaryOp::Not | UnaryOp::Neg | UnaryOp::BitNot) => true,
                    Follow::Index(_, ix) => self.quiet(ix) && self.eval(&Expression::Base {
                        term: term.clone(), follow: follow[..i].to_vec().into_boxed_slice()
                    }).iter().all(|v| matches!(v, St::List(_) | St::Text)),
                    _ => false,
                })
            }
            Expression::TernaryOp { cond, if_, else_ } => self.quiet(cond) && self.quiet(if_) && self.quiet(else_),
            Expression::BinaryOp { op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod | BinaryOp::And | BinaryOp::Or, lhs, rhs } =>
                self.quiet(lhs) && self.quiet(rhs) && self.eval(lhs).iter().all(|v| matches!(v, St::Num | St::Text | St::Null)),
            _ => false,
        }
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

    fn list_operand(&self, expr: &Expression, values: &[St]) -> bool {
        values.iter().any(|s| matches!(s, St::List(_)))
            && values.iter().all(|s| matches!(s, St::List(_) | St::Null))
            && (!values.contains(&St::Null) || self.result_list(expr))
    }

    /// A bare parent call is non-null only if the actual definition it
    /// invokes returns a constructed list on every exit.
    fn result_list(&self, e: &Expression) -> bool {
        if let Expression::TernaryOp { if_, else_, .. } = e {
            return self.result_list(if_) && self.result_list(else_);
        }
        if let Expression::BinaryOp { op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::BitOr | BinaryOp::BitAnd | BinaryOp::BitXor, lhs, .. } = e {
            return self.result_list(lhs);
        }
        if let Some((target, name, _)) = self.call_target(e).filter(|_| matches!(e.as_term(), Some(Term::Call(..)))) {
            // Check actual bodies, never a nullable list declaration.
            if target.get_proc(&name).is_some_and(|p| annotate_returns::fixed_dispatch(self.c, p)
                && annotate_returns::always_list(self.c, p, 1)) {
                return true;
            }
        }
        if !matches!(e.as_term(), Some(Term::ParentCall(_))) {
            return self.fresh_list(e);
        }
        let Some(mut here) = self.owner.get_proc(&self.proc_name) else { return false };
        while here.index() > self.ordinal {
            let Some(previous) = here.parent_proc() else { return false };
            here = previous;
        }
        here.parent_proc().is_some_and(|p| annotate_returns::always_list(self.c, p, 1))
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
        self.nonnull_scan(code, &mut out, &mut never_null, &mut ops, false);
        for (n, p) in ops {
            let list = n == "."
                || self.locals.get(n).is_some_and(|l| !l.param && !l.redeclared && matches!(l.declared, Some(Decl::List(_) | Decl::Alist)));
            if never_null.get(n).copied().unwrap_or(false) && list {
                out.insert(p);
            }
        }
        out
    }

    fn nonnull_scan(&self, b: &'a Block, out: &mut HashSet<*const Expression>, never_null: &mut HashMap<&'a str, bool>, ops: &mut Vec<(&'a str, *const Expression)>, inherited_list: bool) {
        // A fresh result initialized inside an arm dominates later statements
        // in this arm and its children, never siblings or the continuation.
        // All replacements still have to be non-null lists across the body.
        // Earlier arms may have initialized and used their own result before
        // returning. Each preceding operation is judged separately. Any goto,
        // invalid replacement or address escape invalidates never_null below.
        let init = b.iter().position(|s| matches!(&s.elem,
            Statement::Expr(Expression::AssignOp { op: AssignOp::Assign, lhs, .. })
                if super::ast::as_ident(lhs) == Some(".")));
        let list_op_on = |st: &'a Statement, target: &Expression| -> Option<*const Expression> {
            let Statement::Expr(x @ Expression::AssignOp { op, lhs, rhs }) = st else { return None };
            if !is_list_op(*op) || **lhs != *target { return None; }
            // Unlike a field, the implicit result lives only in this call frame.
            // A call on the right cannot rebind it. Reject expressions mentioning
            // the result itself, including a nested assignment to it.
            if super::ast::as_ident(target) == Some(".") {
                let mut mentions_result = false;
                super::ast::walk_expr(rhs, &mut |e| {
                    mentions_result |= super::ast::as_ident(e) == Some(".");
                });
                if !mentions_result { return Some(x as *const Expression); }
            }
            self.quiet(rhs).then_some(x as *const Expression)
        };
        for (i, st) in b.iter().enumerate() {
            let result_ready = inherited_list || init.is_some_and(|at| at < i);
            match &st.elem {
                Statement::Goto(_) => { never_null.insert(".", false); }
                Statement::If { arms, else_arm } if arms.len() == 1 => {
                    let (cond, body) = &arms[0];
                    // `if (!L) { L = <fresh> }` then `L op= v`.
                    if let Expression::Base { term, follow } = &cond.elem {
                        if else_arm.is_none() && matches!(follow.last().map(|f| &f.elem), Some(Follow::Unary(UnaryOp::Not))) {
                            let target = Expression::Base { term: term.clone(), follow: follow[..follow.len() - 1].to_vec().into_boxed_slice() };
                            let made = matches!(&body[..], [only] if matches!(&only.elem, Statement::Expr(Expression::AssignOp { op: AssignOp::Assign, lhs, rhs }) if **lhs == target && self.fresh_list(rhs)));
                            if made && self.quiet(&target) {
                                if let Some(p) = b.get(i + 1).and_then(|next| list_op_on(&next.elem, &target)) {
                                    if super::ast::as_ident(&target) == Some(".") {
                                        ops.push((".", p));
                                    } else {
                                        out.insert(p);
                                    }
                                }
                            }
                        }
                    }
                    // `if (L) { L op= v; ... }`.
                    if self.quiet(&cond.elem) && !matches!(&cond.elem, Expression::Base { follow, .. } if matches!(follow.last().map(|f| &f.elem), Some(Follow::Unary(_)))) {
                        if let Some(p) = body.first().and_then(|first| list_op_on(&first.elem, &cond.elem)) {
                            // A truthy implicit result can also be text or a number.
                            // Require list replacements throughout before treating it as a list.
                            if super::ast::as_ident(&cond.elem) == Some(".") {
                                ops.push((".", p));
                            } else {
                                out.insert(p);
                            }
                        }
                    }
                }
                _ => {}
            }
            // Declared locals that are never null.
            // A helper returning a list on every exit is also non-null.
            // Analyze its body only for relevant locals, and only for the
            // source census. Runtime trust still uses the strict pass.
            let list_value = |name: &str, expr: &Expression| {
                self.fresh_list(expr) || (self.c.strict.is_none()
                    && self.locals.get(name).is_some_and(|l| matches!(l.declared, Some(Decl::List(_))))
                    && self.result_list(expr))
            };
            let mut note = |n: &'a str, ok: bool| {
                let e = never_null.entry(n).or_insert(true);
                *e &= ok;
            };
            match &st.elem {
                Statement::Var(v) => note(v.name.as_str(), v.value.as_ref().is_some_and(|x| list_value(v.name.as_str(), x))),
                Statement::Vars(vs) => {
                    for v in vs.iter() {
                        note(v.name.as_str(), v.value.as_ref().is_some_and(|x| list_value(v.name.as_str(), x)));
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
                        note(v.name.as_str(), v.value.as_ref().is_some_and(|x| list_value(v.name.as_str(), x)));
                    }
                }
                _ => {}
            }
            for top in stmt_all_exprs(&st.elem) {
                walk_stores(top, &mut |x| match x {
                    Expression::AssignOp { op, lhs, rhs } => {
                        if let Some(Term::Ident(n)) = lhs.as_term() {
                            match op {
                                AssignOp::Assign if n.as_str() == "." => note(".", self.result_list(rhs)),
                                AssignOp::Assign | AssignOp::AssignInto | AssignOp::AndAssign => note(n.as_str(), list_value(n.as_str(), rhs)),
                                AssignOp::OrAssign if n.as_str() == "." => note(".", self.result_list(rhs)),
                                AssignOp::OrAssign => {}
                                o if is_list_op(*o) => {
                                    if n.as_str() != "." || result_ready {
                                        ops.push((n.as_str(), x as *const Expression));
                                    }
                                }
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
                self.nonnull_scan(nb, out, never_null, ops, result_ready);
            }
        }
    }
}

/// A returning primitive guard eliminates one arm of a parameter union.
/// Only unchanged parameters can carry that information beyond the if.
fn after_guard(cx: &ProcCx<'_, '_>, cond: &Expression, out: &mut Vec<(String, St)>) {
    // An early exit on !key rules out null, but does not by itself
    // establish a type. Only a single stable binding with exactly one
    // possible non-null kind can be narrowed by this test.
    if let Expression::Base { term, follow } = cond {
        if let Term::Ident(name) = &term.elem {
            if follow.len() == 1 && matches!(follow[0].elem, Follow::Unary(UnaryOp::Not)) {
                if let Some(local) = cx.locals.get(name.as_str()) {
                    if !local.param && !local.redeclared && local.assigns.len() == 1 && local.loop_elem.is_none() {
                        let mut values = cx.local_st(name, local);
                        if values.contains(&St::Null) {
                            values.retain(|s| !matches!(s, St::Null));
                            if matches!(values.as_slice(), [St::Text | St::Num | St::Path]) {
                                out.push((name.clone(), values.remove(0)));
                            }
                        }
                    }
                }
            }
        }
    }
    let Some(Term::Call(test, args)) = cond.as_term() else { return };
    let [arg] = &args[..] else { return };
    let Some(name) = super::ast::as_ident(arg) else { return };
    let Some(l) = cx.locals.get(name) else { return };
    if !l.param || l.written || !l.assigns.is_empty() || l.redeclared || l.loop_elem.is_some() {
        return;
    }
    let kind = match test.as_str() {
        "isnum" => St::Num,
        "istext" => St::Text,
        _ => return,
    };
    let Some(d @ Decl::OneOf(_)) = &l.declared else { return };
    let values = sts_of_decl(d, Reason::UntypedParam);
    if let [a, b] = values.as_slice() {
        if a == &kind || b == &kind {
            out.push((name.to_string(), if a == &kind { b.clone() } else { a.clone() }));
        }
    }
}

/// On the selected arm of "istype(obj.field, /T) ? obj.field : ...",
/// the last test is also valid for the same side-effect-free field chain.
fn tested_field(cond: &Expression, result: &Expression) -> Option<St> {
    match cond {
        Expression::BinaryOp { op: BinaryOp::And, rhs, .. } => tested_field(rhs, result),
        _ => match cond.as_term()? {
            Term::Call(test, args) if test == "istype" && args.len() == 2 && &args[0] == result => {
                let Expression::Base { term, follow } = result else { return None };
                if !matches!(term.elem, Term::Ident(_)) || !follow.iter().all(|f| matches!(f.elem, Follow::Field(..))) {
                    return None;
                }
                let Term::Prefab(p) = args[1].as_term()? else { return None };
                prefab_abs(p).map(St::Obj)
            }
            Term::Expr(inner) => tested_field(inner, result),
            _ => None,
        }
    }
}

/// Every statement of a block (recursively) with the `istype` narrowings in force: inside an `if (istype(x, T))` arm, and after an
/// `if (!istype(x, T)) return` (or `continue`, `break`, `CRASH`) for the rest of the block. No check is added: the test is already there.
fn walk_narrowed<'a, 's>(b: &'a Block, cx: &ProcCx<'a, 's>, f: &mut dyn FnMut(&'a Statement, u32)) {
    let depth = cx.narrow.borrow().len();
    let excluded_depth = cx.excluded.borrow().len();
    let lexical_depth = cx.scopes.borrow().len();
    for st in b.iter() {
        let line = st.location.line;
        let loop_scope = local_types::enter_scope(cx, &st.elem, line);
        f(&st.elem, line);
        match &st.elem {
            Statement::If { arms, else_arm } => {
                let previous = cx.excluded.borrow().len();
                for (cond, block) in arms {
                    let mut n = Vec::new();
                    narrowings(&cond.elem, true, &mut n);
                    let k = cx.narrow.borrow().len();
                    cx.narrow.borrow_mut().extend(n);
                    walk_narrowed(block, cx, f);
                    cx.narrow.borrow_mut().truncate(k);
                    // On a failed istype(x, /T), a subsequent else-if or else
                    // cannot read an instance of exactly T. Keep paths and
                    // other types, and never apply this to a mutable binding.
                    if let Some(Term::Call(test, args)) = cond.elem.as_term() {
                        if test == "istype" && args.len() == 2 {
                            if let (Some(x), Some(Term::Prefab(p))) = (super::ast::as_ident(&args[0]), args[1].as_term()) {
                                if let (Some(local), Some(path)) = (cx.locals.get(x), prefab_abs(p)) {
                                    if !local.written && !local.redeclared && local.loop_elem.is_none()
                                        && local.assigns.len() == usize::from(!local.param)
                                    {
                                        cx.excluded.borrow_mut().push((x.to_string(), path));
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(e) = else_arm {
                    let k = cx.narrow.borrow().len();
                    if arms.len() == 1 {
                        narrowings(&arms[0].0.elem, false, &mut cx.narrow.borrow_mut());
                    }
                    walk_narrowed(e, cx, f);
                    cx.narrow.borrow_mut().truncate(k);
                }
                if arms.len() == 1 && else_arm.is_none() && exits(&arms[0].1) {
                    // Only the failed test can reach the next statement.
                    // Keep its exact class exclusion until this block ends.
                    let mut n = Vec::new();
                    narrowings(&arms[0].0.elem, false, &mut n);
                    after_guard(cx, &arms[0].0.elem, &mut n);
                    cx.narrow.borrow_mut().extend(n);
                } else {
                    cx.excluded.borrow_mut().truncate(previous);
                }
            }
            Statement::TryCatch { try_block, catch_params, catch_block } => {
                walk_narrowed(try_block, cx, f);
                // Catch bindings belong only to the handler, even if an outer
                // local has the same spelling or another catch reuses it.
                let k = cx.narrow.borrow().len();
                for param in catch_params.iter() {
                    let Some((name, prefix)) = param.split_last() else { continue };
                    let ty = if prefix.first().is_some_and(|s| s.as_str() == "var") { &prefix[1..] } else { prefix };
                    if !ty.is_empty() {
                        cx.narrow.borrow_mut().push((name.to_string(), St::Obj(format!("/{}", ty.join("/")))));
                    }
                }
                walk_narrowed(catch_block, cx, f);
                cx.narrow.borrow_mut().truncate(k);
            }
            other => {
                for nb in super::ast::stmt_blocks(other) {
                    walk_narrowed(nb, cx, f);
                }
            }
        }
        if let Some((n, lexical)) = loop_scope {
            cx.narrow.borrow_mut().truncate(n);
            cx.scopes.borrow_mut().truncate(lexical);
        }
    }
    cx.narrow.borrow_mut().truncate(depth);
    cx.excluded.borrow_mut().truncate(excluded_depth);
    cx.scopes.borrow_mut().truncate(lexical_depth);
}

/// Stores into typed locals made by one statement (not its nested blocks): `var/T/x = v`, `x = v`, `for (var/T/x as anything in L)`.
/// `nonnull`: the compound list ops on a list known non-null there (`ProcCx::nonnull_list_ops`).
fn local_stores_of_stmt<'a, 's>(st: &'a Statement, line: u32, cx: &ProcCx<'a, 's>, source: Option<&str>, nonnull: &HashSet<*const Expression>, out: &mut Vec<(Verdict, u32, String)>) {
    // A store on the declaration line is scoped to that variable. A separate
    // block's local with the same spelling must not supply its contract.
    let target_decl = |name: &str, vt: Option<&VarType>| -> Option<Decl> {
        let l = cx.locals.get(name)?;
        if let Some(vt) = vt.filter(|_| l.redeclared) {
            if let Some(d) = source.and_then(|line| parameter_contracts::inline_decl(line, name)) { return Some(d); }
            return match decl_of_vartype(vt, vt.input_type) {
                Decl::Untyped(None) => None,
                d => Some(d),
            };
        }
        if l.redeclared && cx.c.strict.is_none() {
            return cx.scopes.borrow().iter().rev().find(|(n, _, _)| n == name)
                .and_then(|(_, d, _)| (!matches!(d, Decl::Untyped(None))).then(|| d.clone()));
        }
        if l.param { return None; }
        l.declared.clone()
    };
    let judge_into = |name: &str, vt: Option<&VarType>, e: &'a Expression, out: &mut Vec<(Verdict, u32, String)>| {
        if let Some(d) = target_decl(name, vt) {
            let mut verdict = cx.c.judge(&d, &cx.eval(e));
            if verdict != Verdict::Proven && vt.is_some() && cx.c.strict.is_none() {
                if let Some(kinds) = cx.locals.get(name)
                    .and_then(|local| local.tested_slots.as_ref())
                    .and_then(|slots| slots.get(&(e as *const Expression as usize))) {
                    if cx.c.judge(&d, kinds) == Verdict::Proven {
                        verdict = Verdict::Proven;
                    }
                }
            }
            out.push((verdict, line, format!("local {name}")));
        }
    };
    match st {
        Statement::Var(v) => {
            if let Some(e) = &v.value {
                judge_into(&v.name, Some(&v.var_type), e, out);
            }
        }
        Statement::Vars(vs) => {
            for v in vs {
                if let Some(e) = &v.value {
                    judge_into(&v.name, Some(&v.var_type), e, out);
                }
            }
        }
        Statement::ForList(fl) => {
            if let Some(vt) = &fl.var_type {
                // A comment-only type never adds a runtime filter. Judge
                // its element source just like an explicit "as anything".
                let unfiltered = vt.type_path.is_empty() || fl.input_type.is_some_and(|i| i.contains(InputType::ANYTHING));
                if let Some(decl) = target_decl(fl.name.as_str(), Some(vt)).filter(|_| unfiltered) {
                    let v = fl.in_list.as_ref().and_then(|il| local_types::iteration(cx, il, false))
                        .map(|el| cx.c.judge(&decl, &el))
                        .unwrap_or(Verdict::Unproven(Reason::ListElement));
                    out.push((v, line, format!("local {} (for as anything)", fl.name.as_str())));
                }
            }
        }
        // `for (var/T k, v in L)`: the key is an element read; `for (var/n in 1 to 10)`: a number.
        Statement::ForKeyValue(fk) => {
            for (name, associated) in [(fk.key.as_str(), false), (fk.value.as_str(), true)] {
                if let Some(d) = target_decl(name, None).as_ref() {
                    let v = fk.in_list.as_ref().and_then(|il| local_types::iteration(cx, il, associated))
                        .map(|el| cx.c.judge(d, &el)).unwrap_or(Verdict::Unproven(Reason::ListElement));
                    out.push((v, line, format!("local {name} (for key/value)")));
                }
            }
        }
        Statement::ForRange(fr) => {
            if let Some(d) = target_decl(fr.name.as_str(), None).as_ref() {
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
                        AssignOp::Assign | AssignOp::OrAssign | AssignOp::AndAssign => judge_into(n, None, rhs, out),
                        // A compound op keeps a number a number and text text (`+=`); anything else is not proven.
                        _ => {
                            if let Some(d) = target_decl(n.as_str(), None).as_ref() {
                                let alts = cx.eval(rhs);
                                let v = match d {
                                    Decl::List(_) | Decl::Alist if is_list_op(*op)
                                        && (nonnull.contains(&(x as *const Expression)) || local_types::list_ready(cx, n, x)) => Verdict::Proven,
                                    // Subtracting a value from a proven list only removes slots.
                                    // For unions, both the branch type and the unchanged
                                    // non-null list proof must hold at the compound write.
                                    Decl::OneOf(ds) if *op == AssignOp::SubAssign
                                        && ds.iter().any(|d| matches!(d, Decl::List(_)))
                                        && matches!(cx.eval(lhs).as_slice(), [St::List(_)])
                                        && local_types::list_ready(cx, n, x) => Verdict::Proven,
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
    fn nullable_clock_plus_duration_is_numeric() {
        let clock = [St::Num, St::Null];
        assert!(numeric_sum(&clock, &[St::Num]));
        assert!(numeric_sum(&clock, &builtin_result("max", &[St::Num, St::Num])));
        assert!(!numeric_sum(&clock, &builtin_result("min", &[St::Num, St::Text])));
        assert!(numeric_sum(&[St::Num], &clock));
        assert!(!numeric_sum(&clock, &clock));
        assert!(!numeric_sum(&[St::Text], &[St::Num]));
        assert!(!numeric_sum(&[St::Unk(Reason::Other)], &[St::Num]));
        assert!(!numeric_sum(&[], &[St::Num]));
    }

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

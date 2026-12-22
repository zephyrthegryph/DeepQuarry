//! Bind an op callback to the named inputs of the op which registers it.
//! Only literal op keys, takes() names and literal with= packages contribute.
//! Do not infer through opaque argument packages or conflicting call sites.
use super::{Census, Decl, Local, ProcCx, St, TypeRef};
use crate::sem::ast::{as_call, as_ident, strip_parens, walk_block};
use dreammaker::ast::{Expression, Term};
use std::collections::{HashMap, HashSet};

type Steps = HashMap<String, Option<Question>>;

/// Two unrelated classes can register unrelated callbacks with the same
/// spelling. A descendant can inherit an op or chain to a parent's handler,
/// so both directions of that relationship still contribute evidence.
fn reaches_callback(registered: TypeRef<'_>, implementation: TypeRef<'_>, name: &str) -> Option<bool> {
    if registered.is_root() || implementation.is_root() {
        return None;
    }
    let target = registered.get_proc(name)?;
    Some(target.ty().get().path == implementation.get().path
        || registered.is_subtype_of(implementation.get())
        || implementation.is_subtype_of(registered.get()))
}

#[derive(Default)]
pub(super) struct OpInputs {
    ui_bindings: HashMap<String, HashMap<String, HashMap<String, St>>>,
    step_bindings: HashMap<String, Vec<(String, Option<Steps>)>>,
    inputs: HashMap<String, HashMap<String, Vec<St>>>,
    links: HashMap<String, HashSet<String>>,
    requests: HashMap<String, Option<(String, String)>>,
    opaque: HashSet<String>,
    bindings: HashMap<String, Vec<(String, HashSet<String>)>>,
}

fn literal(e: &Expression) -> Option<&str> {
    match strip_parens(e).as_term()? {
        Term::String(s) => Some(s),
        _ => None,
    }
}

// Match the expansion of LINK_END(type, key), taking only constant endpoints.
// A key shared between declarations projects all possible opposite-end types.
fn link_end(e: &Expression) -> Option<(String, &str)> {
    let Term::InterpString(prefix, parts) = strip_parens(e).as_term()? else { return None };
    let [(Some(t), sep), (Some(k), tail)] = &parts[..] else { return None };
    if !prefix.is_empty() || &**sep != "::" || !tail.is_empty() {return None;}
    let Term::Prefab(path) = strip_parens(t).as_term()? else {return None};
    Some((super::prefab_abs(path)?, literal(k)?))
}

/// Read callbacks from the declarative op parts that actually run with
/// the same /datum/act/op. Do not walk arbitrary expressions, where a
/// PROC_REF may name a nested operation with an unrelated argument bag.
fn input_handlers(e: &Expression, names: &mut HashSet<String>) {
    use crate::sem::cap_callbacks::proc_ref_name;
    let Some((part, args)) = as_call(strip_parens(e)) else { return };
    for (index, arg) in args.iter().enumerate() {
        let (key, value) = match arg {
            Expression::AssignOp { lhs, rhs, .. } => (as_ident(lhs), rhs.as_ref()),
            _ => (None, arg),
        };
        match (part, index, key) {
            ("then" | "on_interrupt" | "proc_value", 0, None)
            | ("then" | "on_interrupt" | "proc_value", _, Some("handler"))
            | ("wait" | "req" | "req_answer", 0, None)
            | ("wait", _, Some("after_step" | "t"))
            | ("req", _, Some("what"))
            | ("req_answer", _, Some("check")) => {
                if let Some(name) = proc_ref_name(value) {
                    names.insert(name);
                }
            }
            ("wait", 2, None)
            | ("wait", _, Some("repeats"))
            | ("needs" | "when" | "all_of" | "any_of" | "not", _, _) => {
                input_handlers(value, names);
            }
            ("wait", 3, None) => {
                if let Some(name) = proc_ref_name(value) {
                    names.insert(name);
                }
            }
            _ => {}
        }
    }
}


/// Bind a literal step only if *every* registration of this handler
/// supplies compatible evidence. Missing steps, dynamic names and computed
/// defaults keep the declared step_value result. An optional question can
/// supply its declared default without invoking the normalizer.
#[derive(Clone, Debug)]
struct Question {
    path: String,
    default: Option<St>,
    choices: Option<Vec<St>>,
    uses_initial_choices: bool,
}
fn scalar(e: &Expression) -> Option<St> {
    match strip_parens(e).as_term()? {
        Term::String(_) | Term::InterpString(..) => Some(St::Text),
        Term::Int(_) | Term::Float(_) => Some(St::Num),
        Term::Null => Some(St::Null),
        Term::Prefab(p) => super::prefab_abs(p)
            .filter(|path| !path.contains("/proc/") && !path.contains("/verb/"))
            .map(|_| St::Path),
        _ => None,
    }
}
fn question(args: &[Expression]) -> Option<(String, Option<Question>)> {
    let mut supplied = HashMap::new();
    let mut named = false;
    for (i, e) in args.iter().enumerate() {
        let (name, value) = match e {
            Expression::AssignOp { lhs, rhs, .. } => {
                named = true;
                (as_ident(lhs)?, rhs.as_ref())
            }
            _ if !named => (
                *[
                    "request_type",
                    "fields",
                    "step",
                    "resume",
                    "keeps",
                    "when",
                    "ends_on_no",
                    "repeats",
                    "answerer",
                    "keeps_answer",
                    "answerer_bound",
                    "optional",
                    "default",
                    "when_proc",
                ]
                .get(i)?,
                e,
            ),
            _ => return None,
        };
        if matches!(as_call(value), Some(("arglist", _))) || supplied.insert(name, value).is_some()
        {
            return None;
        }
    }
    let step = match supplied.get("step") {
        None => "answer",
        Some(v) if matches!(v.as_term(), Some(Term::Null)) => "answer",
        Some(v) => literal(v)?,
    };
    let choices = || {
        let Term::List(fields) = supplied.get("fields")?.as_term()? else {
            return None;
        };
        let mut out = None;
        for field in fields {
            let Expression::AssignOp { lhs, rhs, .. } = field else {
                return None;
            };
            let key = literal(lhs).or_else(|| as_ident(lhs))?;
            if key != "choices" {
                continue;
            }
            if out.is_some() {
                return None;
            }
            let Term::List(items) = rhs.as_term()? else {
                return None;
            };
            if items.is_empty()
                || (items.len() == 2 && matches!(literal(&items[0]), Some("computed" | "arg_of")))
            {
                return None;
            }
            let mut values = Vec::new();
            for item in items {
                let val = scalar(item)?;
                if !values.contains(&val) {
                    values.push(val);
                }
            }
            out = Some(values);
        }
        out
    };
    let source = || {
        let Term::Prefab(path) = supplied.get("request_type")?.as_term()? else {
            return None;
        };
        let default = match supplied.get("default") {
            Some(v) => Some(scalar(v)?),
            None => None,
        };
        Some(Question {
            path: super::prefab_abs(path)?,
            default,
            choices: choices(),
            uses_initial_choices: match supplied.get("fields") {
                None => true,
                Some(fields) => {
                    matches!(fields.as_term(), Some(Term::List(items)) if items.iter().all(|item| {
                        matches!(item, Expression::AssignOp{lhs,..} if literal(lhs).or_else(||as_ident(lhs)).is_some_and(|key|key != "choices"))
                    }))
                }
            },
        })
    };
    Some((
        if step.is_empty() { "answer" } else { step }.to_owned(),
        source(),
    ))
}

impl Question {
    fn accepted(&self, c: &Census<'_>) -> Option<Vec<St>> {
        let t = c.sem.ty(&self.path)?;
        let actual = |method: &str, owner: &str, file: &str| {
            let implementation = t.get_proc(method)?;
            if c.sem.file_of(implementation.get().location) != Some(file)
                || c.sem.ty(owner)?.get_proc(method)?.get().location
                    != implementation.get().location
            {
                return None;
            }
            Some(())
        };
        const PROMPTS: &str = "code/engine/parts/prompts.dm";
        const KINDS: &str = "code/library/prompts/kinds.dm";
        // request_submit normalizes the value, then applies refusal.
        // Only use the audited implementation, never a subtype override.
        let base = [
            "/datum/prompt/text",
            "/datum/prompt/color",
            "/datum/prompt/number",
            "/datum/prompt/yes_no",
            "/datum/prompt/choice",
        ]
        .into_iter()
        .find(|base| c.sem.is_subtype(&self.path, base))?;
        let mut values = match base {
            "/datum/prompt/choice" => {
                actual("refusal", base, KINDS)?;
                actual("begin", base, KINDS)?;
                actual("prepare", "/datum/prompt", PROMPTS)?;
                if self.uses_initial_choices {
                    let initial = t.get().vars.get("choices")?.value.expression.as_ref()?;
                    let Term::List(items) = initial.as_term()? else {
                        return None;
                    };
                    if items.is_empty() {
                        return None;
                    }
                    items.iter().map(scalar).collect::<Option<Vec<_>>>()?
                } else {
                    self.choices.clone()?
                }
            }
            _ => {
                actual(
                    "normalize",
                    base,
                    if base.ends_with("/color") {
                        KINDS
                    } else {
                        PROMPTS
                    },
                )?;
                vec![if base.ends_with("/text") || base.ends_with("/color") {
                    St::Text
                } else {
                    St::Num
                }]
            }
        };
        if let Some(value) = &self.default {
            values.push(value.clone());
        }
        Some(values)
    }
}

impl OpInputs {
    // Only project keys checked by every UI binding for this callback.
    // A non-UI registration, opaque binding or conflicting schema forfeits
    // the projection. Optional arguments can always be null.
    fn register_ui(&mut self, owner: &str, args: &[Expression]) {
        use crate::sem::cap_callbacks::proc_ref_name;
        let mut handlers = HashSet::new();
        let mut schema = None;
        let mut opaque = false;
        for part in args.iter().skip(1) {
            input_handlers(part, &mut handlers);
            match as_call(strip_parens(part)) {
                Some(("asks", prompt)) => {
                    for arg in prompt {
                        let Expression::AssignOp {lhs, rhs, ..} = arg else {continue};
                        match as_ident(lhs) {
                            Some("when_proc") => {
                                if let Some(handler) = proc_ref_name(rhs) {handlers.insert(handler);}
                            }
                            Some("fields") => {
                                let Some(Term::List(fields)) = strip_parens(rhs).as_term() else {continue};
                                for field in fields {
                                    let Expression::AssignOp {rhs, ..} = field else {continue};
                                    if let Some(("computed", [handler])) = as_call(strip_parens(rhs)) {
                                        if let Some(name) = proc_ref_name(handler) {handlers.insert(name);}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Some(("ui_act", parts)) if schema.is_none() => {
                    let mut values = HashMap::new();
                    for (i, field) in parts.iter().enumerate() {
                        if i == 0 && literal(field).is_some() {continue;}
                        let Some(("arg", spec)) = as_call(strip_parens(field)) else {opaque=true;continue};
                        let Some(key) = spec.first().and_then(literal) else {opaque=true;continue};
                        if values.contains_key(key) {opaque=true;continue;}
                        let kind = match spec.get(1).and_then(|e| as_call(strip_parens(e))) {
                            Some(("schema_text", _)) => St::Text,
                            Some(("num" | "bool", _)) => St::Num,
                            _ => continue,
                        };
                        values.insert(key.to_owned(), kind);
                    }
                    schema = Some(values);
                }
                Some(("then" | "needs" | "wait" | "on_interrupt" | "when" | "confirms", _)) => {}
                _ => opaque=true,
            }
        }
        if handlers.is_empty() {return;}
        let values = schema.filter(|_| !opaque).unwrap_or_default();
        let bindings = self.ui_bindings.entry(owner.into()).or_default();
        for handler in handlers {
            bindings.entry(handler).and_modify(|old| old.retain(|k,v| values.get(k)==Some(v)))
                .or_insert_with(|| values.clone());
        }
    }

    pub(super) fn ui_result(&self, owner: &str, handler: &str, key: &Expression) -> Option<Vec<St>> {
        let kind = self.ui_bindings.get(owner)?.get(handler)?.get(literal(key)?)?;
        Some(vec![kind.clone(), St::Null])
    }

    fn register_steps(&mut self, owner: &str, args: &[Expression]) {
        let mut questions = Some(HashMap::new());
        let mut names = HashSet::new();
        for part in args.iter().skip(1) {
            input_handlers(part, &mut names);
            if let Some(steps) = &mut questions {
                match as_call(strip_parens(part)) {
                    Some(("asks", prompt)) => match question(prompt) {
                        Some((step, definition)) => {
                            if steps.insert(step.clone(), definition).is_some() {
                                steps.insert(step, None);
                            }
                        }
                        None => questions = None,
                    },
                    Some(("confirms", _)) => {
                        steps.insert("confirm".to_string(), None);
                    }
                    Some(("arglist" | "part_make", _)) => questions = None,
                    _ => {}
                }
            }
        }
        for name in names {
            self.step_bindings
                .entry(name)
                .or_default()
                .push((owner.to_owned(), questions.clone()));
        }
    }

    pub(super) fn step_result(&self, cx: &ProcCx<'_, '_>, args: &[Expression]) -> Option<Vec<St>> {
        let [arg] = args else { return None };
        let step = literal(arg)?;
        let mut result = vec![St::Null];
        let mut found = false;
        for (owner, steps) in self.step_bindings.get(&cx.proc_name)? {
            if !reaches_callback(cx.c.sem.ty(owner)?, cx.owner, &cx.proc_name)? {
                continue;
            }
            found = true;
            for candidate in steps.as_ref()?.get(step)?.as_ref()?.accepted(cx.c)? {
                if !result.contains(&candidate) {
                    result.push(candidate);
                }
            }
        }
        found.then_some(result)
    }

    pub(super) fn link_result(&self, args: &[Expression]) -> Option<Vec<St>> {
        let [_, key] = args else {return None};
        let values = self.links.get(literal(key)?)?;
        let mut out = vec![St::Null];
        out.extend(values.iter().cloned().map(St::Obj));
        Some(out)
    }

    pub(super) fn gather<'s>(c: &Census<'s>, work: &[(TypeRef<'s>, String, usize)]) -> Self {
        let mut table = Self::default();
        for (t, name, ordinal) in work {
            let pv = &t.get().procs[name].value[*ordinal];
            let Some(block) = &*pv.code else { continue };
            let mut cx = None;
            walk_block(block, &mut |e, _| {
                let Some((proc, args)) = as_call(e) else { return };
                match proc {
                    "request_open" if args.len() >= 2 => {
                        table.request(&super::type_path(*t), args);
                    }
                    "op" => {
                        table.register(args);
                        table.register_ui(&super::type_path(*t), args);
                        table.register_steps(&super::type_path(*t),args);
                    }
                    "links" if args.len() >= 2 => {
                        if let (Some((a, ak)), Some((b, bk))) = (link_end(&args[0]), link_end(&args[1])) {
                            table.links.entry(ak.to_string()).or_default().insert(b);
                            table.links.entry(bk.to_string()).or_default().insert(a);
                        }
                    }
                    "perform_op" => {
                        let Some(op) = args.get(2).and_then(literal) else { return };
                        let supplied = args.iter().enumerate().find_map(|(i, arg)| match arg {
                            Expression::AssignOp { lhs, rhs, .. } => (as_ident(lhs) == Some("with")).then_some(&**rhs),
                            _ => (i == 7).then_some(arg),
                        });
                        let Some(package) = supplied else { return };
                        let Some(Term::List(entries)) = strip_parens(package).as_term() else {
                            table.opaque.insert(op.to_owned());
                            return;
                        };
                        let context = cx.get_or_insert_with(|| {
                            let mut locals = HashMap::new();
                            for p in &pv.parameters {
                                let declared = match c.parameter_annotations.get(p) {
                                    Decl::Untyped(None) => None,
                                    d => Some(d),
                                };
                                locals.insert(p.name.clone(), Local { declared, param: true, ..Default::default() });
                            }
                            super::collect_locals(block, &mut locals);
                            super::collect_assigns(block, &mut locals, &|_, _| vec![St::Unk(super::Reason::ListElement)]);
                            ProcCx { c, owner: *t, proc_name: name.clone(), ordinal: *ordinal, locals, memo: Default::default(), busy: Default::default(), narrow: Default::default(), excluded: Default::default(), scopes: Default::default() }
                        });
                        for entry in entries {
                            let Expression::AssignOp { lhs, rhs, .. } = entry else {
                                table.opaque.insert(op.to_owned());
                                return;
                            };
                            let Some(key) = literal(lhs).or_else(|| as_ident(lhs)) else {
                                table.opaque.insert(op.to_owned());
                                return;
                            };
                            let union = table.inputs.entry(op.to_owned()).or_default().entry(key.to_owned()).or_default();
                            for value in context.eval(rhs) {
                                if !union.contains(&value) { union.push(value); }
                            }
                        }
                    }
                    _ => {}
                }
            });
        }
        table
    }

    // open_request expands to request_open(request_new(src, T)?.request_set(...), handler).
    // The kernel supplies the same R as A.request and, on success, A.answer.
    // A shared callback, unknown producer or different receiver loses this refinement.
    fn request(&mut self, owner: &str, args: &[Expression]) {
        let Some(handler) = crate::sem::cap_callbacks::proc_ref_name(&args[1]) else { return };
        let source = (|| {
            let Expression::Base { term, follow } = strip_parens(&args[0]) else { return None };
            let Term::Call(name, make) = &term.elem else { return None };
            if name != "request_new" || make.len() != 2 || as_ident(&make[0]) != Some("src") {
                return None;
            }
            if !follow.is_empty() && !(follow.len() == 1 &&
                matches!(&follow[0].elem, dreammaker::ast::Follow::Call(_, n, _) if n == "request_set")) {
                return None;
            }
            let Term::Prefab(path) = strip_parens(&make[1]).as_term()? else { return None };
            Some((owner.to_owned(), super::prefab_abs(path)?))
        })();
        self.requests.entry(handler).and_modify(|x| {
            if *x != source { *x = None; }
        }).or_insert(source);
    }

    pub(super) fn request_type(&self, owner: &str, handler: &str) -> Option<&str> {
        let (source, ty) = self.requests.get(handler)?.as_ref()?;
        (source == owner).then_some(ty.as_str())
    }

    fn register(&mut self, args: &[Expression]) {
        let mut takes = HashSet::new();
        let mut handlers = HashSet::new();
        for part in args.iter().skip(1) {
            if let Some(("takes", keys)) = as_call(strip_parens(part)) {
                takes.extend(keys.iter().filter_map(literal).map(str::to_owned));
            } else {
                input_handlers(part, &mut handlers);
            }
        }
        let op = args.first().and_then(literal).unwrap_or_default();
        if op.is_empty() {
            self.opaque.insert(op.to_owned());
        }
        for name in handlers {
            self.bindings.entry(name).or_default().push((op.to_owned(), takes.clone()));
        }
    }

    pub(super) fn get(&self, handler: &str, key: &Expression) -> Option<Vec<St>> {
        let key = literal(key)?;
        let mut out = vec![St::Null];
        for (op, takes) in self.bindings.get(handler)? {
            if !takes.contains(key) || self.opaque.contains(op) { return None; }
            for value in self.inputs.get(op)?.get(key)? {
                if !out.contains(value) { out.push(value.clone()); }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &[u8]) -> Expression {
        let context = Default::default();
        let lexer = dreammaker::lexer::Lexer::new(&context, Default::default(), text);
        dreammaker::parser::parse_expression(&context, Default::default(), lexer).unwrap()
    }

    #[test]
    fn ui_schema_requires_unambiguous_handler_and_literal_key() {
        let mut table = OpInputs::default();
        let op = parsed(br#"op("pick",ui_act("pick",arg("key",schema_text(64))),asks(/datum/prompt,fields=list("value"=computed(nameof(/datum/proc/lookup)))),then(nameof(/datum/proc/set_value)))"#);
        table.register_ui("/datum/a", as_call(&op).unwrap().1);
        let key = parsed(br#""key""#);
        for handler in ["lookup","set_value"] {
            assert_eq!(table.ui_result("/datum/a", handler, &key), Some(vec![St::Text, St::Null]));
            assert!(table.ui_result("/datum/b", handler, &key).is_none());
            assert!(table.ui_result("/datum/a", handler, &parsed(b"k")).is_none());
        }
        let other = parsed(br#"op("other",then(nameof(/datum/proc/set_value)))"#);
        table.register_ui("/datum/a", as_call(&other).unwrap().1);
        assert!(table.ui_result("/datum/a","set_value",&key).is_none());
    }

    #[test]
    fn callback_dispatch_observes_inheritance_and_disjoint_owners() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/dispatch.dm";
        let source = concat!(
            "/datum/a/proc/done(A, id)\n    return 1\n",
            "/datum/a/inherited\n",
            "/datum/a/changed/done(A, id)\n    return ..()\n",
            "/datum/b/proc/done(A)\n    return 2\n",
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = crate::sem::Sem::build(root.path(), &tree).unwrap();
        let base = sem.ty("/datum/a").unwrap();
        let child = sem.ty("/datum/a/changed").unwrap();
        assert_eq!(reaches_callback(sem.ty("/datum/a/inherited").unwrap(), base, "done"), Some(true));
        assert_eq!(reaches_callback(child, base, "done"), Some(true));
        assert_eq!(reaches_callback(base, child, "done"), Some(true));
        assert_eq!(reaches_callback(sem.ty("/datum/b").unwrap(), base, "done"), Some(false));
        assert_eq!(reaches_callback(base, child, "unknown"), None);
    }

    #[test]
    fn step_contracts_reject_dynamic_names_defaults_and_choice_sources() {
        let read = |input: &[u8]| {
            let e = parsed(input);
            question(as_call(&e).unwrap().1)
        };
        assert!(read(br#"asks(/datum/prompt/text, step = key)"#).is_none());
        assert!(
            read(br#"asks(/datum/prompt/text, step = "name", default = computed(x))"#)
                .unwrap()
                .1
                .is_none()
        );
        let (key,prompt)=read(br#"asks(/datum/prompt/choice, fields = list("choices" = list("a","b")), step = "mode")"#).unwrap();
        assert_eq!(key, "mode");
        assert_eq!(prompt.unwrap().choices, Some(vec![St::Text]));
        let (_, prompt) = read(
            br#"asks(/datum/prompt/choice, fields = list("choices" = list("computed","handler")))"#,
        )
        .unwrap();
        assert!(prompt.unwrap().choices.is_none());
    }

    #[test]
    fn request_callback_requires_one_known_producer() {
        let mut table = OpInputs::default();
        let one = parsed(br#"request_open(request_new(src, /datum/prompt/number)?.request_set(), nameof(/datum/proc/done))"#);
        table.request("/datum", as_call(&one).unwrap().1);
        assert_eq!(table.request_type("/datum", "done"), Some("/datum/prompt/number"));
        assert_eq!(table.request_type("/datum/other", "done"), None);
        let two = parsed(br#"request_open(request_new(src, /datum/prompt/text), nameof(/datum/proc/done))"#);
        table.request("/datum", as_call(&two).unwrap().1);
        assert_eq!(table.request_type("/datum", "done"), None);
    }

    #[test]
    fn callback_contracts_are_limited_to_registered_parts() {
        let op = parsed(br#"op("work", takes("input"), then(nameof(/datum/proc/done)), wait(5, after_step = nameof(/datum/proc/step_done)), needs(req(nameof(/datum/proc/check))), label(nameof(/datum/proc/unrelated)))"#);
        let mut table = OpInputs::default();
        table.register(as_call(&op).unwrap().1);
        table.inputs.entry("work".into()).or_default().insert("input".into(), vec![St::Num]);
        let key = parsed(br#""input""#);
        for name in ["done", "step_done", "check"] {
            assert_eq!(table.get(name, &key), Some(vec![St::Null, St::Num]));
        }
        assert_eq!(table.get("unrelated", &key), None);
        let dynamic = parsed(br#"op(key, takes("input"), then(nameof(/datum/proc/done)))"#);
        table.register(as_call(&dynamic).unwrap().1);
        assert_eq!(table.get("done", &key), None);
    }
}

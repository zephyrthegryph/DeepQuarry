use super::Result;
use dm_syntax::{Expr, ExprKind as E, Literal, Statement, StatementKind as S};
use rustydream_image::{Const, Insn, Operand as O, Value, VarRef};

#[derive(Default)]
pub struct Function {
    pub linked: std::sync::Mutex<Vec<std::sync::Weak<super::link::Bound>>>,
    pub name: String,
    pub is_verb: bool,
    pub display: Option<Vec<u8>>,
    pub desc: Option<Vec<u8>>,
    pub category: Option<Vec<u8>>,
    pub attributes: u32,
    pub statics: Vec<(String, Option<Expr>)>,
    pub static_types: Vec<String>,
    pub scopes: Option<Box<dm_syntax::LexicalScopes<Slot>>>,
    pub args: Vec<String>,
    pub return_type: Option<String>,
    pub arg_types: Vec<String>,
    pub local_types: Vec<(u32, String)>,
    pub flags: Vec<u32>,
    pub sources: Vec<u32>,
    pub src_mode: (u8, u8),
    pub helpers: Vec<(usize, String)>,
    pub loops: Vec<(Vec<usize>, Vec<usize>, u8)>,
    pub labels: Vec<(String, usize)>,
    pub locals: Vec<String>,
    pub code: Vec<Insn>,
    pub imports: Vec<(usize, Import)>,
}
#[derive(Copy, Clone)]
pub enum Slot {
    Local(u32),
    Static(usize),
}
#[derive(PartialEq)]
pub enum Import {
    Static(usize),
    Cell(rustydream_image::GlobalId),
    Prototype(String, Vec<(String, Expr)>),
    Resource(String),
    Path(String),
    Inferred(Vec<String>),
    Meta(Box<Import>, bool),
    Member(String),
    Initial(String),
    Method(String),
    Field(String),
    Global(String),
    GlobalProc(String),
    Function(String),
    Text(Vec<u8>),
    Template(Vec<u8>),
}
pub(super) fn ident(s: &str) -> Result<String> {
    let s = s.trim();
    if s.is_empty()
        || s.as_bytes()[0].is_ascii_digit()
        || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(format!("unsupported identifier {s:?}"));
    }
    Ok(s.to_owned())
}
// A trailing "as" inside a string or nested expression is data.
pub(super) fn annotated(s: &str) -> Result<(&str, Option<&str>)> {
    if !s.as_bytes().windows(3).any(|w| w[1..] == *b"as" && (w[0].is_ascii_whitespace() || !w[0].is_ascii())) {
        return Ok((s.trim(), None));
    }
    let mut depth = 0;
    let mut split = None;
    dm_syntax::visit_tokens_while(s, |token| {
        match token.text(s) {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "as" if depth == 0 && s[..token.span.start].ends_with(char::is_whitespace) => {
                split = Some(token.span);
                return false;
            }
            _ => {}
        }
        true
    });
    if let Some(span) = split {
        let annotation = s[span.end..].trim();
        for part in annotation.split('|') {
            let part = part.trim();
            if dm_syntax::input_restriction(part).is_none() && !part.starts_with('/') {
                return Err(format!("unsupported annotation {part}"));
            }
        }
        return Ok((s[..span.start].trim(), Some(annotation)));
    }
    Ok((s.trim(), None))
}
pub fn function(text: &str) -> Result<Function> {
    let item = dm_syntax::parse_proc_at_span(text, dm_syntax::Span::new(0, text.len()))
        .map_err(|d| d.message)?;
    function_item(&item)
}

pub(super) fn function_item(item: &dm_syntax::Item) -> Result<Function> {
    let (signature, return_annotation) = annotated(&item.header)?;
    let (path, params) = signature
        .split_once('(')
        .ok_or("missing signature")?;
    let name = ident(path.trim_end_matches('/').rsplit('/').next().unwrap())?;
    let params = params
        .strip_suffix(')')
        .ok_or("unsupported signature")?
        .trim();
    let mut args = Vec::new();
    let mut arg_types = Vec::new();
    let mut flags = Vec::new();
    let mut sources = Vec::new();
    let mut helpers = Vec::new();
    let mut defaults = Vec::new();
    if !params.is_empty() {
        let mut start = 0;
        let mut depth = 0;
        let mut parts = Vec::new();
        dm_syntax::visit_tokens(params, |token| {
            match token.text(params) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "," if depth == 0 => {
                    parts.push(&params[start..token.span.start]);
                    start = token.span.end;
                }
                _ => {}
            }
        });
        parts.push(&params[start..]);
        let count = parts.len();
        for (ordinal, arg) in parts.into_iter().enumerate() {
            if matches!(arg.trim(), "..." | "") && ordinal + 1 == count {
                break;
            }
            let mut level = 0;
            let mut split = None;
            if arg.contains(" in ") {
                for t in dm_syntax::lex_spans(arg).tokens {
                    match t.text(arg) {
                        "(" | "[" | "{" => level += 1,
                        ")" | "]" | "}" => level -= 1,
                        "in" if level == 0
                            && arg[..t.span.start].ends_with(char::is_whitespace) =>
                        {
                            split = Some((&arg[..t.span.start], arg[t.span.end..].trim()));
                            break;
                        }
                        _ => {}
                    }
                }
            }
            let (arg, source) = match split {
                None => (arg, 0x7d01),
                Some((name, "world")) => (name, 0x7f10),
                Some((name, "usr.contents")) => (name, 0x7f08),
                Some((name, "view()")) => (name, 0x7d01),
                Some((name, "oview()")) => (name, 0x7d02),
                Some((name, expr)) => {
                    helpers.push((ordinal, expr.to_owned()));
                    (name, 0x40)
                }
            };
            sources.push(source);
            let (arg, annotation) = annotated(arg)?;
            let arg = if let Some((key, raw)) = arg.split_once('=') {
                defaults.push((args.len() as u32, raw.trim(), String::new()));
                key.trim()
            } else {
                arg
            };
            let (path, name) = match arg.rsplit_once('/') {
                Some((p, n)) => (Some(p), n),
                None => (None, arg),
            };
            let a = ident(name.trim_end_matches("[]"))?;
            if let Some((index, _, annotation)) = defaults.last_mut() {
                if *index == args.len() as u32 {
                    if let Some(p) = path {
                        *annotation = format!("/{}", p.trim_start_matches('/'))
                    }
                }
            }
            let path = path.map(|mut p| {
                while let Some(tail) = p.strip_prefix("var/").or_else(|| p.strip_prefix("const/")) {
                    p = tail
                }
                if matches!(p, "var" | "const") {
                    ""
                } else {
                    p
                }
            });
            let flag = if let Some(annotation) = annotation {
                annotation
                    .split('|')
                    .try_fold(0, |bits, part| {
                        dm_syntax::input_restriction(part.trim()).map(|n| bits | n)
                    })
                    .ok_or("unsupported input mask")?
            } else {
                dm_syntax::parameter_flags(path)
                    .ok_or_else(|| format!("unsupported parameter {}", path.unwrap_or("")))?
            };
            flags.push(if source == 0x7f10 && flag == 0 {
                0x123
            } else {
                flag
            });
            if args.contains(&a) {
                return Err(format!("duplicate argument {a}"));
            }
            arg_types.push(
                path.filter(|p| !p.is_empty())
                    .map(|p| format!("/{}", p.trim_start_matches('/')))
                    .unwrap_or_default(),
            );
            args.push(a)
        }
    }
    let parsed = dm_syntax::parse_proc_body(item);
    if let Some(d) = parsed.diagnostics.first() {
        return Err(d.message.clone());
    }
    let mut f = Function {
        name,
        return_type: return_annotation
            .filter(|s| s.starts_with('/'))
            .map(str::to_owned),
        is_verb: item.kind == dm_syntax::ItemKind::Verb,
        attributes: 4,
        scopes: Some(Box::new(dm_syntax::LexicalScopes::new(
            args.iter().map(String::as_str),
        ))),
        args,
        arg_types,
        flags,
        sources,
        helpers,
        ..Default::default()
    };
    for (index, raw, annotation) in defaults {
        f.emit(0x33, vec![O::Var(VarRef::Arg(index))]);
        f.emit(0x9e, vec![]);
        f.emit(0xd, vec![]);
        let skip = f.mark(0x11);
        f.initialize(raw, &annotation, VarRef::Arg(index))?;
        f.patch(skip);
    }
    f.block(&parsed.statements, 0)?;
    f.scopes = None;
    f.emit(0, vec![]);
    Ok(f)
}
impl Function {
    pub fn parameter_helper(&self, raw: &str) -> Result<Self> {
        let parsed = dm_syntax::parse_expression(raw);
        if let Some(d) = parsed.diagnostics.first() {
            return Err(d.message.clone());
        }
        let mut helper = Self {
            args: self.args.clone(),
            flags: self.flags.clone(),
            sources: vec![0x7d01; self.args.len()],
            scopes: Some(Box::new(dm_syntax::LexicalScopes::new(
                self.args.iter().map(String::as_str),
            ))),
            ..Default::default()
        };
        helper.expr(&parsed.expr.ok_or("missing parameter source")?)?;
        helper.emit(0x12, vec![]);
        helper.scopes = None;
        Ok(helper)
    }
    pub fn initialize(&mut self, raw: &str, annotation: &str, target: VarRef) -> Result<()> {
        let parsed = dm_syntax::parse_expression(raw);
        if let Some(d) = parsed.diagnostics.first() {
            return Err(format!("initializer {raw}: {}", d.message));
        }
        let expr = parsed.expr.ok_or("missing initializer")?;
        match &expr.kind {
            E::Call { callee, args } if matches!(&callee.kind,E::Ident(name) if name=="new") => {
                if annotation.is_empty() {
                    return Err("new needs a declared type".into());
                }
                self.constructor(
                    &Expr {
                        kind: E::TypePath(annotation.to_owned()),
                        span: expr.span,
                    },
                    args,
                )?
            }
            _ => self.expr(&expr)?,
        }
        self.emit(0x34, vec![O::Var(target)]);
        Ok(())
    }
    pub fn finish(&mut self) {
        self.emit(0, vec![])
    }
    fn arguments(&mut self, args: &[Expr]) -> Result<u32> {
        if let Some(expr) = dm_syntax::arglist_argument(args) {
            self.expr(expr)?;
            return Ok(0xffff);
        }
        if args
            .iter()
            .any(|arg| dm_syntax::named_argument(arg).is_some())
        {
            for (i, arg) in args.iter().enumerate() {
                if let Some(pair) = dm_syntax::named_argument(arg) {
                    match &pair.key.kind {
                        E::Ident(n) => {
                            self.imports
                                .push((self.code.len(), Import::Text(n.as_bytes().to_vec())));
                            self.emit(0x60, vec![])
                        }
                        _ => self.expr(pair.key)?,
                    }
                    self.expr(pair.value)?
                } else {
                    self.emit(0x50, vec![O::Word(i as u32 + 1)]);
                    self.expr(arg)?
                }
            }
            self.emit(0xc8, vec![O::Word(args.len() as u32)]);
            return Ok(0xffff);
        }
        for arg in args {
            self.expr(arg)?
        }
        Ok(args.len() as u32)
    }
    fn constructor(&mut self, callee: &Expr, args: &[Expr]) -> Result<()> {
        self.expr(callee)?;
        let n = self.arguments(args)?;
        if n == 0xffff {
            self.emit(0xcf, vec![])
        } else {
            self.emit(1, vec![O::Word(n)])
        }
        Ok(())
    }

    fn emit(&mut self, opcode: u32, operands: Vec<O>) {
        self.code.push(Insn { opcode, operands })
    }
    fn mark(&mut self, opcode: u32) -> usize {
        let pos = self.code.len();
        self.emit(opcode, vec![O::Target(0)]);
        pos
    }
    fn patch(&mut self, pos: usize) {
        let target = self.code.len() as u32;
        self.code[pos].operands[0] = O::Target(target)
    }
    fn constant(&mut self, c: Const) {
        self.emit(0x60, vec![O::Value(Value::new(c))])
    }
    fn var(&self, s: &str) -> Result<VarRef> {
        // A declared parameter (notably part_make's list/args) shadows the
        // implicit call frame. Static bindings must still request relocation.
        if let Some(binding) = self
            .scopes
            .as_ref()
            .and_then(|scope| scope.resolve(s).and_then(|id| scope.binding(id)))
        {
            return Ok(match binding.value {
                dm_syntax::BindingValue::Parameter { ordinal } => VarRef::Arg(ordinal as u32),
                dm_syntax::BindingValue::Local(Slot::Local(index)) => VarRef::Local(index),
                dm_syntax::BindingValue::Local(Slot::Static(_)) => {
                    return Err("static requires relocation".into())
                }
            });
        }
        match s {
            "src" => return Ok(VarRef::Src),
            "usr" => return Ok(VarRef::Usr),
            "world" => return Ok(VarRef::World),
            "args" => return Ok(VarRef::Args),
            "caller" => return Ok(VarRef::Caller),
            "callee" => return Ok(VarRef::Callee),
            "." => return Ok(VarRef::Dot),
            _ => {}
        }
        Err(format!("{}: unknown binding {s}", self.name))
    }
    fn temp(&mut self) -> VarRef {
        let v = VarRef::Local(self.locals.len() as u32);
        self.locals.push(String::new());
        v
    }
    fn index_pair(&mut self, object: &Expr, index: &Expr) -> Result<(VarRef, VarRef)> {
        let object_slot = self.temp();
        let index_slot = self.temp();
        self.expr(object)?;
        self.emit(0x35, vec![O::Var(object_slot.clone())]);
        self.expr(index)?;
        self.emit(0x35, vec![O::Var(index_slot.clone())]);
        self.emit(0x7b, vec![]);
        Ok((object_slot, index_slot))
    }
    fn store_pair(&mut self, (object, index): (VarRef, VarRef)) {
        self.emit(0x33, vec![O::Var(object)]);
        self.emit(0x33, vec![O::Var(index)]);
        self.emit(0x7c, vec![])
    }
    fn assignment(&mut self, target: &Expr, op: &str, value: &Expr) -> Result<()> {
        if let E::Group(t) = &target.kind {
            return self.assignment(t, op, value);
        }
        if let E::Index { object, index } = &target.kind {
            if matches!(op, "||=" | "&&=") {
                let pair = self.index_pair(object, index)?;
                let skip = self.mark(if op == "||=" { 0xb2 } else { 0xb3 });
                let temp = self.temp();
                self.expr(value)?;
                self.emit(0x35, vec![O::Var(temp.clone())]);
                self.store_pair(pair);
                self.emit(0x33, vec![O::Var(temp)]);
                self.patch(skip);
                return Ok(());
            }
        }
        if let E::SafeIndex { object, index } = &target.kind {
            self.expr(object)?;
            let done = self.mark(0x13d);
            let receiver = self.temp();
            self.emit(0x33, vec![O::Var(VarRef::Cache)]);
            self.emit(0x34, vec![O::Var(receiver.clone())]);
            self.expr(value)?;
            self.emit(0x33, vec![O::Var(receiver.clone())]);
            let key = self.temp();
            self.expr(index)?;
            self.emit(0x35, vec![O::Var(key.clone())]);
            let result = self.temp();
            if op == "=" {
                self.emit(0x51, vec![]);
                self.emit(0x51, vec![]);
                self.emit(0x35, vec![O::Var(result.clone())]);
            } else {
                self.emit(0x7b, vec![]);
                self.emit(0x34, vec![O::Var(result.clone())]);
                self.emit(assignment_op(op)?, vec![O::Var(result.clone())]);
                self.emit(0x13f, vec![])
            }
            self.store_pair((receiver, key));
            self.emit(0x33, vec![O::Var(result)]);
            self.patch(done);
            return Ok(());
        }
        if matches!(op, "||=" | "&&=") {
            let receiver = match &target.kind {
                E::Ident(_) => {
                    self.expr(target)?;
                    None
                }
                E::Member {
                    object, selector, ..
                } => {
                    let temp = self.temp();
                    self.expr(object)?;
                    self.emit(0x35, vec![O::Var(temp.clone())]);
                    self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                    self.imports
                        .push((self.code.len(), Import::Member(selector.clone())));
                    self.emit(0x33, vec![]);
                    Some((temp, selector))
                }
                _ => {
                    return Err(format!(
                        "unsupported logical assignment {}",
                        kind(&target.kind)
                    ))
                }
            };
            let done = self.mark(if op == "||=" { 0xb2 } else { 0xb3 });
            self.expr(value)?;
            let operands = if let Some((temp, selector)) = receiver {
                self.emit(0x33, vec![O::Var(temp)]);
                self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                self.imports
                    .push((self.code.len(), Import::Member(selector.clone())));
                vec![]
            } else {
                self.place(target)?
            };
            self.emit(0x35, operands);
            self.patch(done);
            return Ok(());
        }
        let guarded = if let E::SafeMember {
            object, selector, ..
        } = &target.kind
        {
            let temp = self.temp();
            self.expr(object)?;
            let done = self.mark(0x13d);
            self.emit(0x33, vec![O::Var(VarRef::Cache)]);
            self.emit(0x34, vec![O::Var(temp.clone())]);
            Some((temp, done, selector))
        } else {
            None
        };
        self.assigned(value, target)?;
        if let E::Index { object, index } = &target.kind {
            let tmp = self.temp();
            if op == "=" {
                self.emit(0x35, vec![O::Var(tmp.clone())]);
                self.expr(object)?;
                self.expr(index)?;
                self.emit(0x7c, vec![]);
            } else {
                let pair = self.index_pair(object, index)?;
                self.emit(0x34, vec![O::Var(tmp.clone())]);
                self.emit(assignment_op(op)?, vec![O::Var(tmp.clone())]);
                self.emit(0x13f, vec![]);
                self.store_pair(pair);
            }
            self.emit(0x33, vec![O::Var(tmp)]);
            return Ok(());
        }
        let operands = if let Some((temp, _, selector)) = &guarded {
            self.emit(0x33, vec![O::Var(temp.clone())]);
            self.emit(0x34, vec![O::Var(VarRef::Cache)]);
            self.imports
                .push((self.code.len(), Import::Member(selector.to_string())));
            vec![]
        } else {
            self.place(target)?
        };
        if op == "=" {
            self.emit(0x35, operands)
        } else {
            self.emit(assignment_op(op)?, operands);
            self.emit(0x13f, vec![]);
        }
        if let Some((_, done, _)) = guarded {
            self.patch(done)
        }
        Ok(())
    }
    fn place(&mut self, target: &Expr) -> Result<Vec<O>> {
        match &target.kind {
            E::Member {
                object, selector, ..
            } if matches!(&object.kind,E::Ident(id) if id=="global") => {
                self.imports
                    .push((self.code.len(), Import::Global(selector.clone())));
            }
            E::Member {
                object, selector, ..
            } => {
                self.expr(object)?;
                self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                self.imports
                    .push((self.code.len(), Import::Member(selector.clone())));
            }
            E::Ident(name) => match self.var(name) {
                Ok(v) => return Ok(vec![O::Var(v)]),
                Err(_) => {
                    let slot = self
                        .scopes
                        .as_ref()
                        .and_then(|scope| scope.resolve(name).and_then(|id| scope.binding(id)));
                    let import = match slot.map(|s| &s.value) {
                        Some(dm_syntax::BindingValue::Local(Slot::Static(i))) => Import::Static(*i),
                        _ => Import::Field(name.clone()),
                    };
                    self.imports.push((self.code.len(), import))
                }
            },
            _ => return Err(format!("unsupported assignment {}", kind(&target.kind))),
        }
        Ok(vec![])
    }
    pub fn init_field(&mut self, e: &Expr, key: rustydream_image::StrId) -> Result<()> {
        self.expr(e)?;
        self.emit(
            0x34,
            vec![O::Var(VarRef::SetCache(
                Box::new(VarRef::Src),
                Box::new(VarRef::Field(key)),
            ))],
        );
        Ok(())
    }
    pub fn init_static(
        &mut self,
        e: &Expr,
        id: rustydream_image::GlobalId,
        path: &str,
    ) -> Result<()> {
        self.assigned(
            e,
            &Expr {
                kind: E::TypePath(path.into()),
                span: e.span,
            },
        )?;
        self.emit(0x34, vec![O::Var(VarRef::Global(id))]);
        Ok(())
    }
    fn hint(&self, target: &Expr) -> Vec<String> {
        match &target.kind {
            E::Call { callee, .. } => match &callee.kind {
                E::Ident(id) => vec![format!("{id}()")],
                E::Member {
                    object, selector, ..
                }
                | E::SafeMember {
                    object, selector, ..
                } => {
                    let mut steps = self.hint(object);
                    steps.push(format!("{selector}()"));
                    steps
                }
                _ => vec![],
            },
            E::Group(x) => self.hint(x),
            E::Ident(name) => match self.var(name) {
                Ok(VarRef::Local(i)) => self
                    .local_types
                    .iter()
                    .find(|(slot, _)| *slot == i)
                    .map(|(_, s)| vec![s.clone()])
                    .unwrap_or_default(),
                Ok(VarRef::Arg(i)) => self
                    .arg_types
                    .get(i as usize)
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .into_iter()
                    .collect(),
                _ => {
                    if let Some(dm_syntax::BindingValue::Local(Slot::Static(i))) = self
                        .scopes
                        .as_ref()
                        .and_then(|scope| scope.resolve(name).and_then(|id| scope.binding(id)))
                        .map(|b| &b.value)
                    {
                        return vec![self.static_types[*i].clone()];
                    }
                    vec![name.clone()]
                }
            },
            E::Member {
                object, selector, ..
            }
            | E::SafeMember {
                object, selector, ..
            }
            | E::StaticMember { object, selector } => {
                let mut steps = self.hint(object);
                steps.push(selector.clone());
                steps
            }
            E::TypePath(path) => vec![path.clone()],
            _ => vec![],
        }
    }
    fn inferred(&mut self, path: Vec<String>) {
        self.imports.push((self.code.len(), Import::Inferred(path)));
        self.emit(0x60, vec![]);
    }
    fn assigned(&mut self, value: &Expr, target: &Expr) -> Result<()> {
        if let E::Conditional {
            condition,
            then_value,
            else_value,
        } = &value.kind
        {
            self.expr(condition)?;
            self.emit(0xd, vec![]);
            let alt = self.mark(0x11);
            self.assigned(then_value, target)?;
            let done = self.mark(0xf);
            self.patch(alt);
            self.assigned(else_value, target)?;
            self.patch(done);
            return Ok(());
        }
        if let E::Group(inner) = &value.kind {
            return self.assigned(inner, target);
        }
        if let E::Binary { op, lhs, rhs } = &value.kind {
            if op == "in" {
                if let E::Call { callee, args } = &lhs.kind {
                    if matches!(&callee.kind,E::Ident(id) if id=="locate") && args.is_empty() {
                        let path = self.hint(target);
                        self.inferred(path);
                        self.expr(rhs)?;
                        self.emit(0x97, vec![]);
                        return Ok(());
                    }
                }
            }
        }
        if let E::Call { callee, args } = &value.kind {
            match &callee.kind {
                E::Ident(name) if name == "new" => {
                    let path = self.hint(target);
                    if path == ["/icon"] && self.icon_new(args)? {
                        return Ok(());
                    }
                    self.inferred(path);
                    let n = self.arguments(args)?;
                    if n == 0xffff {
                        self.emit(0xcf, vec![]);
                    } else {
                        self.emit(1, vec![O::Word(n)]);
                    }
                    return Ok(());
                }
                E::Ident(name) if name == "locate" && args.is_empty() => {
                    let path = self.hint(target);
                    if path == ["/icon"] && self.icon_new(args)? {
                        return Ok(());
                    }
                    self.inferred(path);
                    self.emit(0x33, vec![O::Var(VarRef::World)]);
                    self.emit(0x97, vec![]);
                    return Ok(());
                }
                _ => {}
            }
        }
        self.expr(value)
    }
    // IconNew takes positional operands. Evaluate named arguments in source
    // order, then arrange operands by their declared position.
    fn icon_new(&mut self, args: &[Expr]) -> Result<bool> {
        if dm_syntax::arglist_argument(args).is_some() || args.len() > 5 {
            return Ok(false);
        }
        let mut order = Vec::new();
        for (i, arg) in args.iter().enumerate() {
            let (pos, v) = if let Some(pair) = dm_syntax::named_argument(arg) {
                let E::Ident(id) = &pair.key.kind else {
                    return Ok(false);
                };
                let pos = match id.as_str() {
                    "icon" | "file" => 0,
                    "icon_state" | "state" => 1,
                    "dir" => 2,
                    "frame" => 3,
                    "moving" => 4,
                    _ => return Ok(false),
                };
                (pos, pair.value)
            } else {
                (i, arg)
            };
            order.push((pos, v));
        }
        let mut slots: [Option<VarRef>; 5] = Default::default();
        let mut count = 0;
        for (pos, value) in order {
            let slot = self.temp();
            self.expr(value)?;
            self.emit(0x34, vec![O::Var(slot.clone())]);
            slots[pos] = Some(slot);
            count = count.max(pos + 1);
        }
        for slot in slots.into_iter().take(count) {
            if let Some(v) = slot {
                self.emit(0x33, vec![O::Var(v)])
            } else {
                self.constant(Const::Null)
            }
        }
        self.emit(0xde, vec![O::Word(count as u32)]);
        Ok(true)
    }
    // Special forms inspect unevaluated arguments before the ordinary call convention.
    fn intrinsic(&mut self, name: &str, args: &[Expr]) -> Result<bool> {
        let n = args.len() as u32;
        match (name, n) {
            ("icon", _) if self.icon_new(args)? => {}
            ("icon_states", 1 | 2) => {
                for arg in args {
                    self.expr(arg)?;
                }
                self.emit(if n == 1 { 0xdd } else { 0x114 }, vec![]);
            }
            ("cmptext", 2..) => {
                self.expr(&args[0])?;
                self.expr(&args[1])?;
                self.emit(0x71, vec![]);
                let mut exits = Vec::new();
                for arg in &args[2..] {
                    exits.push(self.mark(0x11));
                    self.expr(arg)?;
                    self.emit(0x71, vec![]);
                }
                for jump in exits {
                    self.patch(jump);
                }
                self.emit(0x51, vec![]);
                self.emit(0x36, vec![]);
            }
            ("istype", 1) => {
                self.expr(&args[0])?;
                self.inferred(self.hint(&args[0]));
                self.emit(0x7d, vec![]);
            }
            ("initial" | "issaved", 1) => {
                if name == "initial" && matches!(args[0].kind, E::StaticMember { .. }) {
                    self.expr(&args[0])?;
                    return Ok(true);
                }
                let saved = name == "issaved";
                let var = if let E::Index { object, index } = &args[0].kind {
                    let (o, i) = (self.temp(), self.temp());
                    self.expr(object)?;
                    self.emit(0x34, vec![O::Var(o.clone())]);
                    self.expr(index)?;
                    self.emit(0x34, vec![O::Var(i.clone())]);
                    self.emit(0x33, vec![O::Var(o)]);
                    self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                    self.emit(0x33, vec![O::Var(i)]);
                    self.emit(0x34, vec![O::Var(VarRef::CacheKey)]);
                    Some(VarRef::CacheIndex)
                } else {
                    let operands = self.place(&args[0])?;
                    match operands.into_iter().next() {
                        Some(O::Var(v)) => Some(v),
                        None => {
                            let (at, reference) =
                                self.imports.pop().ok_or("missing variable reference")?;
                            self.imports
                                .push((at, Import::Meta(Box::new(reference), saved)));
                            None
                        }
                        _ => return Err("invalid initial variable".into()),
                    }
                };
                self.emit(
                    0x33,
                    var.map(|v| {
                        O::Var(if saved {
                            VarRef::IsSaved(Box::new(v))
                        } else {
                            VarRef::Initial(Box::new(v))
                        })
                    })
                    .into_iter()
                    .collect(),
                );
            }
            ("text", 1..) => {
                let E::Literal(template) = &args[0].kind else {
                    return Err("text needs a literal".into());
                };
                let (bytes, slots) = dm_syntax::parse_text_template(
                    template
                        .strip_prefix('"')
                        .and_then(|v| v.strip_suffix('"'))
                        .ok_or("invalid text template")?,
                )?;
                let mut rest = args[1..].iter();
                for slot in &slots {
                    self.expr(match slot {
                        Some(v) => v,
                        None => rest.next().ok_or("missing text value")?,
                    })?;
                }
                if rest.next().is_some() {
                    return Err("extra text value".into());
                }
                self.imports
                    .push((self.code.len(), Import::Template(bytes)));
                self.emit(2, vec![O::Word(slots.len() as u32)]);
            }
            ("nameof", 1) => {
                let mut arg = &args[0];
                while let E::Group(inner) = &arg.kind {
                    arg = inner;
                }
                let leaf = match &arg.kind {
                    E::Ident(id)
                    | E::Member { selector: id, .. }
                    | E::StaticMember { selector: id, .. }
                    | E::SafeMember { selector: id, .. } => id.as_str(),
                    E::TypePath(path) => path.rsplit('/').next().unwrap(),
                    _ => return Err(format!("invalid nameof argument {:?}", arg.kind)),
                };
                self.imports
                    .push((self.code.len(), Import::Text(leaf.as_bytes().to_vec())));
                self.emit(0x60, vec![]);
            }
            ("alist", _) => {
                for arg in args {
                    if let E::Binary { op, lhs, rhs } = &arg.kind {
                        if op == "=" {
                            self.expr(lhs)?;
                            self.expr(rhs)?;
                            continue;
                        }
                    }
                    self.expr(arg)?;
                    self.constant(Const::Null);
                }
                self.emit(0x17c, vec![O::Word(n)]);
            }
            ("newlist", _) => {
                for arg in args {
                    self.expr(arg)?;
                    self.emit(1, vec![O::Word(0)]);
                }
                self.emit(0x1a, vec![O::Word(n)]);
            }
            ("pick", 1..) => {
                if let Some(arg) = dm_syntax::arglist_argument(args) {
                    self.expr(arg)?;
                    self.emit(0xd2, vec![]);
                    return Ok(true);
                }
                if n == 1 && !matches!(&args[0].kind,E::Binary{op,..} if op==";") {
                    self.expr(&args[0])?;
                    self.emit(0xd2, vec![]);
                    return Ok(true);
                }
                let mut branches = Vec::new();
                for arg in args {
                    if let E::Binary { op, lhs, rhs } = &arg.kind {
                        if op == ";" {
                            let weight = match &lhs.kind {
                                E::Call { callee, args }
                                    if matches!(&callee.kind,E::Ident(id) if id=="prob")
                                        && args.len() == 1 =>
                                {
                                    &args[0]
                                }
                                _ => lhs.as_ref(),
                            };
                            self.expr(weight)?;
                            branches.push(rhs.as_ref());
                            continue;
                        }
                    }
                    self.emit(0x50, vec![O::Word(100)]);
                    branches.push(arg);
                }
                let at = self.code.len();
                self.emit(0xb1, vec![]);
                let mut targets = Vec::new();
                let mut done = Vec::new();
                for (i, branch) in branches.iter().enumerate() {
                    targets.push(self.code.len() as u32);
                    self.expr(branch)?;
                    if i + 1 != branches.len() {
                        done.push(self.mark(0xf));
                    }
                }
                self.code[at].operands.push(O::PickProb(targets));
                for jump in done {
                    self.patch(jump);
                }
            }
            ("file" | "icon" | "sound" | "generator", _) => {
                if name == "file" {
                    self.constant(Const::Primitive(39));
                } else {
                    self.imports.push((
                        self.code.len(),
                        Import::Text(format!("/{name}").into_bytes()),
                    ));
                    self.emit(0x60, vec![]);
                }
                let argc = self.arguments(args)?;
                if argc == 0xffff {
                    self.emit(0xcf, vec![]);
                } else {
                    self.emit(1, vec![O::Word(argc)]);
                }
            }
            ("sleep" | "del", 1) | ("CRASH", 0..=1) => {
                if n == 0 {
                    self.constant(Const::Null);
                } else {
                    self.expr(&args[0])?;
                }
                self.emit(
                    match name {
                        "sleep" => 0x24,
                        "del" => 0xc,
                        _ => 0xc7,
                    },
                    vec![],
                );
                self.constant(Const::Null);
            }
            ("image" | "filter" | "animate", _) => {
                let argc = self.arguments(args)?;
                match (name, argc) {
                    ("image", 0xffff) => self.emit(0xd3, vec![]),
                    ("image", 2) => self.emit(0x61, vec![]),
                    ("image", _) => self.emit(0xd4, vec![O::Word(n)]),
                    ("animate", 1) => self.emit(0x129, vec![]),
                    _ => {
                        if argc != 0xffff {
                            self.emit(0x1a, vec![O::Word(n)]);
                        }
                        self.emit(if name == "filter" { 0x13b } else { 0x128 }, vec![]);
                    }
                }
            }
            ("max" | "min", 1..) => {
                let argc = self.arguments(args)?;
                if argc == 1 || argc == 0xffff {
                    self.emit(if name == "max" { 0xd1 } else { 0xd0 }, vec![]);
                } else {
                    self.emit(if name == "max" { 0xa6 } else { 0xa5 }, vec![O::Word(argc)]);
                }
            }
            ("findtext", 2..=4) | ("copytext", 2..=3) | ("rand", 0..=2) | ("orange", 0..=2) => {
                for arg in args {
                    self.expr(arg)?;
                }
                match name {
                    "findtext" => {
                        if n == 2 {
                            self.emit(0x50, vec![O::Word(1)]);
                        }
                        if n < 4 {
                            self.constant(Const::Null);
                        }
                        self.emit(0x6f, vec![]);
                    }
                    "copytext" => {
                        if n == 2 {
                            self.constant(Const::Null);
                        }
                        self.emit(0x6e, vec![]);
                    }
                    "orange" => {
                        for _ in n..2 {
                            self.constant(Const::Null);
                        }
                        self.emit(0xad, vec![O::Word(0xae)]);
                    }
                    _ => {
                        if n == 0 {
                            self.constant(Const::Null);
                        }
                        self.emit(if n == 2 { 0x23 } else { 0x22 }, vec![]);
                    }
                }
            }
            ("regex", 1..=2) | ("time2text", 3) | ("json_encode", 2) => {
                for arg in args {
                    self.expr(arg)?;
                }
                self.emit(
                    match name {
                        "regex" => 0x13a,
                        "json_encode" => 0x167,
                        _ => 0x15d,
                    },
                    vec![O::Word(n)],
                );
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    // A stream operation needs the savefile node itself, while an ordinary
    // indexed expression loads its current value.
    fn stream_target(&mut self, e: &Expr) -> Result<()> {
        if let E::Index { object, index } = &e.kind {
            self.expr(object)?;
            self.expr(index)?;
            self.emit(0xb0, vec![]);
            Ok(())
        } else {
            self.expr(e)
        }
    }
    fn expr(&mut self, e: &Expr) -> Result<()> {
        let mut exits = Vec::new();
        self.expr_chain(e, &mut exits)?;
        for jump in exits {
            self.patch(jump)
        }
        Ok(())
    }

    // A null receiver bypasses subsequent dereferences in this expression.
    // Independent arguments and grouped expressions use their own exits.
    fn expr_chain(&mut self, e: &Expr, exits: &mut Vec<usize>) -> Result<()> {
        match &e.kind {
            E::TypeFilter { value, types } => match &value.kind {
                E::Call { callee, args }
                    if matches!(&callee.kind,E::Ident(id) if id=="input") && args.len() <= 4 =>
                {
                    let mask = types
                        .iter()
                        .try_fold(0, |mask, part| {
                            dm_syntax::input_restriction(part).map(|n| mask | n)
                        })
                        .ok_or("unsupported input type")?;
                    for arg in args {
                        self.expr(arg)?
                    }
                    for _ in args.len()..4 {
                        self.constant(Const::Null)
                    }
                    self.emit(0xc1, vec![O::Word(mask), O::Word(0), O::Word(0)]);
                    self.emit(0xba, vec![]);
                }
                E::Call { callee, .. } if matches!(&callee.kind,E::Call{callee,..} if matches!(&callee.kind,E::Ident(id) if id=="call_ext")) => {
                    self.expr(value)?
                }
                _ => self.expr(value)?,
            },
            E::ObjectInitializer { object, fields } => {
                let E::TypePath(path) = &object.kind else {
                    return Err("unsupported dynamic prototype".into());
                };
                self.imports.push((
                    self.code.len(),
                    Import::Prototype(path.clone(), fields.clone()),
                ));
                self.emit(0x60, vec![]);
            }
            E::TypePath(path) => {
                self.imports
                    .push((self.code.len(), Import::Path(path.clone())));
                self.emit(0x60, vec![])
            }
            E::Unary { op, value } if op == "new" => match &value.kind {
                E::Call { callee, args } => self.constructor(callee, args)?,
                _ => self.constructor(value, &[])?,
            },
            E::Group(inner) => self.expr(inner)?,
            E::Literal(s) if s == "null" => self.constant(Const::Null),
            E::Literal(s) => {
                if let Some((template, holes)) = dm_syntax::string_literal_parts(s)? {
                    if holes.is_empty() {
                        self.imports.push((self.code.len(), Import::Text(template)));
                        self.emit(0x60, vec![]);
                    } else {
                        for expr in &holes {
                            self.expr(expr)?
                        }
                        self.imports
                            .push((self.code.len(), Import::Template(template)));
                        self.emit(0x02, vec![O::Word(holes.len() as u32)]);
                    }
                } else {
                    match dm_syntax::decode_literal(s).map_err(|e| format!("{e:?}"))? {
                        Literal::Resource(path) => {
                            self.imports.push((self.code.len(), Import::Resource(path)));
                            self.emit(0x60, vec![])
                        }
                        Literal::Int(n) => self.constant(Const::Number((n as f32).to_bits())),
                        Literal::Float(n) => self.constant(Const::Number(n.to_bits())),
                        _ => return Err(format!("unsupported literal {s}")),
                    }
                }
            }
            E::Ident(s) if s == "null" => self.constant(Const::Null),
            E::Ident(_) => {
                let place = self.place(e)?;
                self.emit(0x33, place)
            }
            E::Index { object, index } => {
                self.expr_chain(object, exits)?;
                self.expr(index)?;
                self.emit(0x7b, vec![])
            }
            E::Member {
                object, selector, ..
            } if selector == "vars" && matches!(&object.kind,E::Ident(id) if id=="global") => {
                self.constant(Const::GlobalVars(0))
            }
            E::Member { object, .. } if matches!(&object.kind,E::Ident(id) if id=="global") => {
                let place = self.place(e)?;
                self.emit(0x33, place);
            }
            E::Member {
                object, selector, ..
            }
            | E::SafeMember {
                object, selector, ..
            } => {
                self.expr_chain(object, exits)?;
                let jump = if matches!(e.kind, E::SafeMember { .. }) {
                    Some(self.mark(0x13d))
                } else {
                    self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                    None
                };
                self.imports
                    .push((self.code.len(), Import::Member(selector.clone())));
                self.emit(0x33, vec![]);
                if let Some(j) = jump {
                    exits.push(j)
                }
            }
            E::Unary { op, value }
                if matches!(op.as_str(), "post++" | "post--" | "pre++" | "pre--") =>
            {
                if let E::Call { callee, args } = &value.kind {
                    if matches!(&callee.kind,E::Ident(id) if id=="length") && args.len() == 1 {
                        self.expr(&args[0])?;
                        self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                        self.imports
                            .push((self.code.len(), Import::Member("len".into())));
                        self.emit(
                            match op.as_str() {
                                "pre++" => 0x62,
                                "post++" => 0x63,
                                "pre--" => 0x64,
                                _ => 0x65,
                            },
                            vec![],
                        );
                        return Ok(());
                    }
                }
                if let E::Index { object, index } = &value.kind {
                    let pair = self.index_pair(object, index)?;
                    let temp = self.temp();
                    self.emit(0x34, vec![O::Var(temp.clone())]);
                    self.emit(
                        match op.as_str() {
                            "pre++" => 0x62,
                            "post++" => 0x63,
                            "pre--" => 0x64,
                            _ => 0x65,
                        },
                        vec![O::Var(temp.clone())],
                    );
                    self.emit(0x33, vec![O::Var(temp)]);
                    self.store_pair(pair);
                    return Ok(());
                }
                let place = self.place(value)?;
                self.emit(
                    match op.as_str() {
                        "pre++" => 0x62,
                        "post++" => 0x63,
                        "pre--" => 0x64,
                        _ => 0x65,
                    },
                    place,
                );
            }
            E::Unary { op, value } => {
                self.expr(value)?;
                self.emit(
                    match op.as_str() {
                        "-" => 0x3d,
                        "!" => 0xe,
                        "~" => 0x81,
                        _ => return Err(format!("unsupported unary {op}")),
                    },
                    vec![],
                )
            }
            E::Binary { op, lhs, rhs } if op == ";" => {
                self.expr(lhs)?;
                self.emit(0x51, vec![]);
                self.expr(rhs)?;
            }
            E::Binary { op, lhs, rhs }
                if matches!(op.as_str(), "||=" | "&&=") || assignment_op(op).is_ok() =>
            {
                self.assignment(lhs, op, rhs)?
            }
            E::StaticMember { object, selector } => {
                self.expr(object)?;
                self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                self.imports
                    .push((self.code.len(), Import::Initial(selector.clone())));
                self.emit(0x33, vec![]);
            }
            E::SafeIndex { object, index } => {
                self.expr_chain(object, exits)?;
                let null = self.mark(0x13d);
                self.emit(0x33, vec![O::Var(VarRef::Cache)]);
                self.expr(index)?;
                self.emit(0x7b, vec![]);
                exits.push(null)
            }
            E::Binary { op, lhs, rhs } if op == "in" => {
                // A locate clause returns the matching object even without an
                // assignment target (returns, conditions and nested calls).
                if let E::Call { callee, args } = &lhs.kind {
                    if matches!(&callee.kind, E::Ident(name) if name == "locate") && args.len() == 1 {
                        self.expr(&args[0])?;
                        self.expr(rhs)?;
                        self.emit(0x97, vec![]);
                        return Ok(());
                    }
                }
                let mode = match &rhs.kind {
                    E::Binary { op, lhs, rhs } if op == "to" => {
                        self.expr(lhs)?;
                        self.expr(rhs)?;
                        11
                    }
                    _ => {
                        self.expr(rhs)?;
                        5
                    }
                };
                self.expr(lhs)?;
                self.emit(0xa9, vec![O::Word(mode)]);
                self.emit(0x36, vec![]);
            }
            E::Binary { op, lhs, rhs } => {
                self.expr(lhs)?;
                if op == "||" || op == "&&" {
                    let end = self.mark(if op == "||" { 0xb2 } else { 0xb3 });
                    self.expr(rhs)?;
                    self.patch(end);
                    return Ok(());
                }
                self.expr(rhs)?;
                if op == "==" {
                    self.emit(0x37, vec![]);
                    self.emit(0x51, vec![]);
                    self.emit(0x36, vec![]);
                    return Ok(());
                }
                self.emit(
                    match op.as_str() {
                        "+" => 0x3e,
                        "-" => 0x3f,
                        "*" => 0x40,
                        "/" => 0x41,
                        "%" => 0x42,
                        "&" => 0x7e,
                        "|" => 0x7f,
                        "^" => 0x80,
                        "<<" => 0x82,
                        ">>" => 0x83,
                        "**" => 0x6a,
                        "~=" => 0x140,
                        "~!" => 0x141,
                        "!=" => 0x38,
                        "<" => 0x39,
                        ">" => 0x3a,
                        "<=" => 0x3b,
                        ">=" => 0x3c,
                        _ => return Err(format!("unsupported binary {op}")),
                    },
                    vec![],
                )
            }
            E::Call { callee, args } => {
                if let E::Call {
                    callee: inner,
                    args: target,
                } = &callee.kind
                {
                    let ext = matches!(&inner.kind,E::Ident(id) if id=="call_ext");
                    if (ext || matches!(&inner.kind,E::Ident(id) if id=="call"))
                        && matches!(target.len(), 1 | 2)
                    {
                        for e in target {
                            self.expr(e)?
                        }
                        let argc = self.arguments(args)?;
                        match (target.len(), argc) {
                            (1, 0xffff) => self.emit(if ext { 0x17b } else { 0xcb }, vec![]),
                            (2, 0xffff) => self.emit(if ext { 0x117 } else { 0xcc }, vec![]),
                            (1, n) => self.emit(if ext { 0x17a } else { 0x2b }, vec![O::Word(n)]),
                            (_, n) => self.emit(if ext { 0x116 } else { 0xb5 }, vec![O::Word(n)]),
                        }
                        return Ok(());
                    }
                }
                if let E::SafeMember {
                    object, selector, ..
                } = &callee.kind
                {
                    self.expr_chain(object, exits)?;
                    let null = self.mark(0x13d);
                    self.emit(0x142, vec![]);
                    let argc = self.arguments(args)?;
                    self.emit(0x143, vec![]);
                    self.imports
                        .push((self.code.len(), Import::Method(selector.clone())));
                    self.emit(0x30, vec![O::Word(argc)]);
                    exits.push(null);
                    return Ok(());
                }
                if let E::Ident(id) = &callee.kind {
                    if self.intrinsic(id, args)? {
                        return Ok(());
                    }
                }
                if let E::Member {
                    object, selector, ..
                } = &callee.kind
                {
                    // Matrix methods mutate the receiver through MatrixNew's
                    // operation form. Only a statically known matrix may
                    // bypass normal user-defined method dispatch.
                    if matches!(
                        selector.as_str(),
                        "Multiply" | "Add" | "Subtract" | "Invert" | "Turn" | "Scale" | "Translate"
                    ) && self.hint(object) == ["/matrix"]
                        && args
                            .iter()
                            .all(|arg| dm_syntax::named_argument(arg).is_none())
                        && dm_syntax::arglist_argument(args).is_none()
                    {
                        let mode = match (selector.as_str(), args.len()) {
                            ("Multiply", 1) => Some(1),
                            ("Add", 1) => Some(2),
                            ("Subtract", 1) => Some(3),
                            ("Invert", 0) => Some(4),
                            ("Turn", 1) => Some(5),
                            ("Scale", 1 | 2) => Some(6),
                            ("Translate", 1 | 2) => Some(7),
                            _ => None,
                        };
                        if let Some(mode) = mode {
                            self.expr(object)?;
                            for arg in args {
                                self.expr(arg)?;
                            }
                            self.emit(0x50, vec![O::Word(128 | mode)]);
                            self.emit(0x12a, vec![O::Word(args.len() as u32 + 2)]);
                            return Ok(());
                        }
                    }
                    if selector == "Blend" && (1..=4).contains(&args.len()) {
                        // Evaluate the receiver once before any nested argument calls.
                        let dst = self.temp();
                        self.expr(object)?;
                        self.emit(0x34, vec![O::Var(dst.clone())]);
                        let mut slots: [Option<VarRef>; 4] = Default::default();
                        for (i, arg) in args.iter().enumerate() {
                            let (pos, value) = if let Some(pair) = dm_syntax::named_argument(arg) {
                                let E::Ident(name) = &pair.key.kind else {
                                    return Err("expected Blend argument name".into());
                                };
                                let pos = match name.as_str() {
                                    "icon" | "icon2" | "color" => 0,
                                    "function" | "mode" => 1,
                                    "x" => 2,
                                    "y" => 3,
                                    _ => return Err(format!("unknown Blend argument {name}")),
                                };
                                (pos, pair.value)
                            } else {
                                (i, arg)
                            };
                            let slot = self.temp();
                            self.expr(value)?;
                            self.emit(0x34, vec![O::Var(slot.clone())]);
                            slots[pos] = Some(slot);
                        }
                        for slot in slots {
                            if let Some(v) = slot {
                                self.emit(0x33, vec![O::Var(v)]);
                            } else {
                                self.constant(Const::Null);
                            }
                        }
                        self.emit(0x119, vec![O::Var(dst)]);
                        self.constant(Const::Null);
                        return Ok(());
                    }
                    if selector == "IconStates" && args.len() <= 1 && self.hint(object) == ["/icon"]
                    {
                        self.expr(object)?;
                        for arg in args {
                            self.expr(arg)?;
                        }
                        self.emit(if args.is_empty() { 0xdd } else { 0x114 }, vec![]);
                        return Ok(());
                    }
                    if !matches!(&object.kind,E::Ident(id) if id=="global") {
                        self.expr(object)?;
                        self.emit(0x34, vec![O::Var(VarRef::Cache)]);
                        self.emit(0x142, vec![]);
                        let argc = self.arguments(args)?;
                        self.emit(0x143, vec![]);
                        self.imports
                            .push((self.code.len(), Import::Method(selector.clone())));
                        self.emit(0x30, vec![O::Word(argc)]);
                        return Ok(());
                    }
                }
                let argc = self.arguments(args)?;
                if let E::Ident(id) = &callee.kind {
                    if id == ".." || id == "." {
                        let base = if id == ".." { 0x2c } else { 0x2e };
                        match argc {
                            0 => self.emit(base, vec![]),
                            0xffff if id == ".." => self.emit(0xc9, vec![]),
                            0xffff => return Err("unsupported self arglist".into()),
                            _ => self.emit(base + 1, vec![O::Word(argc)]),
                        }
                        return Ok(());
                    }
                }
                let import = match &callee.kind {
                    E::Ident(name) => {
                        let builtin = match (name.as_str(), args.len()) {
                            ("list", _) => {
                                if argc != 0xffff {
                                    self.emit(0x1a, vec![O::Word(argc)]);
                                }
                                return Ok(());
                            }
                            ("round", 1) => Some(0x43),
                            ("round", 2) => Some(0x44),
                            ("clamp", 3) => Some(0x14a),
                            ("text2num", 2) => Some(0x158),
                            ("num2text", 2) => Some(0x56),
                            ("num2text", 3) => Some(0x159),
                            ("ispath", 1) => Some(0xf5),
                            ("ispath", 2) => Some(0xf6),
                            ("arctan", 2) => Some(0x146),
                            ("log", 2) => Some(0x32),
                            ("locate", 1) => Some(0x5b),
                            ("locate", 2) => Some(0x97),
                            ("locate", 3) => Some(0x5a),
                            ("rgb", 4) => Some(0x113),
                            ("isnull", 1) => Some(0x9e),
                            ("isnum", 1) => Some(0x9f),
                            ("istext", 1) => Some(0xa0),
                            ("islist", 1) => Some(0x147),
                            ("abs", 1) => Some(0x68),
                            ("length", 1) => Some(0x6d),
                            ("istype", 2) => Some(0x7d),
                            _ => None,
                        };
                        if let Some(code) = builtin {
                            self.emit(code, vec![]);
                            return Ok(());
                        }
                        use dm_ir::builtin_catalog::{
                            self as catalog, DefaultValue, OpcodeCountPolicy,
                        };
                        if let Some(spec) =
                            catalog::lookup_with_arity(name, args.len()).filter(|spec| {
                                argc != 0xffff
                                    && (spec.min_args..=spec.max_args).contains(&args.len())
                            })
                        {
                            let omitted = if spec.max_args == usize::MAX {
                                0
                            } else {
                                spec.max_args - args.len()
                            };
                            let start = spec
                                .trailing_defaults
                                .len()
                                .checked_sub(omitted)
                                .ok_or("missing builtin defaults")?;
                            for value in &spec.trailing_defaults[start..] {
                                self.constant(match value {
                                    DefaultValue::Null => Const::Null,
                                    DefaultValue::Number(n) => Const::Number(*n),
                                });
                            }
                            let operands = match spec.count_operand {
                                OpcodeCountPolicy::None => vec![],
                                OpcodeCountPolicy::EmittedArgs => vec![O::Word(argc)],
                                OpcodeCountPolicy::Fixed(n) => vec![O::Word(n)],
                            };
                            self.emit(spec.opcode, operands);
                            if let Some(op) = spec.post_opcode {
                                self.emit(op, vec![]);
                            }
                            if catalog::is_void(name) {
                                self.constant(Const::Null);
                            }
                            return Ok(());
                        }
                        Import::Function(name.clone())
                    }
                    E::Member {
                        object, selector, ..
                    } if matches!(&object.kind,E::Ident(id) if id=="global") => {
                        Import::GlobalProc(selector.clone())
                    }
                    _ => return Err(format!("unsupported call {}", kind(&callee.kind))),
                };
                self.imports.push((self.code.len(), import));
                self.emit(0x30, vec![O::Word(argc)])
            }
            E::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                self.expr(condition)?;
                self.emit(0xd, vec![]);
                let alt = self.mark(0x11);
                self.expr(then_value)?;
                let done = self.mark(0xf);
                self.patch(alt);
                self.expr(else_value)?;
                self.patch(done)
            }
        }
        Ok(())
    }
    fn loop_body(&mut self, body: &[Statement], depth: usize, cleanup: u8) -> Result<()> {
        self.loops.push((Vec::new(), Vec::new(), cleanup));
        self.block(body, depth + 1)?;
        for jump in std::mem::take(&mut self.loops.last_mut().unwrap().1) {
            self.patch(jump)
        }
        Ok(())
    }
    fn end_loop(&mut self) {
        for jump in self.loops.pop().unwrap().0 {
            self.patch(jump)
        }
    }
    fn loop_binding(&mut self, binding: &str) -> Result<(VarRef, Option<String>)> {
        let binding = binding.trim();
        if !binding.starts_with("var/") {
            return Ok((self.var(annotated(binding)?.0)?, None));
        }
        let (spec, annotation) = annotated(binding)?;
        let name = ident(dm_syntax::local_name(spec).ok_or("unsupported loop binding")?)?;
        let slot = self.locals.len() as u32;
        self.scopes
            .as_mut()
            .unwrap()
            .declare(name.as_str(), Slot::Local(slot))
            .map_err(|e| format!("loop binding {e:?}"))?;
        let path = spec[3..].rsplit_once('/').unwrap().0;
        let filter = match annotation {
            Some("anything") => None,
            None if path.is_empty() => None,
            None => Some(path.to_string()),
            Some("mob|obj" | "obj|mob") => Some("/atom/movable".to_string()),
            Some("mob" | "obj" | "turf" | "area" | "atom") => {
                Some(format!("/{}", annotation.unwrap()))
            }
            _ => return Err(format!("unsupported loop annotation {binding}")),
        };
        if !path.is_empty() {
            self.local_types.push((slot, path.to_owned()));
        }
        self.locals.push(name);
        Ok((VarRef::Local(slot), filter))
    }
    fn block(&mut self, stmts: &[Statement], depth: usize) -> Result<()> {
        self.scopes.as_mut().unwrap().enter_scope();
        for s in stmts {
            match &s.kind {
                S::Return(Some(expr)) => {
                    self.expr(expr)?;
                    self.emit(0x12, vec![])
                }
                S::Return(None) => self.emit(0, vec![]),
                S::Set {
                    attribute,
                    relation,
                    value,
                } if attribute == "src" && depth == 0 => {
                    self.src_mode = match (relation.as_str(), &value.kind) {
                        ("=", E::Ident(v)) if v == "usr" => (8, 127),
                        ("in", E::Ident(v)) if v == "usr" => (8, 127),
                        (
                            "=",
                            E::Member {
                                object, selector, ..
                            },
                        ) if matches!(&object.kind,E::Ident(v) if v=="usr")
                            && selector == "contents" =>
                        {
                            (8, 127)
                        }
                        ("in", E::Call { callee, args })
                            if matches!(&callee.kind,E::Ident(x) if x=="view")
                                && args.len() == 1 =>
                        {
                            let E::Literal(n) = &args[0].kind else {
                                return Err("unsupported source view".into());
                            };
                            (1, n.parse().map_err(|_| "invalid source radius")?)
                        }
                        _ => return Err(format!("unsupported source {}", s.raw_header)),
                    }
                }
                S::Set {
                    attribute,
                    relation,
                    value,
                } if relation == "=" && depth == 0 => {
                    let raw = match &value.kind {
                        E::Literal(s) | E::Ident(s) => s.as_str(),
                        _ => return Err(format!("unsupported setting {attribute}")),
                    };
                    match attribute.as_str() {
                        "name" | "desc" | "category" => {
                            let bytes = if raw == "null" {
                                None
                            } else {
                                let (bytes, holes) = dm_syntax::string_literal_parts(raw)?
                                    .ok_or("expected verb string")?;
                                if !holes.is_empty() {
                                    return Err("nonconstant verb string".into());
                                }
                                Some(bytes)
                            };
                            match attribute.as_str() {
                                "name" => self.display = bytes,
                                "desc" => self.desc = bytes,
                                _ => self.category = bytes,
                            }
                        }
                        _ => {
                            let enabled = match raw {
                                "0" => false,
                                "1" => true,
                                _ => return Err(format!("unsupported setting {attribute}")),
                            };
                            let bit = match attribute.as_str() {
                                "hidden" => 1,
                                "waitfor" => 4,
                                "background" => 256,
                                "instant" => 512,
                                "popup_menu" => 64,
                                _ => return Err(format!("unsupported setting {attribute}")),
                            };
                            if enabled != (bit == 64) {
                                self.attributes |= bit
                            } else {
                                self.attributes &= !bit
                            }
                        }
                    }
                }
                S::Var { declaration, value } => {
                    let array_type = declaration.contains('[');
                    let (declaration, array) = array_suffix(annotated(declaration)?.0)?;
                    if array.is_some() && value.is_some() {
                        return Err("unsupported explicit sized local initializer".into());
                    }
                    if let Some(spec) = declaration
                        .strip_prefix("var/static/")
                        .or_else(|| declaration.strip_prefix("var/global/"))
                    {
                        let name = ident(spec.rsplit('/').next().unwrap())?;
                        self.scopes
                            .as_mut()
                            .unwrap()
                            .declare(name.as_str(), Slot::Static(self.statics.len()))
                            .map_err(|e| format!("static binding {e:?}"))?;
                        let initializer = if let Some(raw) = array {
                            let parsed = dm_syntax::parse_expression(&raw);
                            if !parsed.diagnostics.is_empty() {
                                return Err("invalid static dimensions".into());
                            }
                            Some(parsed.expr.ok_or("missing dimensions")?)
                        } else {
                            value.clone()
                        };
                        self.static_types.push(
                            spec.rsplit_once('/')
                                .map(|(p, _)| format!("/{p}"))
                                .unwrap_or_default(),
                        );
                        self.statics.push((name, initializer));
                        continue;
                    }
                    let name = ident(
                        dm_syntax::local_name(declaration)
                            .ok_or_else(|| format!("unsupported local {declaration}"))?,
                    )?;
                    let slot = self.locals.len() as u32;
                    self.scopes
                        .as_mut()
                        .unwrap()
                        .declare(name.as_str(), Slot::Local(slot))
                        .map_err(|e| format!("local {name}: {e:?}"))?;
                    let mut path = declaration.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                    while let Some(rest) = path
                        .strip_prefix("var/")
                        .or_else(|| path.strip_prefix("tmp/"))
                        .or_else(|| path.strip_prefix("const/"))
                    {
                        path = rest;
                    }
                    if array_type {
                        path = "list";
                    }
                    if !matches!(path, "" | "var" | "tmp" | "const") {
                        self.local_types
                            .push((slot, format!("/{}", path.trim_start_matches('/'))));
                    }
                    self.locals.push(name.clone());
                    if let Some(raw) = array {
                        self.initialize(&raw, "/list", VarRef::Local(slot))?;
                        continue;
                    }
                    if let Some(v) = value {
                        self.assigned(
                            v,
                            &Expr {
                                kind: E::Ident(name),
                                span: v.span,
                            },
                        )?;
                    } else {
                        self.constant(Const::Null);
                    }
                    self.emit(0x34, vec![O::Var(VarRef::Local(slot))]);
                }
                S::Assign { target, op, value } => {
                    if matches!(target.kind, E::Ident(_) | E::Member { .. })
                        && assignment_op(op).is_ok()
                    {
                        self.assigned(value, target)?;
                        let operands = self.place(target)?;
                        self.emit(assignment_op(op)?, operands);
                    } else {
                        self.assignment(target, op, value)?;
                        self.emit(0x51, vec![]);
                    }
                }
                S::Call(e) | S::Expression(e) => {
                    if let E::Binary { op, lhs, rhs } = &e.kind {
                        if op == ">>"
                            && matches!(rhs.kind, E::Ident(_) | E::Member { .. } | E::Index { .. })
                        {
                            self.stream_target(lhs)?;
                            self.emit(0xaf, vec![]);
                            if let E::Index { object, index } = &rhs.kind {
                                self.expr(object)?;
                                self.expr(index)?;
                                self.emit(0x7c, vec![]);
                            } else {
                                let dst = self.place(rhs)?;
                                self.emit(0x34, dst);
                            }
                            continue;
                        }
                        if op == "<<" {
                            if let E::Call { callee, args } = &rhs.kind {
                                if let E::Ident(name) = &callee.kind {
                                    let code = match (name.as_str(), args.len()) {
                                        ("output", 2) => Some(0x10b),
                                        ("browse", 1) => Some(0xaa),
                                        ("browse", 2) => Some(0xab),
                                        ("browse_rsc", 1..=2) => Some(0x27),
                                        ("ftp", 1..=2) => Some(8),
                                        ("link", 1) => Some(7),
                                        ("run", 1) => Some(9),
                                        _ => None,
                                    };
                                    if let Some(code) = code {
                                        self.expr(lhs)?;
                                        for arg in args {
                                            self.expr(arg)?;
                                        }
                                        if matches!(code, 0x27 | 8) && args.len() == 1 {
                                            self.constant(Const::Null);
                                        }
                                        self.emit(code, vec![]);
                                        continue;
                                    }
                                }
                            }
                            self.stream_target(lhs)?;
                            self.expr(rhs)?;
                            self.emit(3, vec![]);
                            continue;
                        }
                    }
                    self.expr(e)?;
                    self.emit(0x51, vec![])
                }
                S::Throw(e) => {
                    self.expr(e)?;
                    self.emit(0x12d, vec![])
                }
                S::If {
                    condition,
                    then_branch,
                    else_branch,
                    ..
                } => {
                    self.expr(condition)?;
                    self.emit(0xd, vec![]);
                    let alt = self.mark(0x11);
                    self.block(then_branch, depth + 1)?;
                    if else_branch.is_empty() {
                        self.patch(alt)
                    } else {
                        let done = self.mark(0xf);
                        self.patch(alt);
                        self.block(else_branch, depth + 1)?;
                        self.patch(done)
                    }
                }
                S::Try {
                    body,
                    catch_binding,
                    catch_body,
                    ..
                } => {
                    let handler = self.mark(0x12c);
                    self.block(body, depth + 1)?;
                    let done = self.mark(0x12e);
                    self.patch(handler);
                    self.scopes.as_mut().unwrap().enter_scope();
                    if let Some(binding) = catch_binding.as_deref().filter(|s| !s.is_empty()) {
                        let (var, _) = self.loop_binding(binding)?;
                        self.emit(0x34, vec![O::Var(var)])
                    } else {
                        self.emit(0x51, vec![])
                    }
                    self.block(catch_body, depth + 1)?;
                    self.scopes
                        .as_mut()
                        .unwrap()
                        .leave_scope()
                        .map_err(|e| format!("{e:?}"))?;
                    self.patch(done);
                }
                S::Switch {
                    selector,
                    cases,
                    else_branch,
                } => {
                    // Evaluate once. Only the matching body executes and no
                    // subject is left on the stack across break or continue.
                    let slot = VarRef::Local(self.locals.len() as u32);
                    self.locals.push(String::new());
                    self.expr(selector)?;
                    self.emit(0x34, vec![O::Var(slot.clone())]);
                    let mut joins = Vec::new();
                    for case in cases {
                        let mut hits = Vec::new();
                        for alternative in &case.alternatives {
                            match alternative {
                                dm_syntax::SwitchAlternative::Exact(v) => {
                                    self.emit(0x33, vec![O::Var(slot.clone())]);
                                    self.expr(v)?;
                                    self.emit(0x37, vec![]);
                                    self.emit(0x51, vec![]);
                                }
                                dm_syntax::SwitchAlternative::Range(low, high) => {
                                    self.expr(low)?;
                                    self.expr(high)?;
                                    self.emit(0x33, vec![O::Var(slot.clone())]);
                                    self.emit(0xa9, vec![O::Word(11)]);
                                }
                            }
                            hits.push(self.mark(0x10))
                        }
                        let miss = self.mark(0x0f);
                        for j in hits {
                            self.patch(j)
                        }
                        self.block(&case.body, depth + 1)?;
                        joins.push(self.mark(0x0f));
                        self.patch(miss)
                    }
                    self.block(else_branch, depth + 1)?;
                    for jump in joins {
                        self.patch(jump)
                    }
                }
                S::For {
                    control:
                        dm_syntax::ForControl::CStyle {
                            initializer,
                            condition,
                            step,
                        },
                    body,
                } => {
                    self.scopes.as_mut().unwrap().enter_scope();
                    if let Some(init) = initializer {
                        match init {
                            dm_syntax::ForInitializer::Expr(e) => {
                                self.expr(e)?;
                                self.emit(0x51, vec![])
                            }
                            dm_syntax::ForInitializer::Declare { declaration, value } => {
                                let (var, _) = self.loop_binding(declaration)?;
                                if let Some(e) = value {
                                    self.expr(e)?
                                } else {
                                    self.constant(Const::Null)
                                }
                                self.emit(0x34, vec![O::Var(var)]);
                            }
                        }
                    }
                    let head = self.code.len();
                    let exit = if let Some(e) = condition {
                        self.expr(e)?;
                        self.emit(0xd, vec![]);
                        Some(self.mark(0x11))
                    } else {
                        None
                    };
                    self.loop_body(body, depth, 0)?;
                    if let Some(e) = step {
                        self.expr(e)?;
                        self.emit(0x51, vec![])
                    }
                    self.emit(0xf8, vec![O::Target(head as u32)]);
                    if let Some(j) = exit {
                        self.patch(j)
                    }
                    self.end_loop();
                    self.scopes
                        .as_mut()
                        .unwrap()
                        .leave_scope()
                        .map_err(|e| format!("{e:?}"))?;
                }
                S::For {
                    control:
                        dm_syntax::ForControl::Range {
                            binding,
                            start,
                            end,
                            step,
                        },
                    body,
                } => {
                    self.expr(start)?;
                    self.expr(end)?;
                    if let Some(step) = step {
                        self.expr(step)?
                    }
                    self.scopes.as_mut().unwrap().enter_scope();
                    let (var, filter) = self.loop_binding(binding)?;
                    if filter.is_some() {
                        return Err("typed range variable".into());
                    }
                    let head = self.code.len();
                    self.emit(
                        if step.is_some() { 0xff } else { 0xfd },
                        vec![O::Target(0), O::Var(var)],
                    );
                    self.loop_body(body, depth, if step.is_some() { 3 } else { 2 })?;
                    self.emit(0xf8, vec![O::Target(head as u32)]);
                    self.patch(head);
                    self.end_loop();
                    for _ in 0..if step.is_some() { 3 } else { 2 } {
                        self.emit(0x51, vec![])
                    }
                    self.scopes
                        .as_mut()
                        .unwrap()
                        .leave_scope()
                        .map_err(|e| format!("{e:?}"))?;
                }
                S::Label { name, body } => {
                    self.labels.push((name.clone(), self.loops.len()));
                    self.block(body, depth + 1)?;
                    self.labels.pop();
                }
                S::Break | S::Continue | S::BreakLabel(_) | S::ContinueLabel(_) => {
                    let index = match &s.kind {
                        S::BreakLabel(name) | S::ContinueLabel(name) => self
                            .labels
                            .iter()
                            .rev()
                            .find(|(n, _)| n == name)
                            .map(|(_, i)| *i)
                            .filter(|i| *i < self.loops.len())
                            .ok_or("invalid loop label")?,
                        _ => self
                            .loops
                            .len()
                            .checked_sub(1)
                            .ok_or("loop control outside loop")?,
                    };
                    for nested in (index + 1..self.loops.len()).rev() {
                        match self.loops[nested].2 {
                            1 => self.emit(0x55, vec![]),
                            count => {
                                for _ in 0..count {
                                    self.emit(0x51, vec![])
                                }
                            }
                        }
                    }
                    let jump = self.mark(0x12f);
                    if matches!(s.kind, S::Break | S::BreakLabel(_)) {
                        self.loops[index].0.push(jump)
                    } else {
                        self.loops[index].1.push(jump)
                    }
                }
                S::For {
                    control:
                        control @ (dm_syntax::ForControl::All { .. }
                        | dm_syntax::ForControl::Each { .. }
                        | dm_syntax::ForControl::Pair { .. }),
                    body,
                } => {
                    let world = Expr {
                        kind: E::Ident("world".into()),
                        span: dm_syntax::Span::new(0, 0),
                    };
                    let (binding, pair, iterable) = match control {
                        dm_syntax::ForControl::All { declaration } => (declaration, None, &world),
                        dm_syntax::ForControl::Each { binding, iterable } => {
                            (binding, None, iterable)
                        }
                        dm_syntax::ForControl::Pair {
                            key_binding,
                            value_binding,
                            iterable,
                        } => (key_binding, Some(value_binding), iterable),
                        _ => unreachable!(),
                    };
                    self.expr(iterable)?;
                    self.scopes.as_mut().unwrap().enter_scope();
                    let name = annotated(binding)?.0;
                    let field = if !name.starts_with("var/") && self.var(name).is_err() {
                        Some(ident(name)?)
                    } else {
                        None
                    };
                    let (var, filter) = if field.is_some() {
                        (VarRef::Null, None)
                    } else {
                        self.loop_binding(binding)?
                    };

                    let value = if let Some(name) = pair {
                        let declaration = if name.starts_with("var/") {
                            name.to_string()
                        } else {
                            format!("var/{name}")
                        };
                        let (slot, filter) = self.loop_binding(&declaration)?;
                        if filter.is_some() {
                            return Err("unsupported pair filter".into());
                        }
                        Some(slot)
                    } else {
                        None
                    };
                    self.emit(0x54, vec![]);
                    self.emit(
                        0x52,
                        vec![O::Word(if value.is_some() { 20 } else { 5 }), O::Word(0)],
                    );
                    let head = self.code.len() as u32;
                    self.emit(0x53, vec![]);
                    let exhausted = self.mark(0x11);
                    if let Some(name) = field {
                        self.imports.push((self.code.len(), Import::Field(name)));
                        self.emit(0x34, vec![]);
                    } else {
                        self.emit(0x34, vec![O::Var(var.clone())]);
                    }
                    if let Some(slot) = value {
                        self.emit(0x17e, vec![O::Var(slot)])
                    }
                    if let Some(path) = filter {
                        self.emit(0x33, vec![O::Var(var)]);
                        self.imports.push((self.code.len(), Import::Path(path)));
                        self.emit(0x60, vec![]);
                        self.emit(0x7d, vec![]);
                        self.emit(0xd, vec![]);
                        self.emit(0x11, vec![O::Target(head)]);
                    }
                    self.loop_body(body, depth, 1)?;
                    self.emit(0xf8, vec![O::Target(head)]);
                    self.patch(exhausted);
                    self.emit(0x51, vec![]);
                    self.end_loop();
                    self.emit(0x55, vec![]);
                    self.scopes
                        .as_mut()
                        .unwrap()
                        .leave_scope()
                        .map_err(|e| format!("{e:?}"))?;
                }
                S::DoWhile { condition, body } => {
                    let head = self.code.len();
                    self.loop_body(body, depth, 0)?;
                    self.expr(condition)?;
                    self.emit(0xd, vec![]);
                    self.emit(0x10, vec![O::Target(head as u32)]);
                    self.end_loop()
                }
                S::While { condition, body } => {
                    let head = self.code.len();
                    self.expr(condition)?;
                    self.emit(0xd, vec![]);
                    let done = self.mark(0x11);
                    self.loop_body(body, depth, 0)?;
                    self.emit(0xf8, vec![O::Target(head as u32)]);
                    self.patch(done);
                    self.end_loop()
                }
                _ => {
                    return Err(format!(
                        "unsupported statement {} {}",
                        s.raw_header.split([' ', '(']).next().unwrap_or(""),
                        s.raw_header
                    ))
                }
            }
        }
        self.scopes
            .as_mut()
            .unwrap()
            .leave_scope()
            .map_err(|e| format!("{e:?}"))?;
        Ok(())
    }
}

fn kind(e: &E) -> &'static str {
    match e {
        E::Call { .. } => "call",
        E::Index { .. } => "index",
        E::SafeMember { .. } => "safe_member",
        E::StaticMember { .. } => "static_member",
        E::TypeFilter { .. } => "filter",
        E::ObjectInitializer { .. } => "object_initializer",
        E::Group(..) => "group",
        E::TypePath(..) => "path",
        _ => "other",
    }
}

// Only split dimensions outside strings and nested indexes. A bare []
// declares a list but does not allocate a sized array.
pub(super) fn array_suffix(s: &str) -> Result<(&str, Option<String>)> {
    let Some(i) = s.find('[') else {
        return Ok((s, None));
    };
    let mut dimensions = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let rest = &s[i..];
    for token in dm_syntax::lex_spans(rest).tokens {
        match token.text(rest) {
            "[" => {
                if depth == 0 {
                    start = token.span.end
                }
                depth += 1;
            }
            "]" => {
                depth = depth.checked_sub(1).ok_or("unmatched dimension")?;
                if depth == 0 {
                    dimensions.push(rest[start..token.span.start].trim())
                }
            }
            t if depth == 0 && !t.trim().is_empty() => {
                return Err(format!("invalid dimension {t}"))
            }
            _ => {}
        }
    }
    if depth != 0 || dimensions.is_empty() {
        return Err("missing array dimension".into());
    }
    if dimensions.iter().all(|x| x.is_empty()) {
        return Ok((s[..i].trim(), None));
    }
    if dimensions.iter().any(|x| x.is_empty()) {
        return Err("mixed empty dimensions".into());
    }
    Ok((
        s[..i].trim(),
        Some(format!("new /list({})", dimensions.join(","))),
    ))
}

fn assignment_op(op: &str) -> Result<u32> {
    Ok(match op {
        "=" => 0x34,
        "+=" => 0x45,
        "-=" => 0x46,
        "*=" => 0x47,
        "/=" => 0x48,
        "%=" => 0x49,
        "&=" => 0x4a,
        "|=" => 0x4b,
        "^=" => 0x4c,
        "<<=" => 0x4d,
        ">>=" => 0x4e,
        _ => return Err(format!("unsupported assignment {op}")),
    })
}

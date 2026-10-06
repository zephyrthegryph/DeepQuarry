//! Allocation-independent authored declaration schemas and classifiers.
use super::*;
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum DefaultShape {
    Missing,
    Null,
    Number(u32),
    Text(String),
    Resource(String),
    Path(String),
    Runtime(String),
}
/// Literal list layout preserves source order and associative keys. Each
/// value remains a symbolic expression whose observed semantic dependencies
/// are recorded by constant/lowering queries when resolved in its owner scope.
#[derive(Clone, Serialize, Deserialize)]
pub(super) enum ListEntryPlan {
    Value(String),
    Association { key: String, value: String },
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct DeclarationDefaultPlan {
    pub name: String,
    pub parts: Vec<String>,
    pub initial: Option<String>,
    pub is_tmp: bool,
    pub is_const: bool,
    pub is_static: bool,
    pub dynamic: Result<String, String>,
    pub shape: DefaultShape,
    #[serde(default)]
    pub list_entries: Option<Vec<ListEntryPlan>>,
}

pub(super) fn collect_type_items<'a>(items: &'a [Item], output: &mut Vec<&'a Item>) {
    for item in items {
        if item.kind == ItemKind::Type && item.header.trim() != "/world" {
            output.push(item);
            collect_type_items(&item.children, output);
        }
    }
}

pub(super) fn declared_variable_type(header: &str) -> Option<(String, String)> {
    let raw = header
        .trim()
        .strip_prefix("/var/")
        .or_else(|| header.trim().strip_prefix("var/"))
        .or_else(|| {
            header
                .trim()
                .rsplit_once("/var/")
                .map(|(_, variable)| variable)
        })?;
    let declaration = raw.split_once('=').map_or(raw, |(name, _)| name).trim();
    let mut parts = declaration.split('/').collect::<Vec<_>>();
    let raw_name = parts.pop()?.trim();
    let name = raw_name.split('[').next()?;
    if raw_name.contains('[') {
        return Some((name.into(), "/list".into()));
    }
    let type_parts = parts
        .into_iter()
        .filter(|part| !matches!(*part, "global" | "static" | "const" | "tmp"))
        .collect::<Vec<_>>();
    (!name.is_empty() && !type_parts.is_empty())
        .then(|| (name.to_owned(), format!("/{}", type_parts.join("/"))))
}

pub(super) fn normalize_dynamic_expression(
    value: &str,
    type_parts: &[&str],
    declaration: &str,
) -> Result<String, String> {
    let Some(arguments) = value.trim().strip_prefix("new") else {
        return Ok(value.into());
    };
    let arguments = arguments.trim();
    // An explicit constructor type remains unchanged. Only a missing type
    // inherits the declaration's type, including constructors with arguments.
    if !arguments.is_empty() && !arguments.starts_with('(') {
        return Ok(value.into());
    }
    if type_parts.contains(&"list") && matches!(arguments, "" | "()") {
        return Ok("list()".into());
    }
    let path: Vec<_> = type_parts
        .iter()
        .copied()
        .filter(|part| !matches!(*part, "global" | "static" | "const" | "tmp"))
        .collect();
    if path.is_empty() {
        return Err(format!(
            "untyped new initializer is unsupported: {declaration}"
        ));
    }
    // List element annotations describe elements, not the list constructor.
    let path = if path.contains(&"list") {
        "list".into()
    } else {
        path.join("/")
    };
    Ok(format!(
        "new /{path}{}",
        if arguments.is_empty() {
            "()"
        } else {
            arguments
        }
    ))
}

pub(super) fn numeric(value:&str)->bool {value.bytes().any(|byte|byte.is_ascii_digit())&&value.bytes().all(|byte|byte.is_ascii_digit()||matches!(byte,b'.'|b'+'|b'-'|b'e'|b'E'))&&value.parse::<f32>().is_ok()}
/// Purity is syntactic: no symbol lookup, calls, mutation, or type binding.
/// Normal semantic evaluation still determines the value on the first build.
pub(super) fn closed_arithmetic(value:&str)->bool {
 if !value.bytes().any(|byte|byte.is_ascii_digit()){return false;}
 // Cheap rejection prevents parsing ordinary named defaults during prefetch.
 if !value.bytes().all(|byte|byte.is_ascii_digit()||byte.is_ascii_whitespace()||matches!(byte,b'.'|b'e'|b'E'|b'+'|b'-'|b'*'|b'/'|b'%'|b'&'|b'|'|b'^'|b'~'|b'!'|b'<'|b'>'|b'='|b'('|b')'|b'?'|b':')){return false;}
 fn closed(expr:&dm_syntax::Expr)->bool {use dm_syntax::ExprKind;match &expr.kind {
  ExprKind::Literal(text)=>numeric(text),ExprKind::Group(value)=>closed(value),
  ExprKind::Unary {op,value}=>matches!(op.as_str(),"+"|"-"|"~"|"!")&&closed(value),
  ExprKind::Binary {op,lhs,rhs}=>matches!(op.as_str(),"+"|"-"|"*"|"/"|"%"|"**"|"&"|"|"|"^"|"<<"|">>"|"=="|"!="|"<"|">"|"<="|">="|"&&"|"||")&&closed(lhs)&&closed(rhs),
  ExprKind::Conditional {condition,then_value,else_value}=>closed(condition)&&closed(then_value)&&closed(else_value),_=>false,
 }}
 const_eval::parsed_expression(value).is_some_and(|expr|closed(&expr))
}
pub(super) fn closed_expression(source:&str)->bool {
 fn closed(expr:&dm_syntax::Expr,depth:usize)->bool {
  if depth>64{return false;}use dm_syntax::ExprKind;
  match &expr.kind {
   ExprKind::Literal(value)=>literal_scalar(value),ExprKind::Ident(name)=>name=="null",
   ExprKind::Group(value)=>closed(value,depth+1),
   ExprKind::Unary {op,value}=>matches!(op.as_str(),"+"|"-"|"~"|"!")&&closed(value,depth+1),
   ExprKind::Binary {op,lhs,rhs}=>matches!(op.as_str(),"="|"+"|"-"|"*"|"/"|"%"|"**"|"&"|"|"|"^"|"<<"|">>"|"=="|"!="|"<"|">"|"<="|">="|"&&"|"||")&&closed(lhs,depth+1)&&closed(rhs,depth+1),
   ExprKind::Call {callee,args}=>matches!(&callee.kind,ExprKind::Ident(name) if name=="list")&&args.iter().all(|arg|closed(arg,depth+1)),_=>false,
  }
 }
 const_eval::parsed_expression(source).is_some_and(|expr|closed(&expr,0))
}
pub(super) fn closed_list(source:&str)->bool{source.trim_start().starts_with("list(")&&closed_expression(source)}
pub(super) fn closed_producer_source(source:&str)->bool{eligible(source)&&closed_expression(source.split_once('=').map_or("null",|(_,value)|value.trim()))}
pub(super) fn literal_scalar(value:&str)->bool {value=="null"||numeric(value)||(value.len()>=2&&value.starts_with('"')&&value.ends_with('"')&&!value[1..value.len()-1].contains(['[',']','\\','"']))||(value.len()>=2&&value.starts_with('\'')&&value.ends_with('\''))}
pub(super) fn literal(value:&str)->bool {value=="null"||numeric(value)||closed_arithmetic(value)||(value.len()>=2&&value.starts_with('"')&&value.ends_with('"')&&!value[1..value.len()-1].contains(['[',']','\\','"']))||(value.len()>=2&&value.starts_with('\'')&&value.ends_with('\''))}
pub(super) fn eligible_variable(source:&str)->bool {let (name,value)=source.split_once('=').unwrap_or((source,"null"));name.trim().starts_with("var/")&&!name.contains(['[',']'])&&(literal(value.trim())||closed_list(value.trim()))}
pub(super) fn eligible(source:&str)->bool {
 if eligible_variable(source){return true;}
 let Some((name,value))=source.split_once('=')else{return false;};let name=name.trim();let value=value.trim();
 match name {
  "name"|"desc"|"icon_state"|"maptext"|"text"|"suffix"=>value=="null"||(value.len()>=2&&value.starts_with('"')&&value.ends_with('"')&&!value[1..value.len()-1].contains(['[',']','\\','"'])),
  "icon"=>value=="null"||(value.len()>=2&&value.starts_with('\'')&&value.ends_with('\'')),
  "density"|"opacity"|"layer"|"dir"|"maptext_width"|"maptext_height"|"maptext_x"|"maptext_y"|"mouse_opacity"|"animate_movement"=>numeric(value),
  _=>false,
 }
}

pub(super) fn operation_key(owner:&str,source:&str)->String {let mut hash=Sha256::new();hash.update(b"authored-operation-source-v1\0");hash.update(env!("DM_SEMANTIC_SOURCE_FINGERPRINT"));hash.update((owner.len()as u64).to_le_bytes());hash.update(owner);hash.update((source.len()as u64).to_le_bytes());hash.update(source);format!("{:x}",hash.finalize())}

/// The authored header projection shared by full default derivation and
/// source-owner recipes. It borrows initializer text and does not parse an
/// expression, allocate list entries, or access the optional default cache.
pub(super) struct DeclarationHeader<'a> {
    pub name: &'a str,
    pub initial: Option<&'a str>,
    pub parts: Vec<&'a str>,
}
impl DeclarationHeader<'_> {
    pub fn is_const(&self)->bool { self.parts.contains(&"const") }
}
pub(super) fn declaration_header(source:&str)->Result<DeclarationHeader<'_>,String> {
    let raw=source.strip_prefix("/var/").or_else(||source.strip_prefix("var/"))
        .ok_or_else(||format!("unsupported variable declaration: {source}"))?;
    let (raw_name,initial)=raw.split_once('=').map_or((raw.trim(),None),|(name,value)|(name.trim(),Some(value.trim())));
    let mut parts:Vec<_>=raw_name.split('/').collect();
    let name=parts.pop().unwrap_or_default();
    if name.is_empty(){return Err(format!("unsupported variable declaration: {source}"));}
    Ok(DeclarationHeader{name,initial,parts})
}
pub(super) fn derive_declaration(source:&str)->Result<DeclarationDefaultPlan,String> {
    let header=declaration_header(source)?;
    let name=header.name.to_owned();
    let initial=header.initial.map(str::to_owned);
    let parts:Vec<String>=header.parts.iter().map(|part|(*part).to_owned()).collect();
    let borrowed=header.parts;
    let dynamic = initial.as_deref().map_or_else(
        || Ok(String::new()),
        |value| normalize_dynamic_expression(value, &borrowed, source),
    );
    let shape = match initial.as_deref() {
        None => DefaultShape::Missing,
        Some("null") => DefaultShape::Null,
        Some(value) if value.parse::<f32>().is_ok() => {
            DefaultShape::Number(value.parse::<f32>().unwrap().to_bits())
        }
        Some(value) if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 => {
            DefaultShape::Text(value[1..value.len() - 1].to_owned())
        }
        Some(value) if value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2 => {
            DefaultShape::Resource(value[1..value.len() - 1].replace('\\', "/"))
        }
        Some(value) if value.starts_with('/') => DefaultShape::Path(value.to_owned()),
        Some(value) => DefaultShape::Runtime(value.to_owned()),
    };
    let list_entries = initial.as_deref().and_then(|source| {
        let parsed = const_eval::parsed_expression(source)?;
        let dm_syntax::ExprKind::Call { callee, args } = &parsed.kind else {
            return None;
        };
        if !matches!(&callee.kind,dm_syntax::ExprKind::Ident(name) if name=="list") {
            return None;
        }
        let text = |expr: &dm_syntax::Expr| {
            source
                .get(expr.span.start..expr.span.end)
                .unwrap_or(source)
                .to_owned()
        };
        Some(
            args.iter()
                .map(|arg| {
                    if let dm_syntax::ExprKind::Binary { op, lhs, rhs } = &arg.kind {
                        if op == "=" {
                            return ListEntryPlan::Association {
                                key: text(lhs),
                                value: text(rhs),
                            };
                        }
                    }
                    ListEntryPlan::Value(text(arg))
                })
                .collect(),
        )
    });
    let plan = DeclarationDefaultPlan {
        name,
        is_tmp: parts.iter().any(|p| p == "tmp"),
        is_const: parts.iter().any(|p| p == "const"),
        is_static: parts.iter().any(|p| p == "static" || p == "global"),
        parts,
        initial,
        dynamic,
        shape,
        list_entries,
    };
    Ok(plan)
}

/// Owner-local declaration derivation, independent of output allocation. Child
/// indexes preserve author order without retaining procedure bodies or offsets.
/// Parent identity is symbolic; inherited constant observations are recorded by
/// the existing constant query when the allocator resolves each initializer.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct OwnerFieldExpression {
    pub name: String,
    pub expression: Option<String>,
    pub constant: bool,
    pub override_only: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct OwnerDeclarationPlan {
    #[serde(skip)] pub source_lease:Option<Arc<dm_output::retained_memory::AllocationReservation>>,
    pub identity: String,
    pub semantic_identity: String,
    pub expressions: Vec<OwnerFieldExpression>,
    pub explicit_parent: Option<String>,
    /// Ordinals in declaration_members, never raw AST child positions.
    pub const_member_ordinals: Vec<usize>,
    /// Source-ordered operation addresses, produced with the authored owner.
    /// Required so legacy plans cannot silently omit eligible members.
    pub operation_keys: Vec<String>,
    /// (declaration-member ordinal, operation-key ordinal), independent of proc
    /// positions. None retains exact source classification for excluded kinds.
    pub operation_members: Option<Vec<(usize,usize)>>,
    pub closed_member_program: bool,
    pub mutable_names: HashSet<String>,
    pub field_types: dm_codegen_byond::CompactMap<String, String>,
    #[serde(default)] pub field_types_root:[u8;32],
    #[serde(default)] pub field_types_bytes:usize,
}
/// Current source-roster v7 inline marker expands to this exact producer shape.
/// The publisher calls the ordinary owner producer first, then verifies every
/// field before eliding an addressed leaf. No syntax heuristic issues a marker.
pub(super) fn empty_owner_plan(identity:String)->OwnerDeclarationPlan {
 let field_types=dm_codegen_byond::CompactMap::default();
 let ordered:Vec<(&String,&String)>=Vec::new();
 let field_types_root=crate::content_hash::compact(b"owner-binding-field-types-v1",&ordered).expect("serializable empty field types");
 let explicit_parent:Option<String>=None;let expressions:Vec<OwnerFieldExpression>=Vec::new();
 let semantic_identity=format!("{:x}",Sha256::digest(serde_json::to_vec(&(&explicit_parent,&expressions)).expect("serializable empty owner")));
 OwnerDeclarationPlan{source_lease:None,identity,semantic_identity,expressions,explicit_parent,const_member_ordinals:Vec::new(),operation_keys:Vec::new(),operation_members:Some(Vec::new()),closed_member_program:true,mutable_names:HashSet::new(),field_types_root,field_types_bytes:field_types.storage_bytes(),field_types}
}
pub(super) fn is_empty_owner_plan(plan:&OwnerDeclarationPlan)->bool {
 let canonical=empty_owner_plan(String::new());
 plan.explicit_parent.is_none()&&plan.expressions.is_empty()&&plan.const_member_ordinals.is_empty()
  &&plan.operation_keys.is_empty()&&plan.operation_members.as_ref().is_some_and(Vec::is_empty)
  &&plan.closed_member_program&&plan.mutable_names.is_empty()&&plan.field_types.is_empty()
  &&plan.field_types_root==canonical.field_types_root&&plan.field_types_bytes==canonical.field_types_bytes
  &&plan.semantic_identity==canonical.semantic_identity
}
pub(super) fn declaration_members(item:&Item)->impl Iterator<Item=(usize,&Item)> {
    item.children.iter().enumerate().filter(|(_,child)|matches!(child.kind,ItemKind::Var|ItemKind::Unknown|ItemKind::Statement))
}
pub(super) fn owner_key(item:&Item)->String {
    let mut hash=Sha256::new();hash.update(b"owner-declaration-members-v6");hash.update((item.header.len()as u64).to_le_bytes());hash.update(item.header.as_bytes());
    for(_,child)in declaration_members(item){
        hash.update([child.kind as u8]);hash.update((child.header.len()as u64).to_le_bytes());hash.update(child.header.as_bytes());
    }
    // Rare non-declaration children that the operation classifier consumes
    // must also belong to this result's exact input identity.
    for child in &item.children {
        if !matches!(child.kind,ItemKind::Var|ItemKind::Unknown|ItemKind::Statement)
            && eligible(&child.header) {
            hash.update([child.kind as u8]);hash.update((child.header.len()as u64).to_le_bytes());hash.update(child.header.as_bytes());
        }
    }
    format!("{:x}",hash.finalize())
}

/// Conservative live derivation allowance for the consumed header projection.
/// Each member contributes at most one expression/type/name and operation key;
/// geometric vector growth and temporary semantic encodings are included. Body
/// subtrees are borrowed and are not part of the owner declaration result.
pub(super) fn owner_derivation_reservation(item:&Item)->usize {
    item.children.iter().fold(4096usize.saturating_add(item.header.len().saturating_mul(32)),|bytes,child|
        bytes.saturating_add(2048).saturating_add(child.header.len().saturating_mul(32)))
}

// The semantic source DAG owns persisted owner plans. This is the pure miss
// producer; a second JSON owner cache would read/write the same result again.
pub(super) fn owner(item: &Item) -> Arc<OwnerDeclarationPlan> {
    let key=owner_key(item);
    let mut plan = OwnerDeclarationPlan { source_lease:None,identity:key.clone(), semantic_identity:String::new(), expressions:Vec::new(), explicit_parent: None, const_member_ordinals: Vec::new(), operation_keys:Vec::new(), operation_members:Some(Vec::new()),closed_member_program:true, mutable_names: HashSet::new(), field_types: Default::default(),field_types_root:[0;32],field_types_bytes:0 };
    let mut member_ordinal=0;
    for child in &item.children {
        let ordinal=member_ordinal;
        let member=matches!(child.kind,ItemKind::Var|ItemKind::Unknown|ItemKind::Statement);
        let eligible=eligible(&child.header);
        if eligible{
            let operation=plan.operation_keys.len();plan.operation_keys.push(operation_key(item.header.trim(),&child.header));
            if member{if let Some(rows)=&mut plan.operation_members{rows.push((ordinal,operation));}}
            else{plan.operation_members=None;}
        }
        if member{
            if !child.header.trim().starts_with("parent_type")&&!eligible{plan.closed_member_program=false;}
            member_ordinal+=1;
        }
        if plan.explicit_parent.is_none() {
            plan.explicit_parent = child.header.trim().strip_prefix("parent_type")
                .and_then(|tail|tail.trim().strip_prefix('=').map(|value|value.trim().to_owned()));
        }
        if child.kind != ItemKind::Var {
            if matches!(child.kind, ItemKind::Statement | ItemKind::Unknown) {
                if let Some((name, value)) = child.header.split_once('=') {
                    if name.trim() != "parent_type" {
                        plan.expressions.push(OwnerFieldExpression { name:name.trim().to_owned(), expression:Some(value.trim().to_owned()), constant:false, override_only:true });
                    }
                }
            }
            continue;
        }
        if let Ok(declaration) = declaration_header(child.header.trim()) {
            let name = declaration.name.split('[').next().unwrap_or(&declaration.name).to_owned();
            let expression = if declaration.name.contains('[') { "list()".to_owned() }
                else { declaration.initial.unwrap_or("null").to_owned() };
            plan.expressions.push(OwnerFieldExpression {name, expression:Some(expression), constant:declaration.is_const(), override_only:false});
        }
        if let Some((name, ty)) = declared_variable_type(&child.header) { plan.field_types.insert(name, ty); }
        let is_const = child.header.split('=').next().is_some_and(|header|header.split('/').any(|part|part.trim()=="const"));
        if is_const { plan.const_member_ordinals.push(ordinal); }
        else if let Some(name) = child.header.split('=').next().and_then(|header|header.trim().rsplit('/').next()) { plan.mutable_names.insert(name.to_owned()); }
    }
    let ordered:Vec<_>=plan.field_types.iter().collect();
    plan.field_types_root=crate::content_hash::compact(b"owner-binding-field-types-v1",&ordered).expect("serializable authored field-type pairs");
    plan.field_types_bytes=plan.field_types.storage_bytes()+plan.field_types.iter().map(|(a,b)|a.capacity()+b.capacity()+64).sum::<usize>();
    let mut semantic=Sha256::new();
    semantic.update(serde_json::to_vec(&(&plan.explicit_parent,&plan.expressions)).unwrap_or_default());
    plan.semantic_identity=format!("{:x}",semantic.finalize());
    Arc::new(plan)
}
/// Derive only the missing owners selected by the semantic source DAG. That
/// caller publishes/reuses the result; this producer has no second owner cache.
pub(super) fn owner_batch(items: &[&Item], workers:usize) -> Vec<Arc<OwnerDeclarationPlan>> {
    let limits=dm_work::WorkLimits {workers:workers.clamp(1,4),max_active_bytes:8*1024*1024};
    let mut output=Vec::with_capacity(items.len());
    for chunk in items.chunks(4096) {
        let plans=dm_work::map_ordered(chunk,limits,|item|item.header.len()+item.children.iter().map(|child|child.header.len()+128).sum::<usize>(),|item|owner(item))
            .unwrap_or_else(|_|chunk.iter().map(|item|owner(item)).collect());
        output.extend(plans);
    }
    output
}


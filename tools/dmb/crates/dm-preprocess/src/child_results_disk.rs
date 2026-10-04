//! Durable occurrence recipes are input-license payloads, never semantic effects.
//! Their same-store edges own each addressed descendant source receipt.
use super::*;
use dm_store::{QueryResultDescriptor,QueryResultRecord,QueryResults,Store};
const NAMESPACE:&str="preprocess-child-result-recipes-v1";
const LIMIT:usize=2*1024*1024;
#[derive(Serialize,Deserialize)]
struct Row{path:PathBuf,writes:Vec<(String,Option<Macro>)>,directories:Vec<FileDirChange>,effect:[u8;32],reads:QueryResultDescriptor,#[serde(default)] license:child_results::MacroLicense}
#[derive(Serialize,Deserialize)]
struct Root{version:u8,pages:Vec<QueryResultDescriptor>}
fn addressed(query:&QueryResults,payload:Vec<u8>,dependencies:Vec<dm_store::Key>,stage:Option<&dm_store::ProducerStage>)->Result<QueryResultDescriptor,String>{
 let key=format!("{:x}",Sha256::digest(&payload));match stage{Some(stage)=>query.publish_owned(&[QueryResultRecord{key,payload,dependencies}],stage,None),None=>query.publish(&[QueryResultRecord{key,payload,dependencies}],None)}.map_err(|e|e.to_string())?.pop().ok_or("recipe publication missing descriptor".into())
}
pub(super) fn publish(store:&Store,recipes:&[child_results::Recipe],project:&Path)->Result<Option<QueryResultDescriptor>,String>{
 publish_inner(store,recipes,project,None).map(|(root,_)|root)
}
pub(super) fn publish_owned(store:&Store,recipes:&[child_results::Recipe],project:&Path,stage:&dm_store::ProducerStage)->Result<(Option<QueryResultDescriptor>,Vec<dm_store::Key>),String>{publish_inner(store,recipes,project,Some(stage))}
fn publish_inner(store:&Store,recipes:&[child_results::Recipe],project:&Path,stage:Option<&dm_store::ProducerStage>)->Result<(Option<QueryResultDescriptor>,Vec<dm_store::Key>),String>{
 if recipes.is_empty(){return Ok((None,Vec::new()));}if recipes.len()>1024{return Err("child recipe count bound".into());}
 let query=QueryResults::new(store.clone(),NAMESPACE).map_err(|e|e.to_string())?;
 let mut pages=Vec::new();let mut rows=Vec::new();let mut bytes=0usize;let mut total=0usize;let mut leases=Vec::<readset_transport::PublishedReads>::new();let mut lease_bytes=0usize;
 let flush=|rows:&mut Vec<Row>,pages:&mut Vec<QueryResultDescriptor>,leases:&mut Vec<readset_transport::PublishedReads>|->Result<(),String>{
  let payload=serde_json::to_vec(rows).map_err(|e|e.to_string())?;if payload.len()>1024*1024{return Err("recipe page payload bound".into());}
  let dependencies=rows.iter().map(|row|row.reads.locator()).collect();pages.push(addressed(&query,payload,dependencies,stage)?);for lease in leases.drain(..){lease.parent_published()?;}rows.clear();Ok(())
 };
 for recipe in recipes{
  let reads=readset_transport::publish(store,&recipe.result.current(),project)?;
  if !rows.is_empty()&&lease_bytes.saturating_add(reads.retained_bytes())>8*1024*1024{flush(&mut rows,&mut pages,&mut leases)?;bytes=0;lease_bytes=0;}
  let descriptor=reads.descriptor.clone();
  if let Some(stage)=stage{let witnesses=store.witness_many(&[descriptor.locator()],4096,None).map_err(|e|e.to_string())?;match stage.retain_named(&witnesses,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("recipe readset handoff conflict".into())}}
  let row=Row{path:recipe.path.strip_prefix(project).unwrap_or(&recipe.path).to_path_buf(),writes:recipe.writes.clone(),directories:recipe.directories.iter().map(|change|match change{FileDirChange::Push(path,value)=>FileDirChange::Push(path.strip_prefix(project).unwrap_or(path).to_path_buf(),value.clone()),FileDirChange::Pop=>FileDirChange::Pop}).collect(),effect:recipe.result.effect,reads:descriptor,license:recipe.result.license()};
  let size=serde_json::to_vec(&row).map_err(|e|e.to_string())?.len();total=total.saturating_add(size+2);if total>LIMIT{return Err("recipe transport exceeds2MiB".into());}
  if !rows.is_empty()&&(rows.len()>=64||bytes.saturating_add(size)>512*1024){flush(&mut rows,&mut pages,&mut leases)?;bytes=0;lease_bytes=0;}
  bytes+=size;rows.push(row);lease_bytes+=reads.retained_bytes();leases.push(reads);
 }
 if !rows.is_empty(){flush(&mut rows,&mut pages,&mut leases)?;}
 if pages.len()>1023{return Err("recipe root fanout bound".into());}
 let payload=serde_json::to_vec(&Root{version:1,pages:pages.clone()}).map_err(|e|e.to_string())?;
 if payload.len()>32*1024{return Err("recipe root metadata bound".into());}
 let mut complete=pages.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
 let root=addressed(&query,payload,complete.clone(),stage)?;complete.push(root.locator());Ok((Some(root),complete))
}
pub(super) fn read(store:&Store,descriptor:&QueryResultDescriptor,project:&Path,expected:&BTreeMap<PathBuf,[u8;32]>)->Result<(Arc<[child_results::Recipe]>,Arc<dependency_reads::ReadNode>),String>{
 let query=QueryResults::new(store.clone(),NAMESPACE).map_err(|e|e.to_string())?;
 let bytes=query.read_many(std::slice::from_ref(descriptor),32*1024,32*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("recipe root missing")?;
 if descriptor.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("recipe root addressed identity mismatch".into());}
 let root:Root=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;if root.version!=1||root.pages.len()>1023{return Err("recipe root schema/fanout bound".into());}
 let mut recipes=Vec::new();let mut encoded=0usize;let mut retained=0usize;
 for group in root.pages.chunks(4){let payloads=query.read_many(group,1024*1024,4*1024*1024,None).map_err(|e|e.to_string())?;
  for(page,bytes)in group.iter().zip(payloads){let bytes=bytes.ok_or("recipe page missing")?;encoded+=bytes.len();if encoded>LIMIT||page.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("recipe page extent/identity bound".into());}
   let rows:Vec<Row>=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;if rows.is_empty()||rows.len()>64{return Err("recipe page row count bound".into());}
   for row in rows{if recipes.len()>=1024{return Err("recipe count bound".into());}
    let reads=readset_transport::read(store,&row.reads,project)?;
    let path=normalize(project.join(row.path));
    let directories=row.directories.into_iter().map(|change|match change{FileDirChange::Push(path,value)=>FileDirChange::Push(normalize(project.join(path)),value),FileDirChange::Pop=>FileDirChange::Pop}).collect::<Vec<_>>();
    let result=child_results::ChildResult::restore(row.effect,Arc::clone(&reads),row.license).ok_or("recipe result slot capacity exhausted")?;
    let charge=256+result.license_budget+path.as_os_str().len()*2+serde_json::to_vec(&row.writes).map_err(|e|e.to_string())?.len()*3+serde_json::to_vec(&directories).map_err(|e|e.to_string())?.len()*3;
    retained=retained.saturating_add(charge).saturating_add(reads.charge);if retained>8*1024*1024{return Err("recipe retained closure exceeds8MiB".into());}
    recipes.push(child_results::Recipe{path,writes:row.writes,directories,result,charge});
   }
  }
 }
 let node=dependency_reads::DependencyReads::compose(recipes.iter().map(|recipe|dependency_reads::ReadRoot::Result(Arc::clone(&recipe.result))).collect());
 // This is an equality between stored authenticated proofs, not a test against
 // today's source. Dirty children must remain demandable after a cold restart.
 if node.flatten(project,MAX_CACHED_PATHS).as_ref()!=Some(expected){return Err("recipe closure differs from authenticated parent input".into());}
 Ok((Arc::from(recipes),node))
}

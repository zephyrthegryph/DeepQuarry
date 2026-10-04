//! The ordinary certificate producer's chunked immutable columns. Ordinals
//! remain page-local; manifests own every column through the common stage.
use super::*;
pub(super) const MAGIC:&[u8;8]=b"DMCERT02";
const COLUMN_MAGIC:&[u8;8]=b"DMCOL002";
const COLUMN_BYTES:usize=512*1024;
const MANIFEST_BYTES:usize=128*1024;
#[derive(Serialize,Deserialize)]
struct Column{start:u32,count:u32,digest:dm_store::Digest256}
#[derive(Serialize,Deserialize)]
struct Manifest{version:u8,facts:u32,values:u32,headers:u32,columns:Vec<(u8,Column)>}
pub(super) struct Encoded{pub records:Vec<(dm_store::Key,Vec<u8>)>,pub name:String}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"invalid certificate column source")}
fn pressure()->io::Error{io::Error::new(io::ErrorKind::InvalidInput,"certificate column source budget")}
fn encode_rows<T:Serialize>(kind:u8,rows:&[T])->io::Result<Vec<u8>>{
 let mut bytes=dm_store::BoundedBytes::new(COLUMN_BYTES);std::io::Write::write_all(&mut bytes,COLUMN_MAGIC)?;std::io::Write::write_all(&mut bytes,&[kind])?;
 rows.serialize(&mut rmp_serde::Serializer::new(&mut bytes)).map_err(io::Error::other)?;Ok(bytes.into_inner())
}
pub(super) fn encode(p:&Persistence,page:&CertificatePage)->Option<Encoded>{
 if page.facts.len()>64000||page.values.len()>64000||page.headers.len()>1024{return None;}
 let mut records=Vec::new();let mut columns=Vec::new();
 fn column<T:Serialize>(p:&Persistence,kind:u8,rows:&[T],window:usize,records:&mut Vec<(dm_store::Key,Vec<u8>)>,columns:&mut Vec<(u8,Column)>)->Option<()>{
  fn group<T:Serialize>(p:&Persistence,kind:u8,start:usize,rows:&[T],records:&mut Vec<(dm_store::Key,Vec<u8>)>,columns:&mut Vec<(u8,Column)>)->Option<()>{
   let bytes=match encode_rows(kind,rows){Ok(bytes)=>bytes,Err(_)if rows.len()>1=>{
    let middle=rows.len()/2;group(p,kind,start,&rows[..middle],records,columns)?;return group(p,kind,start+middle,&rows[middle..],records,columns);
   },Err(_)=>return None};
   if columns.len()>=512||records.iter().map(|(_,bytes)|bytes.len()).sum::<usize>().saturating_add(bytes.len())>PAGE_RAW_BYTES{return None;}
   let digest=dm_store::Digest256::new(Sha256::digest(&bytes).into());
   records.push((dm_store::Key::new(&p.certificate_pages_namespace,crate::content_hash::text(digest.into_bytes())),bytes));
   columns.push((kind,Column{start:start as u32,count:rows.len() as u32,digest}));Some(())
  }
  for(start,rows)in rows.chunks(window).enumerate(){group(p,kind,start*window,rows,records,columns)?;}Some(())
 }
 column(p,1,&page.facts,512,&mut records,&mut columns)?;column(p,2,&page.values,512,&mut records,&mut columns)?;column(p,3,&page.headers,32,&mut records,&mut columns)?;
 if columns.len()>512{return None;}
 // Same positional row serializers as CertificatePage: subtract each emitted
 // column's tag and array prefix, then add the original page/version and three
 // array prefixes. This measures the old logical source bound without building
 // a second whole-page byte buffer.
 let array_prefix=|count:usize|if count<16{1usize}else if count<=u16::MAX as usize{3}else{5};
 let row_bytes=records.iter().zip(&columns).try_fold(0usize,|total,((_,bytes),(_,column))|{
  total.checked_add(bytes.len().checked_sub(9+array_prefix(column.count as usize))?)
 })?;
 let logical_bytes=row_bytes.checked_add(2+array_prefix(page.facts.len())+array_prefix(page.values.len())+array_prefix(page.headers.len()))?;
 if logical_bytes>PAGE_RAW_BYTES{return None;}
 let manifest=Manifest{version:2,facts:page.facts.len() as u32,values:page.values.len() as u32,headers:page.headers.len() as u32,columns};
 let mut bytes=dm_store::BoundedBytes::new(MANIFEST_BYTES);std::io::Write::write_all(&mut bytes,MAGIC).ok()?;
 manifest.serialize(&mut rmp_serde::Serializer::new(&mut bytes)).ok()?;let bytes=bytes.into_inner();let name=format!("{:x}",Sha256::digest(&bytes));
 let root=dm_store::Key::new(&p.certificate_pages_namespace,&name);
 records.push((root.clone(),bytes));Some(Encoded{records,name})
}
fn manifest(bytes:&[u8])->io::Result<Manifest>{
 if !bytes.starts_with(MAGIC)||bytes.len()>MANIFEST_BYTES{return Err(invalid());}
 let mut fields=msgpack_budget::Array::new(&bytes[8..],5)?;if fields.len()!=5{return Err(invalid());}
 let version=rmp_serde::from_slice(fields.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;
 let facts=rmp_serde::from_slice(fields.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;
 let values=rmp_serde::from_slice(fields.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;
 let headers=rmp_serde::from_slice(fields.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;
 let encoded=fields.next()?.ok_or_else(invalid)?;fields.finish()?;
 let mut rows=msgpack_budget::Array::new(encoded,512)?;let mut columns=Vec::with_capacity(rows.len());
 while let Some(row)=rows.next()?{if !msgpack_budget::preflight(row,128*1024)?{return Err(pressure());}columns.push(rmp_serde::from_slice(row).map_err(|_|invalid())?);}rows.finish()?;
 let manifest=Manifest{version,facts,values,headers,columns};
 if manifest.version!=2||manifest.facts>64000||manifest.values>64000||manifest.headers>1024||manifest.columns.len()>512{return Err(invalid());}
 let mut ends=[0u32;3];let mut previous=0;
 for(kind,column)in &manifest.columns{
  if !(1..=3).contains(kind)||*kind<previous||column.count==0||column.count>if *kind==3{32}else{512}{return Err(invalid());}
  let end=&mut ends[*kind as usize-1];if column.start!=*end{return Err(invalid());}*end=end.checked_add(column.count).ok_or_else(invalid)?;previous=*kind;
 }
 if ends!=[manifest.facts,manifest.values,manifest.headers]{return Err(invalid());}Ok(manifest)
}
pub(super) fn complete(bytes:&[u8])->bool{bytes.starts_with(MAGIC)||bytes.starts_with(COLUMN_MAGIC)}
pub(super) fn edges(p:&Persistence,key:&dm_store::Key,bytes:&[u8])->io::Result<Option<Vec<dm_store::Key>>>{
 if !bytes.starts_with(MAGIC){return Ok(None);}
 if format!("{:x}",Sha256::digest(bytes))!=key.name{return Err(invalid());}
 Ok(Some(manifest(bytes)?.columns.into_iter().map(|(_,column)|dm_store::Key::new(&p.certificate_pages_namespace,crate::content_hash::text(column.digest.into_bytes()))).collect()))
}
fn load_column(p:&Persistence,kind:u8,column:&Column)->io::Result<Vec<u8>>{
 let key=dm_store::Key::new(&p.certificate_pages_namespace,crate::content_hash::text(column.digest.into_bytes()));
 let bytes=p.store.read_many_bounded(&[key],COLUMN_BYTES,COLUMN_BYTES+32,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
 if bytes.len()<9||!bytes.starts_with(COLUMN_MAGIC)||bytes[8]!=kind||Sha256::digest(&bytes).as_slice()!=column.digest.as_bytes(){return Err(invalid());}Ok(bytes)
}
pub(super) fn decode_header(encoded:&[u8],max_pairs:usize)->io::Result<PackedHeader>{
 let mut fields=msgpack_budget::Array::new(encoded,2)?;if fields.len()!=2{return Err(invalid());}
 let head=fields.next()?.ok_or_else(invalid)?;let refs=fields.next()?.ok_or_else(invalid)?;fields.finish()?;
 if !msgpack_budget::preflight(head,2*1024*1024)?{return Err(pressure());}
 let header=rmp_serde::from_slice(head).map_err(|_|invalid())?;
 let mut refs=msgpack_budget::Array::new(refs,max_pairs)?;let mut witnesses=Vec::with_capacity(refs.len());
 while let Some(pair)=refs.next()?{let mut pair=msgpack_budget::Array::new(pair,2)?;if pair.len()!=2{return Err(invalid());}
  let fact=rmp_serde::from_slice(pair.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;
  let value=rmp_serde::from_slice(pair.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;pair.finish()?;witnesses.push((fact,value));
 }refs.finish()?;Ok(PackedHeader{header,witnesses})
}
pub(super) struct Selected{pub headers:BTreeMap<u32,PackedHeader>,pub facts:BTreeMap<u32,Vec<u8>>,pub values:BTreeMap<u32,Vec<u8>>}
pub(super) fn selected(p:&Persistence,bytes:&[u8],slots:&BTreeSet<u32>,budget:usize,max_pairs:usize)->io::Result<Selected>{
 let manifest=manifest(bytes)?;if slots.iter().any(|slot|*slot>=manifest.headers){return Err(invalid());}
 let mut output=Selected{headers:BTreeMap::new(),facts:BTreeMap::new(),values:BTreeMap::new()};let mut charge=bytes.len();let mut pairs=0usize;
 for(kind,column)in &manifest.columns{if *kind!=3||!slots.range(column.start..column.start+column.count).next().is_some(){continue;}
  let bytes=load_column(p,*kind,column)?;let mut rows=msgpack_budget::Array::new(&bytes[9..],32)?;if rows.len()!=column.count as usize{return Err(invalid());}
  for ordinal in column.start..column.start+column.count{let row=rows.next()?.ok_or_else(invalid)?;if !slots.contains(&ordinal){continue;}
   let predicted=row.len().saturating_mul(4).saturating_add(1024);if charge.saturating_add(predicted)>budget{return Err(pressure());}
   let header=decode_header(row,max_pairs.saturating_sub(pairs).min(64000))?;pairs+=header.witnesses.len();charge+=predicted;output.headers.insert(ordinal,header);
  }rows.finish()?;
 }
 let wanted_facts:BTreeSet<_>=output.headers.values().flat_map(|header|header.witnesses.iter().map(|(fact,_)|*fact)).collect();
 let wanted_values:BTreeSet<_>=output.headers.values().flat_map(|header|header.witnesses.iter().map(|(_,value)|*value)).collect();
 if wanted_facts.iter().any(|id|*id>=manifest.facts)||wanted_values.iter().any(|id|*id>=manifest.values){return Err(invalid());}
 for(kind,column)in &manifest.columns{let wanted=match kind{1=>&wanted_facts,2=>&wanted_values,_=>continue};
  if wanted.range(column.start..column.start+column.count).next().is_none(){continue;}
  let bytes=load_column(p,*kind,column)?;let mut rows=msgpack_budget::Array::new(&bytes[9..],512)?;if rows.len()!=column.count as usize{return Err(invalid());}
  for ordinal in column.start..column.start+column.count{let row=rows.next()?.ok_or_else(invalid)?;if !wanted.contains(&ordinal){continue;}
   let remaining=budget.saturating_sub(charge)/4;let payload=msgpack_budget::bytes(row,remaining)?;let predicted=payload.len().saturating_mul(4).saturating_add(256);
   if charge.saturating_add(predicted)>budget{return Err(pressure());}charge+=predicted;
   if *kind==1{output.facts.insert(ordinal,payload);}else{output.values.insert(ordinal,payload);}
  }rows.finish()?;
 }
 if output.headers.len()!=slots.len()||output.facts.len()!=wanted_facts.len()||output.values.len()!=wanted_values.len(){return Err(invalid());}Ok(output)
}
pub(super) fn full(p:&Persistence,bytes:&[u8])->io::Result<CertificatePage>{
 let manifest=manifest(bytes)?;let mut page=CertificatePage{version:1,facts:Vec::new(),values:Vec::new(),headers:Vec::new()};let mut charge=0usize;
 for(kind,column)in &manifest.columns{let bytes=load_column(p,*kind,column)?;let mut rows=msgpack_budget::Array::new(&bytes[9..],if *kind==3{32}else{512})?;if rows.len()!=column.count as usize{return Err(invalid());}
  while let Some(row)=rows.next()?{charge=charge.saturating_add(row.len()*4+96);if charge>PAGE_DECODED_BYTES{return Err(pressure());}
   match kind{1=>page.facts.push(msgpack_budget::bytes(row,PAGE_RAW_BYTES)?),2=>page.values.push(msgpack_budget::bytes(row,PAGE_RAW_BYTES)?),3=>page.headers.push(decode_header(row,64000)?),_=>return Err(invalid())}
  }rows.finish()?;
 }Ok(page)
}

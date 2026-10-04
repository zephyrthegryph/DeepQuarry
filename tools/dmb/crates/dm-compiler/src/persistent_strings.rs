//! Immutable ordered literal lookup. Snapshots share nodes; only the search
//! path changes on insertion. Tree shape never assigns a BYOND string ID.
use std::{collections::{HashMap,HashSet},sync::Arc};
#[derive(Clone,Default)]
pub(super) struct LiteralLookup {root:Option<Arc<Node>>,len:usize,account:Arc<dm_output::retained_memory::AllocationAccount>}
struct LiteralKey {bytes:byond_dmb::shared_bytes::SharedBytes,_reservation:dm_output::retained_memory::AllocationReservation}
impl AsRef<[u8]> for LiteralKey {fn as_ref(&self)->&[u8]{&self.bytes}}
struct Node {key:Arc<LiteralKey>,id:u32,left:Option<Arc<Node>>,right:Option<Arc<Node>>,height:u16,_reservation:dm_output::retained_memory::AllocationReservation}
fn height(node:&Option<Arc<Node>>)->u16{node.as_ref().map_or(0,|node|node.height)}
fn node(key:Arc<LiteralKey>,id:u32,left:Option<Arc<Node>>,right:Option<Arc<Node>>)->Arc<Node>{{let reservation=key._reservation.account().reserve(std::mem::size_of::<Node>()+32);Arc::new(Node{key,id,height:1+height(&left).max(height(&right)),left,right,_reservation:reservation})}}
fn rotate_left(root:&Arc<Node>)->Arc<Node>{let right=root.right.as_ref().expect("AVL right child");node(right.key.clone(),right.id,Some(node(root.key.clone(),root.id,root.left.clone(),right.left.clone())),right.right.clone())}
fn rotate_right(root:&Arc<Node>)->Arc<Node>{let left=root.left.as_ref().expect("AVL left child");node(left.key.clone(),left.id,left.left.clone(),Some(node(root.key.clone(),root.id,left.right.clone(),root.right.clone())))}
fn balance(root:Arc<Node>)->Arc<Node>{
 if height(&root.left)>height(&root.right)+1{let left=root.left.as_ref().unwrap();let root=if height(&left.right)>height(&left.left){node(root.key.clone(),root.id,Some(rotate_left(left)),root.right.clone())}else{root};rotate_right(&root)}
 else if height(&root.right)>height(&root.left)+1{let right=root.right.as_ref().unwrap();let root=if height(&right.left)>height(&right.right){node(root.key.clone(),root.id,root.left.clone(),Some(rotate_right(right)))}else{root};rotate_left(&root)}else{root}
}
impl Clone for Node {fn clone(&self)->Self{Self{key:self.key.clone(),id:self.id,left:self.left.clone(),right:self.right.clone(),height:self.height,_reservation:self._reservation.account().reserve(std::mem::size_of::<Node>()+32)}}}
fn insert(root:&mut Option<Arc<Node>>,key:Arc<LiteralKey>,id:u32)->Option<u32>{
 let Some(mut current)=root.take() else{*root=Some(node(key,id,None,None));return None;};
 let order=key.bytes.as_ref().cmp(current.key.bytes.as_ref());
 let changed=Arc::make_mut(&mut current);
 let prior=match order{
  std::cmp::Ordering::Less=>insert(&mut changed.left,key,id),
  std::cmp::Ordering::Greater=>insert(&mut changed.right,key,id),
  std::cmp::Ordering::Equal=>{let old=changed.id;changed.id=id;Some(old)},
 };
 changed.height=1+height(&changed.left).max(height(&changed.right));
 *root=Some(balance(current));prior
}
fn build(rows:&[(Arc<LiteralKey>,u32)])->Option<Arc<Node>>{if rows.is_empty(){return None;}let middle=rows.len()/2;Some(node(rows[middle].0.clone(),rows[middle].1,build(&rows[..middle]),build(&rows[middle+1..])))}
impl From<HashMap<Vec<u8>,u32>> for LiteralLookup {fn from(values:HashMap<Vec<u8>,u32>)->Self{values.into_iter().map(|(key,id)|(key.into(),id)).collect::<HashMap<byond_dmb::shared_bytes::SharedBytes,u32>>().into()}}
impl From<HashMap<byond_dmb::shared_bytes::SharedBytes,u32>> for LiteralLookup {fn from(values:HashMap<byond_dmb::shared_bytes::SharedBytes,u32>)->Self{let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());let mut rows:Vec<_>=values.into_iter().map(|(key,id)|{let reservation=account.reserve(key.allocation().1+std::mem::size_of::<LiteralKey>()+32);(Arc::new(LiteralKey{bytes:key.into(),_reservation:reservation}),id)}).collect();rows.sort_unstable_by(|a,b|a.0.bytes.cmp(&b.0.bytes));Self{root:build(&rows),len:rows.len(),account}}}
impl LiteralLookup {
 pub fn from_ordered_shared(values:Vec<(byond_dmb::shared_bytes::SharedBytes,u32)>)->Result<Self,String>{
  if values.len()>2_000_000||values.windows(2).any(|pair|pair[0].0>=pair[1].0){return Err("literal lookup order/count bound".into());}
  let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
  let _working=account.reserve(values.capacity()*std::mem::size_of::<(byond_dmb::shared_bytes::SharedBytes,u32)>()+64);
  let rows:Vec<_>=values.into_iter().map(|(bytes,id)|{let reservation=account.reserve(bytes.allocation().1+std::mem::size_of::<LiteralKey>()+32);(Arc::new(LiteralKey{bytes,_reservation:reservation}),id)}).collect();
  let len=rows.len();let root=build(&rows);Ok(Self{root,len,account})
 }

 pub fn get<K:AsRef<[u8]>+?Sized>(&self,key:&K)->Option<&u32>{let key=key.as_ref();let mut at=self.root.as_deref();while let Some(node)=at{match key.cmp(node.key.bytes.as_ref()){std::cmp::Ordering::Less=>at=node.left.as_deref(),std::cmp::Ordering::Greater=>at=node.right.as_deref(),std::cmp::Ordering::Equal=>return Some(&node.id)}}None}
 pub fn contains_key<K:AsRef<[u8]>+?Sized>(&self,key:&K)->bool{self.get(key).is_some()}
 pub fn insert(&mut self,key:Vec<u8>,id:u32)->Option<u32>{self.insert_shared(key.into(),id)}
 pub fn insert_shared(&mut self,key:byond_dmb::shared_bytes::SharedBytes,id:u32)->Option<u32>{let reservation=self.account.reserve(key.allocation().1+std::mem::size_of::<LiteralKey>()+32);let key=Arc::new(LiteralKey{bytes:key.into(),_reservation:reservation});let prior=insert(&mut self.root,key,id);if prior.is_none(){self.len+=1;}prior}
 pub fn len(&self)->usize{self.len}
 pub fn shares_account(&self,other:&Self)->bool{Arc::ptr_eq(&self.account,&other.account)}
 pub fn insertion_reservation_bound(&self,key_bytes:usize)->usize{(height(&self.root) as usize+8).saturating_mul(std::mem::size_of::<Node>()+32).saturating_add(key_bytes+32+std::mem::size_of::<LiteralKey>()+32)}
 pub fn allocation_bytes(&self)->usize{let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();self.account.charge(&mut ledger);ledger.bytes()}
 pub fn iter(&self)->LiteralIter<'_>{let mut iter=LiteralIter{stack:Vec::with_capacity(32)};iter.descend(self.root.as_deref());iter}
 pub fn charge_retained(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger,_seen:&mut HashSet<usize>){self.account.charge(ledger);}
}
pub(super) struct LiteralIter<'a>{stack:Vec<&'a Node>}
impl<'a> LiteralIter<'a>{fn descend(&mut self,mut at:Option<&'a Node>){while let Some(node)=at{self.stack.push(node);at=node.left.as_deref();}}}
impl<'a> Iterator for LiteralIter<'a>{type Item=(&'a byond_dmb::shared_bytes::SharedBytes,&'a u32);fn next(&mut self)->Option<Self::Item>{let node=self.stack.pop()?;self.descend(node.right.as_deref());Some((&node.key.bytes,&node.id))}}

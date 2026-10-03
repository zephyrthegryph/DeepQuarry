//! Source-ordered immutable row chunks shared by compiler sidecar consumers.
//! Public artifact boundaries may materialize; incremental adapters retain arcs.
use std::sync::Arc;
pub(super) trait OrderedRowSource<T>{fn len(&self)->usize;fn get(&self,index:usize)->Option<&T>;}
impl<T> OrderedRowSource<T> for [T]{fn len(&self)->usize{<[T]>::len(self)}fn get(&self,index:usize)->Option<&T>{<[T]>::get(self,index)}}
impl<T> OrderedRowSource<T> for Vec<T>{fn len(&self)->usize{Vec::len(self)}fn get(&self,index:usize)->Option<&T>{self.as_slice().get(index)}}
const CHUNK:usize=256;
pub(super) struct OrderedRows<T>{chunks:Vec<Arc<[T]>>,ends:Vec<usize>,tail:Vec<T>,len:usize}
impl<T> Default for OrderedRows<T>{fn default()->Self{Self{chunks:Vec::new(),ends:Vec::new(),tail:Vec::new(),len:0}}}
impl<T> OrderedRows<T>{
 pub fn len(&self)->usize{self.len}
 fn seal(&mut self){if self.tail.is_empty(){return;}let rows:Arc<[T]>=std::mem::take(&mut self.tail).into();let end=self.ends.last().copied().unwrap_or(0)+rows.len();self.chunks.push(rows);self.ends.push(end);}
 pub fn push(&mut self,row:T){self.tail.push(row);self.len+=1;if self.tail.len()==CHUNK{self.seal();}}
 pub fn append_shared(&mut self,rows:Arc<[T]>){if rows.is_empty(){return;}self.seal();self.len+=rows.len();self.chunks.push(rows);self.ends.push(self.len);}
 pub fn get(&self,index:usize)->Option<&T>{if index>=self.len{return None;}let chunk=self.ends.partition_point(|&end|end<=index);if chunk==self.chunks.len(){return self.tail.get(index-self.ends.last().copied().unwrap_or(0));}let base=if chunk==0{0}else{self.ends[chunk-1]};self.chunks[chunk].get(index-base)}
 pub fn iter(&self)->impl Iterator<Item=&T>{self.chunks.iter().flat_map(|rows|rows.iter()).chain(self.tail.iter())}
 pub fn range(&self,start:usize,end:usize)->impl Iterator<Item=&T>{assert!(start<=end&&end<=self.len);let chunk=self.ends.partition_point(|&stop|stop<=start);let base=if chunk==0{0}else{self.ends[chunk-1]};self.chunks[chunk..].iter().flat_map(|rows|rows.iter()).chain(self.tail.iter()).skip(start-base).take(end-start)}
}
impl<T> OrderedRowSource<T> for OrderedRows<T>{fn len(&self)->usize{self.len}fn get(&self,index:usize)->Option<&T>{self.get(index)}}
impl<T:Clone> OrderedRows<T>{pub fn materialize(self)->Vec<T>{let mut rows=Vec::with_capacity(self.len);for chunk in self.chunks{rows.extend(chunk.iter().cloned());}rows.extend(self.tail);rows}}

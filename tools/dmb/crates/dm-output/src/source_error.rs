//! Required immutable-source demand failures, distinct from optional publication.
//! The original kind and error chain survive wrapping; this is provenance, not
//! a decision based on an operating-system error kind.
use std::{error::Error,fmt,io};
#[derive(Debug)]
struct RequiredSource(io::Error);
impl fmt::Display for RequiredSource{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{write!(f,"required output source read: {}",self.0)}}
impl Error for RequiredSource{fn source(&self)->Option<&(dyn Error+'static)>{Some(&self.0)}}
/// True only for an error issued by an actual required source-read boundary.
/// Optional cache writes and unsupported capture shapes never receive this tag.
pub fn is_required_source_error(error:&io::Error)->bool{
 let mut current:Option<&(dyn Error+'static)>=Some(error);for _ in 0..32{let Some(value)=current else{return false;};if value.is::<RequiredSource>(){return true;}if let Some(value)=value.downcast_ref::<io::Error>(){if let Some(inner)=value.get_ref(){if inner.is::<RequiredSource>(){return true;}}}current=value.source();}false
}
pub(crate) fn required(error:io::Error)->io::Error{if is_required_source_error(&error){error}else{io::Error::new(error.kind(),RequiredSource(error))}}

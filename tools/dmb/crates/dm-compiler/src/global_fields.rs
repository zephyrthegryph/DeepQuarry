//! Complete producer metadata paired with the common lazy owned field map.
use super::*;
#[derive(Clone,Default,Serialize,Deserialize)]
pub(super) struct GlobalFields {
    fields:dm_store::AddressedMap<Field>,
    #[serde(deserialize_with="identities")]
    identities:im::HashMap<String,String>,
}
fn identities<'de,D:serde::Deserializer<'de>>(decoder:D)->Result<im::HashMap<String,String>,D::Error>{
    struct Rows;
    impl<'de> serde::de::Visitor<'de> for Rows {
        type Value=im::HashMap<String,String>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded complete field identities")}
        fn visit_map<A:serde::de::MapAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{
            if rows.size_hint().is_some_and(|count|count>65536){return Err(serde::de::Error::custom("global field identity count"));}
            let mut result=im::HashMap::new();let mut bytes=0usize;
            while let Some((key,value))=rows.next_entry::<String,String>()?{
                bytes=bytes.saturating_add(key.capacity()).saturating_add(value.capacity()).saturating_add(160);
                if result.len()>=65536||key.len()>16384||value.len()!=64||!value.bytes().all(|c|c.is_ascii_hexdigit())||bytes>16*1024*1024||result.contains_key(&key){return Err(serde::de::Error::custom("global field identity bound/duplicate"));}
                result.insert(key,value);
            }Ok(result)
        }
    }decoder.deserialize_map(Rows)
}
impl dm_store::AddressedValue for Field {
    fn retained_bytes(&self)->usize{
        std::mem::size_of::<Self>()+self.expression.as_ref().map_or(0,String::capacity)+match &self.imported{
            Some(const_eval::Constant::Text(value)|const_eval::Constant::TypePath(value))=>value.capacity(),
            Some(const_eval::Constant::EncodedText(value))=>value.capacity(),_=>0,
        }
    }
}
impl GlobalFields {
    pub(super) fn from_resident(rows:im::HashMap<String,Field>)->Self{
        let identities=rows.iter().map(|(name,field)|(name.clone(),field_identity(Some(field)))).collect();
        let fields=dm_store::AddressedMap::from(rows.into_iter().collect::<std::collections::HashMap<_,_>>());
        Self{fields,identities}
    }
    pub(super) fn len(&self)->usize{self.identities.len()}
    pub(super) fn is_empty(&self)->bool{self.identities.is_empty()}
    pub(super) fn keys(&self)->impl Iterator<Item=&String>{self.identities.keys()}
    pub(super) fn identity(&self,name:&str)->String{self.identities.get(name).cloned().unwrap_or_else(||field_identity(None))}
    pub(super) fn get(&self,name:&str)->Result<Option<Field>,String>{
        let row=self.fields.get(name).map_err(|error|error.to_string())?;
        if field_identity(row.as_ref())!=self.identity(name){return Err(format!("global field source identity mismatch: {name}"));}Ok(row)
    }
    pub(super) fn insert(&mut self,name:String,field:Field)->Result<Option<Field>,String>{
        if name.len()>16384||(!self.identities.contains_key(&name)&&self.identities.len()>=65536){return Err("global field count/key bound".into());}
        let identity=field_identity(Some(&field));let old=self.fields.insert(name.clone(),field).map_err(|error|error.to_string())?;self.identities.insert(name,identity);Ok(old)
    }
    pub(super) fn remove(&mut self,name:&str)->Result<Option<Field>,String>{let old=self.fields.remove(name).map_err(|error|error.to_string())?;self.identities.remove(name);Ok(old)}
    pub(super) fn bind(&mut self,store:&dm_store::Store)->Result<(),String>{
        if self.fields.len()!=self.identities.len()||self.identities.len()>65536{return Err("global field complete roster count mismatch".into());}
        self.fields.bind(store).map_err(|error|error.to_string())
    }
    pub(super) fn bind_with_parent(&mut self,store:&dm_store::Store,records:&dm_store::PackedRecords,parent:&dm_store::OwnedPackedReceipt,stage:&dm_store::ProducerStage)->Result<(),String>{
        if self.fields.len()!=self.identities.len()||self.identities.len()>65536{return Err("global field complete roster count mismatch".into());}
        let Some(root)=self.fields.source_root()else{return self.bind(store);};
        match records.owned_child_closure(parent,&[root],None).map_err(|error|error.to_string())?{
            Some(proof)=>self.fields.bind_with_parent(store,stage,&proof).map_err(|error|error.to_string()),
            None=>self.bind(store),
        }
    }
    pub(super) fn bind_from_empty_source(&mut self,store:&dm_store::Store,source:&Self)->Result<bool,String>{
        if self.fields.len()!=self.identities.len()||source.fields.len()!=source.identities.len(){return Err("global field complete roster count mismatch".into());}
        if !self.identities.is_empty()||!source.identities.is_empty(){return Ok(false);}
        self.fields.bind_from_same_source(store,&source.fields).map_err(|error|error.to_string())
    }
    pub(super) fn capture_owned(&self,store:&dm_store::Store,stage:&dm_store::ProducerStage)->Result<(Self,dm_store::Key),String>{
        if self.fields.len()!=self.identities.len(){return Err("global field complete roster count mismatch".into());}
        let(fields,key)=self.fields.capture_owned(store,stage).map_err(|error|error.to_string())?;Ok((Self{fields,identities:self.identities.clone()},key))
    }
    pub(super) fn ownership_key(&self)->Option<dm_store::Key>{self.fields.ownership_key()}
    pub(super) fn retained_bytes(&self)->usize{self.fields.retained_bytes()+self.identities.iter().map(|(key,value)|key.capacity()+value.capacity()+160).sum::<usize>()+std::mem::size_of::<Self>()}
    pub(super) fn visit(&self,visitor:&mut dyn FnMut(&str,&Field)->Result<(),String>)->Result<(),String>{
        self.fields.visit(&mut |name,field|{
            if field_identity(Some(field))!=self.identity(name){return Err(std::io::Error::other("global field source identity mismatch"));}
            visitor(name,field).map_err(std::io::Error::other)
        }).map_err(|error|error.to_string())
    }
}

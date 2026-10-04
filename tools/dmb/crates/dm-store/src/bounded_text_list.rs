//! Allocation-bounded text inventories for optional persisted query results.
use serde::de::{self, DeserializeSeed, Deserializer, SeqAccess, Visitor};
use std::fmt;

#[derive(Clone, Copy)]
pub struct BoundedTextListSeed {
    pub max_items: usize,
    pub max_item_bytes: usize,
    /// Includes string bytes and the vector's allocated String slots.
    pub max_total_bytes: usize,
}
struct TextSeed { limit: usize }
impl<'de> DeserializeSeed<'de> for TextSeed {
    type Value=String;
    fn deserialize<D:Deserializer<'de>>(self,d:D)->Result<String,D::Error>{
        struct Text(usize);
        impl<'de> Visitor<'de> for Text {
            type Value=String;
            fn expecting(&self,f:&mut fmt::Formatter)->fmt::Result{f.write_str("bounded text")}
            fn visit_str<E:de::Error>(self,value:&str)->Result<String,E>{
                if value.len()>self.0{return Err(E::custom("text inventory item exceeds bound"));}
                Ok(value.to_owned())
            }
            fn visit_string<E:de::Error>(self,value:String)->Result<String,E>{
                if value.capacity()>self.0{return Err(E::custom("text inventory item exceeds bound"));}
                Ok(value)
            }
        }
        d.deserialize_str(Text(self.limit))
    }
}
impl<'de> DeserializeSeed<'de> for BoundedTextListSeed {
    type Value=Vec<String>;
    fn deserialize<D:Deserializer<'de>>(self,d:D)->Result<Self::Value,D::Error>{
        impl<'de> Visitor<'de> for BoundedTextListSeed {
            type Value=Vec<String>;
            fn expecting(&self,f:&mut fmt::Formatter)->fmt::Result{f.write_str("bounded text inventory")}
            fn visit_seq<A:SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
                // Ignore untrusted size hints. Grow only inside the actual
                // payload budget, before the decoder can materialize a value.
                let mut values=Vec::<String>::new();let mut text_bytes=0usize;
                loop {
                    if values.len()==self.max_items {
                        if seq.next_element::<de::IgnoredAny>()?.is_some(){return Err(<A::Error as de::Error>::custom("text inventory count exceeds bound"));}
                        break;
                    }
                    if values.len()==values.capacity(){
                        let target=values.capacity().saturating_mul(2).max(1).min(self.max_items);
                        let slots=target.checked_mul(std::mem::size_of::<String>()).ok_or_else(||<A::Error as de::Error>::custom("text inventory allocation overflow"))?;
                        if slots.saturating_add(text_bytes)>self.max_total_bytes{return Err(<A::Error as de::Error>::custom("text inventory allocation exceeds bound"));}
                        values.try_reserve_exact(target-values.len()).map_err(|error|<A::Error as de::Error>::custom(error))?;
                    }
                    let charged=values.capacity().checked_mul(std::mem::size_of::<String>()).and_then(|n|n.checked_add(text_bytes)).ok_or_else(||<A::Error as de::Error>::custom("text inventory allocation overflow"))?;
                    let remaining=self.max_total_bytes.checked_sub(charged).ok_or_else(||<A::Error as de::Error>::custom("text inventory allocation exceeds bound"))?;
                    let Some(value)=seq.next_element_seed(TextSeed{limit:self.max_item_bytes.min(remaining)})?else{break;};
                    text_bytes=text_bytes.checked_add(value.capacity()).ok_or_else(||<A::Error as de::Error>::custom("text inventory allocation overflow"))?;
                    values.push(value);
                }
                Ok(values)
            }
        }
        d.deserialize_seq(self)
    }
}

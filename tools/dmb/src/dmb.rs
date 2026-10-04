//! BYOND 516 compiled-world container reader and writer.
//!
//! Table boundaries and field widths are validated on DeepQuarry's v516 DMB.
//! Unknown fields retain their exact numeric values. Procedure bytecode is
//! stored as list words; semantic opcode decoding is a separate layer.
use crate::hash::nqcrc;
use serde::{Deserialize, Serialize};
use crate::ids::{ResourceId, NONE};
use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
pub use crate::list_words::{ListTable, ListWords};

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    object_size: usize,
    compatibility_version: u16,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> io::Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(len)
            .ok_or_else(|| invalid("offset overflow"))?;
        let bytes = self.data.get(self.at..end).ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidData,
                format!("truncated DMB at byte {} reading {len} bytes", self.at),
            )
        })?;
        self.at = end;
        Ok(bytes)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn object(&mut self) -> io::Result<u32> {
        if self.object_size == 2 {
            Ok(u32::from(self.u16()?))
        } else {
            self.u32()
        }
    }
    fn f32_bits(&mut self) -> io::Result<u32> {
        self.u32()
    }
    fn line(&mut self) -> io::Result<Vec<u8>> {
        let rest = &self.data[self.at..];
        let len = rest
            .iter()
            .position(|&x| x == b'\n')
            .ok_or_else(|| invalid("missing DMB header newline"))?
            + 1;
        Ok(self.take(len)?.to_vec())
    }
    fn table<T>(&mut self, mut read: impl FnMut(&mut Self) -> io::Result<T>) -> io::Result<Vec<T>> {
        let count = self.object()? as usize;
        let mut entries = Vec::new();
        for _ in 0..count {
            entries.push(read(self)?);
        }
        Ok(entries)
    }
}

struct Writer {
    bytes: Vec<u8>,
    pages: Vec<Arc<[u8]>>,
    sink: Option<Box<dyn FnMut(&[u8])->io::Result<()>>>,
    sink_error: Option<io::Error>,
    sealed: usize,
    segmented: bool,
    object_size: usize,
    object_overflow: bool,
    compatibility_version: u16,
}
impl Writer {
    fn new(object_size: usize, compatibility_version: u16) -> Self {
        Self {
            bytes: Vec::new(),
            pages: Vec::new(), sink:None, sink_error:None, sealed: 0, segmented: false,
            object_size,
            object_overflow: false,
            compatibility_version,
        }
    }
    fn at(&self) -> usize {
        self.sealed + self.bytes.len()
    }
    fn raw(&mut self, bytes: &[u8]) {
        if self.sink_error.is_some() {return;}
        self.bytes.extend_from_slice(bytes);
        if self.sink.is_some() {self.bounded_page();}
    }
    fn seal(&mut self) {
        if self.segmented && !self.bytes.is_empty() {
            self.sealed += self.bytes.len();
            let bytes=std::mem::take(&mut self.bytes);
            if let Some(sink)=&mut self.sink {if self.sink_error.is_none() {if let Err(error)=sink(&bytes) {self.sink_error=Some(error);}}}
            else {self.pages.push(bytes.into());}
        }
    }
    fn shared(&mut self, bytes: &Arc<[u8]>) {
        if self.segmented && bytes.len() >= 4096 {
            self.seal(); self.sealed += bytes.len();
            if let Some(sink)=&mut self.sink {if self.sink_error.is_none() {if let Err(error)=sink(bytes) {self.sink_error=Some(error);}}}
            else {self.pages.push(Arc::clone(bytes));}
        } else { self.raw(bytes); }
    }
    fn bounded_page(&mut self) {
        if self.bytes.len() >= 256 * 1024 { self.seal(); }
    }
    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }
    fn u16(&mut self, value: u16) {
        self.raw(&value.to_le_bytes());
    }
    fn u32(&mut self, value: u32) {
        self.raw(&value.to_le_bytes());
    }
    fn object(&mut self, value: u32) {
        if self.object_size == 2 {
            if value > u16::MAX as u32 {
                self.object_overflow = true;
            }
            self.u16(value as u16);
        } else {
            self.u32(value);
        }
    }
    fn table<T>(&mut self, items: &[T], mut write: impl FnMut(&mut Self, &T)) -> io::Result<()> {
        let count = u32::try_from(items.len()).map_err(|_| invalid("table exceeds u32 count"))?;
        self.object(count);
        for item in items {
            write(self, item);
            self.bounded_page();
        }
        Ok(())
    }
}

fn compatibility_version(line: &[u8]) -> io::Result<u16> {
    let text = std::str::from_utf8(line).map_err(|_| invalid("non-ASCII compatibility line"))?;
    let number = text
        .strip_prefix("min compatibility v")
        .and_then(|tail| tail.split_ascii_whitespace().next())
        .ok_or_else(|| invalid("unsupported compatibility header"))?;
    number
        .parse::<u16>()
        .map_err(|_| invalid("invalid compatibility version"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// Optional native CGI executor prefix, including all its authored lines.
    pub executor_line: Option<Vec<u8>>,
    pub version_line: Vec<u8>,
    pub compatibility_line: Vec<u8>,
    pub flags: u32,
    /// Present when bit 31 of `flags` is set. Its bit meanings need probes.
    pub extended_flags: Option<u32>,
}
impl Header {
    /// Dream Maker emits DbgFile/DbgLine instructions when this bit is set.
    pub fn debug_symbols(&self) -> bool {
        self.flags & 0x0002_0000 != 0
    }
    pub fn uses_large_object_ids(&self) -> bool {
        self.flags & 0x4000_0000 != 0
    }
    pub fn loop_checks_disabled(&self) -> bool {
        self.flags & 0x2 != 0
    }
    pub fn sleeps_offline(&self) -> bool {
        self.flags & 0x20 != 0
    }
    pub fn hidden_from_hub(&self) -> bool {
        self.flags & 0x2000 != 0
    }
    pub fn verb_panel_disabled(&self) -> bool {
        self.flags & 0x400 != 0
    }
    pub fn hub_authentication_disabled(&self) -> bool {
        self.flags & 0x8000 != 0
    }
    pub fn client_map_disabled(&self) -> bool {
        self.flags & 0x10_0000 != 0
    }
    pub fn popup_menus_disabled(&self) -> bool {
        self.flags & 0x1000_0000 != 0
    }
    pub fn uses_dynamic_calls(&self) -> bool {
        self.flags & 0x2000_0000 != 0
    }
    pub fn resource_preload_mode(&self) -> Option<u8> {
        match self.flags & 0x1800 {
            0 => Some(1),
            0x800 => Some(0),
            0x1000 => Some(2),
            _ => None,
        }
    }
    pub fn movement_mode_setting(&self) -> Option<u8> {
        match self.extended_flags.unwrap_or(0) & 0xc {
            0 => Some(0),
            4 => Some(1),
            8 => Some(2),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct GridRun {
    pub turf: u32,
    pub area: u32,
    pub contents: u32,
    pub copies: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Class {
    pub initial_ids: [u32; 6],
    pub direction: u8,
    pub interface: u8,
    pub extended_interface: Option<u32>,
    pub text: u32,
    pub maptext: u32,
    pub maptext_geometry: [u16; 4],
    pub suffix: u32,
    pub flags: u64,
    pub lists_and_procs: [u32; 6],
    pub layer_bits: u32,
    pub transform_flag: u8,
    pub transform: Option<[u32; 6]>,
    pub color_matrix_flag: u8,
    pub color_matrix: Option<[u32; 20]>,
    pub overrides: u32,
}

/// Schema-defined relocation sites. Unknown class scalars are deliberately
/// excluded: numeric resemblance to a table ID does not make a relocation.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum ClassReferenceSite {Path,Parent,Name,Description,Icon,IconState,Text,MapText,Suffix,Verbs,Procedures,Initializer,InitialValues,Declarations,Overrides}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum ClassReferenceTable {String,Class,Resource,List,Procedure}
impl ClassReferenceSite {
    pub const ALL:[Self;15]=[Self::Path,Self::Parent,Self::Name,Self::Description,Self::Icon,Self::IconState,Self::Text,Self::MapText,Self::Suffix,Self::Verbs,Self::Procedures,Self::Initializer,Self::InitialValues,Self::Declarations,Self::Overrides];
    pub fn table(self)->ClassReferenceTable {match self {
        Self::Parent=>ClassReferenceTable::Class,Self::Icon=>ClassReferenceTable::Resource,Self::Initializer=>ClassReferenceTable::Procedure,
        Self::Verbs|Self::Procedures|Self::InitialValues|Self::Declarations|Self::Overrides=>ClassReferenceTable::List,
        _=>ClassReferenceTable::String,
    }}
    pub fn read(self,row:&Class)->u32 {match self {
        Self::Path=>row.initial_ids[0],Self::Parent=>row.initial_ids[1],Self::Name=>row.initial_ids[2],Self::Description=>row.initial_ids[3],Self::Icon=>row.initial_ids[4],Self::IconState=>row.initial_ids[5],
        Self::Text=>row.text,Self::MapText=>row.maptext,Self::Suffix=>row.suffix,Self::Verbs=>row.lists_and_procs[0],Self::Procedures=>row.lists_and_procs[1],Self::Initializer=>row.lists_and_procs[2],Self::InitialValues=>row.lists_and_procs[3],Self::Declarations=>row.lists_and_procs[4],Self::Overrides=>row.overrides,
    }}
    pub fn write(self,row:&mut Class,id:u32) {match self {
        Self::Path=>row.initial_ids[0]=id,Self::Parent=>row.initial_ids[1]=id,Self::Name=>row.initial_ids[2]=id,Self::Description=>row.initial_ids[3]=id,Self::Icon=>row.initial_ids[4]=id,Self::IconState=>row.initial_ids[5]=id,
        Self::Text=>row.text=id,Self::MapText=>row.maptext=id,Self::Suffix=>row.suffix=id,Self::Verbs=>row.lists_and_procs[0]=id,Self::Procedures=>row.lists_and_procs[1]=id,Self::Initializer=>row.lists_and_procs[2]=id,Self::InitialValues=>row.lists_and_procs[3]=id,Self::Declarations=>row.lists_and_procs[4]=id,Self::Overrides=>row.overrides=id,
    }}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClassInterface {
    Regular,
    Image,
    Sound,
    Icon,
    Matrix,
    Regex,
    MutableAppearance,
    Generator,
    DatabaseQuery,
    Other {
        discriminator: u8,
        extension: Option<u32>,
    },
}

impl Class {
    pub fn native_interface(&self) -> ClassInterface {
        match (self.interface, self.extended_interface) {
            (1, None) => ClassInterface::Regular,
            (15, Some(65)) => ClassInterface::Image,
            (15, Some(545)) => ClassInterface::Sound,
            (15, Some(769)) => ClassInterface::Icon,
            (15, Some(1025)) => ClassInterface::Matrix,
            (15, Some(8193)) => ClassInterface::Regex,
            (15, Some(16449)) => ClassInterface::MutableAppearance,
            (15, Some(32769)) => ClassInterface::Generator,
            (15, Some(36865)) => ClassInterface::DatabaseQuery,
            (discriminator, extension) => ClassInterface::Other {
                discriminator,
                extension,
            },
        }
    }
    /// Initial invisibility is zero when this flag is set.
    pub fn is_normally_visible(&self) -> bool {
        self.flags & 0x4 != 0
    }

    /// The three low luminosity bits stored with the initial appearance.
    pub fn luminosity(&self) -> u8 {
        ((self.flags >> 3) & 0x7) as u8
    }

    pub fn set_luminosity(&mut self, value: u8) -> io::Result<()> {
        if value > 7 {
            return Err(invalid("packed luminosity exceeds three bits"));
        }
        self.flags = (self.flags & !(0x7 << 3)) | (u64::from(value) << 3);
        Ok(())
    }

    pub fn has_mouse_event_proc(&self) -> bool {
        self.flags & 0x800 != 0
    }

    pub fn is_mouse_drop_zone(&self) -> bool {
        self.flags & 0x100 != 0
    }

    pub fn set_mouse_drop_zone(&mut self, enabled: bool) {
        self.flags = (self.flags & !0x100) | (u64::from(enabled) << 8);
    }

    pub fn has_mouse_move_proc(&self) -> bool {
        self.flags & 0x80000 != 0
    }

    pub fn has_mouse_wheel_proc(&self) -> bool {
        self.flags & 0x100000 != 0
    }

    /// Initial animate_movement (0 through 3). Zero additionally sets bit 10.
    pub fn animate_movement(&self) -> u8 {
        if self.flags & 0x400 != 0 {
            0
        } else {
            ((((self.flags >> 14) & 0x3) as u8) + 1) & 0x3
        }
    }

    pub fn set_animate_movement(&mut self, value: u8) -> io::Result<()> {
        if value > 3 {
            return Err(invalid("animate_movement exceeds two bits"));
        }
        self.flags &= !(0xc000 | 0x400);
        self.flags |= u64::from(value.wrapping_sub(1) & 0x3) << 14;
        if value == 0 {
            self.flags |= 0x400;
        }
        Ok(())
    }

    pub fn is_opaque(&self) -> bool {
        self.flags & 0x1 != 0
    }

    pub fn set_opaque(&mut self, opaque: bool) {
        self.flags = (self.flags & !0x1) | u64::from(opaque);
    }

    /// Initial density bit in the class flag word.
    pub fn is_dense(&self) -> bool {
        self.flags & 0x2 != 0
    }

    pub fn set_dense(&mut self, dense: bool) {
        self.flags = (self.flags & !0x2) | (u64::from(dense) << 1);
    }

    /// Enum encoding: 0 neuter, 1 male, 2 female, 3 plural.
    pub fn gender_code(&self) -> u8 {
        ((self.flags >> 6) & 0x3) as u8
    }

    pub fn set_gender_code(&mut self, code: u8) -> io::Result<()> {
        if code > 3 {
            return Err(invalid("gender code exceeds two bits"));
        }
        self.flags = (self.flags & !(0x3 << 6)) | (u64::from(code) << 6);
        Ok(())
    }

    /// Initial mouse_opacity (0 through 3), packed as value minus one.
    pub fn mouse_opacity(&self) -> u8 {
        (((self.flags >> 12) as u8 & 0x3) + 1) & 0x3
    }

    pub fn set_mouse_opacity(&mut self, value: u8) -> io::Result<()> {
        if value > 3 {
            return Err(invalid("mouse_opacity exceeds two bits"));
        }
        let encoded = (value.wrapping_sub(1) & 0x3) as u64;
        self.flags = (self.flags & !(0x3 << 12)) | (encoded << 12);
        Ok(())
    }

    /// Initial atom appearance_flags, packed above the 21 low class flag bits.
    pub fn appearance_flags(&self) -> u32 {
        (self.flags >> 21) as u32
    }

    pub fn set_appearance_flags(&mut self, value: u32) {
        self.flags = (self.flags & ((1u64 << 21) - 1)) | (u64::from(value) << 21);
    }

    pub fn path_string_id(&self) -> u32 {
        self.initial_ids[0]
    }
    pub fn parent_class_id(&self) -> u32 {
        self.initial_ids[1]
    }
    pub fn name_string_id(&self) -> u32 {
        self.initial_ids[2]
    }
    pub fn description_string_id(&self) -> u32 {
        self.initial_ids[3]
    }
    pub fn icon_resource_id(&self) -> u32 {
        self.initial_ids[4]
    }
    pub fn icon_state_string_id(&self) -> u32 {
        self.initial_ids[5]
    }
    pub fn verb_list_id(&self) -> u32 {
        self.lists_and_procs[0]
    }
    pub fn proc_list_id(&self) -> u32 {
        self.lists_and_procs[1]
    }
    pub fn initializer_proc_id(&self) -> u32 {
        self.lists_and_procs[2]
    }
    pub fn initialized_variable_list_id(&self) -> u32 {
        self.lists_and_procs[3]
    }
    pub fn defining_variable_list_id(&self) -> u32 {
        self.lists_and_procs[4]
    }
    pub fn overriding_variable_list_id(&self) -> u32 {
        self.overrides
    }

    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let mut initial_ids = [0; 6];
        for id in &mut initial_ids {
            *id = r.object()?;
        }
        let direction = r.u8()?;
        let interface = r.u8()?;
        let extended_interface = if interface == 15 {
            Some(r.u32()?)
        } else {
            None
        };
        let text = r.object()?;
        let maptext = r.object()?;
        let mut maptext_geometry = [0; 4];
        for value in &mut maptext_geometry {
            *value = r.u16()?;
        }
        let suffix = r.object()?;
        let flags = u64::from(r.u32()?) | (u64::from(r.u32()?) << 32);
        let mut lists_and_procs = [0; 6];
        for id in &mut lists_and_procs {
            *id = r.object()?;
        }
        let layer_bits = r.f32_bits()?;
        let transform_flag = r.u8()?;
        let transform = if transform_flag != 0 {
            let mut values = [0; 6];
            for value in &mut values {
                *value = r.f32_bits()?;
            }
            Some(values)
        } else {
            None
        };
        let color_matrix_flag = r.u8()?;
        let color_matrix = if color_matrix_flag != 0 {
            let mut values = [0; 20];
            for value in &mut values {
                *value = r.f32_bits()?;
            }
            Some(values)
        } else {
            None
        };
        let overrides = r.object()?;
        Ok(Self {
            initial_ids,
            direction,
            interface,
            extended_interface,
            text,
            maptext,
            maptext_geometry,
            suffix,
            flags,
            lists_and_procs,
            layer_bits,
            transform_flag,
            transform,
            color_matrix_flag,
            color_matrix,
            overrides,
        })
    }
    fn write(&self, w: &mut Writer) {
        for id in self.initial_ids {
            w.object(id);
        }
        w.u8(self.direction);
        w.u8(self.interface);
        if let Some(value) = self.extended_interface {
            w.u32(value);
        }
        w.object(self.text);
        w.object(self.maptext);
        for value in self.maptext_geometry {
            w.u16(value);
        }
        w.object(self.suffix);
        w.u32(self.flags as u32);
        w.u32((self.flags >> 32) as u32);
        for id in self.lists_and_procs {
            w.object(id);
        }
        w.u32(self.layer_bits);
        w.u8(self.transform_flag);
        if let Some(values) = self.transform {
            for value in values {
                w.u32(value);
            }
        }
        w.u8(self.color_matrix_flag);
        if let Some(values) = self.color_matrix {
            for value in values {
                w.u32(value);
            }
        }
        w.object(self.overrides);
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct MobType {
    pub class: u32,
    pub key: u32,
    pub sight: u8,
    pub extended_sight: Option<(u32, u8, u8)>,
}
pub mod mob_sight {
    pub const BLIND: u32 = 1;
    pub const SEE_MOBS: u32 = 4;
    pub const SEE_OBJS: u32 = 8;
    pub const SEE_TURFS: u32 = 16;
    pub const SEE_SELF: u32 = 32;
    pub const SEE_INFRA: u32 = 64;
    pub const SEE_PIXELS: u32 = 256;
    pub const SEE_THRU: u32 = 512;
    pub const SEE_BLACKNESS: u32 = 1024;
    pub const SEE_INFRARED: u32 = 65536;
}
impl MobType {
    /// Effective `sight` bit mask; bit 0x80 in the wire record marks the
    /// extended form and is removed from the semantic value.
    pub fn sight_bits(&self) -> u32 {
        self.extended_sight
            .map_or(u32::from(self.sight), |record| record.0)
            & !0x80
    }
    pub fn see_in_dark_setting(&self) -> Option<u8> {
        self.extended_sight.map(|record| record.1)
    }
    pub fn see_invisible_setting(&self) -> Option<u8> {
        self.extended_sight.map(|record| record.2)
    }
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let class = r.object()?;
        let key = r.object()?;
        let sight = r.u8()?;
        let extended_sight = if sight & 0x80 != 0 {
            Some((r.u32()?, r.u8()?, r.u8()?))
        } else {
            None
        };
        Ok(Self {
            class,
            key,
            sight,
            extended_sight,
        })
    }
    fn write(&self, w: &mut Writer) {
        w.object(self.class);
        w.object(self.key);
        w.u8(self.sight);
        if let Some((flags, dark, invisible)) = self.extended_sight {
            w.u32(flags);
            w.u8(dark);
            w.u8(invisible);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DmString {
    pub data: crate::shared_bytes::SharedBytes,
    /// Original count of 0xffff length chunks, kept for exact round trips.
    pub long_chunks: u16,
}

fn reserved_proc_record(index:usize,proc:&Proc)->bool {
    index==NONE as usize&&proc.strings==[NONE;4]&&proc.code_locals_args==[NONE;3]
        &&proc.source_parameter==255&&proc.source_kind==0&&proc.flags==4&&proc.extended_flags.is_none()
}

fn crypt_string(data: &mut [u8], offset: usize) {
    let mut key = offset as u8;
    for byte in data {
        *byte ^= key;
        key = key.wrapping_add(9);
    }
}

/// An immutable borrow of the exact image whose references were checked.
/// Only Dmb's validator can construct this proof; mutation requires ending the
/// borrow, so serializers cannot accidentally apply it to another generation.
pub struct ReferenceValidatedImage<'a> { image: &'a Dmb }
/// Immutable ordered physical pages. List spans refer to absolute output
/// offsets, independent of page boundaries. Pages can be persisted/composed
/// without allocating a second complete wire image.
/// Metadata minted by the final native writer, not independent publication authority.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResourceTailReceipt { pub version:u32, pub offset:usize, pub count:usize, pub width:usize, pub resources:String }
impl ResourceTailReceipt {
    pub fn valid(&self,len:usize)->bool {self.version==1 && matches!(self.width,2|4) && self.resources.len()==64 && self.resources.bytes().all(|b|b.is_ascii_hexdigit()) && self.count.checked_mul(5).and_then(|n|n.checked_add(self.width)).and_then(|n|n.checked_add(self.offset))==Some(len)}
}
pub struct ChunkedDmb {
    pub pages: Vec<Arc<[u8]>>,
    pub resource_tail: Option<ResourceTailReceipt>,
    pub list_spans: Vec<std::ops::Range<usize>>,
    pub len: usize,
}
fn required_count(id:u32)->usize{if id==NONE{0}else{(id as usize).saturating_add(1)}}
fn validate_tagged_keys(words:&[u32],bound:usize,message:&'static str)->io::Result<usize> {
    let mut at=0usize;let mut minimum=0usize;
    while at<words.len() {
        let key=words[at];minimum=minimum.max(required_count(key));if key!=NONE&&key as usize>=bound {return Err(invalid(message));}
        let (_,count)=crate::operands::Value::decode(&words[at+1..]).map_err(|_|invalid("malformed tagged value list"))?;
        at=at.checked_add(count+1).ok_or_else(||invalid("tagged value list overflow"))?;
    } Ok(minimum)
}
/// Fallible physical list objects. A source owns actual records, never dummy
/// logical vectors; callers authorize reference validity before composition.
/// Authoritative fallible typed rows for a physical image. Native images
/// use their vectors; addressed images supply the same logical rows explicitly.
/// Scalar metadata roles have different reference domains; identity alone never
/// substitutes for the first successful grammar and bounds check.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash)]
pub enum ScalarReferenceRole {Mob,Instance,Grid,MapObject,ProcedureReference}
/// Schema-tagged typed record roles. A certificate covers every row field,
/// absolute range and source branch; referenced lists remain independent facts.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum RecordReferenceRole {Class,Procedure,Variable}
impl ScalarReferenceRole {
    fn bounds(self,current:[usize;7])->[usize;7]{let mut bounds=[0;7];let slots:&[usize]=match self{Self::Mob=>&[0,1],Self::Instance=>&[1,2,4],Self::Grid=>&[3,5],Self::MapObject=>&[5],Self::ProcedureReference=>&[4]};for &slot in slots{bounds[slot]=current[slot];}bounds}
}
/// Opaque exact producer window license, retained by the existing validation
/// cache. It is runtime authority, never a serialized content identity.
pub trait ScalarWindowIdentity:Send+Sync {
    fn as_any(&self)->&dyn std::any::Any;
    fn matches(&self,other:&dyn ScalarWindowIdentity)->bool;
    fn resident_bytes(&self)->usize;
}
/// Complete native typed-window encoder policy. Typed source identities are
/// supplied separately and must describe the exact current logical rows.
/// Schema1 includes class presence and proc extended-flag validation, native
/// field order, fixed integer widths, and overflow rejection.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct NativeWirePolicy {pub schema:u32,pub role:u8,pub object_size:usize,pub compatibility_version:u16}
/// A successful schema1 validator receipt over exact source rows and every
/// consumed list. Bounds are minimum required counts, never current lengths.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct ReferenceWindowCertificate {
 pub schema:u32,pub role:RecordReferenceRole,pub start:usize,pub end:usize,
 #[serde(deserialize_with="reference_digest")]pub identity:String,
 pub width:usize,pub bounds:[usize;6],
 #[serde(deserialize_with="reference_lists")]pub lists:Vec<(u32,ListReferenceIdentity)>,
}
fn reference_digest<'de,D:serde::Deserializer<'de>>(d:D)->Result<String,D::Error>{
 struct Digest;impl<'de>serde::de::Visitor<'de> for Digest{type Value=String;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"a SHA256 digest")}fn visit_str<E:serde::de::Error>(self,value:&str)->Result<String,E>{if value.len()!=64||!value.bytes().all(|b|b.is_ascii_hexdigit()){return Err(E::custom("reference certificate digest"));}Ok(value.to_owned())}}
 d.deserialize_str(Digest)
}
fn reference_lists<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(u32,ListReferenceIdentity)>,D::Error>{
 struct Lists;impl<'de>serde::de::Visitor<'de> for Lists{type Value=Vec<(u32,ListReferenceIdentity)>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most1280 reference dependencies")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while rows.len()<1280{match seq.next_element()?{Some(row)=>rows.push(row),None=>return Ok(rows)}}if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("reference dependency extent"));}Ok(rows)}}d.deserialize_seq(Lists)
}
pub trait WireRecordSource {
    fn grid_count(&self)->Option<usize>{None}
    fn grid_rows(&self,_start:usize,_end:usize)->io::Result<Vec<GridRun>>{Err(io::Error::new(ErrorKind::Unsupported,"addressed grid rows unavailable"))}
    fn mob_count(&self)->Option<usize>{None}
    fn mob_rows(&self,_start:usize,_end:usize)->io::Result<Vec<MobType>>{Err(io::Error::new(ErrorKind::Unsupported,"addressed mob rows unavailable"))}
    fn map_object_count(&self)->Option<usize>{None}
    fn map_object_rows(&self,_start:usize,_end:usize)->io::Result<Vec<MapObject>>{Err(io::Error::new(ErrorKind::Unsupported,"addressed map_object rows unavailable"))}
    fn resource_count(&self)->Option<usize>{None}
    fn resource_rows(&self,_start:usize,_end:usize)->io::Result<Vec<ResourceRef>>{Err(io::Error::new(ErrorKind::Unsupported,"addressed resource rows unavailable"))}
    fn grid_total_cells(&self)->io::Result<Option<usize>>{Ok(None)}
    fn procedure_reference_count(&self)->Option<usize>{None}
    fn procedure_reference_rows(&self,_start:usize,_end:usize)->io::Result<Vec<u32>>{Err(io::Error::new(ErrorKind::Unsupported,"addressed procedure references unavailable"))}
    fn instance_count(&self)->Option<usize>{None}
    fn instance_rows(&self,_start:usize,_end:usize)->io::Result<Vec<Instance>>{Err(io::Error::new(ErrorKind::Unsupported,"addressed instances unavailable"))}
 fn reference_range_identity(&self,_role:RecordReferenceRole,_start:usize,_end:usize)->io::Result<Option<String>>{Ok(None)}
 fn reference_window_certificate(&self,_role:RecordReferenceRole,_start:usize,_end:usize,_identity:&str,_width:usize)->io::Result<Option<ReferenceWindowCertificate>>{Ok(None)}
 fn remember_reference_window_certificate(&self,_certificate:&ReferenceWindowCertificate)->io::Result<()>{Ok(())}
    fn native_wire_window(&self,_start:usize,_end:usize,_identity:&str,_policy:NativeWirePolicy)->io::Result<Option<Arc<[u8]>>>{Ok(None)}
    fn remember_native_wire_window(&self,_start:usize,_end:usize,_identity:&str,_policy:NativeWirePolicy,_bytes:&[u8])->io::Result<()>{Ok(())}

    /// Exact runtime typed-row producer license. Unknown/native sources retain
    /// legacy hashing. Certificates must be revoked by every affected mutation.
    fn record_range_license(&self,_role:RecordReferenceRole,_start:usize,_end:usize)->io::Result<Option<Arc<dyn ScalarWindowIdentity>>>{Ok(None)}
    /// Runtime producer license over every field in this exact scalar window.
    /// Return None unless every mutation updates the exact affected row licenses.
    fn scalar_range_identity(&self,_metadata:&Dmb,_role:ScalarReferenceRole,_start:usize,_end:usize)->io::Result<Option<Arc<dyn ScalarWindowIdentity>>>{Ok(None)}
    /// None keeps the native metadata vector as the string authority. An
    /// addressed source supplies its full logical count and fallible rows.
    fn string_count(&self)->Option<usize>{None}
    fn string_row(&self,_index:usize)->io::Result<DmString>{Err(io::Error::new(ErrorKind::Unsupported,"addressed string rows unavailable"))}
    fn string_rows(&self,start:usize,end:usize)->io::Result<Vec<DmString>>{
        let count=self.string_count().ok_or_else(||invalid("addressed string count unavailable"))?;
        if start>end||end>count||end-start>1024{return Err(invalid("string row window exceeds bound"));}
        (start..end).map(|index|self.string_row(index)).collect()
    }
    /// A source may shorten a row window to bound retained payload bytes.
    fn prepare_string_window(&self,start:usize,max_rows:usize)->io::Result<usize>{
        Ok(start.saturating_add(max_rows).min(self.string_count().ok_or_else(||invalid("addressed string count unavailable"))?))
    }
    /// Sum of decoded byte lengths plus one terminator per string. A producer
    /// summary avoids a preliminary payload pass; absence derives from rows.
    fn string_total_bytes(&self)->io::Result<Option<usize>>{Ok(None)}
    fn string_range_identity(&self,_start:usize,_end:usize)->io::Result<Option<String>>{Ok(None)}

    fn class_count(&self)->usize;
    fn class_row(&self,index:usize)->io::Result<Class>;
    fn class_rows(&self,start:usize,end:usize)->io::Result<Vec<Class>> {if start>end||end>self.class_count()||end-start>1024 {return Err(invalid("class row window exceeds bound"));}(start..end).map(|index|self.class_row(index)).collect()}
    /// Exact SHA over every typed field, source slice and replacement in this
    /// window. Implementers without immutable provenance must return None.
    fn class_range_identity(&self,_start:usize,_end:usize)->io::Result<Option<String>> {Ok(None)}

    fn proc_count(&self)->usize;
    fn proc_row(&self,index:usize)->io::Result<Proc>;
    fn proc_range_identity(&self,_start:usize,_end:usize)->io::Result<Option<String>> {Ok(None)}
    fn variable_count(&self)->usize;
    fn variable_row(&self,index:usize)->io::Result<Variable>;
    fn variable_range_identity(&self,_start:usize,_end:usize)->io::Result<Option<String>> {Ok(None)}
    fn proc_rows(&self,start:usize,end:usize)->io::Result<Vec<Proc>> {
        if start>end||end>self.proc_count()||end-start>1024 {return Err(invalid("proc row window exceeds bound"));}
        (start..end).map(|index|self.proc_row(index)).collect()
    }
    fn variable_rows(&self,start:usize,end:usize)->io::Result<Vec<Variable>> {
        if start>end||end>self.variable_count()||end-start>1024 {return Err(invalid("variable row window exceeds bound"));}
        (start..end).map(|index|self.variable_row(index)).collect()
    }
}
/// Exact immutable bytes or a typed deferred recipe and shape. Equality can
/// reuse a previous successful reference check, never publish unchecked bytes.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub enum ListReferenceIdentityKind {RawBytesSHA,ProjectedPlanIdentity}
#[derive(Clone,Debug,Eq,PartialEq,Serialize)]
pub struct ListReferenceIdentity {pub kind:ListReferenceIdentityKind,pub digest:String,pub words:usize,pub width:usize}
impl<'de> Deserialize<'de> for ListReferenceIdentity {
    fn deserialize<D:serde::Deserializer<'de>>(deserializer:D)->Result<Self,D::Error> {
        fn artifact_digest<'de,D:serde::Deserializer<'de>>(d:D)->Result<String,D::Error> {
            struct Digest;
            impl<'de> serde::de::Visitor<'de> for Digest {
                type Value=String;
                fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("a bounded list artifact digest")}
                fn visit_str<E:serde::de::Error>(self,value:&str)->Result<String,E>{
                    let hex=value.strip_prefix("projected-plan-v2:").or_else(||value.strip_prefix("extended-plan-v3:")).unwrap_or(value);
                    if hex.len()!=64||!hex.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(E::custom("list artifact digest domain"));}
                    Ok(value.to_owned())
                }
            }
            d.deserialize_str(Digest)
        }
        #[derive(Deserialize)]
        struct WireIdentity {kind:ListReferenceIdentityKind,#[serde(deserialize_with="artifact_digest")]digest:String,words:usize,width:usize}
        let row=WireIdentity::deserialize(deserializer)?;
        let identity=Self{kind:row.kind,digest:row.digest,words:row.words,width:row.width};
        if identity.words>u16::MAX as usize||!matches!(identity.width,2|4)||identity.artifact_digest_hex().is_none(){return Err(serde::de::Error::custom("list artifact kind/shape mismatch"));}
        Ok(identity)
    }
}
impl ListReferenceIdentity {
    /// Digest of the declared artifact kind, not necessarily emitted bytes.
    /// Unknown recipe domains fail closed; callers retain kind and shape.
    pub fn artifact_digest_hex(&self)->Option<&str> {
        let value=match self.kind {
            ListReferenceIdentityKind::RawBytesSHA=>self.digest.as_str(),
            ListReferenceIdentityKind::ProjectedPlanIdentity=>self.digest.strip_prefix("projected-plan-v2:")
                .or_else(||self.digest.strip_prefix("extended-plan-v3:"))?,
        };
        (value.len()==64&&value.bytes().all(|byte|byte.is_ascii_hexdigit())).then_some(value)
    }
}
pub trait WireListSource {
    fn len(&self)->usize;
    fn word_count(&self,index:usize)->io::Result<usize>;
    /// Actual producer summary used only for output capacity estimation.
    /// Individual row counts and bytes are still checked during emission.
    fn total_word_count(&self,_object_width:usize)->io::Result<Option<usize>> {Ok(None)}
    fn read_wire(&self,index:usize,object_width:usize)->io::Result<Arc<[u8]>>;
    fn resident_words(&self,_index:usize)->Option<&ListWords> {None}
    /// Runtime exact list producer license, including object width. It owns
    /// provenance markers without cloning or retaining decoded list words.
    fn reference_license(&self,_index:usize,_width:usize)->io::Result<Option<Arc<dyn ScalarWindowIdentity>>>{Ok(None)}
    fn reference_identity(&self,_index:usize,_width:usize)->io::Result<Option<ListReferenceIdentity>> {Ok(None)}
    fn read_words(&self,index:usize,width:usize)->io::Result<ListWords> {
        if let Some(words)=self.resident_words(index) {return Ok(words.clone());}
        let bytes=self.read_wire(index,width)?;let count=self.word_count(index)?;
        if !matches!(width,2|4)||bytes.len()!=2+count*width||bytes.get(..2)!=Some((count as u16).to_le_bytes().as_slice()) {
            return Err(invalid("wire list logical shape mismatch"));
        }
        Ok(bytes[2..].chunks_exact(width).map(|b|if width==2 {u16::from_le_bytes([b[0],b[1]]) as u32}
            else {u32::from_le_bytes([b[0],b[1],b[2],b[3]])}).collect::<Vec<_>>().into())
    }
    /// Prepare schema-known reference lists without loading instruction code.
    /// Implementations keep at most one bounded payload window; native sources
    /// need no preparation and retain the same logical validation checks.
    fn prepare_reference_indices(&self,_indices:&[usize])->io::Result<()> {Ok(())}
    fn prepare_window(&self,start:usize,max_rows:usize)->io::Result<usize> {Ok(start.saturating_add(max_rows).min(self.len()))}
}
impl ChunkedDmb {
    pub fn into_bytes(self) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
        let mut bytes = Vec::with_capacity(self.len);
        for page in self.pages { bytes.extend_from_slice(&page); }
        (bytes, self.list_spans)
    }
}
impl<'a> ReferenceValidatedImage<'a> {
    pub fn image(&self) -> &'a Dmb { self.image }
    pub fn to_bytes_with_list_spans_cached(&self, cache: &mut DmbWireCache) -> io::Result<(Vec<u8>, Vec<std::ops::Range<usize>>)> {
        self.image.serialize_with_list_spans(true, Some(cache))
    }
    pub fn to_bytes_with_list_spans(&self) -> io::Result<(Vec<u8>, Vec<std::ops::Range<usize>>)> {
        self.image.serialize_with_list_spans(true, None)
    }
    pub fn to_chunks_cached(&self, cache: &mut DmbWireCache) -> io::Result<ChunkedDmb> {
        self.image.serialize_chunks(true, Some(cache))
    }
}

/// Bounded content-addressed wire records. Hashes select collision buckets only;
/// exact record equality is mandatory before reuse. Physical table positions are
/// deliberately absent, so inserting a declaration does not discard unrelated
/// record encodings. Offset-dependent string encryption is never cached here.
#[derive(Default)]
pub struct DmbWireCache {
    records: HashMap<(u8, usize, u16, u64), Vec<(WireRecord, Arc<[u8]>)>>,
    active: HashSet<(u8, usize, u16, u64)>,
    windows:HashMap<(u8,usize,u16,usize,String),Arc<[u8]>>,
    active_windows:HashSet<(u8,usize,u16,usize,String)>,
    bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub window_hits:u64,
    pub window_misses:u64,
}
#[derive(Clone, Eq, PartialEq, Hash)]
enum WireRecord {
    Class(Class), Mob(MobType), List(ListWords), Proc(Proc), Variable(Variable),
    Reference(u32), Instance(Instance), MapObject(MapObject), World(World),
    Resource(ResourceRef), Grid(GridRun),
}
impl DmbWireCache {
    pub fn resident_bytes(&self) -> usize { self.bytes+self.active_windows.iter().map(|key|key.4.capacity()+128).sum::<usize>() }
    pub fn clear(&mut self) { self.records.clear(); self.active.clear();self.windows.clear();self.active_windows.clear(); self.bytes = 0; }
    fn finish_generation(&mut self) {
        self.records.retain(|key, _| self.active.contains(key));
        self.windows.retain(|key,_|self.active_windows.contains(key));
        self.bytes = self.records.values().flat_map(|bucket| bucket.iter()).map(|(record, bytes)| {
            let dynamic = match record {
                WireRecord::List(words) => words.capacity() * 4,
                WireRecord::World(world) => world.client_script_files.capacity() * 4,
                _ => 0,
            };
            bytes.len() + dynamic + std::mem::size_of::<WireRecord>() + 96
        }).sum::<usize>()+self.windows.iter().map(|(key,bytes)|bytes.len()+key.4.capacity()+160).sum::<usize>();
        self.active.clear();
        self.active_windows.clear();
    }
    fn window(&mut self,writer:&Writer,section:u8,rows:usize,identity:&str)->Option<Arc<[u8]>> {
        if identity.len()!=64||!identity.bytes().all(|byte|byte.is_ascii_hexdigit()){return None;}
        let key=(section,writer.object_size,writer.compatibility_version,rows,identity.to_owned());self.active_windows.insert(key.clone());
        if let Some(bytes)=self.windows.get(&key){self.window_hits+=1;Some(bytes.clone())}else{self.window_misses+=1;None}
    }
    fn remember_window(&mut self,writer:&Writer,section:u8,rows:usize,identity:String,bytes:Arc<[u8]>) {
        if identity.len()!=64||!identity.bytes().all(|byte|byte.is_ascii_hexdigit()){return;}
        let key=(section,writer.object_size,writer.compatibility_version,rows,identity);let charge=bytes.len()+key.4.capacity()+160;
        if bytes.len()>1024*1024||self.windows.contains_key(&key)||self.bytes.saturating_add(charge)>64*1024*1024{return;}
        self.bytes+=charge;self.windows.insert(key,bytes);
    }
    fn append_list(&mut self, writer: &mut Writer, words: &ListWords) {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        words.hash(&mut hash);
        let key = (3, writer.object_size, writer.compatibility_version, hash.finish());
        self.active.insert(key);
        if let Some((_, bytes)) = self.records.get(&key).and_then(|bucket| bucket.iter()
            .find(|(old, _)| matches!(old, WireRecord::List(prior) if prior.as_slice() == words.as_slice()))) {
            writer.shared(bytes);
            self.hits += 1;
            return;
        }
        self.append(writer, 3, WireRecord::List(words.clone()), |writer| {
            writer.u16(words.len() as u16);
            for &word in words { writer.object(word); }
        });
    }
    fn append(&mut self, writer: &mut Writer, section: u8, record: WireRecord,
        encode: impl FnOnce(&mut Writer)) {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        match &record {
            WireRecord::Class(value) => value.hash(&mut hash),
            WireRecord::Mob(value) => value.hash(&mut hash),
            WireRecord::List(value) => value.hash(&mut hash),
            WireRecord::Proc(value) => value.hash(&mut hash),
            WireRecord::Variable(value) => value.hash(&mut hash),
            WireRecord::Reference(value) => value.hash(&mut hash),
            WireRecord::Instance(value) => value.hash(&mut hash),
            WireRecord::MapObject(value) => value.hash(&mut hash),
            WireRecord::World(value) => value.hash(&mut hash),
            WireRecord::Resource(value) => value.hash(&mut hash),
            WireRecord::Grid(value) => value.hash(&mut hash),
        }
        let key = (section, writer.object_size, writer.compatibility_version, hash.finish());
        self.active.insert(key);
        if let Some((_, bytes)) = self.records.get(&key).and_then(|bucket|
            bucket.iter().find(|(old, _)| *old == record)) {
            writer.shared(bytes);
            self.hits += 1;
            return;
        }
        self.misses += 1;
        let mut fragment = Writer::new(writer.object_size, writer.compatibility_version);
        encode(&mut fragment);
        writer.object_overflow |= fragment.object_overflow;
        let encoded: Arc<[u8]> = fragment.bytes.into();
        writer.shared(&encoded);
        // Overflowed records are never proofs of valid wire data.
        if fragment.object_overflow { return; }
        let dynamic = match &record {
            WireRecord::List(words) => words.capacity() * 4,
            WireRecord::World(world) => world.client_script_files.capacity() * 4,
            _ => 0,
        };
        let charge = encoded.len() + dynamic + std::mem::size_of::<WireRecord>() + 96;
        if self.bytes.saturating_add(charge) > 64 * 1024 * 1024 { return; }
        self.bytes += charge;
        self.records.entry(key).or_default().push((record, encoded));
    }
}

/// Session-local successful procedure-reference proofs. Derived state is never
/// serialized into a DMB and cannot change the emitted generation.
#[derive(Default)]
pub struct ReferenceValidationCache {
    procedures: HashMap<usize, ProcedureReferenceProof>,
    classes: HashMap<usize, ClassReferenceProof>,
    class_windows: HashMap<(usize,usize),TypedWindowProof>,
    proc_windows: HashMap<(usize,usize),TypedWindowProof>,
    variable_windows: HashMap<(usize,usize),TypedWindowProof>,
    other: HashMap<WireRecord, [usize; 7]>,
    scalar_windows:HashMap<(ScalarReferenceRole,usize,usize),ScalarWindowProof>,
    role_lists:HashMap<(ReferenceListRole,u32),ReferenceListProof>,
    role_list_hits:usize,role_list_words:usize,
    bytes: usize,
}
#[derive(Clone,Copy,Eq,PartialEq,Hash)]
enum ReferenceListRole {ProcedureIDs,VariablePairs,TaggedVariables,TaggedStrings,Locals,Arguments}
enum ListValidationIdentity {Source(Arc<dyn ScalarWindowIdentity>),Legacy(ListReferenceIdentity)}
impl ListValidationIdentity {
 fn capture(source:&dyn WireListSource,index:usize,width:usize)->io::Result<Option<Self>>{
  if let Some(source)=source.reference_license(index,width)?{return Ok(Some(Self::Source(source)));}
  Ok(source.reference_identity(index,width)?.map(Self::Legacy))
 }
 fn same(&self,current:&Self)->bool{match(self,current){(Self::Source(old),Self::Source(current))=>old.matches(current.as_ref()),(Self::Legacy(old),Self::Legacy(current))=>old==current,_=>false}}
 fn accepts(&self,source:&dyn WireListSource,index:usize,width:usize)->io::Result<bool>{Ok(Self::capture(source,index,width)?.is_some_and(|current|self.same(&current)))}
 fn charge(&self)->usize{match self{Self::Source(source)=>source.resident_bytes(),Self::Legacy(identity)=>identity.digest.capacity()}}
}
struct ReferenceListProof {identity:ListValidationIdentity,bounds:[usize;2],content:Option<ListReferenceIdentity>}
impl ReferenceListProof{fn charge(&self)->usize{std::mem::size_of::<Self>()+96+self.identity.charge()+self.content.as_ref().map_or(0,|identity|identity.digest.capacity())}}
/// A list identity authenticates words, while its role authenticates how those
/// words are interpreted. A successful grammar check cannot cross roles.
fn validate_role_list(role:ReferenceListRole,id:u32,bounds:[usize;2],source:Option<&dyn WireListSource>,width:usize,get_words:&impl Fn(usize)->io::Result<Option<ListWords>>,cache:&mut Option<&mut ReferenceValidationCache>)->io::Result<[usize;2]> {
 let identity=source.map(|source|ListValidationIdentity::capture(source,id as usize,width)).transpose()?.flatten();
 if let (Some(identity),Some(cache))=(identity.as_ref(),cache.as_deref_mut()){if cache.role_lists.get(&(role,id)).is_some_and(|proof|proof.identity.same(identity)&&proof.bounds.iter().zip(bounds).all(|(old,current)|*old<=current)){cache.role_list_hits+=1;return Ok(cache.role_lists[&(role,id)].bounds);}}
 let words=get_words(id as usize)?.ok_or_else(||invalid(match role{ReferenceListRole::ProcedureIDs=>"class procedure list missing",ReferenceListRole::VariablePairs=>"class declaration list missing",ReferenceListRole::TaggedVariables=>"class initial value list missing",ReferenceListRole::TaggedStrings=>"class builtin override list missing",ReferenceListRole::Locals=>"proc locals list missing",ReferenceListRole::Arguments=>"proc argument list missing"}))?;
 if let Some(cache)=cache.as_deref_mut(){cache.role_list_words=cache.role_list_words.saturating_add(words.len());}
 let valid=|id:u32,bound:usize|id==NONE||(id as usize)<bound;
 let mut minimum=[0usize;2];
 match role {
  ReferenceListRole::ProcedureIDs=>{minimum[0]=words.iter().map(|id|required_count(*id)).max().unwrap_or(0);if words.iter().any(|&id|!valid(id,bounds[0])){return Err(invalid("class procedure list contains invalid ProcID"));}}
  ReferenceListRole::VariablePairs=>{minimum[0]=words.chunks_exact(2).map(|row|required_count(row[0])).max().unwrap_or(0);if words.len()%2!=0{return Err(invalid("malformed class declaration list"));}if words.chunks_exact(2).any(|row|!valid(row[0],bounds[0])){return Err(invalid("class declaration has invalid VarID"));}}
  ReferenceListRole::TaggedVariables=>minimum[0]=validate_tagged_keys(&words,bounds[0],"class initial value has invalid VarID")?,
  ReferenceListRole::TaggedStrings=>minimum[0]=validate_tagged_keys(&words,bounds[0],"class builtin override has invalid StringID")?,
  ReferenceListRole::Locals=>{minimum[0]=words.iter().map(|id|required_count(*id)).max().unwrap_or(0);if words.iter().any(|&id|!valid(id,bounds[0])){return Err(invalid("proc locals list contains invalid VarID"));}}
  ReferenceListRole::Arguments=>{if words.len()%4!=0{return Err(invalid("malformed proc argument list"));}for row in words.chunks_exact(4){let arg=ProcArgument{type_flags:row[0],value_source:row[1],variable_id:row[2],reserved:row[3]};minimum[0]=minimum[0].max(required_count(arg.variable_id));if let Some(index)=arg.source_expression_index(){minimum[1]=minimum[1].max(usize::from(index)+1);}if !valid(arg.variable_id,bounds[0]){return Err(invalid("proc argument contains invalid VarID"));}if arg.source_expression_index().is_some_and(|index|usize::from(index)>=bounds[1]){return Err(invalid("proc argument expression reference out of range"));}}}
 }
 if let (Some(identity),Some(cache))=(identity,cache.as_deref_mut()){let key=(role,id);if let Some(old)=cache.role_lists.remove(&key){cache.bytes=cache.bytes.saturating_sub(old.charge());}let proof=ReferenceListProof{identity,bounds:minimum,content:None};let charge=proof.charge();if cache.bytes.saturating_add(charge)<=32*1024*1024{cache.bytes+=charge;cache.role_lists.insert(key,proof);}}
 Ok(minimum)
}
fn reference_content_identity(source:&dyn WireListSource,id:u32,width:usize,cache:&mut Option<&mut ReferenceValidationCache>)->io::Result<Option<ListReferenceIdentity>>{
 let current=source.reference_license(id as usize,width)?;
 let roles=[ReferenceListRole::ProcedureIDs,ReferenceListRole::VariablePairs,ReferenceListRole::TaggedVariables,ReferenceListRole::TaggedStrings,ReferenceListRole::Locals,ReferenceListRole::Arguments];
 if let (Some(current),Some(cache))=(current.as_ref(),cache.as_deref()){
  for role in roles{if let Some(proof)=cache.role_lists.get(&(role,id)){if let (ListValidationIdentity::Source(old),Some(content))=(&proof.identity,&proof.content){if content.width==width&&old.matches(current.as_ref()){return Ok(Some(content.clone()));}}}}
 }
 let content=source.reference_identity(id as usize,width)?;
 if let (Some(current),Some(content),Some(cache))=(current.as_ref(),content.as_ref(),cache.as_deref_mut()){
  for role in roles{if let Some(proof)=cache.role_lists.get_mut(&(role,id)){if let ListValidationIdentity::Source(old)=&proof.identity{if old.matches(current.as_ref()){
   let previous=proof.content.as_ref().map_or(0,|content|content.digest.capacity());let additional=content.digest.capacity();
   if cache.bytes.saturating_sub(previous).saturating_add(additional)<=32*1024*1024{cache.bytes=cache.bytes.saturating_sub(previous).saturating_add(additional);proof.content=Some(content.clone());}break;
  }}}}
 }
 Ok(content)
}

fn accepts_reference_window(records:Option<&dyn WireRecordSource>,source:Option<&dyn WireListSource>,role:RecordReferenceRole,start:usize,end:usize,identity:Option<&str>,width:usize,bounds:[usize;6],cache:&mut Option<&mut ReferenceValidationCache>)->io::Result<bool>{
 let (Some(records),Some(identity))=(records,identity)else{return Ok(false)};
 if identity.len()!=64||!identity.bytes().all(|b|b.is_ascii_hexdigit()){return Err(invalid("reference window source digest"));}
 let Some(certificate)=records.reference_window_certificate(role,start,end,identity,width)?else{return Ok(false)};
 if certificate.schema!=1||certificate.role!=role||certificate.start!=start||certificate.end!=end||certificate.identity!=identity||certificate.width!=width||start>=end||end-start>256||certificate.lists.len()>1280||certificate.lists.windows(2).any(|w|w[0].0>=w[1].0){return Err(invalid("reference certificate source/policy mismatch"));}
 if !certificate.bounds.iter().zip(bounds).all(|(required,current)|*required<=current){return Ok(false)}
 if role==RecordReferenceRole::Variable&&!certificate.lists.is_empty(){return Err(invalid("variable certificate has list dependencies"));}
 for(id,expected)in &certificate.lists{
  let bound=match role{RecordReferenceRole::Class=>bounds[3],RecordReferenceRole::Procedure=>bounds[1],RecordReferenceRole::Variable=>0};
  if *id==NONE||*id as usize>=bound||expected.words>65535||expected.width!=width{return Err(invalid("reference certificate list shape"));}
  let Some(source)=source else{return Ok(false)};
  if reference_content_identity(source,*id,width,cache)?.as_ref()!=Some(expected){return Ok(false)}
 }
 records.remember_reference_window_certificate(&certificate)?;
 // Seed the existing RAM proof only after complete current-source admission.
 let mut lists=Vec::with_capacity(certificate.lists.len());let mut complete=true;
 for(id,_)in &certificate.lists{match source.map(|source|ListValidationIdentity::capture(source,*id as usize,width)).transpose()?.flatten(){Some(identity)=>lists.push((*id,identity)),None=>{complete=false;break;}}}
 if complete{let opaque=records.record_range_license(role,start,end)?;let proof=TypedWindowProof{identity:identity.to_owned(),source:opaque,lists,bounds:certificate.bounds,persisted:Some(certificate)};
  if let Some(cache)=cache.as_deref_mut(){match role{RecordReferenceRole::Class=>cache.remember_class_window(start,end,proof),RecordReferenceRole::Procedure=>cache.remember_typed_window(start,end,proof,true),RecordReferenceRole::Variable=>cache.remember_typed_window(start,end,proof,false)}}
 }
 Ok(true)
}
fn remember_reference_window(records:Option<&dyn WireRecordSource>,source:Option<&dyn WireListSource>,role:RecordReferenceRole,start:usize,end:usize,identity:Option<&str>,width:usize,bounds:[usize;6],mut ids:Vec<u32>,cache:&mut Option<&mut ReferenceValidationCache>)->io::Result<Option<ReferenceWindowCertificate>> {
 let (Some(records),Some(identity))=(records,identity)else{return Ok(None)};
 ids.retain(|id|*id!=NONE);ids.sort_unstable();ids.dedup();if ids.len()>1280{return Ok(None)}
 let mut lists=Vec::with_capacity(ids.len());
 for id in ids{let Some(source)=source else{return Ok(None)};let Some(identity)=reference_content_identity(source,id,width,cache)?else{return Ok(None)};if identity.words>65535||identity.width!=width||identity.digest.len()!=64||!identity.digest.bytes().all(|b|b.is_ascii_hexdigit()){return Err(invalid("validated list source identity"));}lists.push((id,identity));}
 let certificate=ReferenceWindowCertificate{schema:1,role,start,end,identity:identity.to_owned(),width,bounds,lists};records.remember_reference_window_certificate(&certificate)?;Ok(Some(certificate))
}

struct ScalarWindowProof {identity:Arc<dyn ScalarWindowIdentity>,bounds:[usize;7]}
impl ScalarWindowProof {fn charge(&self)->usize{std::mem::size_of::<Self>()+96+self.identity.resident_bytes()}}
struct ClassReferenceProof {
    record: Class,
    lists: Vec<(u32, ClassListProof)>,
    bounds: [usize; 6],
}
struct TypedWindowProof {identity:String,source:Option<Arc<dyn ScalarWindowIdentity>>,lists:Vec<(u32,ListValidationIdentity)>,bounds:[usize;6],persisted:Option<ReferenceWindowCertificate>}
impl TypedWindowProof {
 fn matches(&self,identity:Option<&String>,source:Option<&Arc<dyn ScalarWindowIdentity>>)->bool{
  match (&self.source,source){(Some(old),Some(current))=>old.matches(current.as_ref()),(None,None)=>identity.is_some_and(|identity|self.identity==*identity),_=>false}
 }
 fn charge(&self)->usize {std::mem::size_of::<Self>()+96+self.source.as_ref().map_or(0,|source|source.resident_bytes())+self.identity.capacity()+self.lists.capacity()*std::mem::size_of::<(u32,ListValidationIdentity)>()+self.lists.iter().map(|(_,identity)|identity.charge()).sum::<usize>()+self.persisted.as_ref().map_or(0,|certificate|certificate.identity.capacity()+certificate.lists.capacity()*std::mem::size_of::<(u32,ListReferenceIdentity)>()+certificate.lists.iter().map(|(_,identity)|identity.digest.capacity()).sum::<usize>())}}
enum ClassListProof {Words(Vec<u32>),Identity(ListValidationIdentity)}
impl ClassReferenceProof {
    fn charge(&self) -> usize {
        std::mem::size_of::<Self>() + 64 + self.lists.capacity() * std::mem::size_of::<(u32, ClassListProof)>()
            + self.lists.iter().map(|(_, proof)|match proof {ClassListProof::Words(words)=>words.capacity()*4,ClassListProof::Identity(identity)=>identity.charge()}).sum::<usize>()
    }
}
struct ProcedureReferenceProof {
    record: Proc,
    locals: Vec<u32>,
    arguments: Vec<u32>,
    bounds: [usize; 4],
}
impl ReferenceValidationCache {
    fn accepts_scalar_window(&self,role:ScalarReferenceRole,start:usize,end:usize,identity:&dyn ScalarWindowIdentity,bounds:[usize;7])->bool{
        self.scalar_windows.get(&(role,start,end)).is_some_and(|proof|proof.identity.matches(identity)&&proof.bounds.iter().zip(bounds).all(|(old,current)|*old<=current))
    }
    fn remember_scalar_window(&mut self,role:ScalarReferenceRole,start:usize,end:usize,identity:Arc<dyn ScalarWindowIdentity>,bounds:[usize;7]){
        if let Some(old)=self.scalar_windows.remove(&(role,start,end)){self.bytes=self.bytes.saturating_sub(old.charge());}
        let proof=ScalarWindowProof{identity,bounds};let charge=proof.charge();if self.bytes.saturating_add(charge)>32*1024*1024{return;}self.bytes+=charge;self.scalar_windows.insert((role,start,end),proof);
    }
    fn accepts_record(&self, record: &WireRecord, bounds: [usize; 7]) -> bool {
        self.other.get(record).is_some_and(|previous|
            previous.iter().zip(bounds).all(|(old, current)| *old <= current))
    }
    fn remember_record(&mut self, record: WireRecord, bounds: [usize; 7]) {
        if self.other.contains_key(&record) { return; }
        let charge = std::mem::size_of::<WireRecord>() + 128;
        if self.bytes.saturating_add(charge) > 32 * 1024 * 1024 { return; }
        self.bytes += charge;
        self.other.insert(record, bounds);
    }
    pub fn resident_bytes(&self) -> usize { self.bytes }
    pub fn clear(&mut self) { self.procedures.clear(); self.classes.clear();self.class_windows.clear();self.proc_windows.clear();self.variable_windows.clear(); self.other.clear();self.scalar_windows.clear();self.role_lists.clear(); self.bytes = 0; }
    fn remember_class_window(&mut self,start:usize,end:usize,proof:TypedWindowProof) {
        for index in start..end {if let Some(old)=self.classes.remove(&index){self.bytes=self.bytes.saturating_sub(old.charge());}}
        if let Some(old)=self.class_windows.remove(&(start,end)){self.bytes=self.bytes.saturating_sub(old.charge());}
        let charge=proof.charge();if self.bytes.saturating_add(charge)>32*1024*1024{return;}self.bytes+=charge;self.class_windows.insert((start,end),proof);
    }
    fn remember_typed_window(&mut self,start:usize,end:usize,proof:TypedWindowProof,procedure:bool) {
        if procedure {for index in start..end {if let Some(old)=self.procedures.remove(&index){self.bytes=self.bytes.saturating_sub(std::mem::size_of::<ProcedureReferenceProof>()+64+4*(old.locals.len()+old.arguments.len()));}}}
        let windows=if procedure {&mut self.proc_windows}else{&mut self.variable_windows};
        if let Some(old)=windows.remove(&(start,end)){self.bytes=self.bytes.saturating_sub(old.charge());}
        let charge=proof.charge();if self.bytes.saturating_add(charge)>32*1024*1024{return;}self.bytes+=charge;windows.insert((start,end),proof);
    }
    fn remember_class_rows(&mut self, index: usize, record: &Class, lists:Vec<(u32,ClassListProof)>, bounds: [usize; 6]) {
        if let Some(old) = self.classes.remove(&index) { self.bytes = self.bytes.saturating_sub(old.charge()); }
        let proof = ClassReferenceProof { record: record.clone(), lists, bounds };
        let charge = proof.charge();
        if self.bytes.saturating_add(charge) > 32 * 1024 * 1024 { return; }
        self.bytes += charge;
        self.classes.insert(index, proof);
    }
    fn remember(&mut self, index: usize, record: &Proc, locals: &[u32], arguments: &[u32], bounds: [usize; 4]) {
        let charge = std::mem::size_of::<ProcedureReferenceProof>() + 64
            + 4 * (locals.len() + arguments.len());
        if self.bytes.saturating_add(charge) > 32 * 1024 * 1024 { return; }
        if let Some(old) = self.procedures.remove(&index) {
            self.bytes = self.bytes.saturating_sub(std::mem::size_of::<ProcedureReferenceProof>() + 64
                + 4 * (old.locals.len() + old.arguments.len()));
        }
        self.procedures.insert(index, ProcedureReferenceProof {
            record: record.clone(), locals: locals.to_vec(), arguments: arguments.to_vec(), bounds,
        });
        self.bytes += charge;
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Proc {
    pub strings: [u32; 4],
    pub source_parameter: u8,
    pub source_kind: u8,
    pub flags: u8,
    pub extended_flags: Option<(u32, u8)>,
    pub code_locals_args: [u32; 3],
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcSource {
    Default,
    InView(u8),
    InOView(u8),
    InRange(u8),
    InUsr,
    IsUsr,
    IsUsrLoc,
    Other { kind: u8, parameter: u8 },
}
impl Proc {
    pub fn source_location(&self) -> ProcSource {
        match self.source_kind {
            0 => ProcSource::Default,
            1 => ProcSource::InView(self.source_parameter),
            2 => ProcSource::InOView(self.source_parameter),
            3 => ProcSource::IsUsrLoc,
            5 => ProcSource::InRange(self.source_parameter),
            8 => ProcSource::InUsr,
            32 => ProcSource::IsUsr,
            kind => ProcSource::Other {
                kind,
                parameter: self.source_parameter,
            },
        }
    }
    /// Extended records replace the compact flag bits, retaining the same
    /// low-bit meanings and adding background/instant controls.
    pub fn effective_flags(&self) -> u32 {
        self.extended_flags
            .map_or(u32::from(self.flags), |extra| extra.0)
    }
    pub fn is_hidden(&self) -> bool {
        self.effective_flags() & 1 != 0
    }
    pub fn waits_for_completion(&self) -> bool {
        self.effective_flags() & 4 != 0
    }
    pub fn runs_in_background(&self) -> bool {
        self.effective_flags() & 0x100 != 0
    }
    pub fn is_instant(&self) -> bool {
        self.effective_flags() & 0x200 != 0
    }
    pub fn has_explicit_source(&self) -> bool {
        self.effective_flags() & 0x2 != 0
    }
    pub fn has_no_category(&self) -> bool {
        self.effective_flags() & 0x20 != 0
    }
    pub fn popup_menu_disabled(&self) -> bool {
        self.effective_flags() & 0x40 != 0
    }
    /// Explicit `set invisibility` value. Wire byte 255 encodes level zero;
    /// positive values use the byte directly and are capped at 127.
    pub fn invisibility_setting(&self) -> Option<u8> {
        let (flags, level) = self.extended_flags?;
        if flags & 0x8 == 0 {
            None
        } else if flags & 0x10 == 0 {
            Some(0)
        } else {
            Some(level)
        }
    }
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let mut strings = [0; 4];
        for value in &mut strings {
            *value = r.object()?;
        }
        let source_parameter = r.u8()?;
        let source_kind = r.u8()?;
        let flags = r.u8()?;
        let extended_flags = if flags & 0x80 != 0 {
            Some((r.u32()?, r.u8()?))
        } else {
            None
        };
        let mut code_locals_args = [0; 3];
        for value in &mut code_locals_args {
            *value = r.object()?;
        }
        Ok(Self {
            strings,
            source_parameter,
            source_kind,
            flags,
            extended_flags,
            code_locals_args,
        })
    }
    fn write(&self, w: &mut Writer) {
        for value in self.strings {
            w.object(value);
        }
        w.u8(self.source_parameter);
        w.u8(self.source_kind);
        w.u8(self.flags);
        if let Some((value, byte)) = self.extended_flags {
            w.u32(value);
            w.u8(byte);
        }
        for value in self.code_locals_args {
            w.object(value);
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Variable {
    pub kind: u8,
    pub value: u32,
    pub name: u32,
}
impl Variable {
    pub fn value_kind(&self) -> crate::operands::ValueKind {
        crate::operands::ValueKind::from_tag(self.kind)
    }
    pub fn number(&self) -> Option<f32> {
        (self.kind == 42).then(|| f32::from_bits(self.value))
    }
    /// Compiler-assigned marker for a value constructed by an initializer proc.
    /// The initializer bytecode uses the variable ID, not this marker.
    pub fn hidden_initializer_marker(&self) -> Option<u32> {
        (self.kind == 62).then_some(self.value)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Instance {
    pub kind: u8,
    pub class: u32,
    pub initializer: u32,
}
impl Instance {
    pub fn value_kind(&self) -> crate::operands::ValueKind {
        crate::operands::ValueKind::from_tag(self.kind)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct MapObject {
    pub offset: u16,
    pub instance: u32,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ResourceRef {
    pub id: u32,
    pub kind: u8,
}

/// Native loader interpretation of the serialized world.view word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldViewEncoding {
    Radius(i16),
    Dimensions { width: u8, height: u8 },
}
impl WorldViewEncoding {
    /// Dimensions of the native loader's signed 16-bit axis fields.
    pub fn dimensions(self) -> (i16, i16) {
        match self {
            Self::Radius(radius) => {
                let side = radius.wrapping_mul(2).wrapping_add(1);
                (side, side)
            }
            Self::Dimensions { width, height } => (i16::from(width), i16::from(height)),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct World {
    pub ids: [u32; 7],
    /// `world.tick_lag` expressed in integer milliseconds by Dream Maker.
    pub tick_lag: u32,
    pub client: u32,
    pub image: u32,
    /// Initial /savefile/byond_version value.
    pub savefile_byond_version: u32,
    pub eye: u8,
    pub direction: u8,
    pub control: u16,
    /// Authored client Import-handler presence. Kept under its original public
    /// field name for compatibility; use the semantic accessors below.
    pub unknown_byte: u8,
    pub client_script: u32,
    pub client_script_files: Vec<u32>,
    /// Serialized world.view word; use view_encoding() for the native radius/axis interpretation.
    pub view_dimensions: u16,
    pub hub_password: u32,
    pub server_name: u32,
    pub hub_number: u32,
    pub version: u32,
    pub cache_lifespan: u16,
    pub command_ids: [u32; 2],
    pub hub_channel_skin: [u32; 3],
    pub icon_dimensions_format: [u16; 3],
}
impl World {
    pub fn has_client_import_handler(&self) -> bool {
        self.unknown_byte != 0
    }
    pub fn set_client_import_handler(&mut self, present: bool) {
        self.unknown_byte = u8::from(present);
    }
    pub fn mob_type_id(&self) -> u32 {
        self.ids[0]
    }
    pub fn turf_class_id(&self) -> u32 {
        self.ids[1]
    }
    pub fn area_class_id(&self) -> u32 {
        self.ids[2]
    }
    pub fn proc_list_id(&self) -> u32 {
        self.ids[3]
    }
    pub fn global_initializer_proc_id(&self) -> u32 {
        self.ids[4]
    }
    pub fn domain_string_id(&self) -> u32 {
        self.ids[5]
    }
    pub fn name_string_id(&self) -> u32 {
        self.ids[6]
    }
    pub fn client_command_text_id(&self) -> u32 {
        self.command_ids[0]
    }
    pub fn client_command_prompt_id(&self) -> u32 {
        self.command_ids[1]
    }
    pub fn hub_string_id(&self) -> u32 {
        self.hub_channel_skin[0]
    }
    pub fn channel_string_id(&self) -> u32 {
        self.hub_channel_skin[1]
    }
    pub fn skin_resource_id(&self) -> u32 {
        self.hub_channel_skin[2]
    }
    pub fn icon_size(&self) -> (u16, u16) {
        (
            self.icon_dimensions_format[0],
            self.icon_dimensions_format[1],
        )
    }
    pub fn map_format(&self) -> u16 {
        self.icon_dimensions_format[2]
    }
    pub fn view_encoding(&self) -> WorldViewEncoding {
        let signed = self.view_dimensions as i16;
        if signed <= 255 {
            WorldViewEncoding::Radius(signed)
        } else {
            WorldViewEncoding::Dimensions {
                width: (self.view_dimensions >> 8) as u8,
                height: self.view_dimensions as u8,
            }
        }
    }
    pub fn native_view_size(&self) -> (i16, i16) {
        self.view_encoding().dimensions()
    }
    /// Raw high/low bytes, retained for compatibility. These are not always axes.
    pub fn view_size(&self) -> (u8, u8) {
        (
            (self.view_dimensions >> 8) as u8,
            self.view_dimensions as u8,
        )
    }

    pub fn set_view_size(&mut self, width: u8, height: u8) {
        self.view_dimensions = (u16::from(width) << 8) | u16::from(height);
    }

    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let mut ids = [0; 7];
        for value in &mut ids {
            *value = r.object()?;
        }
        let tick_lag = r.u32()?;
        let client = r.object()?;
        let image = r.object()?;
        let savefile_byond_version = if r.compatibility_version <= 514 {
            0
        } else {
            r.u32()?
        };
        let eye = r.u8()?;
        let direction = r.u8()?;
        let control = r.u16()?;
        let unknown_byte = r.u8()?;
        let client_script = r.object()?;
        let script_file_count = r.u16()? as usize;
        let mut client_script_files = Vec::with_capacity(script_file_count);
        for _ in 0..script_file_count {
            client_script_files.push(r.object()?);
        }
        let view_dimensions = r.u16()?;
        let hub_password = r.object()?;
        let server_name = r.object()?;
        let hub_number = r.u32()?;
        let version = r.u32()?;
        let cache_lifespan = r.u16()?;
        let mut command_ids = [0; 2];
        for value in &mut command_ids {
            *value = r.object()?;
        }
        let mut hub_channel_skin = [0; 3];
        for value in &mut hub_channel_skin {
            *value = r.object()?;
        }
        let mut icon_dimensions_format = [0; 3];
        for value in &mut icon_dimensions_format {
            *value = r.u16()?;
        }
        Ok(Self {
            ids,
            tick_lag,
            client,
            image,
            savefile_byond_version,
            eye,
            direction,
            control,
            unknown_byte,
            client_script,
            client_script_files,
            view_dimensions,
            hub_password,
            server_name,
            hub_number,
            version,
            cache_lifespan,
            command_ids,
            hub_channel_skin,
            icon_dimensions_format,
        })
    }
    fn write(&self, w: &mut Writer) {
        for value in self.ids {
            w.object(value);
        }
        w.u32(self.tick_lag);
        w.object(self.client);
        w.object(self.image);
        if w.compatibility_version > 514 {
            w.u32(self.savefile_byond_version);
        }
        w.u8(self.eye);
        w.u8(self.direction);
        w.u16(self.control);
        w.u8(self.unknown_byte);
        w.object(self.client_script);
        w.u16(self.client_script_files.len() as u16);
        for value in &self.client_script_files {
            w.object(*value);
        }
        w.u16(self.view_dimensions);
        w.object(self.hub_password);
        w.object(self.server_name);
        w.u32(self.hub_number);
        w.u32(self.version);
        w.u16(self.cache_lifespan);
        for value in self.command_ids {
            w.object(value);
        }
        for value in self.hub_channel_skin {
            w.object(value);
        }
        for value in self.icon_dimensions_format {
            w.u16(value);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dmb {
    pub header: Header,
    pub dimensions: [u16; 3],
    pub grid: Vec<GridRun>,
    pub classes: Vec<Class>,
    pub mobs: Vec<MobType>,
    pub strings: Vec<DmString>,
    pub lists: ListTable,
    pub procs: Vec<Proc>,
    pub variables: Vec<Variable>,
    /// List ID of (variable ID, declaration flags) pairs for globals.
    pub variable_footer: u32,
    pub proc_references: Vec<u32>,
    pub instances: Vec<Instance>,
    pub map_objects: Vec<MapObject>,
    pub world: World,
    pub resources: Vec<ResourceRef>,
}

/// Reusable index for looking up many DMB resource references in one archive.
pub struct ResourceLookup<'a> {
    archive: &'a [crate::rsc::Entry],
    by_key: HashMap<(u32, u8), usize>,
}

impl<'a> ResourceLookup<'a> {
    pub fn new(archive: &'a [crate::rsc::Entry]) -> Self {
        let mut by_key = HashMap::new();
        for (index, entry) in archive.iter().enumerate() {
            if let crate::rsc::Entry::Named(resource) = entry {
                by_key.entry((resource.id, resource.kind)).or_insert(index);
            }
        }
        Self { archive, by_key }
    }

    pub fn get(&self, dmb: &Dmb, index: ResourceId) -> Option<&'a crate::rsc::NamedResource> {
        let reference = dmb.resources.get(index.index())?;
        let entry = self
            .archive
            .get(*self.by_key.get(&(reference.id, reference.kind))?)?;
        match entry {
            crate::rsc::Entry::Named(resource) => Some(resource),
            crate::rsc::Entry::Opaque { .. } => None,
        }
    }
}

/// Attach borrowed assets while retaining only references to archive payloads.
/// Distinct spellings of identical content share a table and archive entry.
pub fn attach_resource_refs<'a>(
    dmb: &mut Dmb,
    resources: impl IntoIterator<Item = &'a crate::rsc::NamedResource>,
) -> io::Result<(Vec<ResourceId>, Vec<&'a crate::rsc::NamedResource>)> {
    let mut references = HashMap::new();
    for (id, resource) in dmb.resources.iter().enumerate() {
        references
            .entry((resource.id, resource.kind))
            .or_insert(id as u32);
    }
    let mut archive: Vec<&crate::rsc::NamedResource> = Vec::new();
    let mut entries: HashMap<(u32, u8), usize> = HashMap::new();
    let mut ids = Vec::new();
    for resource in resources {
        if resource.content_id()? != resource.id {
            return Err(invalid("RSC resource ID does not match asset content"));
        }
        let key = (resource.id, resource.kind);
        if let Some(&entry) = entries.get(&key) {
            if archive[entry].asset_bytes()? != resource.asset_bytes()? {
                return Err(invalid("RSC resource ID collision"));
            }
        } else {
            entries.insert(key, archive.len());
            archive.push(resource);
        }
        let index = if let Some(&index) = references.get(&key) {
            index
        } else {
            let index = u32::try_from(dmb.resources.len())
                .map_err(|_| invalid("resource index exceeds u32"))?;
            ResourceId::from_raw(index).ok_or_else(|| invalid("reserved resource index"))?;
            dmb.resources.push(ResourceRef {
                id: resource.id,
                kind: resource.kind,
            });
            references.insert(key, index);
            index
        };
        ids.push(ResourceId::from_raw(index).ok_or_else(|| invalid("reserved resource index"))?);
    }
    Ok((ids, archive))
}

/// Keeps resource tables indexed while inserting a batch of assets.
pub struct ResourceAttachment<'a> {
    dmb: &'a mut Dmb,
    archive: &'a mut Vec<crate::rsc::Entry>,
    references: HashMap<(u32, u8), u32>,
    archive_entries: HashMap<(u32, u8), usize>,
}

impl<'a> ResourceAttachment<'a> {
    pub fn new(dmb: &'a mut Dmb, archive: &'a mut Vec<crate::rsc::Entry>) -> Self {
        let mut references = HashMap::new();
        for (index, reference) in dmb.resources.iter().enumerate() {
            references
                .entry((reference.id, reference.kind))
                .or_insert(index as u32);
        }
        let mut archive_entries = HashMap::new();
        for (index, entry) in archive.iter().enumerate() {
            if let crate::rsc::Entry::Named(resource) = entry {
                archive_entries
                    .entry((resource.id, resource.kind))
                    .or_insert(index);
            }
        }
        Self {
            dmb,
            archive,
            references,
            archive_entries,
        }
    }

    pub fn attach(&mut self, resource: crate::rsc::NamedResource) -> io::Result<ResourceId> {
        if resource.content_id()? != resource.id {
            return Err(invalid("RSC resource ID does not match asset content"));
        }
        let key = (resource.id, resource.kind);
        if let Some(&index) = self.references.get(&key) {
            let entry = self
                .archive_entries
                .get(&key)
                .and_then(|&position| self.archive.get(position))
                .ok_or_else(|| invalid("DMB resource reference missing from RSC"))?;
            let crate::rsc::Entry::Named(existing) = entry else {
                return Err(invalid("RSC resource index is not named"));
            };
            if existing.asset_bytes()? != resource.asset_bytes()? {
                return Err(invalid("RSC resource ID collision"));
            }
            return ResourceId::from_raw(index).ok_or_else(|| invalid("reserved resource index"));
        }
        let index = u32::try_from(self.dmb.resources.len())
            .map_err(|_| invalid("resource index exceeds u32"))?;
        let typed =
            ResourceId::from_raw(index).ok_or_else(|| invalid("reserved resource index"))?;
        self.dmb.resources.push(ResourceRef {
            id: resource.id,
            kind: resource.kind,
        });
        self.references.insert(key, index);
        self.archive_entries.insert(key, self.archive.len());
        self.archive.push(crate::rsc::Entry::Named(resource));
        Ok(typed)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProcArgument {
    /// DM `as` type restriction bits.
    pub type_flags: u32,
    /// Low byte identifies a `in` value source; the next byte is its argument.
    pub value_source: u32,
    /// VarID of the declared parameter (whose variable record owns the name).
    pub variable_id: u32,
    /// Zero in all arguments observed in the two DeepQuarry builds.
    pub reserved: u32,
}

pub mod argument_type {
    pub const MOB: u32 = 0x0001;
    pub const OBJ: u32 = 0x0002;
    pub const TEXT: u32 = 0x0004;
    pub const NUM: u32 = 0x0008;
    pub const FILE: u32 = 0x0010;
    pub const TURF: u32 = 0x0020;
    pub const NULL: u32 = 0x0080;
    pub const AREA: u32 = 0x0100;
    pub const ICON: u32 = 0x0200;
    pub const SOUND: u32 = 0x0400;
    pub const MESSAGE: u32 = 0x0800;
    pub const ANYTHING: u32 = 0x1000;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClassInitialValue {
    pub variable_id: u32,
    pub value: crate::operands::Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClassBuiltinOverride {
    pub name_string_id: u32,
    pub value: crate::operands::Value,
}

impl ProcArgument {
    pub fn value_source_kind(&self) -> u8 {
        self.value_source as u8
    }
    pub fn value_source_parameter(&self) -> u8 {
        (self.value_source >> 8) as u8
    }
    /// Index into DMB's generated argument-expression procedure table when
    /// the source code's low byte is 0x40 (`arg in expression`).
    pub fn source_expression_index(&self) -> Option<u8> {
        (self.value_source_kind() == 0x40).then(|| self.value_source_parameter())
    }
}

impl Dmb {
    pub fn list_words(&self, id: u32) -> Option<&[u32]> {
        self.lists.get(id as usize).map(ListWords::as_slice)
    }
    pub fn append_shared_list(&mut self, words: Arc<[u32]>) -> io::Result<u32> {
        if words.len()>u16::MAX as usize {return Err(invalid("list exceeds u16 element count"));}
        if self.lists.len()==NONE as usize {self.lists.push(Vec::new());}
        let id=u32::try_from(self.lists.len()).map_err(|_|invalid("list table exceeds u32"))?;
        self.lists.push(words);
        if self.lists.len()>u16::MAX as usize {self.header.flags|=0x4000_0000;}
        Ok(id)
    }
    pub fn materialize_sources(&mut self) {
        for list in &mut self.lists {let _=list.to_mut();}
    }
    /// Checks the typed cross-table references needed to construct a world.
    /// Generic list contents and bytecode words have context-specific meanings.
    /// Remove unreachable list records and intern identical immutable word arrays.
    /// Call only after all procedure bodies and metadata lists have been finalized.
    /// List words contain values, procedure/variable IDs, or bytecode, never list IDs.
    pub fn compact_lists(&mut self) -> io::Result<usize> {
        self.validate_references()?;
        let old_count = self.lists.len();
        let mut live = vec![false; old_count];
        let mut mark = |id: u32| {
            if id != NONE {
                live[id as usize] = true;
            }
        };
        for class in &self.classes {
            for id in [
                class.verb_list_id(),
                class.proc_list_id(),
                class.initialized_variable_list_id(),
                class.defining_variable_list_id(),
                class.overriding_variable_list_id(),
            ] {
                mark(id);
            }
        }
        for proc in &self.procs {
            for &id in &proc.code_locals_args {
                mark(id);
            }
        }
        for run in &self.grid {
            mark(run.contents);
        }
        mark(self.world.ids[3]);
        mark(self.variable_footer);
        let mut remap = vec![NONE; old_count];
        use std::hash::{Hash, Hasher};
        let mut intern = std::collections::HashMap::<u64, Vec<u32>>::new();
        let mut lists = Vec::<ListWords>::new();
        for (old, words) in self.lists.iter().enumerate() {
            if !live[old] {
                continue;
            }
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            words.hash(&mut hasher);
            let bucket = intern.entry(hasher.finish()).or_default();
            let id = if let Some(&id) = bucket.iter().find(|&&id| lists[id as usize] == *words) {
                id
            } else {
                // 0xffff is NONE even when the table uses 32-bit object IDs.
                if lists.len() == NONE as usize {
                    lists.push(Vec::new().into());
                }
                let id =
                    u32::try_from(lists.len()).map_err(|_| invalid("list table exceeds u32"))?;
                lists.push(words.clone());
                bucket.push(id);
                id
            };
            remap[old] = id;
        }
        let map = |id: &mut u32| {
            if *id != NONE {
                *id = remap[*id as usize];
            }
        };
        for class in &mut self.classes {
            for index in [0, 1, 3, 4] {
                map(&mut class.lists_and_procs[index]);
            }
            map(&mut class.overrides);
        }
        for proc in &mut self.procs {
            for id in &mut proc.code_locals_args {
                map(id);
            }
        }
        for run in &mut self.grid {
            map(&mut run.contents);
        }
        map(&mut self.world.ids[3]);
        map(&mut self.variable_footer);
        self.lists = lists.into();
        self.validate_references()?;
        Ok(old_count.saturating_sub(self.lists.len()))
    }

    /// Validate list mutations against an already validated image. The caller
    /// must prove all non-list tables and list count are unchanged. Arbitrary
    /// structural edits require `validate_references` instead.
    pub fn validate_changed_lists(&self, changed: &[u32]) -> io::Result<()> {
        if changed.is_empty() {
            return Ok(());
        }
        let changed: std::collections::HashSet<u32> = changed.iter().copied().collect();
        if changed.iter().any(|&id| id as usize >= self.lists.len()) {
            return Err(invalid("changed list ID out of range"));
        }
        // Class/global payloads have several distinct schemas. These edits are
        // uncommon and keep the complete validator as their correctness gate.
        if changed.contains(&self.variable_footer)
            || changed.contains(&self.world.ids[3])
            || self.classes.iter().any(|class| {
                [
                    class.lists_and_procs[0],
                    class.lists_and_procs[1],
                    class.lists_and_procs[3],
                    class.lists_and_procs[4],
                    class.overrides,
                ]
                .iter()
                .any(|id| changed.contains(id))
            })
        {
            return self.validate_references();
        }
        for (index, proc_) in self.procs.iter().enumerate() {
            if self.is_reserved_proc_slot(index) {
                continue;
            }
            if changed.contains(&proc_.code_locals_args[1]) {
                let locals = self
                    .lists
                    .get(proc_.code_locals_args[1] as usize)
                    .ok_or_else(|| invalid("proc locals list missing"))?;
                if locals
                    .iter()
                    .any(|&id| id != NONE && id as usize >= self.variables.len())
                {
                    return Err(invalid("proc locals list contains invalid VarID"));
                }
            }
            if changed.contains(&proc_.code_locals_args[2]) {
                let arguments = self
                    .proc_arguments(index)
                    .ok_or_else(|| invalid("malformed proc argument list"))?;
                if arguments.iter().any(|arg| {
                    arg.variable_id != NONE && arg.variable_id as usize >= self.variables.len()
                }) {
                    return Err(invalid("proc argument contains invalid VarID"));
                }
                if arguments.iter().any(|arg| {
                    arg.source_expression_index().is_some_and(|reference| {
                        usize::from(reference) >= self.proc_references.len()
                    })
                }) {
                    return Err(invalid("proc argument expression reference out of range"));
                }
            }
        }
        Ok(())
    }

    pub fn validate_references(&self) -> io::Result<()> {
        self.validate_references_impl(None)
    }
    /// Reuse successful proofs only for byte-identical records and dependent
    /// lists. Growth of referenced tables preserves an in-range proof; shrinking
    /// any referenced table revalidates the record. Other sections use the same
    /// validation path as a fresh image.
    pub fn reference_validated<'a>(&'a self, cache: &mut ReferenceValidationCache) -> io::Result<ReferenceValidatedImage<'a>> {
        self.validate_references_incremental(cache)?;
        Ok(ReferenceValidatedImage { image: self })
    }
    pub fn validate_references_incremental(&self, cache: &mut ReferenceValidationCache) -> io::Result<()> {
        cache.procedures.retain(|index, _| *index < self.procs.len());
        cache.classes.retain(|index, _| *index < self.classes.len());
        cache.class_windows.retain(|(start,end),_|start<=end&&*end<=self.classes.len());
        cache.bytes = cache.procedures.values().map(|proof| std::mem::size_of::<ProcedureReferenceProof>() + 64
            + 4 * (proof.locals.len() + proof.arguments.len())).sum::<usize>()
            + cache.classes.values().map(ClassReferenceProof::charge).sum::<usize>()
            + cache.class_windows.values().chain(cache.proc_windows.values()).chain(cache.variable_windows.values()).map(TypedWindowProof::charge).sum::<usize>()+cache.scalar_windows.values().map(ScalarWindowProof::charge).sum::<usize>()+cache.role_lists.values().map(ReferenceListProof::charge).sum::<usize>()
            + cache.other.len() * (std::mem::size_of::<WireRecord>() + 128);
        self.validate_references_impl(Some(cache))
    }
    fn validate_references_impl(&self, mut cache: Option<&mut ReferenceValidationCache>) -> io::Result<()> {
        self.validate_references_source(cache.take(),None,None)
    }
    /// Check actual metadata and non-code list rows without reading procedure
    /// instructions. The native validator also treats code as an opaque list.
    pub fn validate_metadata_with_lists(&self,source:&dyn WireListSource,cache:&mut ReferenceValidationCache)->io::Result<()> {
        cache.procedures.retain(|index,_|*index<self.procs.len());
        cache.classes.retain(|index,_|*index<self.classes.len());
        self.validate_references_source(Some(cache),Some(source),None)
    }
    pub fn validate_physical_sources(&self,lists:&dyn WireListSource,records:&dyn WireRecordSource,cache:&mut ReferenceValidationCache)->io::Result<()> {
        cache.procedures.retain(|index,_|*index<records.proc_count());
        cache.classes.retain(|index,_|*index<records.class_count());
        cache.class_windows.retain(|(start,end),_|start<=end&&*end<=records.class_count());
        cache.bytes=cache.procedures.values().map(|proof|std::mem::size_of::<ProcedureReferenceProof>()+64+4*(proof.locals.len()+proof.arguments.len())).sum::<usize>()
            +cache.classes.values().map(ClassReferenceProof::charge).sum::<usize>()+cache.class_windows.values().chain(cache.proc_windows.values()).chain(cache.variable_windows.values()).map(TypedWindowProof::charge).sum::<usize>()+cache.scalar_windows.values().map(ScalarWindowProof::charge).sum::<usize>()+cache.role_lists.values().map(ReferenceListProof::charge).sum::<usize>()
            +cache.other.len()*(std::mem::size_of::<WireRecord>()+128);
        self.validate_references_source(Some(cache),Some(lists),Some(records))
    }
    fn validate_references_source(&self, mut cache: Option<&mut ReferenceValidationCache>,source:Option<&dyn WireListSource>,records:Option<&dyn WireRecordSource>) -> io::Result<()> {
        if let Some(cache)=cache.as_deref_mut(){cache.role_list_hits=0;cache.role_list_words=0;}
        let string_count=records.and_then(|source|source.string_count()).unwrap_or(self.strings.len());
        let class_count=records.map_or(self.classes.len(),|source|source.class_count());
        let proc_count=records.map_or(self.procs.len(),|source|source.proc_count());
        let variable_count=records.map_or(self.variables.len(),|source|source.variable_count());
        let reference_count=records.and_then(|source|source.procedure_reference_count()).unwrap_or(self.proc_references.len());
        let instance_count=records.and_then(|source|source.instance_count()).unwrap_or(self.instances.len());
        let grid_count=records.and_then(|source|source.grid_count()).unwrap_or(self.grid.len());
        let mob_count=records.and_then(|source|source.mob_count()).unwrap_or(self.mobs.len());
        let map_object_count=records.and_then(|source|source.map_object_count()).unwrap_or(self.map_objects.len());
        let resource_count=records.and_then(|source|source.resource_count()).unwrap_or(self.resources.len());
        let list_count=source.map_or(self.lists.len(),|source|source.len());
        if let Some(cache)=cache.as_deref_mut() {cache.proc_windows.retain(|(start,end),_|start<=end&&*end<=proc_count);cache.variable_windows.retain(|(start,end),_|start<=end&&*end<=variable_count);}
        let width=if self.header.flags&0x4000_0000!=0 {4}else{2};
        let get_words=|id:usize|->io::Result<Option<ListWords>> {if id>=list_count {return Ok(None);}match source {
            Some(source)=>source.read_words(id,width).map(Some),None=>Ok(self.lists.get(id).cloned())
        }};
        fn in_table(id: u32, len: usize) -> bool {
            id == NONE || (id as usize) < len
        }
        let other_bounds = [string_count, class_count, mob_count, list_count,
            proc_count, instance_count, resource_count];
        let mut windows_reused=0usize;let mut persisted_class_hits=0usize;let mut rows_checked=0usize;let class_validation_started=std::time::Instant::now();let mut identity_seconds=0.0f64;let mut certificate_seconds=0.0f64;let mut class_read_seconds=0.0f64;
        for class_start in (0..class_count).step_by(256) {
        let class_end=(class_start+256).min(class_count);
        let bounds=[string_count,class_count,resource_count,list_count,proc_count,variable_count];


        let mut minimum=[0usize;6];let mut certificate_complete=true;
        let identity_started=std::time::Instant::now();
        let record_certificate=records.map(|records|records.record_range_license(RecordReferenceRole::Class,class_start,class_end)).transpose()?.flatten();
        let window_identity=if record_certificate.is_none(){records.map(|source|source.class_range_identity(class_start,class_end)).transpose()?.flatten()}else{None};identity_seconds+=identity_started.elapsed().as_secs_f64();
        let certificate_started=std::time::Instant::now();if let (Some(source),Some(cache))=(source,cache.as_ref()) {
            if cache.class_windows.get(&(class_start,class_end)).is_some_and(|proof|proof.matches(window_identity.as_ref(),record_certificate.as_ref())
                &&proof.persisted.as_ref().is_none_or(|certificate|certificate.width==width)
                &&proof.bounds.iter().zip(bounds).all(|(old,current)|*old<=current)
                &&proof.lists.iter().all(|(id,identity)|identity.accepts(source,*id as usize,width).unwrap_or(false))) {if let (Some(records),Some(certificate))=(records,cache.class_windows.get(&(class_start,class_end)).and_then(|proof|proof.persisted.as_ref())){records.remember_reference_window_certificate(certificate)?;}certificate_seconds+=certificate_started.elapsed().as_secs_f64();windows_reused+=1;continue;}
        }
        let persisted_identity=records.map(|records|records.reference_range_identity(RecordReferenceRole::Class,class_start,class_end)).transpose()?.flatten();
        if accepts_reference_window(records,source,RecordReferenceRole::Class,class_start,class_end,persisted_identity.as_deref(),width,bounds,&mut cache)?{windows_reused+=1;persisted_class_hits+=1;continue;}
        certificate_seconds+=certificate_started.elapsed().as_secs_f64();let class_read_started=std::time::Instant::now();let rows=match records {Some(source)=>source.class_rows(class_start,class_end)?,None=>self.classes[class_start..class_end].to_vec()};class_read_seconds+=class_read_started.elapsed().as_secs_f64();if rows.len()!=class_end-class_start{return Err(invalid("class validation window count mismatch"));}
        // The same bounded reference preparation used for procedure metadata
        // batches class lists before individual exact reference checks consume
        // them. No instruction objects are included in this dependency window.
        if let Some(source)=source {
            let mut ids=Vec::with_capacity(rows.len()*5);
            for class in &rows {ids.extend([class.verb_list_id(),class.proc_list_id(),class.initialized_variable_list_id(),class.defining_variable_list_id(),class.overriding_variable_list_id()].into_iter().filter(|id|*id!=NONE).map(|id|id as usize));}
            ids.sort_unstable();ids.dedup();source.prepare_reference_indices(&ids)?;
        }
        rows_checked+=rows.len();
        for (relative,class) in rows.iter().enumerate() {let class_index=class_start+relative;
            for site in ClassReferenceSite::ALL{let slot=match site.table(){ClassReferenceTable::String=>0,ClassReferenceTable::Class=>1,ClassReferenceTable::Resource=>2,ClassReferenceTable::List=>3,ClassReferenceTable::Procedure=>4};minimum[slot]=minimum[slot].max(required_count(site.read(class)));}
            let bounds = [string_count, class_count, resource_count, list_count,
                proc_count, variable_count];
            if cache.as_ref().and_then(|cache| cache.classes.get(&class_index)).is_some_and(|proof|
                proof.record == *class
                && proof.bounds.iter().zip(bounds).all(|(old, current)| *old <= current)
                && proof.lists.iter().all(|(id, proof)| match proof {
                    ClassListProof::Words(words)=>get_words(*id as usize).ok().flatten().is_some_and(|actual|actual.as_slice()==words.as_slice()),
                    ClassListProof::Identity(identity)=>source.is_some_and(|source|identity.accepts(source,*id as usize,width).unwrap_or(false)),
                })) {
                certificate_complete=false;continue;
            }
            if ClassReferenceSite::ALL.iter().any(|site|!in_table(site.read(class),match site.table() {
                ClassReferenceTable::String=>string_count,ClassReferenceTable::Class=>class_count,
                ClassReferenceTable::Resource=>resource_count,ClassReferenceTable::List=>list_count,ClassReferenceTable::Procedure=>proc_count,
            })) {
                return Err(invalid("class cross-table reference out of range"));
            }
            for list_id in [class.verb_list_id(),class.proc_list_id()]{if list_id!=NONE{let required=validate_role_list(ReferenceListRole::ProcedureIDs,list_id,[proc_count,0],source,width,&get_words,&mut cache)?;minimum[4]=minimum[4].max(required[0]);}}
            for (role,id,bound) in [(ReferenceListRole::TaggedVariables,class.initialized_variable_list_id(),variable_count),(ReferenceListRole::VariablePairs,class.defining_variable_list_id(),variable_count),(ReferenceListRole::TaggedStrings,class.overriding_variable_list_id(),string_count)]{if id!=NONE{let required=validate_role_list(role,id,[bound,0],source,width,&get_words,&mut cache)?;let slot=if role==ReferenceListRole::TaggedStrings{0}else{5};minimum[slot]=minimum[slot].max(required[0]);}}
            if let Some(cache) = cache.as_deref_mut() {
                let mut ids=vec![class.lists_and_procs[0],class.lists_and_procs[1],class.lists_and_procs[3],class.lists_and_procs[4],class.overrides];
                ids.sort_unstable();ids.dedup();
                let mut rows=Vec::new();for id in ids.into_iter().filter(|&id|id!=NONE) {
                    if let Some(identity)=source.map(|source|ListValidationIdentity::capture(source,id as usize,width)).transpose()?.flatten() {
                        rows.push((id,ClassListProof::Identity(identity)));
                    } else if let Some(words)=get_words(id as usize)? {rows.push((id,ClassListProof::Words(words.to_vec())));}
                }
                cache.remember_class_rows(class_index,class,rows,bounds);
            }
        }
        let minted_certificate=if certificate_complete{let ids=rows.iter().flat_map(|class|[class.verb_list_id(),class.proc_list_id(),class.initialized_variable_list_id(),class.defining_variable_list_id(),class.overriding_variable_list_id()]).collect();remember_reference_window(records,source,RecordReferenceRole::Class,class_start,class_end,persisted_identity.as_deref(),width,minimum,ids,&mut cache)?}else{None};
        if let (Some(source),Some(cache))=(source,cache.as_deref_mut()){if window_identity.is_some()||record_certificate.is_some(){
            let mut ids=Vec::new();for class in &rows {ids.extend([class.lists_and_procs[0],class.lists_and_procs[1],class.lists_and_procs[3],class.lists_and_procs[4],class.overrides].into_iter().filter(|id|*id!=NONE));}ids.sort_unstable();ids.dedup();
            let mut lists=Vec::with_capacity(ids.len());let mut complete=true;
            for id in ids {match ListValidationIdentity::capture(source,id as usize,width)? {Some(identity)=>lists.push((id,identity)),None=>{complete=false;break;}}}
            if complete {cache.remember_class_window(class_start,class_end,TypedWindowProof {identity:window_identity.unwrap_or_default(),source:record_certificate,lists,bounds:minted_certificate.as_ref().map_or(bounds,|certificate|certificate.bounds),persisted:minted_certificate});}
        }}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE class reference certificates: windows_reused={} persisted_windows_reused={} rows_checked={} total_rows={} identity_seconds={:.3} certificate_seconds={:.3} read_seconds={:.3} total_seconds={:.3}",windows_reused,persisted_class_hits,rows_checked,class_count,identity_seconds,certificate_seconds,class_read_seconds,class_validation_started.elapsed().as_secs_f64());}
        let scalar_started=std::time::Instant::now();let mut scalar_hits=0usize;let mut scalar_rows=0usize;
        for start in (0..mob_count).step_by(256) {let end=(start+256).min(mob_count);let role=ScalarReferenceRole::Mob;let scalar_bounds=role.bounds(other_bounds);
            let identity=records.map(|records|records.scalar_range_identity(self,role,start,end)).transpose()?.flatten();
            if let (Some(identity),Some(cache))=(identity.as_ref(),cache.as_ref()){if cache.accepts_scalar_window(role,start,end,identity.as_ref(),scalar_bounds){scalar_hits+=1;continue;}}
            let rows=match records.filter(|source|source.mob_count().is_some()){Some(source)=>source.mob_rows(start,end)?,None=>self.mobs[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("mob row window count mismatch"));}
            scalar_rows+=end-start;for mob in &rows {
            let proof_record = WireRecord::Mob(mob.clone());
            if cache.as_ref().is_some_and(|cache| cache.accepts_record(&proof_record, other_bounds)) { continue; }
            if !in_table(mob.class, class_count) || !in_table(mob.key, string_count) {
                return Err(invalid("mob cross-table reference out of range"));
            }
            if identity.is_none(){if let Some(cache) = cache.as_deref_mut() { cache.remember_record(proof_record, other_bounds); }}

            }
            if let (Some(identity),Some(cache))=(identity,cache.as_deref_mut()){cache.remember_scalar_window(role,start,end,identity,scalar_bounds);}
        }
        let proc_started=std::time::Instant::now();let mut proc_window_hits=0usize;let mut persisted_proc_hits=0usize;let mut proc_rows_checked=0usize;let mut proc_prepare_seconds=0f64;let mut proc_prepare_windows=0usize;
        for start in (0..proc_count).step_by(256) {let end=(start+256).min(proc_count);
            let bounds=[string_count,list_count,variable_count,reference_count,0,0];


            let mut minimum=[0usize;6];
            let record_certificate=records.map(|records|records.record_range_license(RecordReferenceRole::Procedure,start,end)).transpose()?.flatten();
            let identity=if record_certificate.is_none(){records.map(|records|records.proc_range_identity(start,end)).transpose()?.flatten()}else{None};
            if let (Some(source),Some(cache))=(source,cache.as_ref()) {if cache.proc_windows.get(&(start,end)).is_some_and(|proof|proof.matches(identity.as_ref(),record_certificate.as_ref())&&proof.persisted.as_ref().is_none_or(|certificate|certificate.width==width)&&proof.bounds.iter().zip(bounds).all(|(old,current)|*old<=current)&&proof.lists.iter().all(|(id,identity)|identity.accepts(source,*id as usize,width).unwrap_or(false))){if let (Some(records),Some(certificate))=(records,cache.proc_windows.get(&(start,end)).and_then(|proof|proof.persisted.as_ref())){records.remember_reference_window_certificate(certificate)?;}proc_window_hits+=1;continue;}}
            let persisted_identity=records.map(|records|records.reference_range_identity(RecordReferenceRole::Procedure,start,end)).transpose()?.flatten();
            if accepts_reference_window(records,source,RecordReferenceRole::Procedure,start,end,persisted_identity.as_deref(),width,bounds,&mut cache)?{proc_window_hits+=1;persisted_proc_hits+=1;continue;}
            let rows=match records {Some(records)=>records.proc_rows(start,end)?,None=>self.procs[start..end].to_vec()};if rows.len()!=end-start{return Err(invalid("proc validation window count mismatch"));}proc_rows_checked+=rows.len();
            if let Some(source)=source {
                let ids:Vec<_>=rows.iter().enumerate().filter(|(relative,proc)|!reserved_proc_record(start+*relative,proc))
                    .flat_map(|(_,proc)|[proc.code_locals_args[1] as usize,proc.code_locals_args[2] as usize]).filter(|id|*id<list_count).collect();
                let prepared=std::time::Instant::now();source.prepare_reference_indices(&ids)?;proc_prepare_seconds+=prepared.elapsed().as_secs_f64();proc_prepare_windows+=1;
            }
            for (relative,proc) in rows.iter().enumerate() {let proc_index=start+relative;
            // Native wide tables reserve the nullable ProcID at FFFF as an
            // empty record. Its list references are absent by construction.
            if reserved_proc_record(proc_index,proc) {
                continue;
            }
            for id in proc.strings{minimum[0]=minimum[0].max(required_count(id));}for id in proc.code_locals_args{minimum[1]=minimum[1].max(required_count(id));}
            let bounds = [string_count, list_count, variable_count, reference_count];
            if source.is_some(){
                if proc_index==NONE as usize||(proc.strings==[NONE;4]&&proc.code_locals_args==[NONE;3]){return Err(invalid("invalid reserved procedure record"));}
                if proc.strings.iter().any(|&id|!in_table(id,string_count))||proc.code_locals_args.iter().any(|&id|!in_table(id,list_count)){return Err(invalid("proc cross-table reference out of range"));}
                let locals=validate_role_list(ReferenceListRole::Locals,proc.code_locals_args[1],[variable_count,0],source,width,&get_words,&mut cache)?;
                let arguments=validate_role_list(ReferenceListRole::Arguments,proc.code_locals_args[2],[variable_count,reference_count],source,width,&get_words,&mut cache)?;
                minimum[2]=minimum[2].max(locals[0]).max(arguments[0]);minimum[3]=minimum[3].max(arguments[1]);
                continue;
            }
            let locals_words = get_words(proc.code_locals_args[1] as usize)?;
            let argument_words = get_words(proc.code_locals_args[2] as usize)?;
            if cache.as_ref().and_then(|cache| cache.procedures.get(&proc_index)).is_some_and(|proof|
                proof.record == *proc
                && proof.bounds.iter().zip(bounds).all(|(old, current)| *old <= current)
                && locals_words.as_ref().is_some_and(|words| words == &proof.locals)
                && argument_words.as_ref().is_some_and(|words| words == &proof.arguments)) {
                continue;
            }
            if proc_index == NONE as usize
                || (proc.strings == [NONE; 4] && proc.code_locals_args == [NONE; 3])
            {
                return Err(invalid("invalid reserved procedure record"));
            }
            if proc
                .strings
                .iter()
                .any(|&id| !in_table(id, string_count))
                || proc
                    .code_locals_args
                    .iter()
                    .any(|&id| !in_table(id, list_count))
            {
                return Err(invalid("proc cross-table reference out of range"));
            }
            let locals = locals_words.as_ref()
                .ok_or_else(|| invalid("proc locals list missing"))?;
            if locals.iter().any(|&id| !in_table(id, variable_count)) {
                return Err(invalid("proc locals list contains invalid VarID"));
            }
            let argument_words=argument_words.as_ref().ok_or_else(||invalid("proc argument list missing"))?;
            if argument_words.len()%4!=0 {return Err(invalid("malformed proc argument list"));}
            let arguments:Vec<_>=argument_words.chunks_exact(4).map(|arg|ProcArgument {type_flags:arg[0],value_source:arg[1],variable_id:arg[2],reserved:arg[3]}).collect();
            if arguments
                .iter()
                .any(|arg| !in_table(arg.variable_id, variable_count))
            {
                return Err(invalid("proc argument contains invalid VarID"));
            }
            if arguments.iter().any(|arg| {
                arg.source_expression_index()
                    .is_some_and(|index| usize::from(index) >= reference_count)
            }) {
                return Err(invalid("proc argument expression reference out of range"));
            }
            if let Some(cache) = cache.as_deref_mut() {
                cache.remember(proc_index, proc, locals, argument_words, bounds);
            }
        }
            let minted_certificate=if source.is_some(){let ids=rows.iter().enumerate().filter(|(relative,proc)|!reserved_proc_record(start+*relative,proc)).flat_map(|(_,proc)|[proc.code_locals_args[1],proc.code_locals_args[2]]).collect();remember_reference_window(records,source,RecordReferenceRole::Procedure,start,end,persisted_identity.as_deref(),width,minimum,ids,&mut cache)?}else{None};
            if let (Some(source),Some(cache))=(source,cache.as_deref_mut()){if identity.is_some()||record_certificate.is_some(){
                let mut ids=Vec::new();for (relative,proc) in rows.iter().enumerate(){if !reserved_proc_record(start+relative,proc){ids.extend([proc.code_locals_args[1],proc.code_locals_args[2]]);}}ids.sort_unstable();ids.dedup();
                let mut lists=Vec::with_capacity(ids.len());let mut complete=true;for id in ids {match ListValidationIdentity::capture(source,id as usize,width)? {Some(identity)=>lists.push((id,identity)),None=>{complete=false;break;}}}
                if complete {cache.remember_typed_window(start,end,TypedWindowProof {identity:identity.unwrap_or_default(),source:record_certificate,lists,bounds:minted_certificate.as_ref().map_or(bounds,|certificate|certificate.bounds),persisted:minted_certificate},true);}
            }}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE proc reference certificates: windows_reused={} persisted_windows_reused={} rows_checked={} prepare_windows={} prepare_seconds={:.3} total_seconds={:.3}",proc_window_hits,persisted_proc_hits,proc_rows_checked,proc_prepare_windows,proc_prepare_seconds,proc_started.elapsed().as_secs_f64());}
        let variable_started=std::time::Instant::now();let mut variable_window_hits=0usize;let mut persisted_variable_hits=0usize;let mut variable_rows_checked=0usize;
        for start in (0..variable_count).step_by(256) {let end=(start+256).min(variable_count);let bounds=[string_count,0,0,0,0,0];


            let mut minimum=[0usize;6];
            let record_certificate=records.map(|records|records.record_range_license(RecordReferenceRole::Variable,start,end)).transpose()?.flatten();
            let identity=if record_certificate.is_none(){records.map(|records|records.variable_range_identity(start,end)).transpose()?.flatten()}else{None};
            if let Some(cache)=cache.as_ref(){if cache.variable_windows.get(&(start,end)).is_some_and(|proof|proof.matches(identity.as_ref(),record_certificate.as_ref())&&proof.persisted.as_ref().is_none_or(|certificate|certificate.width==width)&&proof.bounds.iter().zip(bounds).all(|(old,current)|*old<=current)){if let (Some(records),Some(certificate))=(records,cache.variable_windows.get(&(start,end)).and_then(|proof|proof.persisted.as_ref())){records.remember_reference_window_certificate(certificate)?;}variable_window_hits+=1;continue;}}
            let persisted_identity=records.map(|records|records.reference_range_identity(RecordReferenceRole::Variable,start,end)).transpose()?.flatten();
            if accepts_reference_window(records,source,RecordReferenceRole::Variable,start,end,persisted_identity.as_deref(),width,bounds,&mut cache)?{variable_window_hits+=1;persisted_variable_hits+=1;continue;}
            let rows=match records {Some(records)=>records.variable_rows(start,end)?,None=>self.variables[start..end].to_vec()};if rows.len()!=end-start{return Err(invalid("variable validation window count mismatch"));}variable_rows_checked+=rows.len();
            for variable in rows {
                minimum[0]=minimum[0].max(required_count(variable.name));
                let proof_record=WireRecord::Variable(variable.clone());
                if cache.as_ref().is_some_and(|cache|cache.accepts_record(&proof_record,other_bounds)){continue;}
                if !in_table(variable.name,string_count){return Err(invalid("variable name out of range"));}
                if identity.is_none()&&record_certificate.is_none(){if let Some(cache)=cache.as_deref_mut(){cache.remember_record(proof_record,other_bounds);}}
                else if let Some(cache)=cache.as_deref_mut(){if cache.other.remove(&proof_record).is_some(){cache.bytes=cache.bytes.saturating_sub(std::mem::size_of::<WireRecord>()+128);}}
            }
            let minted_certificate=remember_reference_window(records,source,RecordReferenceRole::Variable,start,end,persisted_identity.as_deref(),width,minimum,Vec::new(),&mut cache)?;
            if let Some(cache)=cache.as_deref_mut(){if identity.is_some()||record_certificate.is_some(){cache.remember_typed_window(start,end,TypedWindowProof {identity:identity.unwrap_or_default(),source:record_certificate,lists:Vec::new(),bounds:minted_certificate.as_ref().map_or(bounds,|certificate|certificate.bounds),persisted:minted_certificate},false);}}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE variable reference certificates: windows_reused={} persisted_windows_reused={} rows_checked={} total_seconds={:.3}",variable_window_hits,persisted_variable_hits,variable_rows_checked,variable_started.elapsed().as_secs_f64());}
        for start in (0..instance_count).step_by(256) {let end=(start+256).min(instance_count);let role=ScalarReferenceRole::Instance;let scalar_bounds=role.bounds(other_bounds);
            let identity=records.map(|records|records.scalar_range_identity(self,role,start,end)).transpose()?.flatten();
            if let (Some(identity),Some(cache))=(identity.as_ref(),cache.as_ref()){if cache.accepts_scalar_window(role,start,end,identity.as_ref(),scalar_bounds){scalar_hits+=1;continue;}}
            let rows=match records.filter(|source|source.instance_count().is_some()){Some(source)=>source.instance_rows(start,end)?,None=>self.instances[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("instance row window count mismatch"));}
            scalar_rows+=end-start;for instance in &rows {
            let proof_record = WireRecord::Instance(instance.clone());
            if cache.as_ref().is_some_and(|cache| cache.accepts_record(&proof_record, other_bounds)) { continue; }
            let descriptors = if instance.kind == 8 {
                mob_count
            } else {
                class_count
            };
            if !in_table(instance.class, descriptors)
                || !in_table(instance.initializer, proc_count)
            {
                return Err(invalid("instance cross-table reference out of range"));
            }
            if identity.is_none(){if let Some(cache) = cache.as_deref_mut() { cache.remember_record(proof_record, other_bounds); }}

            }
            if let (Some(identity),Some(cache))=(identity,cache.as_deref_mut()){cache.remember_scalar_window(role,start,end,identity,scalar_bounds);}
        }
        for start in (0..grid_count).step_by(256) {let end=(start+256).min(grid_count);let role=ScalarReferenceRole::Grid;let scalar_bounds=role.bounds(other_bounds);
            let identity=records.map(|records|records.scalar_range_identity(self,role,start,end)).transpose()?.flatten();
            if let (Some(identity),Some(cache))=(identity.as_ref(),cache.as_ref()){if cache.accepts_scalar_window(role,start,end,identity.as_ref(),scalar_bounds){scalar_hits+=1;continue;}}
            let rows=match records.filter(|source|source.grid_count().is_some()){Some(source)=>source.grid_rows(start,end)?,None=>self.grid[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("grid row window count mismatch"));}
            scalar_rows+=end-start;for run in &rows {
            let proof_record = WireRecord::Grid(run.clone());
            if cache.as_ref().is_some_and(|cache| cache.accepts_record(&proof_record, other_bounds)) { continue; }
            if !in_table(run.turf, instance_count)
                || !in_table(run.area, instance_count)
                || !in_table(run.contents, list_count)
            {
                return Err(invalid("grid cross-table reference out of range"));
            }
            if identity.is_none(){if let Some(cache) = cache.as_deref_mut() { cache.remember_record(proof_record, other_bounds); }}

            }
            if let (Some(identity),Some(cache))=(identity,cache.as_deref_mut()){cache.remember_scalar_window(role,start,end,identity,scalar_bounds);}
        }
        for start in (0..map_object_count).step_by(256) {let end=(start+256).min(map_object_count);let role=ScalarReferenceRole::MapObject;let scalar_bounds=role.bounds(other_bounds);
            let identity=records.map(|records|records.scalar_range_identity(self,role,start,end)).transpose()?.flatten();
            if let (Some(identity),Some(cache))=(identity.as_ref(),cache.as_ref()){if cache.accepts_scalar_window(role,start,end,identity.as_ref(),scalar_bounds){scalar_hits+=1;continue;}}
            let rows=match records.filter(|source|source.map_object_count().is_some()){Some(source)=>source.map_object_rows(start,end)?,None=>self.map_objects[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("map_object row window count mismatch"));}
            scalar_rows+=end-start;for object in &rows {
            let proof_record = WireRecord::MapObject(object.clone());
            if cache.as_ref().is_some_and(|cache| cache.accepts_record(&proof_record, other_bounds)) { continue; }
            if !in_table(object.instance, instance_count) {
                return Err(invalid("map object instance out of range"));
            }
            if identity.is_none(){if let Some(cache) = cache.as_deref_mut() { cache.remember_record(proof_record, other_bounds); }}

            }
            if let (Some(identity),Some(cache))=(identity,cache.as_deref_mut()){cache.remember_scalar_window(role,start,end,identity,scalar_bounds);}
        }
        for start in (0..reference_count).step_by(256) {let end=(start+256).min(reference_count);let role=ScalarReferenceRole::ProcedureReference;let scalar_bounds=role.bounds(other_bounds);
            let identity=records.map(|records|records.scalar_range_identity(self,role,start,end)).transpose()?.flatten();
            if let (Some(identity),Some(cache))=(identity.as_ref(),cache.as_ref()){if cache.accepts_scalar_window(role,start,end,identity.as_ref(),scalar_bounds){scalar_hits+=1;continue;}}
            let rows=match records.filter(|source|source.procedure_reference_count().is_some()){Some(source)=>source.procedure_reference_rows(start,end)?,None=>self.proc_references[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("procedure reference row window count mismatch"));}
            scalar_rows+=end-start;for &id in &rows {
            let proof_record = WireRecord::Reference(id);
            if cache.as_ref().is_some_and(|cache| cache.accepts_record(&proof_record, other_bounds)) { continue; }
            if !in_table(id, proc_count) {
                return Err(invalid("procedure reference out of range"));
            }
            if identity.is_none(){if let Some(cache) = cache.as_deref_mut() { cache.remember_record(proof_record, other_bounds); }}

            }
            if let (Some(identity),Some(cache))=(identity,cache.as_deref_mut()){cache.remember_scalar_window(role,start,end,identity,scalar_bounds);}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE scalar reference certificates: windows_reused={scalar_hits} rows_checked={scalar_rows} seconds={:.3}",scalar_started.elapsed().as_secs_f64());}
        if !in_table(self.variable_footer, list_count) {
            return Err(invalid("global declaration list out of range"));
        }
        let w = &self.world;
        if !in_table(w.ids[0], mob_count)
            || !in_table(w.ids[1], class_count)
            || !in_table(w.ids[2], class_count)
            || !in_table(w.ids[3], list_count)
            || !in_table(w.ids[4], proc_count)
            || !in_table(w.ids[5], string_count)
            || !in_table(w.ids[6], string_count)
            || !in_table(w.client, class_count)
            || !in_table(w.image, class_count)
            || !in_table(w.client_script, string_count)
            || w.client_script_files
                .iter()
                .any(|&id| id as usize >= resource_count)
            || !in_table(w.hub_password, string_count)
            || !in_table(w.server_name, string_count)
            || w.command_ids
                .iter()
                .any(|&id| !in_table(id, string_count))
            || !in_table(w.hub_channel_skin[0], string_count)
            || !in_table(w.hub_channel_skin[1], string_count)
            || !in_table(w.hub_channel_skin[2], resource_count)
        {
            return Err(invalid("world cross-table reference out of range"));
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){if let Some(cache)=cache.as_ref(){eprintln!("DM_BUILD_TRACE role list certificates: hits={} decoded_words={}",cache.role_list_hits,cache.role_list_words);}}
        Ok(())
    }
    /// Installs new code for one procedure in a fresh list-table slot.
    /// Existing lists may be shared, so they are never modified in place.
    pub fn replace_proc_code(
        &mut self,
        proc_index: usize,
        instructions: &[crate::bytecode::Instruction],
    ) -> io::Result<()> {
        if proc_index >= self.procs.len() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "proc index out of range",
            ));
        }
        let words = crate::bytecode::encode(instructions);
        if words.len() > u16::MAX as usize {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "procedure code exceeds list limit",
            ));
        }
        crate::bytecode::decode(&words)
            .map_err(|error| io::Error::new(ErrorKind::InvalidInput, error.reason))?;
        if self.lists.len() == NONE as usize {
            self.lists.push(Vec::new());
        }
        let list_id =
            u32::try_from(self.lists.len()).map_err(|_| invalid("list ID exceeds u32"))?;
        self.lists.push(words);
        self.procs[proc_index].code_locals_args[0] = list_id;
        if self.lists.len() > u16::MAX as usize {
            self.header.flags |= 0x4000_0000;
        }
        Ok(())
    }

    pub fn string(&self, id: u32) -> Option<&[u8]> {
        self.strings
            .get(id as usize)
            .map(|entry| entry.data.as_slice())
    }

    /// Whether this is the exact nullable ProcID record reserved by native wide tables.
    pub fn is_reserved_proc_slot(&self, index: usize) -> bool {
        self.procs.get(index).is_some_and(|proc| {
            index == NONE as usize
                && proc.strings == [NONE; 4]
                && proc.source_parameter == 255
                && proc.source_kind == 0
                && proc.flags == 4
                && proc.extended_flags.is_none()
                && proc.code_locals_args == [NONE; 3]
        })
    }

    pub fn proc_code_words(&self, proc_index: usize) -> Option<&[u32]> {
        if self.is_reserved_proc_slot(proc_index) {
            return None;
        }
        let list_id = self.procs.get(proc_index)?.code_locals_args[0];
        self.list_words(list_id)
    }

    pub fn proc_arguments(&self, proc_index: usize) -> Option<Vec<ProcArgument>> {
        if self.is_reserved_proc_slot(proc_index) {
            return None;
        }
        let list_id = self.procs.get(proc_index)?.code_locals_args[2];
        let words = self.lists.get(list_id as usize)?;
        if words.len() % 4 != 0 {
            return None;
        }
        Some(
            words
                .chunks_exact(4)
                .map(|arg| ProcArgument {
                    type_flags: arg[0],
                    value_source: arg[1],
                    variable_id: arg[2],
                    reserved: arg[3],
                })
                .collect(),
        )
    }

    pub fn argument_source_proc_id(&self, argument: &ProcArgument) -> Option<u32> {
        self.proc_references
            .get(usize::from(argument.source_expression_index()?))
            .copied()
    }

    /// Variable IDs and declaration flags defined on this class itself.
    /// Inherited declarations are stored on parent classes.
    pub fn class_variable_declarations(&self, class_index: usize) -> Option<Vec<(u32, u32)>> {
        let list_id = self.classes.get(class_index)?.defining_variable_list_id();
        if list_id == NONE {
            return None;
        }
        let words = self.lists.get(list_id as usize)?;
        if words.len() % 2 != 0 {
            return None;
        }
        Some(
            words
                .chunks_exact(2)
                .map(|pair| (pair[0], pair[1]))
                .collect(),
        )
    }

    /// Initial variable assignments attached to this class. Each entry is a
    /// variable ID followed by the same tagged value used in bytecode.
    pub fn class_initial_values(&self, class_index: usize) -> Option<Vec<ClassInitialValue>> {
        let list_id = self
            .classes
            .get(class_index)?
            .initialized_variable_list_id();
        if list_id == NONE {
            return None;
        }
        let words = self.lists.get(list_id as usize)?;
        let mut result = Vec::new();
        let mut at = 0usize;
        while at < words.len() {
            let variable_id = *words.get(at)?;
            let (value, len) = crate::operands::Value::decode(&words[at + 1..]).ok()?;
            result.push(ClassInitialValue { variable_id, value });
            at += len + 1;
        }
        Some(result)
    }

    /// Builtin properties without dedicated class fields. The key is a
    /// StringID, followed by the same tagged value representation as above.
    pub fn class_builtin_overrides(&self, class_index: usize) -> Option<Vec<ClassBuiltinOverride>> {
        let list_id = self.classes.get(class_index)?.overriding_variable_list_id();
        if list_id == NONE {
            return None;
        }
        let words = self.lists.get(list_id as usize)?;
        let mut result = Vec::new();
        let mut at = 0usize;
        while at < words.len() {
            let name_string_id = *words.get(at)?;
            let (value, len) = crate::operands::Value::decode(&words[at + 1..]).ok()?;
            result.push(ClassBuiltinOverride {
                name_string_id,
                value,
            });
            at += len + 1;
        }
        Some(result)
    }

    /// Global variable declaration flags: 1 = global, 2 = const.
    pub fn global_variable_flags(&self) -> Option<Vec<(u32, u32)>> {
        let words = self.lists.get(self.variable_footer as usize)?;
        if words.len() % 2 != 0 {
            return None;
        }
        Some(
            words
                .chunks_exact(2)
                .map(|pair| (pair[0], pair[1]))
                .collect(),
        )
    }

    /// Finds DMB cache-file references absent from the parsed RSC archive.
    pub fn missing_resources(&self, archive: &[crate::rsc::Entry]) -> Vec<ResourceRef> {
        let present: HashSet<(u32, u8)> = archive
            .iter()
            .filter_map(|entry| match entry {
                crate::rsc::Entry::Named(resource) => Some((resource.id, resource.kind)),
                crate::rsc::Entry::Opaque { .. } => None,
            })
            .collect();
        self.resources
            .iter()
            .filter(|resource| !present.contains(&(resource.id, resource.kind)))
            .cloned()
            .collect()
    }

    /// Reads a BYOND 516 DMB. Older or newer versions must be implemented
    /// deliberately; their version-gated field layouts differ.
    pub fn from_bytes(data: &[u8]) -> io::Result<Self> {
        Self::from_bytes_with_list_spans(data).map(|(dmb, _)| dmb)
    }

    /// Decode while recording exact serialized list records. List words use
    /// object-width encoding and have no position-dependent cipher or offsets.
    pub fn from_bytes_with_list_spans(
        data: &[u8],
    ) -> io::Result<(Self, Vec<std::ops::Range<usize>>)> {
        let mut r = Reader {
            data,
            at: 0,
            object_size: 4,
            compatibility_version: 516,
        };
        let first_line = r.line()?;
        let (executor_line, version_line) = if first_line.starts_with(b"#!") {
            let mut prefix = first_line;
            loop {
                let line = r.line()?;
                if line == b"world bin v516\n" && r.data[r.at..].starts_with(b"min compatibility v")
                {
                    break (Some(prefix), line);
                }
                prefix.extend_from_slice(&line);
            }
        } else {
            (None, first_line)
        };
        let compatibility_line = r.line()?;
        if version_line != b"world bin v516\n"
            || !compatibility_line.starts_with(b"min compatibility v")
        {
            return Err(invalid("only BYOND v516 is supported"));
        }
        let flags = r.u32()?;
        let extended_flags = (flags & 0x8000_0000 != 0).then(|| r.u32()).transpose()?;
        r.object_size = if flags & 0x4000_0000 != 0 { 4 } else { 2 };
        r.compatibility_version = compatibility_version(&compatibility_line)?;
        let header = Header {
            executor_line,
            version_line,
            compatibility_line,
            flags,
            extended_flags,
        };
        let dimensions = [r.u16()?, r.u16()?, r.u16()?];
        let cell_count = dimensions
            .iter()
            .try_fold(1usize, |a, &b| a.checked_mul(usize::from(b)))
            .ok_or_else(|| invalid("grid dimensions overflow"))?;
        let mut grid = Vec::new();
        let mut covered = 0usize;
        while covered < cell_count {
            let run = GridRun {
                turf: r.object()?,
                area: r.object()?,
                contents: r.object()?,
                copies: r.u8()?,
            };
            if run.copies == 0 {
                return Err(invalid("zero-length grid run"));
            }
            covered += usize::from(run.copies);
            if covered > cell_count {
                return Err(invalid("grid runs exceed map dimensions"));
            }
            grid.push(run);
        }
        let expected_string_bytes = r.u32()? as usize;
        let classes = r.table(Class::read)?;
        let mobs = r.table(MobType::read)?;
        let string_count = r.object()? as usize;
        let mut strings = Vec::new();
        let mut string_bytes = 0usize;
        let mut string_hash = u32::MAX;
        // Executor text is outside the position-based string cipher's origin.
        let string_origin = header.executor_line.as_ref().map_or(0, Vec::len);
        for _ in 0..string_count {
            let mut len = 0usize;
            let mut long_chunks = 0u16;
            loop {
                let offset = r.at - string_origin;
                let chunk = r.u16()? ^ offset as u16;
                len = len
                    .checked_add(usize::from(chunk))
                    .ok_or_else(|| invalid("string length overflow"))?;
                if chunk != u16::MAX {
                    break;
                }
                long_chunks = long_chunks
                    .checked_add(1)
                    .ok_or_else(|| invalid("too many string length chunks"))?;
                if len == expected_string_bytes {
                    break;
                }
            }
            let start = r.at - string_origin;
            let mut data = r.take(len)?.to_vec();
            crypt_string(&mut data, start);
            string_hash = nqcrc(string_hash, &data);
            string_hash = nqcrc(string_hash, &[0]);
            string_bytes = string_bytes
                .checked_add(len + 1)
                .ok_or_else(|| invalid("string byte count overflow"))?;
            strings.push(DmString { data:data.into(), long_chunks });
        }
        if string_bytes != expected_string_bytes {
            return Err(invalid("string byte count mismatch"));
        }
        if r.u32()? != string_hash {
            return Err(invalid("string table checksum mismatch"));
        }
        let mut list_spans = Vec::new();
        let lists = r.table(|r| {
            let start = r.at;
            let count = r.u16()? as usize;
            let mut list = Vec::with_capacity(count);
            for _ in 0..count {
                list.push(r.object()?);
            }
            list_spans.push(start..r.at);
            Ok(list)
        })?;
        let procs = r.table(Proc::read)?;
        let variables = r.table(|r| {
            Ok(Variable {
                kind: r.u8()?,
                value: r.u32()?,
                name: r.object()?,
            })
        })?;
        let variable_footer = r.u32()?;
        let proc_references = r.table(|r| r.object())?;
        let instances = r.table(|r| {
            Ok(Instance {
                kind: r.u8()?,
                class: r.u32()?,
                initializer: r.object()?,
            })
        })?;
        let map_object_count = r.u32()? as usize;
        let mut map_objects = Vec::with_capacity(map_object_count);
        for _ in 0..map_object_count {
            map_objects.push(MapObject {
                offset: r.u16()?,
                instance: r.object()?,
            });
        }
        let world = World::read(&mut r)?;
        let resources = r.table(|r| {
            Ok(ResourceRef {
                id: r.u32()?,
                kind: r.u8()?,
            })
        })?;
        if r.at != data.len() {
            return Err(invalid("trailing DMB bytes"));
        }
        Ok((
            Self {
                header,
                dimensions,
                grid,
                classes,
                mobs,
                strings,
                lists: lists.into(),
                procs,
                variables,
                variable_footer,
                proc_references,
                instances,
                map_objects,
                world,
                resources,
            },
            list_spans,
        ))
    }

    /// Serializes decoded v516 records, recomputing string offsets and checksum.
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        self.to_bytes_with_list_spans().map(|(bytes, _)| bytes)
    }

    /// Serialize and produce the exact list-record index in the same pass.
    pub fn to_bytes_with_list_spans(&self) -> io::Result<(Vec<u8>, Vec<std::ops::Range<usize>>)> {
        self.serialize_with_list_spans(false, None)
    }
    // The only true caller is the immutable validator token above. Wire-width,
    // header and grid checks remain mandatory for both entry points.
    fn serialize_with_list_spans(&self, references_proven: bool, mut wire_cache: Option<&mut DmbWireCache>) -> io::Result<(Vec<u8>, Vec<std::ops::Range<usize>>)> {
        self.serialize_chunks(references_proven, wire_cache.take()).map(ChunkedDmb::into_bytes)
    }
    fn serialize_chunks(&self, references_proven: bool, mut wire_cache: Option<&mut DmbWireCache>) -> io::Result<ChunkedDmb> {
        self.serialize_chunks_source(references_proven,wire_cache.take(),None,None,None)
    }
    /// Physical encoder boundary for a separately certified list-object table.
    /// The caller must validate the metadata together with this exact source.
    /// Logical readers continue using Dmb; disk-backed images use a distinct
    /// owner with explicit fallible materialization.
    pub fn encode_metadata_with_lists(&self,lists:&dyn WireListSource,cache:&mut DmbWireCache)->io::Result<ChunkedDmb> {
        self.serialize_chunks_source(true,Some(cache),Some(lists),None,None)
    }
    /// Bounded streaming encoding; sink errors abort publication. No page bytes
    /// are retained after the sink consumes them.
    pub fn encode_metadata_to_sink(&self,lists:&dyn WireListSource,cache:&mut DmbWireCache,
        sink:Box<dyn FnMut(&[u8])->io::Result<()>>)->io::Result<(usize,Vec<std::ops::Range<usize>>)> {
        let encoded=self.serialize_chunks_source(true,Some(cache),Some(lists),Some(sink),None)?;
        Ok((encoded.len,encoded.list_spans))
    }
    pub fn encode_physical_to_sink(&self,lists:&dyn WireListSource,records:&dyn WireRecordSource,cache:&mut DmbWireCache,
        sink:Box<dyn FnMut(&[u8])->io::Result<()>>)->io::Result<(usize,Vec<std::ops::Range<usize>>)> {
        let encoded=self.encode_physical_to_sink_receipt(lists,records,cache,sink)?;Ok((encoded.len,encoded.list_spans))
    }
    pub fn encode_physical_to_sink_receipt(&self,lists:&dyn WireListSource,records:&dyn WireRecordSource,cache:&mut DmbWireCache,
        sink:Box<dyn FnMut(&[u8])->io::Result<()>>)->io::Result<ChunkedDmb> {
        self.serialize_chunks_source(true,Some(cache),Some(lists),Some(sink),Some(records))
    }
    pub fn encode_physical_chunks(&self,lists:&dyn WireListSource,records:&dyn WireRecordSource,cache:&mut DmbWireCache)->io::Result<ChunkedDmb> {
        self.serialize_chunks_source(true,Some(cache),Some(lists),None,Some(records))
    }
    fn serialize_chunks_source(&self, references_proven: bool, mut wire_cache: Option<&mut DmbWireCache>, lists:Option<&dyn WireListSource>,sink:Option<Box<dyn FnMut(&[u8])->io::Result<()>>>,records:Option<&dyn WireRecordSource>) -> io::Result<ChunkedDmb> {
        let addressed_strings=records.filter(|source|source.string_count().is_some());
        let string_count=addressed_strings.and_then(|source|source.string_count()).unwrap_or(self.strings.len());
        let string_rows=|start:usize,end:usize|->io::Result<Vec<DmString>>{
            let rows=match addressed_strings{Some(source)=>source.string_rows(start,end)?,None=>self.strings[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("string row window count mismatch"));}Ok(rows)
        };
        let string_window_end=|start:usize|->io::Result<usize>{
            let limit=start.saturating_add(256).min(string_count);
            let end=match addressed_strings{Some(source)=>source.prepare_string_window(start,256)?,None=>limit};
            if end<=start||end>limit{return Err(invalid("string source window extent invalid"));}Ok(end)
        };
        let proc_count=records.map_or(self.procs.len(),|source|source.proc_count());
        let variable_count=records.map_or(self.variables.len(),|source|source.variable_count());
        let class_count=records.map_or(self.classes.len(),|source|source.class_count());
        let reference_count=records.and_then(|source|source.procedure_reference_count()).unwrap_or(self.proc_references.len());
        let instance_count=records.and_then(|source|source.instance_count()).unwrap_or(self.instances.len());
        let grid_count=records.and_then(|source|source.grid_count()).unwrap_or(self.grid.len());
        let mob_count=records.and_then(|source|source.mob_count()).unwrap_or(self.mobs.len());
        let map_object_count=records.and_then(|source|source.map_object_count()).unwrap_or(self.map_objects.len());
        let resource_count=records.and_then(|source|source.resource_count()).unwrap_or(self.resources.len());

        let grid_rows=|start:usize,end:usize|->io::Result<Vec<GridRun>>{
            if start>end||end>grid_count||end-start>256{return Err(invalid("grid output window bound"));}
            let rows=match records.filter(|source|source.grid_count().is_some()){Some(source)=>source.grid_rows(start,end)?,None=>self.grid[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("grid output window count mismatch"));}Ok(rows)
        };

        let mob_rows=|start:usize,end:usize|->io::Result<Vec<MobType>>{
            if start>end||end>mob_count||end-start>256{return Err(invalid("mob output window bound"));}
            let rows=match records.filter(|source|source.mob_count().is_some()){Some(source)=>source.mob_rows(start,end)?,None=>self.mobs[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("mob output window count mismatch"));}Ok(rows)
        };

        let map_object_rows=|start:usize,end:usize|->io::Result<Vec<MapObject>>{
            if start>end||end>map_object_count||end-start>256{return Err(invalid("map_object output window bound"));}
            let rows=match records.filter(|source|source.map_object_count().is_some()){Some(source)=>source.map_object_rows(start,end)?,None=>self.map_objects[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("map_object output window count mismatch"));}Ok(rows)
        };

        let resource_rows=|start:usize,end:usize|->io::Result<Vec<ResourceRef>>{
            if start>end||end>resource_count||end-start>256{return Err(invalid("resource output window bound"));}
            let rows=match records.filter(|source|source.resource_count().is_some()){Some(source)=>source.resource_rows(start,end)?,None=>self.resources[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("resource output window count mismatch"));}Ok(rows)
        };
        let list_count=lists.map_or(self.lists.len(),|source|source.len());
        let list_len=|id:usize|->io::Result<usize> {match lists {Some(source)=>source.word_count(id),None=>Ok(self.lists[id].len())}};
        if self.header.version_line != b"world bin v516\n"
            || !self
                .header
                .compatibility_line
                .starts_with(b"min compatibility v")
            || !self.header.compatibility_line.ends_with(b"\n")
            || self
                .header
                .compatibility_line
                .iter()
                .filter(|&&byte| byte == b'\n')
                .count()
                != 1
            || (self.header.flags & 0x8000_0000 != 0) != self.header.extended_flags.is_some()
        {
            return Err(invalid("unsupported DMB header"));
        }
        if !references_proven { self.validate_references_source(None,lists,records)?; }
        let cells = self
            .dimensions
            .iter()
            .try_fold(1usize, |product, &value| {
                product.checked_mul(usize::from(value))
            })
            .ok_or_else(|| invalid("grid dimensions overflow"))?;
        let covered=if let Some(total)=records.map(|source|source.grid_total_cells()).transpose()?.flatten(){total}else{
            let mut total=0usize;
            for start in (0..grid_count).step_by(256){for run in grid_rows(start,(start+256).min(grid_count))?{
                if run.copies==0{return Err(invalid("zero-length grid run"));}
                total=total.checked_add(usize::from(run.copies)).ok_or_else(||invalid("grid run count overflow"))?;
            }}total
        };
        if covered != cells {
            return Err(invalid("grid runs do not cover map dimensions"));
        }
        let list_word_total=match lists {Some(source)=>source.total_word_count(if self.header.flags&0x4000_0000!=0{4}else{2})?,None=>None};
        if list_word_total.is_none(){for id in 0..list_count {if list_len(id)?>u16::MAX as usize {return Err(invalid("list exceeds u16 element count"));}}}
        if self.world.client_script_files.len() > u16::MAX as usize {
            return Err(invalid("client script file list exceeds u16 count"));
        }
        if compatibility_version(&self.header.compatibility_line)? <= 514
            && self.world.savefile_byond_version != 0
        {
            return Err(invalid(
                "savefile version has no field at this compatibility level",
            ));
        }


        let mut w = Writer::new(
            if self.header.flags & 0x4000_0000 != 0 {
                4
            } else {
                2
            },
            compatibility_version(&self.header.compatibility_line)?,
        );
        w.segmented = true;
        w.sink=sink;
        // Reserve once for the mandatory new dense generation. The upper bound
        // avoids geometric reallocations/copies while remaining close to the
        // actual image (only optional fixed-size record fields are overestimated).
        let width = w.object_size;
        let mut estimate = self.header.executor_line.as_ref().map_or(0, Vec::len)
            .checked_add(self.header.version_line.len()).and_then(|n| n.checked_add(self.header.compatibility_line.len()))
            .and_then(|n| n.checked_add(512)).ok_or_else(|| invalid("wire image size overflow"))?;
        let mut reserve = |count: usize, record: usize| -> io::Result<()> {
            estimate = count.checked_mul(record).and_then(|n| estimate.checked_add(n))
                .ok_or_else(|| invalid("wire image size overflow"))?;
            Ok(())
        };
        reserve(grid_count, 3 * width + 1)?;
        reserve(class_count, 16 * width + 132)?;
        reserve(mob_count, 2 * width + 7)?;
        reserve(proc_count, 7 * width + 8)?;
        reserve(variable_count, 5 + width)?;
        reserve(reference_count, width)?;
        reserve(instance_count, 5 + width)?;
        reserve(map_object_count, 2 + width)?;
        reserve(resource_count, 5)?;
        reserve(self.world.client_script_files.len(), width)?;
        // Addressed strings are streamed later. Reserving the bounded output
        // page must not demand their payloads merely to estimate its capacity.
        if addressed_strings.is_none(){for string in &self.strings { reserve(1, string.data.len().checked_add(2 * (usize::from(string.long_chunks) + 1))
            .ok_or_else(|| invalid("wire string size overflow"))?)?; }}
        if let Some(total)=list_word_total {
            reserve(total,width)?;reserve(list_count,2)?;
        }else{for id in 0..list_count { reserve(1, list_len(id)?.checked_mul(width).and_then(|n| n.checked_add(2))
            .ok_or_else(|| invalid("wire list size overflow"))?)?; }}
        w.bytes.try_reserve_exact(estimate.min(256 * 1024)).map_err(io::Error::other)?;
        if let Some(line) = &self.header.executor_line {
            // Native world.executor text may contain newlines. The reader stops
            // at a version line followed by a compatibility line, so reject
            // that ambiguous sentinel rather than valid multiline text.
            if !line.starts_with(b"#!")
                || !line.ends_with(b"\n")
                || line
                    .windows(b"\nworld bin v516\nmin compatibility v".len())
                    .any(|part| part == b"\nworld bin v516\nmin compatibility v")
            {
                return Err(invalid("invalid executor shebang"));
            }
            w.raw(line);
        }
        w.raw(&self.header.version_line);
        w.raw(&self.header.compatibility_line);
        w.u32(self.header.flags);
        if let Some(flags) = self.header.extended_flags {
            w.u32(flags);
        }
        for value in self.dimensions {
            w.u16(value);
        }
        for start in (0..grid_count).step_by(256){for run in grid_rows(start,(start+256).min(grid_count))?{
            if run.copies==0{return Err(invalid("zero-length grid run"));}
            let encode=|w:&mut Writer|{w.object(run.turf);w.object(run.area);w.object(run.contents);w.u8(run.copies);};
            if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,11,WireRecord::Grid(run.clone()),encode);}else{encode(&mut w);}w.bounded_page();
        }}
        let total_string_bytes=if let Some(total)=addressed_strings.map(|source|source.string_total_bytes()).transpose()?.flatten(){total}else{
            let mut total=0usize;
            let mut start=0;
            while start<string_count{let end=string_window_end(start)?;for string in string_rows(start,end)?{
                total=total.checked_add(string.data.len()).and_then(|n|n.checked_add(1)).ok_or_else(||invalid("string total overflow"))?;
            }start=end;}total
        };
        w.u32(u32::try_from(total_string_bytes).map_err(|_| invalid("string total exceeds u32"))?);
        w.object(u32::try_from(class_count).map_err(|_|invalid("class table count exceeds u32"))?);
        for start in (0..class_count).step_by(256) {let end=(start+256).min(class_count);
            let identity=records.map(|source|source.class_range_identity(start,end)).transpose()?.flatten();
            if let (Some(cache),Some(identity))=(wire_cache.as_deref_mut(),identity.as_ref()){if let Some(bytes)=cache.window(&w,1,end-start,identity){if let Some(source)=records{source.remember_native_wire_window(start,end,identity,NativeWirePolicy{schema:1,role:1,object_size:w.object_size,compatibility_version:w.compatibility_version},&bytes)?;}w.shared(&bytes);continue;}}
            let policy=NativeWirePolicy{schema:1,role:1,object_size:w.object_size,compatibility_version:w.compatibility_version};
          if let (Some(source),Some(identity))=(records,identity.as_ref()){if let Some(bytes)=source.native_wire_window(start,end,identity,policy)?{w.shared(&bytes);if let Some(cache)=wire_cache.as_deref_mut(){cache.remember_window(&w,1,end-start,identity.clone(),bytes);}continue;}}
          let rows=match records {Some(source)=>source.class_rows(start,end)?,None=>self.classes[start..end].to_vec()};if rows.len()!=end-start{return Err(invalid("class row window count mismatch"));}
            if identity.is_none(){for item in &rows {if (item.interface==15)!=item.extended_interface.is_some()||(item.transform_flag!=0)!=item.transform.is_some()||(item.color_matrix_flag!=0)!=item.color_matrix.is_some(){return Err(invalid("class presence flag disagrees with data"));}if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,1,WireRecord::Class(item.clone()),|w|item.write(w));}else{item.write(&mut w);}}continue;}
            let mut encoded=Writer::new(w.object_size,w.compatibility_version);
            for item in &rows {if (item.interface==15)!=item.extended_interface.is_some()||(item.transform_flag!=0)!=item.transform.is_some()||(item.color_matrix_flag!=0)!=item.color_matrix.is_some(){return Err(invalid("class presence flag disagrees with data"));}item.write(&mut encoded);}
            if encoded.object_overflow{return Err(invalid("class row window object overflow"));}
            let bytes:Arc<[u8]>=encoded.bytes.into();w.shared(&bytes);
            if let (Some(source),Some(identity))=(records,identity.as_ref()){source.remember_native_wire_window(start,end,identity,policy,&bytes)?;}
          if let (Some(cache),Some(identity))=(wire_cache.as_deref_mut(),identity){cache.remember_window(&w,1,end-start,identity,bytes);}
        }
        w.object(u32::try_from(mob_count).map_err(|_|invalid("mob count exceeds u32"))?);
        for start in (0..mob_count).step_by(256){for item in mob_rows(start,(start+256).min(mob_count))?{
            if (item.sight&0x80!=0)!=item.extended_sight.is_some(){return Err(invalid("mob sight flag disagrees with data"));}
            if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,2,WireRecord::Mob(item.clone()),|w|item.write(w));}else{item.write(&mut w);}w.bounded_page();
        }}
        w.object(
            u32::try_from(string_count).map_err(|_| invalid("string count exceeds u32"))?,
        );
        let mut string_hash = u32::MAX;
        let string_origin = self.header.executor_line.as_ref().map_or(0, Vec::len);
        let mut encrypted_string=Vec::with_capacity(64*1024);
        let mut string_start=0;
        while string_start<string_count{let string_end=string_window_end(string_start)?;
        for string in string_rows(string_start,string_end)? {
            let mut remaining = string.data.len();
            for _ in 0..string.long_chunks {
                let offset = w.at() - string_origin;
                w.u16(u16::MAX ^ offset as u16);
                remaining = remaining
                    .checked_sub(u16::MAX as usize)
                    .ok_or_else(|| invalid("invalid long string chunks"))?;
            }
            if remaining >= u16::MAX as usize {
                return Err(invalid("string needs additional length chunks"));
            }
            let offset = w.at() - string_origin;
            w.u16((remaining as u16) ^ offset as u16);
            let offset = w.at() - string_origin;
            // Encrypt before handing bytes to the fallible streaming sink.
            // No borrowed slice may span a Writer page flush.
            let mut encrypted_offset=offset;
            for chunk in string.data.chunks(64*1024) {
                encrypted_string.clear();encrypted_string.extend_from_slice(chunk);
                crypt_string(&mut encrypted_string,encrypted_offset);
                w.raw(&encrypted_string);
                encrypted_offset=encrypted_offset.wrapping_add(chunk.len().wrapping_mul(9));
            }
            string_hash = nqcrc(string_hash, &string.data);
            string_hash = nqcrc(string_hash, &[0]);
            w.bounded_page();
        }
        string_start=string_end;
        }
        w.u32(string_hash);
        let mut list_spans = Vec::with_capacity(list_count);
        let mut prepared_until=0;
        w.object(u32::try_from(list_count).map_err(|_|invalid("list table exceeds u32"))?);
        for id in 0..list_count {
            if let Some(source)=lists {
                if id>=prepared_until {
                    prepared_until=source.prepare_window(id,4096)?;
                    if prepared_until<=id||prepared_until>list_count {return Err(invalid("wire list preparation made no progress"));}
                }
                if let (Some(cache),Some(words))=(wire_cache.as_deref_mut(),source.resident_words(id)) {
                    if words.len()>u16::MAX as usize{return Err(invalid("list exceeds u16 element count"));}
                    let start=w.at();cache.append_list(&mut w,words);list_spans.push(start..w.at());w.bounded_page();continue;
                }
                let count=list_len(id)?;
                if count>u16::MAX as usize{return Err(invalid("list exceeds u16 element count"));}
                let start=w.at();let bytes=source.read_wire(id,width)?;
                if bytes.len()!=2+count*width || bytes.get(..2)!=Some((count as u16).to_le_bytes().as_slice()) {
                    return Err(invalid("wire list source shape mismatch"));
                }
                w.shared(&bytes);list_spans.push(start..w.at());w.bounded_page();continue;
            }
            let list=&self.lists[id];
            let start = w.at();
            let encode = |w: &mut Writer| {
                w.u16(list.len() as u16);
                for &value in list { w.object(value); }
            };
            if let Some(cache) = wire_cache.as_deref_mut() { cache.append_list(&mut w, list); } else { encode(&mut w); }
            list_spans.push(start..w.at());
            w.bounded_page();
        }
        w.object(u32::try_from(proc_count).map_err(|_|invalid("proc table count exceeds u32"))?);
        for start in (0..proc_count).step_by(256) {
          let end=(start+256).min(proc_count);let identity=records.map(|source|source.proc_range_identity(start,end)).transpose()?.flatten();
          if let (Some(cache),Some(identity))=(wire_cache.as_deref_mut(),identity.as_ref()){if let Some(bytes)=cache.window(&w,4,end-start,identity){if let Some(source)=records{source.remember_native_wire_window(start,end,identity,NativeWirePolicy{schema:1,role:4,object_size:w.object_size,compatibility_version:w.compatibility_version},&bytes)?;}w.shared(&bytes);continue;}}
          let policy=NativeWirePolicy{schema:1,role:4,object_size:w.object_size,compatibility_version:w.compatibility_version};
          if let (Some(source),Some(identity))=(records,identity.as_ref()){if let Some(bytes)=source.native_wire_window(start,end,identity,policy)?{w.shared(&bytes);if let Some(cache)=wire_cache.as_deref_mut(){cache.remember_window(&w,4,end-start,identity.clone(),bytes);}continue;}}
          let rows=match records {Some(source)=>source.proc_rows(start,end)?,None=>self.procs[start..end].to_vec()};
          if rows.len()!=end-start {return Err(invalid("proc row window count mismatch"));}
          if identity.is_none(){for item in rows {if (item.flags&0x80!=0)!=item.extended_flags.is_some(){return Err(invalid("proc flag disagrees with data"));}if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,4,WireRecord::Proc(item.clone()),|w|item.write(w));}else{item.write(&mut w);}w.bounded_page();}continue;}
          let mut encoded=Writer::new(w.object_size,w.compatibility_version);
          for item in rows {
            if (item.flags&0x80!=0)!=item.extended_flags.is_some() {return Err(invalid("proc flag disagrees with data"));}
            item.write(&mut encoded);
          }
          if encoded.object_overflow{return Err(invalid("proc row window object overflow"));}let bytes:Arc<[u8]>=encoded.bytes.into();w.shared(&bytes);
          if let (Some(source),Some(identity))=(records,identity.as_ref()){source.remember_native_wire_window(start,end,identity,policy,&bytes)?;}
          if let (Some(cache),Some(identity))=(wire_cache.as_deref_mut(),identity){cache.remember_window(&w,4,end-start,identity,bytes);}
        }
        w.object(u32::try_from(variable_count).map_err(|_|invalid("variable table count exceeds u32"))?);
        for start in (0..variable_count).step_by(256) {
          let end=(start+256).min(variable_count);let identity=records.map(|source|source.variable_range_identity(start,end)).transpose()?.flatten();
          if let (Some(cache),Some(identity))=(wire_cache.as_deref_mut(),identity.as_ref()){if let Some(bytes)=cache.window(&w,5,end-start,identity){if let Some(source)=records{source.remember_native_wire_window(start,end,identity,NativeWirePolicy{schema:1,role:5,object_size:w.object_size,compatibility_version:w.compatibility_version},&bytes)?;}w.shared(&bytes);continue;}}
          let policy=NativeWirePolicy{schema:1,role:5,object_size:w.object_size,compatibility_version:w.compatibility_version};
          if let (Some(source),Some(identity))=(records,identity.as_ref()){if let Some(bytes)=source.native_wire_window(start,end,identity,policy)?{w.shared(&bytes);if let Some(cache)=wire_cache.as_deref_mut(){cache.remember_window(&w,5,end-start,identity.clone(),bytes);}continue;}}
          let rows=match records {Some(source)=>source.variable_rows(start,end)?,None=>self.variables[start..end].to_vec()};
          if rows.len()!=end-start {return Err(invalid("variable row window count mismatch"));}
          if identity.is_none(){for item in rows {let encode=|w:&mut Writer|{w.u8(item.kind);w.u32(item.value);w.object(item.name);};if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,5,WireRecord::Variable(item.clone()),encode);}else{encode(&mut w);}w.bounded_page();}continue;}
          let mut encoded=Writer::new(w.object_size,w.compatibility_version);for item in rows {encoded.u8(item.kind);encoded.u32(item.value);encoded.object(item.name);}
          if encoded.object_overflow{return Err(invalid("variable row window object overflow"));}let bytes:Arc<[u8]>=encoded.bytes.into();w.shared(&bytes);
          if let (Some(source),Some(identity))=(records,identity.as_ref()){source.remember_native_wire_window(start,end,identity,policy,&bytes)?;}
          if let (Some(cache),Some(identity))=(wire_cache.as_deref_mut(),identity){cache.remember_window(&w,5,end-start,identity,bytes);}
        }
        w.u32(self.variable_footer);
        w.object(u32::try_from(reference_count).map_err(|_|invalid("procedure reference count exceeds u32"))?);
        for start in (0..reference_count).step_by(256){let end=(start+256).min(reference_count);
            let rows=match records.filter(|source|source.procedure_reference_count().is_some()){Some(source)=>source.procedure_reference_rows(start,end)?,None=>self.proc_references[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("procedure reference output window mismatch"));}
            for value in rows{if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,6,WireRecord::Reference(value),|w|w.object(value));}else{w.object(value);}w.bounded_page();}
        }
        w.object(u32::try_from(instance_count).map_err(|_|invalid("instance count exceeds u32"))?);
        for start in (0..instance_count).step_by(256){let end=(start+256).min(instance_count);
            let rows=match records.filter(|source|source.instance_count().is_some()){Some(source)=>source.instance_rows(start,end)?,None=>self.instances[start..end].to_vec()};
            if rows.len()!=end-start{return Err(invalid("instance output window mismatch"));}
            for item in rows{let encode=|w:&mut Writer|{w.u8(item.kind);w.u32(item.class);w.object(item.initializer);};if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,7,WireRecord::Instance(item.clone()),encode);}else{encode(&mut w);}w.bounded_page();}
        }
        w.u32(u32::try_from(map_object_count).map_err(|_|invalid("map object count exceeds u32"))?);
        for start in (0..map_object_count).step_by(256){for item in map_object_rows(start,(start+256).min(map_object_count))?{
            let encode=|w:&mut Writer|{w.u16(item.offset);w.object(item.instance);};
            if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,8,WireRecord::MapObject(item.clone()),encode);}else{encode(&mut w);}w.bounded_page();
        }}
        if let Some(cache) = wire_cache.as_deref_mut() { cache.append(&mut w, 9, WireRecord::World(self.world.clone()), |w| self.world.write(w)); } else { self.world.write(&mut w); }
        let resource_offset=w.at();
        let mut resource_hash=sha2::Sha256::new();
        use sha2::Digest;
        w.object(u32::try_from(resource_count).map_err(|_|invalid("resource count exceeds u32"))?);
        for start in (0..resource_count).step_by(256){let end=(start+256).min(resource_count);let rows=resource_rows(start,end)?;if rows.len()!=end-start{return Err(invalid("resource output window mismatch"));}for item in rows{
            resource_hash.update(item.id.to_le_bytes());resource_hash.update([item.kind]);
            let encode=|w:&mut Writer|{w.u32(item.id);w.u8(item.kind);};
            if let Some(cache)=wire_cache.as_deref_mut(){cache.append(&mut w,10,WireRecord::Resource(item.clone()),encode);}else{encode(&mut w);}w.bounded_page();
        }}
        if w.object_overflow {
            return Err(invalid("object ID exceeds selected 16-bit width"));
        }
        if let Some(cache) = wire_cache.as_deref_mut() { cache.finish_generation(); }
        let len = w.at();
        w.seal();
        if let Some(error)=w.sink_error {return Err(error);}
        Ok(ChunkedDmb { pages: w.pages, list_spans, len, resource_tail:Some(ResourceTailReceipt {version:1,offset:resource_offset,count:resource_count,width:w.object_size,resources:format!("{:x}",resource_hash.finalize())}) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rsc::{Entry, NamedResource};

    #[test]
    fn writer_rejects_unterminated_and_multiline_header_fields() {
        for line in [
            b"min compatibility v516 516".as_slice(),
            b"min compatibility v516 516\nextra\n",
        ] {
            let mut dmb =
                Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
            dmb.header.compatibility_line = line.to_vec();
            assert!(dmb.to_bytes().is_err());
        }
        let mut dmb = Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        dmb.header.executor_line = Some(b"#!/usr/bin/env DreamDaemon".to_vec());
        assert!(dmb.to_bytes().is_err());
        dmb.header.executor_line =
            Some(b"#!cmd\nworld bin v516\nmin compatibility v516 516\n".to_vec());
        assert!(dmb.to_bytes().is_err());
    }

    #[test]
    fn native_wide_proc_reserved_record_is_the_only_blank_exception() {
        let mut dmb = Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        let filler = dmb.procs[0].clone();
        dmb.procs.resize(0x10000, filler);
        let blank = Proc {
            strings: [0xffff; 4],
            source_parameter: 255,
            source_kind: 0,
            flags: 4,
            extended_flags: None,
            code_locals_args: [0xffff; 3],
        };
        dmb.procs[0xffff] = blank.clone();
        assert!(dmb.is_reserved_proc_slot(0xffff));
        assert!(!dmb.is_reserved_proc_slot(0x10000));
        dmb.lists.resize(0x10000, Vec::new());
        dmb.lists[0xffff] = (vec![0, 0, 0, 0]).into();
        assert!(dmb.proc_code_words(0xffff).is_none());
        assert!(dmb.proc_arguments(0xffff).is_none());
        dmb.validate_references().unwrap();
        dmb.procs[0xffff].flags = 0;
        assert!(!dmb.is_reserved_proc_slot(0xffff));
        assert!(dmb.validate_references().is_err());
        dmb.procs[0xffff] = blank.clone();
        dmb.procs[0xfffe] = blank;
        assert!(!dmb.is_reserved_proc_slot(0xfffe));
        assert!(dmb.validate_references().is_err());
    }

    #[test]
    fn finalized_list_compaction_preserves_semantics_and_roundtrip() {
        let mut dmb = Dmb::from_bytes(include_bytes!(
            "../fixtures/translation/builtin_next.native.bin"
        ))
        .unwrap();
        let before = dmb.clone();
        // A duplicate live procedure body plus an unreachable construction snapshot.
        let old = dmb.procs[0].code_locals_args[0];
        let duplicate = dmb.lists.len() as u32;
        dmb.lists.push(dmb.lists[old as usize].to_vec());
        dmb.procs[0].code_locals_args[0] = duplicate;
        dmb.lists.push(vec![0xdead_beef]);
        assert!(dmb.compact_lists().unwrap() >= 2);
        assert!(crate::compare::compare_dmbs(&before, &dmb, &Default::default()).is_empty());
        assert!(crate::compare::compare_maps(&before, &dmb, 100).is_empty());
        for index in 0..before.procs.len() {
            assert_eq!(before.proc_code_words(index), dmb.proc_code_words(index));
        }
        let encoded = dmb.to_bytes().unwrap();
        let decoded = Dmb::from_bytes(&encoded).unwrap();
        assert_eq!(decoded.to_bytes().unwrap(), encoded);
        assert_eq!(dmb.compact_lists().unwrap(), 0);
    }

    #[test]
    fn list_compaction_keeps_none_reserved_above_u16() {
        let mut dmb = minimal();
        dmb.lists = (0..65_538).map(|i| vec![i]).collect();
        dmb.grid = (0..65_538)
            .filter(|&i| i != 0xffff)
            .map(|i| GridRun {
                turf: 0xffff,
                area: 0xffff,
                contents: i,
                copies: 1,
            })
            .collect();
        let words: Vec<_> = dmb
            .grid
            .iter()
            .map(|run| dmb.lists[run.contents as usize].to_vec())
            .collect();
        dmb.compact_lists().unwrap();
        assert_eq!(dmb.world.ids[3], 0xffff);
        assert_eq!(dmb.variable_footer, 0xffff);
        assert!(dmb.lists.len() > 65_535);
        assert!(dmb.lists[65_535].is_empty());
        for (run, expected) in dmb.grid.iter().zip(words) {
            assert_ne!(run.contents, 0xffff);
            assert_eq!(dmb.lists[run.contents as usize], expected);
        }
    }

    #[test]
    fn optional_class_list_ids_do_not_resolve_list_65535() {
        let mut dmb = Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        let class_id = dmb
            .classes
            .iter()
            .position(|class| dmb.string(class.path_string_id()) == Some(b"/alist"))
            .unwrap();
        assert_eq!(dmb.classes[class_id].defining_variable_list_id(), 0xffff);
        assert_eq!(dmb.classes[class_id].initialized_variable_list_id(), 0xffff);
        assert_eq!(dmb.classes[class_id].overriding_variable_list_id(), 0xffff);
        dmb.lists.resize(65_536, Vec::new());
        dmb.lists[65_535] = (vec![0, 0]).into();
        assert_eq!(dmb.class_variable_declarations(class_id), None);
        assert_eq!(dmb.class_initial_values(class_id), None);
        assert_eq!(dmb.class_builtin_overrides(class_id), None);
    }

    fn minimal() -> Dmb {
        Dmb {
            header: Header {
                executor_line: None,
                version_line: b"world bin v516\n".to_vec(),
                compatibility_line: b"min compatibility v516 516\n".to_vec(),
                flags: 0x4000_0000,
                extended_flags: None,
            },
            dimensions: [1, 1, 1],
            grid: vec![GridRun {
                turf: 0xffff,
                area: 0xffff,
                contents: 0xffff,
                copies: 1,
            }],
            classes: vec![],
            mobs: vec![],
            strings: vec![DmString {
                data: (b"hello".to_vec()).into(),
                long_chunks: 0,
            }],
            lists: vec![vec![0, 42]].into(),
            procs: vec![],
            variables: vec![],
            variable_footer: 0xffff,
            proc_references: vec![],
            instances: vec![],
            map_objects: vec![],
            world: World {
                ids: [0xffff; 7],
                tick_lag: 10,
                client: 0xffff,
                image: 0xffff,
                savefile_byond_version: 0,
                eye: 0,
                direction: 2,
                control: 0,
                unknown_byte: 0,
                client_script: 0xffff,
                client_script_files: vec![],
                view_dimensions: 0x0b0b,
                hub_password: 0xffff,
                server_name: 0xffff,
                hub_number: 0,
                version: 0,
                cache_lifespan: 0,
                command_ids: [0xffff; 2],
                hub_channel_skin: [0xffff; 3],
                icon_dimensions_format: [32, 32, 0],
            },
            resources: vec![ResourceRef { id: 23, kind: 6 }],
        }
    }

    #[test]
    fn list_delta_validator_checks_affected_local_and_argument_schemas() {
        let mut dmb = minimal();
        dmb.variables.push(Variable {
            kind: 0,
            value: 0,
            name: 0,
        });
        dmb.lists.extend([vec![0], Vec::new()]);
        dmb.procs.push(Proc {
            strings: [0; 4],
            source_parameter: 0,
            source_kind: 0,
            flags: 0,
            extended_flags: None,
            code_locals_args: [0, 1, 2],
        });
        dmb.validate_references().unwrap();
        dmb.lists[0] = (vec![0, 42, 0]).into();
        dmb.validate_changed_lists(&[0]).unwrap();
        dmb.lists[1] = (vec![1]).into();
        assert!(dmb.validate_changed_lists(&[1]).is_err());
        assert!(dmb.validate_references().is_err());
        dmb.lists[1] = (vec![0]).into();
        dmb.lists[2] = (vec![7]).into();
        assert!(dmb.validate_changed_lists(&[2]).is_err());
        assert!(dmb.validate_changed_lists(&[u32::MAX]).is_err());
        dmb.lists[2].clear();
        dmb.validate_changed_lists(&[0, 1, 2]).unwrap();
        dmb.validate_references().unwrap();
    }

    #[test]
    fn string_change_reencodes_offsets_and_checksum() {
        let mut dmb = minimal();
        let original = dmb.to_bytes().unwrap();
        assert_eq!(Dmb::from_bytes(&original).unwrap(), dmb);
        dmb.strings[0].data = b"a longer string".to_vec();
        let changed = dmb.to_bytes().unwrap();
        assert_ne!(changed, original);
        assert_eq!(Dmb::from_bytes(&changed).unwrap(), dmb);
    }

    #[test]
    fn narrow_object_ids_roundtrip_and_reject_overflow() {
        let mut dmb = minimal();
        dmb.header.flags &= !0x4000_0000;
        dmb.header.compatibility_line = b"min compatibility v516 468\n".to_vec();
        let encoded = dmb.to_bytes().unwrap();
        assert_eq!(Dmb::from_bytes(&encoded).unwrap(), dmb);
        dmb.grid[0].turf = 0x1_0000;
        assert!(dmb.to_bytes().is_err());
    }

    #[test]
    fn compatibility_514_omits_savefile_version() {
        let mut dmb = minimal();
        dmb.header.flags &= !0x4000_0000;
        dmb.header.compatibility_line = b"min compatibility v514 468\n".to_vec();
        let bytes = dmb.to_bytes().unwrap();
        assert_eq!(Dmb::from_bytes(&bytes).unwrap(), dmb);
    }

    #[test]
    fn world_view_dimensions_match_dm_order() {
        let mut world = minimal().world;
        world.set_view_size(9, 13);
        assert_eq!(world.view_dimensions, 0x090d);
        assert_eq!(world.view_size(), (9, 13));
    }

    #[test]
    fn extended_header_word_round_trips() {
        let mut dmb = minimal();
        assert_eq!(dmb.header.movement_mode_setting(), Some(0));
        dmb.header.flags |= 0x8000_0000;
        dmb.header.extended_flags = Some(0x1234_567c);
        assert_eq!(dmb.header.movement_mode_setting(), None);
        let encoded = dmb.to_bytes().unwrap();
        assert_eq!(Dmb::from_bytes(&encoded).unwrap(), dmb);
        dmb.header.extended_flags = None;
        assert!(dmb.to_bytes().is_err());
    }

    #[test]
    fn declaration_and_argument_lists_decode_without_losing_raw_words() {
        let mut dmb = minimal();
        dmb.strings.push(DmString {
            data: (b"target".to_vec()).into(),
            long_chunks: 0,
        });
        dmb.variables.push(Variable {
            kind: 0,
            value: 0,
            name: 1,
        });
        dmb.lists.push(vec![0, 5]);
        let declarations = (dmb.lists.len() - 1) as u32;
        dmb.classes.push(Class {
            initial_ids: [0; 6],
            direction: 2,
            interface: 1,
            extended_interface: None,
            text: 0xffff,
            maptext: 0xffff,
            maptext_geometry: [0; 4],
            suffix: 0xffff,
            flags: 4,
            lists_and_procs: [0xffff, 0xffff, 0xffff, 0xffff, declarations, 0xffff],
            layer_bits: 0,
            transform_flag: 0,
            transform: None,
            color_matrix_flag: 0,
            color_matrix: None,
            overrides: 0xffff,
        });
        assert_eq!(dmb.class_variable_declarations(0), Some(vec![(0, 5)]));
        dmb.lists.push(vec![8, 0x7d01, 0, 0]);
        let args = (dmb.lists.len() - 1) as u32;
        dmb.procs.push(Proc {
            strings: [0; 4],
            source_parameter: 0,
            source_kind: 0,
            flags: 0,
            extended_flags: None,
            code_locals_args: [0xffff, 0xffff, args],
        });
        let decoded = dmb.proc_arguments(0).unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].value_source_kind(), 1);
        assert_eq!(decoded[0].value_source_parameter(), 125);
        assert_eq!(decoded[0].variable_id, 0);
        let source = ProcArgument {
            value_source: 0x140,
            ..decoded[0]
        };
        assert_eq!(source.source_expression_index(), Some(1));
        dmb.proc_references = vec![0, 7];
        assert_eq!(dmb.argument_source_proc_id(&source), Some(7));
    }

    #[test]
    fn extended_proc_flags_match_compiler_settings() {
        let proc = Proc {
            strings: [0; 4],
            source_parameter: 0,
            source_kind: 0,
            flags: 0x80,
            extended_flags: Some((0x285, 0)),
            code_locals_args: [0; 3],
        };
        assert!(proc.is_hidden());
        assert!(proc.is_instant());
        assert!(proc.waits_for_completion());
        assert!(!proc.runs_in_background());
        assert_eq!(proc.invisibility_setting(), None);
        let mut proc = proc;
        proc.extended_flags = Some((0x9c, 42));
        assert_eq!(proc.invisibility_setting(), Some(42));
        proc.extended_flags = Some((0x8c, 255));
        assert_eq!(proc.invisibility_setting(), Some(0));
        proc.source_kind = 1;
        proc.source_parameter = 5;
        assert_eq!(proc.source_location(), ProcSource::InView(5));
    }

    #[test]
    fn extended_mob_sight_keeps_setting_bytes_distinct_from_flags() {
        let mob = MobType {
            class: 0,
            key: 0xffff,
            sight: 0x80,
            extended_sight: Some((0x10084, 12, 42)),
        };
        assert_eq!(
            mob.sight_bits(),
            mob_sight::SEE_INFRARED | mob_sight::SEE_MOBS
        );
        assert_eq!(mob.see_in_dark_setting(), Some(12));
        assert_eq!(mob.see_invisible_setting(), Some(42));
    }

    #[test]
    fn appearance_flags_occupy_high_class_flag_bits() {
        let mut class = Class {
            initial_ids: [0; 6],
            direction: 2,
            interface: 1,
            extended_interface: None,
            text: 0xffff,
            maptext: 0xffff,
            maptext_geometry: [0; 4],
            suffix: 0xffff,
            flags: 0x6430_4804,
            lists_and_procs: [0xffff; 6],
            layer_bits: 0,
            transform_flag: 0,
            transform: None,
            color_matrix_flag: 0,
            color_matrix: None,
            overrides: 0xffff,
        };
        assert_eq!(class.appearance_flags(), 0x321);
        assert_eq!(class.native_interface(), ClassInterface::Regular);
        assert!(!class.is_dense());
        assert!(!class.is_opaque());
        assert_eq!(class.gender_code(), 0);
        assert_eq!(class.mouse_opacity(), 1);
        assert!(class.is_normally_visible());
        assert!(class.has_mouse_event_proc());
        assert!(!class.has_mouse_move_proc());
        assert!(class.has_mouse_wheel_proc());
        assert_eq!(class.animate_movement(), 2);
        class.set_opaque(true);
        assert!(class.is_opaque());
        class.set_opaque(false);
        class.set_dense(true);
        assert!(class.is_dense());
        class.set_dense(false);
        class.set_gender_code(2).unwrap();
        assert_eq!(class.gender_code(), 2);
        class.set_gender_code(0).unwrap();
        class.set_mouse_opacity(0).unwrap();
        assert_eq!(class.mouse_opacity(), 0);
        class.set_mouse_opacity(1).unwrap();
        class.set_luminosity(7).unwrap();
        assert_eq!(class.luminosity(), 7);
        class.set_luminosity(0).unwrap();
        class.set_animate_movement(0).unwrap();
        assert_eq!(class.animate_movement(), 0);
        class.set_animate_movement(2).unwrap();
        class.set_appearance_flags(0x100);
        assert_eq!(class.flags, 0x2010_4804);
    }

    #[test]
    fn resource_refs_match_archive_id_and_kind() {
        let dmb = minimal();
        let archive = [Entry::Named(NamedResource {
            kind: 6,
            id: 23,
            timestamp: 0,
            source_timestamp: 0,
            declared_size: 0,
            name: b"icon.png".to_vec(),
            data: vec![],
        })];
        assert!(dmb.missing_resources(&archive).is_empty());
        assert_eq!(dmb.missing_resources(&[]), dmb.resources);
        assert_eq!(
            ResourceLookup::new(&archive)
                .get(&dmb, ResourceId::from_raw(0).unwrap())
                .unwrap()
                .name,
            b"icon.png"
        );
    }

    #[test]
    fn writer_rejects_dangling_cross_table_reference() {
        let mut dmb = Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        dmb.validate_references().unwrap();
        dmb.classes[0].lists_and_procs[2] = dmb.procs.len() as u32 + 1;
        assert_eq!(dmb.to_bytes().unwrap_err().kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn attach_resource_writes_matching_dmb_and_rsc_entries() {
        let mut dmb = minimal();
        let mut archive = Vec::new();
        let resource =
            NamedResource::from_data(6, b"new.png".to_vec(), b"abc".to_vec(), 0, 0).unwrap();
        let index = {
            let mut batch = ResourceAttachment::new(&mut dmb, &mut archive);
            let index = batch.attach(resource.clone()).unwrap();
            assert_eq!(batch.attach(resource.clone()).unwrap(), index);
            index
        };
        assert_eq!(index.raw(), 1);
        assert_eq!(
            ResourceLookup::new(&archive).get(&dmb, index),
            Some(&resource)
        );
        assert_eq!(archive.len(), 1);
    }

    #[test]
    fn indexed_resource_batch_reuses_entries() {
        let mut dmb = minimal();
        let mut archive = Vec::new();
        let first =
            NamedResource::from_data(6, b"one.txt".to_vec(), b"one".to_vec(), 0, 0).unwrap();
        let second =
            NamedResource::from_data(6, b"two.txt".to_vec(), b"two".to_vec(), 0, 0).unwrap();
        let (first_id, second_id) = {
            let mut batch = ResourceAttachment::new(&mut dmb, &mut archive);
            let first_id = batch.attach(first.clone()).unwrap();
            let second_id = batch.attach(second.clone()).unwrap();
            assert_eq!(batch.attach(first.clone()).unwrap(), first_id);
            (first_id, second_id)
        };
        assert_eq!(archive.len(), 2);
        let lookup = ResourceLookup::new(&archive);
        assert_eq!(lookup.get(&dmb, first_id), Some(&first));
        assert_eq!(lookup.get(&dmb, second_id), Some(&second));
    }

    #[test]
    fn code_edit_uses_a_fresh_list_slot() {
        let mut dmb = minimal();
        // The raw list under test is not a procedure locals/arguments table.
        let empty_list = dmb.lists.len() as u32;
        dmb.lists.push(Vec::new());
        dmb.procs.push(Proc {
            strings: [0; 4],
            source_parameter: 0,
            source_kind: 0,
            flags: 0,
            extended_flags: None,
            code_locals_args: [0, empty_list, empty_list],
        });
        let old_list = dmb.lists[0].to_vec();
        let instructions = crate::bytecode::decode(&[0x50, 7, 0]).unwrap();
        dmb.replace_proc_code(0, &instructions).unwrap();
        assert_eq!(dmb.lists[0], old_list);
        assert_eq!(dmb.proc_code_words(0).unwrap(), [0x50, 7, 0]);
        let reparsed = Dmb::from_bytes(&dmb.to_bytes().unwrap()).unwrap();
        assert_eq!(reparsed.proc_code_words(0).unwrap(), [0x50, 7, 0]);
    }
}

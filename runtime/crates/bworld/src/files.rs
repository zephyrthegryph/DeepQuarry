//! Files, savefiles, icons and filters: the host values that are not objects of an image type.
//!
//! `file("path")` is an interned object (two calls with one path give one value, so a file works as a list key).
//! A savefile is an in-memory tree: nothing is written to disk, and an existing file is refused by name, because
//! BYOND's binary savefile format is not read here. An icon is the metadata of a `.dmi` (size, states) plus its
//! PNG bytes; resource bytes come from the sibling `.rsc` of the program (what DreamDaemon does), else from the
//! resource's path on disk. Pixel operations on an icon are not implemented and fail by name.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;

use rustydream_bvm::{ObjId, Value};
use rustydream_resources::runtime::{ResourceLimits, parse_dmi};

use crate::world::{Kind, Obj, World};

pub struct Savefile {
    pub path: Vec<u8>,
    /// Entries by key; a `dir` is not modelled, a key is the whole text.
    pub data: BTreeMap<Vec<u8>, Value>,
}

#[derive(Clone, Debug)]
pub struct IconState {
    pub name: String,
    pub directions: u32,
    pub frames: u32,
    pub movement: bool,
}

#[derive(Clone, Debug)]
pub struct IconData {
    pub width: u32,
    pub height: u32,
    pub states: Vec<IconState>,
    /// The PNG the icon was read from (kept so a pixel operation can decode it when one is implemented).
    pub png: Option<Arc<Vec<u8>>>,
}

/// Where each `(id, kind)` resource of the `.rsc` sits: `(data offset, declared size)`.
pub struct RscIndex {
    path: PathBuf,
    at: HashMap<(u32, u8), (u64, usize)>,
}

impl RscIndex {
    /// One pass over the archive reading only entry headers (the 220 MB of asset bytes are skipped).
    pub fn build(path: PathBuf) -> Result<Self, String> {
        let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut r = std::io::BufReader::with_capacity(1 << 20, file);
        let mut at = HashMap::new();
        loop {
            let mut head = [0u8; 5];
            match r.read(&mut head[..1]) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => return Err(e.to_string()),
            }
            r.read_exact(&mut head[1..]).map_err(|e| e.to_string())?;
            let len = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
            let wrapper = head[4];
            if wrapper != 1 {
                r.seek_relative(len as i64).map_err(|e| e.to_string())?;
                continue;
            }
            let mut h = [0u8; 17];
            r.read_exact(&mut h).map_err(|e| e.to_string())?;
            let kind = h[0];
            let id = u32::from_le_bytes(h[1..5].try_into().unwrap());
            let declared = u32::from_le_bytes(h[13..17].try_into().unwrap()) as usize;
            let mut name = Vec::new();
            r.read_until(0, &mut name).map_err(|e| e.to_string())?;
            let data_at = r.stream_position().map_err(|e| e.to_string())?;
            let used = 17 + name.len();
            let rest = len.saturating_sub(used);
            at.entry((id, kind)).or_insert((data_at, declared.min(rest)));
            r.seek_relative(rest as i64).map_err(|e| e.to_string())?;
        }
        Ok(Self { path, at })
    }

    pub fn read(&self, id: u32, kind: u8) -> Result<Option<Vec<u8>>, String> {
        let Some(&(offset, size)) = self.at.get(&(id, kind)) else { return Ok(None) };
        let mut f = std::fs::File::open(&self.path).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; size];
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
        Ok(Some(buf))
    }
}

pub fn path_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

impl World {
    fn push_obj(&mut self, kind: Kind) -> ObjId {
        self.objects.push(Obj {
            kind,
            ty: None,
            vars: Vec::new(),
            extra: Vec::new(),
            loc: None,
            contents: Vec::new(),
            contents_list: None,
            vars_list: None,
            pos: [0; 3],
            deleted: false,
        });
        ObjId((self.objects.len() - 1) as u32)
    }

    /// `file("path")`: one object per path.
    pub fn file_object(&mut self, path: &[u8]) -> ObjId {
        if let Some(o) = self.files.get(path) {
            return *o;
        }
        let o = self.push_obj(Kind::File(path.to_vec()));
        self.files.insert(path.to_vec(), o);
        o
    }

    /// The path a text or a `file()` value names.
    pub fn path_of(&self, v: &Value) -> Option<Vec<u8>> {
        match v {
            Value::Str(s) => Some(s.to_vec()),
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::File(p) => Some(p.clone()),
                _ => None,
            },
            Value::Res(r) => self.image.resources.get(r.index()).and_then(|d| d.path).map(|p| self.image.string(p).to_vec()),
            _ => None,
        }
    }

    /// `new /file(path)` and `new /savefile(path)`.
    pub fn new_file_prim(&mut self, prim: u8, args: &[Value]) -> Result<Option<Value>, String> {
        match prim {
            39 => {
                let Some(p) = args.first().and_then(|a| self.path_of(a)) else {
                    return Err("file(): the argument is not a path".into());
                };
                Ok(Some(Value::Obj(self.file_object(&p))))
            }
            36 => {
                let path = match args.first() {
                    Some(v) => self.path_of(v).ok_or("savefile(): the argument is not a path")?,
                    None => Vec::new(),
                };
                if !path.is_empty() {
                    let p = path_text(&path);
                    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 0) {
                        self.gap(format!("savefile: reading an existing savefile ({p}) is not implemented"));
                        return Err(format!("savefile `{p}` exists: reading BYOND savefiles is not implemented"));
                    }
                }
                self.gap("note: savefile is in memory only (nothing is written to disk)");
                self.savefiles.push(Savefile { path, data: BTreeMap::new() });
                let id = self.savefiles.len() - 1;
                Ok(Some(Value::Obj(self.push_obj(Kind::Savefile(id)))))
            }
            _ => Ok(None),
        }
    }

    /// `savefile[key]`: a node that `>>` reads and `<<` writes.
    pub fn savefile_index(&mut self, sf: &Value, key: &Value) -> Result<Value, String> {
        let Value::Obj(o) = sf else { return Err("index of a value that is not a savefile".into()) };
        let Kind::Savefile(id) = self.obj(*o).kind else { return Err("index of an object that is not a savefile".into()) };
        let key = match key {
            Value::Str(s) => s.to_vec(),
            Value::Num(n) => rustydream_bvm::format_number(*n).into_bytes(),
            other => return Err(format!("savefile index by a {}", other.kind_name())),
        };
        Ok(Value::Obj(self.push_obj(Kind::SavefileNode(id, key))))
    }

    pub fn savefile_read(&mut self, node: &Value) -> Result<Value, String> {
        let Value::Obj(o) = node else { return Err("read of a value that is not a savefile node".into()) };
        let Kind::SavefileNode(id, key) = self.obj(*o).kind.clone() else { return Err("read of an object that is not a savefile node".into()) };
        Ok(self.savefiles[id].data.get(&key).cloned().unwrap_or(Value::Null))
    }

    /// `node << value`.
    pub fn savefile_write(&mut self, node: ObjId, value: &Value) -> bool {
        let Kind::SavefileNode(id, key) = self.obj(node).kind.clone() else { return false };
        self.savefiles[id].data.insert(key, value.clone());
        true
    }

    /// The bytes of a resource value or a path: the `.rsc` first, else the file on disk.
    pub fn resource_bytes(&mut self, v: &Value) -> Result<Vec<u8>, String> {
        if let Value::Res(r) = v {
            let def = self.image.resources.get(r.index()).ok_or_else(|| format!("resource {} is not in the image", r.0))?.clone();
            if self.rsc.is_none() {
                if let Some(p) = self.rsc_path.clone().filter(|p| p.exists()) {
                    self.rsc = Some(RscIndex::build(p)?);
                }
            }
            if let Some(rsc) = &self.rsc {
                if let Some(b) = rsc.read(def.id, def.kind)? {
                    return Ok(b);
                }
            }
            let named = def.path.map(|p| self.image.text(p));
            if let Some(p) = &named {
                if let Ok(b) = std::fs::read(p) {
                    return Ok(b);
                }
            }
            return Err(format!("resource {} ({}) has no bytes: not in the .rsc and not on disk", def.id, named.unwrap_or_default()));
        }
        let path = self.path_of(v).ok_or("not a file or resource")?;
        let p = path_text(&path);
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    }

    fn icon_from_bytes(&self, bytes: Vec<u8>, only_state: Option<&[u8]>) -> Result<IconData, String> {
        let (width, height) = png_size(&bytes).ok_or("icon(): the file is not a PNG")?;
        let mut data = match parse_dmi(&bytes, ResourceLimits::default()) {
            Ok(m) => IconData {
                width: m.width.unwrap_or(width),
                height: m.height.unwrap_or(height),
                states: m
                    .states
                    .iter()
                    .map(|s| IconState { name: s.name.clone(), directions: s.directions, frames: s.frames, movement: s.movement })
                    .collect(),
                png: Some(Arc::new(bytes)),
            },
            // A plain PNG is one nameless state.
            Err(_) => IconData {
                width,
                height,
                states: vec![IconState { name: String::new(), directions: 1, frames: 1, movement: false }],
                png: Some(Arc::new(bytes)),
            },
        };
        if let Some(want) = only_state {
            let want = String::from_utf8_lossy(want).into_owned();
            data.states.retain(|s| s.name == want);
        }
        Ok(data)
    }

    /// `icon(file, icon_state, dir, frame, moving)`.
    pub fn icon_new(&mut self, args: &[Value]) -> Result<Value, String> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        let mut src = arg(0);
        // `icon(I)` of an /icon object reads the icon it holds.
        if let Value::Obj(o) = &src {
            if matches!(self.obj(*o).kind, Kind::Real) {
                let id = self.names.builtin.icon;
                src = rustydream_bvm::Host::get_var(self, *o, rustydream_bvm::Name { id, text: b"icon" })?;
            }
        }
        if let Value::Obj(o) = &src {
            if let Kind::Icon(i) = self.obj(*o).kind {
                let mut d = self.icons[i].clone();
                if let Value::Str(st) = arg(1) {
                    let want = path_text(&st);
                    d.states.retain(|s| s.name == want);
                }
                self.icons.push(d);
                let id = self.icons.len() - 1;
                return Ok(Value::Obj(self.push_obj(Kind::Icon(id))));
            }
        }
        let state = match arg(1) {
            Value::Str(s) => Some(s.to_vec()),
            _ => None,
        };
        if !arg(2).is_null() || !arg(3).is_null() || !arg(4).is_null() {
            self.gap("icon(): the dir, frame and moving arguments are not applied (no pixel data is kept)");
        }
        let data = if src.is_null() {
            IconData { width: 32, height: 32, states: Vec::new(), png: None }
        } else {
            let bytes = self.resource_bytes(&src)?;
            self.icon_from_bytes(bytes, state.as_deref())?
        };
        self.icons.push(data);
        let id = self.icons.len() - 1;
        Ok(Value::Obj(self.push_obj(Kind::Icon(id))))
    }

    fn icon_of(&self, v: &Value) -> Result<&IconData, String> {
        let Value::Obj(o) = v else { return Err(format!("icon operation on a {}", v.kind_name())) };
        match self.obj(*o).kind {
            Kind::Icon(i) => Ok(&self.icons[i]),
            _ => Err("icon operation on an object that is not an icon".into()),
        }
    }

    /// `icon_states(icon, mode)`: mode 0 lists each name once, mode 1 every state (a movement state again).
    pub fn icon_states(&mut self, icon: &Value, mode: i32) -> Result<Value, String> {
        let names: Vec<Value> = {
            let d = self.icon_of(icon)?;
            let mut seen = std::collections::HashSet::new();
            d.states.iter().filter(|s| mode == 1 || seen.insert(s.name.clone())).map(|s| Value::text(&s.name)).collect()
        };
        Ok(Value::List(self.lists.alloc_items(names)))
    }

    /// `icon.Width()` (which = 1) and `icon.Height()` (2).
    pub fn icon_size(&mut self, icon: &Value, which: i32) -> Result<Value, String> {
        let d = self.icon_of(icon)?;
        Ok(Value::Num(if which == 2 { d.height } else { d.width } as f32))
    }

    /// `filter(type = "outline", ...)`: the named parameters, kept as given.
    pub fn filter_new(&mut self, list: &Value) -> Result<Value, String> {
        let Value::List(l) = list else { return Err("filter(): not an argument list".into()) };
        let mut params = Vec::new();
        if let Some(list) = self.lists.get(*l) {
            for (i, k) in list.items.iter().enumerate() {
                match (k, list.assoc.as_ref().map(|a| a[i].clone())) {
                    (Value::Str(s), Some(v)) => params.push((s.to_vec(), v)),
                    _ => return Err("filter(): an argument without a name".into()),
                }
            }
        }
        Ok(Value::Obj(self.push_obj(Kind::Filter(params))))
    }
}

fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(..8)? != b"\x89PNG\r\n\x1a\n" || b.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((u32::from_be_bytes(b.get(16..20)?.try_into().ok()?), u32::from_be_bytes(b.get(20..24)?.try_into().ok()?)))
}

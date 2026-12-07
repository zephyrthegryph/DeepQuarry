//! Icon pixels: `/icon` Blend, Insert and GetPixel over decoded frames (the data the game reads back: sizes, states, the
//! blended pixels). An icon's frames are decoded from its PNG sheet on the first pixel operation; decoded sheets are shared
//! per PNG. Results measured on DreamDaemon 516.1687 (host corpus `census_icon_*`). Not implemented (they still raise by
//! name): Scale, Crop, Shift, Turn, Flip, SwapColor, DrawBox, MapColors, SetIntensity, ICON_AND/ICON_OR blending.

use std::sync::Arc;

use rustydream_bvm::Value;
use rustydream_resources::icon::{BlendMode, IconImage, IconLimits, decode_png};

use crate::files::IconState;
use crate::world::{Kind, World};

/// DMI direction order of a state's images: south, north, east, west, then the diagonals.
const DIR_ORDER: [i32; 8] = [2, 1, 4, 8, 6, 10, 5, 9];

fn blank(w: u32, h: u32) -> IconImage {
    IconImage::new(w, h, vec![0; (w * h * 4) as usize], IconLimits::default()).expect("a blank frame fits the limits")
}

/// `"#rrggbb"` / `"#rrggbbaa"` / `"#rgb"` to RGBA.
pub fn parse_color(t: &[u8]) -> Option<[u8; 4]> {
    let h = t.strip_prefix(b"#")?;
    let hex = |s: &[u8]| u8::from_str_radix(std::str::from_utf8(s).ok()?, 16).ok();
    match h.len() {
        3 | 4 => {
            let mut c = [255u8; 4];
            for i in 0..h.len() {
                let v = hex(&h[i..i + 1])?;
                c[i] = v * 17;
            }
            Some(c)
        }
        6 | 8 => {
            let mut c = [255u8; 4];
            for i in 0..h.len() / 2 {
                c[i] = hex(&h[i * 2..i * 2 + 2])?;
            }
            Some(c)
        }
        _ => None,
    }
}

/// `ICON_ADD` 0, `ICON_SUBTRACT` 1, `ICON_MULTIPLY` 2, `ICON_OVERLAY` 3, `ICON_AND` 4, `ICON_OR` 5, `ICON_UNDERLAY` 6.
fn blend_mode(f: f32) -> Result<BlendMode, String> {
    Ok(match f as i32 {
        0 => BlendMode::Add,
        1 => BlendMode::Subtract,
        2 => BlendMode::Multiply,
        3 => BlendMode::Overlay,
        6 => BlendMode::Underlay,
        other => return Err(format!("host: icon Blend function {other} (ICON_AND/ICON_OR) is not implemented")),
    })
}

impl World {
    /// The icon a value holds: an icon value, or an `/icon` datum's `icon` var.
    pub(crate) fn icon_index(&mut self, v: &Value) -> Result<usize, String> {
        let Value::Obj(o) = v else { return Err(format!("icon operation on a {}", v.kind_name())) };
        match &self.obj(*o).kind {
            Kind::Icon(i) => Ok(*i),
            Kind::Real => {
                let id = self.names.builtin.icon;
                let held = rustydream_bvm::Host::get_var(self, *o, rustydream_bvm::Name { id, text: b"icon" })?;
                match &held {
                    Value::Obj(h) if *h != *o && matches!(self.obj(*h).kind, Kind::Icon(_)) => self.icon_index(&held),
                    other => {
                        let ty = self.obj(*o).ty.map(|t| String::from_utf8_lossy(self.image.string(self.image.types[t.index()].path)).into_owned());
                        Err(format!("icon operation on a {} whose icon var is a {}", ty.as_deref().unwrap_or("datum"), other.kind_name()))
                    }
                }
            }
            k => Err(format!("icon operation on an object that is not an icon ({k:?})")),
        }
    }

    /// Decode icon `i`'s frames if they are not yet (once per PNG for the sheet).
    fn icon_pixels(&mut self, i: usize) -> Result<(), String> {
        if self.icons[i].pixels.is_some() {
            return Ok(());
        }
        let d = &self.icons[i];
        let (Some(png), Some(sheet)) = (d.png.clone(), d.sheet.clone()) else {
            self.icons[i].pixels = Some(self.icons[i].states.iter().map(|_| Vec::new()).collect());
            return Ok(());
        };
        let key = Arc::as_ptr(&png) as usize;
        let image = match self.icon_sheets.get(&key) {
            Some(img) => img.clone(),
            None => {
                let img = Arc::new(decode_png(&png, IconLimits::default()).map_err(|e| format!("icon: {e}"))?);
                self.icon_sheets.insert(key, img.clone());
                img
            }
        };
        let (w, h) = (self.icons[i].width.max(1), self.icons[i].height.max(1));
        let columns = (image.width() / w).max(1);
        let mut out = Vec::with_capacity(self.icons[i].states.len());
        for st in &self.icons[i].states {
            // The state's first cell in the sheet: every cell before it, in sheet order.
            let at = sheet.iter().position(|s| s.name == st.name && s.directions == st.directions && s.frames == st.frames && s.movement == st.movement);
            let before: u32 = at.map_or(0, |k| sheet[..k].iter().map(|s| s.directions * s.frames).sum());
            let n = st.directions * st.frames;
            let mut frames = Vec::with_capacity(n as usize);
            for k in 0..n {
                let idx = before + k;
                let (x, y) = ((idx % columns) * w, (idx / columns) * h);
                frames.push(image.crop(x, y, w, h, IconLimits::default()).unwrap_or_else(|_| blank(w, h)));
            }
            out.push(frames);
        }
        self.icons[i].pixels = Some(out);
        Ok(())
    }

    /// The image of icon `i`'s state `si` for direction `dir` (a BYOND dir) and frame `frame` (1-based); the state's first
    /// direction or frame when it has fewer.
    fn icon_frame(&self, i: usize, si: usize, dir: i32, frame: u32) -> Option<&IconImage> {
        let st = self.icons[i].states.get(si)?;
        let px = self.icons[i].pixels.as_ref()?.get(si)?;
        let d = DIR_ORDER.iter().position(|x| *x == dir).map_or(0, |p| p as u32);
        let d = if d < st.directions { d } else { 0 };
        let f = frame.saturating_sub(1);
        let f = if f < st.frames { f } else { 0 };
        px.get((f * st.directions + d) as usize)
    }

    /// `I.Blend(icon_or_color, function, x, y)`: args `[I, other, function, x, y]`.
    pub fn icon_blend(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let other = args.get(1).cloned().unwrap_or(Value::Null);
        let mode = blend_mode(args.get(2).and_then(Value::as_num).unwrap_or(0.0))?;
        let x = args.get(3).and_then(Value::as_num).unwrap_or(1.0) as i32;
        let y = args.get(4).and_then(Value::as_num).unwrap_or(1.0) as i32;
        self.icon_pixels(i)?;
        match &other {
            Value::Str(t) => {
                let c = parse_color(t).ok_or_else(|| format!("icon Blend: bad color {:?}", String::from_utf8_lossy(t)))?;
                for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
                    for f in frames.iter_mut() {
                        f.blend_color(c, mode);
                    }
                }
            }
            Value::Obj(_) => {
                let j = self.icon_index(&other)?;
                self.icon_pixels(j)?;
                let h = self.icons[i].height as i32;
                let mut out = self.icons[i].pixels.clone().unwrap_or_default();
                for (si, frames) in out.iter_mut().enumerate() {
                    let st = self.icons[i].states[si].clone();
                    // The other icon's state of the same name, else its first.
                    let sj = self.icons[j].states.iter().position(|s| s.name == st.name).unwrap_or(0);
                    for (k, f) in frames.iter_mut().enumerate() {
                        let k = k as u32;
                        let (fd, ff) = (k % st.directions.max(1), k / st.directions.max(1));
                        if let Some(src) = self.icon_frame(j, sj, DIR_ORDER[fd as usize], ff + 1) {
                            // x, y are 1-based from the bottom-left corner.
                            let top = h - (y - 1) - src.height() as i32;
                            f.blend(src, x - 1, top, mode);
                        }
                    }
                }
                self.icons[i].pixels = Some(out);
            }
            Value::Null => {}
            other => return Err(format!("icon Blend with a {}", other.kind_name())),
        }
        Ok(Value::Null)
    }

    /// `I.Insert(new_icon, icon_state, dir, frame, moving, delay)`: args `[I, new_icon, icon_state, dir, frame, moving, delay]`.
    /// The state is added (or replaced) with the new icon's first state; with `dir` or `frame` only that image is set. The
    /// icon's own size does not change (`census_icon_insert_state`: a blank icon stays 0 wide).
    pub fn icon_insert(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let src = args.get(1).cloned().unwrap_or(Value::Null);
        let name = match args.get(2) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s).into_owned(),
            _ => String::new(),
        };
        let dir = args.get(3).and_then(Value::as_num).filter(|d| *d != 0.0).map(|d| d as i32);
        let frame = args.get(4).and_then(Value::as_num).filter(|f| *f >= 1.0).map(|f| f as u32);
        let moving = args.get(5).is_some_and(Value::truthy);
        self.icon_pixels(i)?;
        let (src_state, src_frames) = match &src {
            Value::Obj(_) => {
                let j = self.icon_index(&src)?;
                self.icon_pixels(j)?;
                match self.icons[j].states.first() {
                    Some(st) => (st.clone(), self.icons[j].pixels.as_ref().and_then(|p| p.first().cloned()).unwrap_or_default()),
                    None => return Ok(Value::Null),
                }
            }
            other => return Err(format!("host: icon Insert of a {} is not implemented", other.kind_name())),
        };
        let at = self.icons[i].states.iter().position(|s| s.name == name && s.movement == moving);
        if dir.is_none() && frame.is_none() {
            let st = IconState { name, directions: src_state.directions, frames: src_state.frames, movement: moving };
            let px = self.icons[i].pixels.get_or_insert_with(Vec::new);
            match at {
                Some(k) => {
                    px[k] = src_frames;
                    self.icons[i].states[k] = st;
                }
                None => {
                    px.push(src_frames);
                    self.icons[i].states.push(st);
                }
            }
            return Ok(Value::Null);
        }
        // One image: the state grows to 4 directions for a dir other than south, and to `frame` frames.
        let img = src_frames.first().cloned().unwrap_or_else(|| blank(1, 1));
        let k = match at {
            Some(k) => k,
            None => {
                self.icons[i].states.push(IconState { name, directions: 1, frames: 1, movement: moving });
                self.icons[i].pixels.get_or_insert_with(Vec::new).push(vec![img.clone()]);
                self.icons[i].states.len() - 1
            }
        };
        let mut st = self.icons[i].states[k].clone();
        let mut frames = self.icons[i].pixels.as_ref().and_then(|p| p.get(k).cloned()).unwrap_or_default();
        let want_dirs = match dir {
            Some(d) if d != 2 && st.directions < 4 => if [6, 10, 5, 9].contains(&d) { 8 } else { 4 },
            Some(d) if [6, 10, 5, 9].contains(&d) && st.directions < 8 => 8,
            _ => st.directions,
        };
        let want_frames = frame.map_or(st.frames, |f| st.frames.max(f));
        if want_dirs != st.directions || want_frames != st.frames {
            let mut grown = Vec::with_capacity((want_dirs * want_frames) as usize);
            for f in 0..want_frames {
                for d in 0..want_dirs {
                    let old = if f < st.frames && d < st.directions { frames.get((f * st.directions + d) as usize).cloned() } else { None };
                    grown.push(old.unwrap_or_else(|| blank(img.width(), img.height())));
                }
            }
            frames = grown;
            st.directions = want_dirs;
            st.frames = want_frames;
        }
        let dirs: Vec<u32> = match dir {
            Some(d) => vec![DIR_ORDER.iter().position(|x| *x == d).unwrap_or(0) as u32],
            None => (0..st.directions).collect(),
        };
        let fs: Vec<u32> = match frame {
            Some(f) => vec![f - 1],
            None => (0..st.frames).collect(),
        };
        for f in &fs {
            for d in &dirs {
                if let Some(slot) = frames.get_mut((f * st.directions + d) as usize) {
                    *slot = img.clone();
                }
            }
        }
        self.icons[i].states[k] = st;
        if let Some(p) = self.icons[i].pixels.as_mut() {
            p[k] = frames;
        }
        Ok(Value::Null)
    }

    /// `I.GetPixel(x, y, icon_state, dir, frame, moving)`: args `[I, x, y, icon_state, dir, frame, moving]`. `"#rrggbb"`, or
    /// `"#rrggbbaa"` when not opaque; null for a transparent pixel or one outside the icon.
    pub fn icon_get_pixel(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let x = args.get(1).and_then(Value::as_num).unwrap_or(1.0) as i32;
        let y = args.get(2).and_then(Value::as_num).unwrap_or(1.0) as i32;
        let state = match args.get(3) {
            Some(Value::Str(s)) => Some(String::from_utf8_lossy(s).into_owned()),
            _ => None,
        };
        let dir = args.get(4).and_then(Value::as_num).filter(|d| *d != 0.0).map_or(2, |d| d as i32);
        let frame = args.get(5).and_then(Value::as_num).filter(|f| *f >= 1.0).map_or(1, |f| f as u32);
        self.icon_pixels(i)?;
        let si = match &state {
            Some(s) => match self.icons[i].states.iter().position(|st| &st.name == s) {
                Some(k) => k,
                None => return Ok(Value::Null),
            },
            None => 0,
        };
        let Some(img) = self.icon_frame(i, si, dir, frame) else { return Ok(Value::Null) };
        if x < 1 || y < 1 || x as u32 > img.width() || y as u32 > img.height() {
            return Ok(Value::Null);
        }
        let Some(p) = img.pixel(x as u32 - 1, img.height() - y as u32) else { return Ok(Value::Null) };
        Ok(match p[3] {
            0 => Value::Null,
            255 => Value::text(&format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2])),
            a => Value::text(&format!("#{:02x}{:02x}{:02x}{:02x}", p[0], p[1], p[2], a)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::parse_color;

    #[test]
    fn colors() {
        assert_eq!(parse_color(b"#ff0000"), Some([255, 0, 0, 255]));
        assert_eq!(parse_color(b"#00ff0080"), Some([0, 255, 0, 128]));
        assert_eq!(parse_color(b"#fff"), Some([255, 255, 255, 255]));
        assert_eq!(parse_color(b"red"), None);
    }
}

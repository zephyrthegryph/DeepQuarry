//! Icon pixels: `/icon` Blend, Insert and GetPixel over decoded frames (the data the game reads back: sizes, states, the
//! blended pixels). An icon's frames are decoded from its PNG sheet on the first pixel operation; decoded sheets are shared
//! per PNG. Results measured on DreamDaemon 516.1687 (host corpus `census_icon_*`). Not implemented (they still raise by
//! name): Shift, Flip, ICON_AND/ICON_OR blending.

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

/// What `atom.color = "text"` stores, and the alpha it sets: a `#rgb`/`#rgba`/`#rrggbb`/`#rrggbbaa` or a colour name (any case)
/// reads back as lowercase `#rrggbb`; white, an unknown name or bad text is null; the alpha digits, when present, set `alpha`
/// (host corpus `color_text_normalised`, `color_names`; client lighting's base is `color = "#000"`).
pub fn color_var_text(t: &[u8]) -> (Option<Value>, Option<u8>) {
    const NAMES: [(&[u8], [u8; 3]); 19] = [
        (b"black", [0, 0, 0]), (b"silver", [0xc0, 0xc0, 0xc0]), (b"gray", [0x80, 0x80, 0x80]), (b"grey", [0x80, 0x80, 0x80]),
        (b"white", [0xff, 0xff, 0xff]), (b"maroon", [0x80, 0, 0]), (b"red", [0xff, 0, 0]), (b"purple", [0x80, 0, 0x80]),
        (b"fuchsia", [0xff, 0, 0xff]), (b"magenta", [0xff, 0, 0xff]), (b"green", [0, 0xc0, 0]), (b"lime", [0, 0xff, 0]),
        (b"olive", [0x80, 0x80, 0]), (b"yellow", [0xff, 0xff, 0]), (b"navy", [0, 0, 0x80]), (b"blue", [0, 0, 0xff]),
        (b"teal", [0, 0x80, 0x80]), (b"aqua", [0, 0xff, 0xff]), (b"cyan", [0, 0xff, 0xff]),
    ];
    let (rgb, alpha) = if t.starts_with(b"#") {
        match parse_color(t) {
            Some(c) => ([c[0], c[1], c[2]], matches!(t.len(), 5 | 9).then_some(c[3])),
            None => return (None, None),
        }
    } else {
        match NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(t)) {
            Some((_, c)) => (*c, None),
            None => return (None, None),
        }
    };
    if rgb == [0xff, 0xff, 0xff] {
        return (None, alpha);
    }
    (Some(Value::text(&format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))), alpha)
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

    /// `icon(file, state, dir, frame)`: icon `i` keeps only frame `frame` (1-based) of each state, as a one-frame state; a state
    /// with fewer frames is dropped (host corpus `animated_icon_ops`: `icon(I, null, null, 2)` is I's second frame alone).
    pub(crate) fn icon_pick_frame(&mut self, i: usize, frame: u32) -> Result<(), String> {
        let f = frame.saturating_sub(1);
        self.icon_pixels(i)?;
        let icon = &mut self.icons[i];
        let px = icon.pixels.take().unwrap_or_default();
        let (mut states, mut pixels) = (Vec::new(), Vec::new());
        for (mut st, frames) in std::mem::take(&mut icon.states).into_iter().zip(px) {
            if f >= st.frames.max(1) {
                continue;
            }
            let dirs = st.directions.max(1);
            pixels.push((0..dirs).filter_map(|d| frames.get((f * dirs + d) as usize).cloned()).collect());
            st.frames = 1;
            st.sheet = None;
            states.push(st);
        }
        icon.states = states;
        icon.pixels = Some(pixels);
        Ok(())
    }

    /// `icon(file, state, dir)`: icon `i` keeps only direction `dir` of each state; a state without that direction is dropped
    /// (`icon(f, s, NORTH)` of a one-direction state has no states: test `icon_state_directions_match_the_icon`).
    pub(crate) fn icon_pick_dir(&mut self, i: usize, dir: i32) -> Result<(), String> {
        let Some(d) = DIR_ORDER.iter().position(|x| *x == dir).map(|p| p as u32) else {
            return Err(format!("icon(): bad dir {dir}"));
        };
        self.icon_pixels(i)?;
        let icon = &mut self.icons[i];
        let px = icon.pixels.take().unwrap_or_default();
        let (mut states, mut pixels) = (Vec::new(), Vec::new());
        for (mut st, frames) in std::mem::take(&mut icon.states).into_iter().zip(px) {
            if d >= st.directions.max(1) {
                continue;
            }
            let dirs = st.directions.max(1);
            pixels.push((0..st.frames.max(1)).filter_map(|f| frames.get((f * dirs + d) as usize).cloned()).collect());
            st.directions = 1;
            st.sheet = None;
            states.push(st);
        }
        icon.states = states;
        icon.pixels = Some(pixels);
        Ok(())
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
            let at = st.sheet.or_else(|| sheet.iter().position(|s| s.name == st.name && s.directions == st.directions && s.frames == st.frames && s.movement == st.movement));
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
                let mut out = self.icons[i].pixels.clone().unwrap_or_default();
                for (si, frames) in out.iter_mut().enumerate() {
                    let mut st = self.icons[i].states[si].clone();
                    // The other icon's state of the same name, else its first.
                    let sj = self.icons[j].states.iter().position(|s| s.name == st.name).unwrap_or(0);
                    // An animated other icon makes this state as long as it: the frames past this state's own repeat its first
                    // (host corpus `animated_blend_frames`: getFlatIcon of an animated state with a still overlay).
                    let src_frames = self.icons[j].states.get(sj).map_or(1, |s| s.frames);
                    let dirs = st.directions.max(1);
                    if src_frames > st.frames && !frames.is_empty() {
                        for _ in st.frames..src_frames {
                            for d in 0..dirs {
                                let first = frames[d.min(frames.len() as u32 - 1) as usize].clone();
                                frames.push(first);
                            }
                        }
                        st.frames = src_frames;
                        self.icons[i].states[si].frames = src_frames;
                    }
                    for (k, f) in frames.iter_mut().enumerate() {
                        let k = k as u32;
                        let (fd, ff) = (k % dirs, k / dirs);
                        if let Some(src) = self.icon_frame(j, sj, DIR_ORDER[fd as usize], ff + 1) {
                            // x, y are 1-based from the bottom-left corner of this frame (an icon built by Insert reads 0 high
                            // while its frames have their own size).
                            let top = f.height() as i32 - (y - 1) - src.height() as i32;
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
            let st = IconState { name, sheet: None, directions: src_state.directions, frames: src_state.frames, movement: moving };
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
                self.icons[i].states.push(IconState { name, sheet: None, directions: 1, frames: 1, movement: moving });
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

    /// `I.SwapColor(old, new)`: args `[I, old, new]`. Every pixel of colour `old` becomes `new` (null: transparent). An `old`
    /// with no alpha matches the colour at any alpha and keeps the pixel's alpha (host corpus `icon_swapcolor`).
    pub fn icon_swap_color(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let color = |v: Option<&Value>| -> Result<Option<([u8; 4], bool)>, String> {
            match v {
                None | Some(Value::Null) => Ok(None),
                Some(Value::Str(t)) => {
                    let c = parse_color(t).ok_or_else(|| format!("icon SwapColor: bad color {:?}", String::from_utf8_lossy(t)))?;
                    Ok(Some((c, matches!(t.len(), 5 | 9))))
                }
                Some(other) => Err(format!("icon SwapColor with a {}", other.kind_name())),
            }
        };
        let Some((old, old_alpha)) = color(args.get(1))? else { return Ok(Value::Null) };
        let new = color(args.get(2))?;
        self.icon_pixels(i)?;
        for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
            for f in frames.iter_mut() {
                f.map_pixels(|p| {
                    let hit = if old_alpha { p == old || (old[3] == 0 && p[3] == 0) } else { p[3] != 0 && p[..3] == old[..3] };
                    if !hit {
                        return p;
                    }
                    match new {
                        None => [0, 0, 0, 0],
                        Some((n, true)) => n,
                        Some((n, false)) => [n[0], n[1], n[2], if old_alpha { 255 } else { p[3] }],
                    }
                });
            }
        }
        Ok(Value::Null)
    }

    /// `I.MapColors(...)`: args `[I, a...]`. A colour matrix: 9 or 12 numbers (rows r, g, b, then the constant row; alpha is
    /// kept), 20 (rows r, g, b, a, constant), or 3 to 5 colours, each a row (`#rrggbb` rows leave alpha alone; any
    /// `#rrggbbaa` row makes the alpha rows count). Each channel is `sum(input * row) + constant * 255`, clamped and rounded
    /// (host corpus `icon_mapcolors_*`).
    pub fn icon_map_colors(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let rest = &args[1.min(args.len())..];
        // m[input][output] for inputs r, g, b, a and the constant row 4.
        let mut m = [[0f32; 4]; 5];
        for (k, row) in m.iter_mut().enumerate().take(4) {
            row[k] = 1.0;
        }
        let nums: Option<Vec<f32>> = rest.iter().map(|v| match v {
            Value::Num(n) => Some(*n),
            Value::Null => Some(0.0),
            _ => None,
        }).collect();
        match nums {
            Some(n) if matches!(n.len(), 9 | 12) => {
                for r in 0..3 {
                    for c in 0..3 {
                        m[r][c] = n[r * 3 + c];
                    }
                }
                if n.len() == 12 {
                    m[4][..3].copy_from_slice(&n[9..12]);
                }
            }
            // 16 numbers (no constant row) raise in DreamDaemon 516 (host corpus `icon_mapcolors_numbers`).
            Some(n) if n.len() == 16 => return Err("list index out of bounds".into()),
            Some(n) if n.len() == 20 => {
                for r in 0..4 {
                    for c in 0..4 {
                        m[r][c] = n[r * 4 + c];
                    }
                }
                m[4].copy_from_slice(&n[16..20]);
            }
            Some(n) => return Err(format!("icon MapColors with {} numbers", n.len())),
            None => {
                let mut rows = Vec::new();
                let mut alpha = false;
                for v in rest {
                    match v {
                        Value::Str(t) => {
                            rows.push(parse_color(t).ok_or_else(|| format!("icon MapColors: bad color {:?}", String::from_utf8_lossy(t)))?);
                            alpha |= matches!(t.len(), 5 | 9);
                        }
                        Value::Null => rows.push([0, 0, 0, 0]),
                        other => return Err(format!("icon MapColors with a {}", other.kind_name())),
                    }
                }
                let f = |c: [u8; 4], a: bool| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, if a { c[3] as f32 / 255.0 } else { 0.0 }];
                let order: &[usize] = match (alpha, rows.len()) {
                    (false, 3) => &[0, 1, 2],
                    (false, 4) => &[0, 1, 2, 4],
                    (true, 4) => &[0, 1, 2, 3],
                    (true, 5) => &[0, 1, 2, 3, 4],
                    (_, n) => return Err(format!("icon MapColors with {n} colours")),
                };
                for (k, &r) in order.iter().enumerate() {
                    let mut row = f(rows[k], alpha);
                    if !alpha && r < 3 {
                        row[3] = 0.0;
                    }
                    m[r] = row;
                }
                if !alpha {
                    m[3] = [0.0, 0.0, 0.0, 1.0];
                }
            }
        }
        self.icon_pixels(i)?;
        for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
            for f in frames.iter_mut() {
                f.map_pixels(|p| {
                    let x = [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32];
                    let mut out = [0u8; 4];
                    for (c, o) in out.iter_mut().enumerate() {
                        let v = x[0] * m[0][c] + x[1] * m[1][c] + x[2] * m[2][c] + x[3] * m[3][c] + 255.0 * m[4][c];
                        *o = v.round().clamp(0.0, 255.0) as u8;
                    }
                    out
                });
            }
        }
        Ok(Value::Null)
    }

    /// `I.SetIntensity(r, g = r, b = r)`: args `[I, r, g, b]`; each colour channel scaled, alpha kept (host corpus
    /// `icon_set_intensity`).
    pub fn icon_set_intensity(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let r = args.get(1).and_then(Value::as_num).unwrap_or(1.0);
        // A missing g or b arrives as -1 (the compiled default) and takes r.
        let g = args.get(2).and_then(Value::as_num).filter(|n| *n >= 0.0).unwrap_or(r);
        let b = args.get(3).and_then(Value::as_num).filter(|n| *n >= 0.0).unwrap_or(r);
        self.icon_pixels(i)?;
        for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
            for f in frames.iter_mut() {
                f.map_pixels(|p| {
                    let k = |c: u8, m: f32| (f32::from(c) * m).round().clamp(0.0, 255.0) as u8;
                    [k(p[0], r), k(p[1], g), k(p[2], b), p[3]]
                });
            }
        }
        Ok(Value::Null)
    }

    /// `icon + x`, `icon - x`, `icon * x` (x a colour or an icon): a new icon, the left one blended with x by ICON_ADD,
    /// ICON_SUBTRACT or ICON_MULTIPLY; `I += x` stores that new icon (host corpus `icon_arithmetic`). None when `a` is not an icon.
    pub(crate) fn icon_operator(&mut self, op: u32, a: &Value, b: &Value) -> Option<Result<Value, String>> {
        use rustydream_bvm::arith::{OP_ADD, OP_MUL, OP_SUB};
        let from_file = matches!(a, Value::Res(_));
        if !from_file {
            let Value::Obj(o) = a else { return None };
            let is_icon = match self.obj(*o).kind {
                Kind::Icon(_) => true,
                Kind::Real => self.types.by_path("/icon").is_some_and(|i| self.is_type(*o, Some(i))),
                _ => false,
            };
            if !is_icon {
                return None;
            }
        }
        let mode = match op {
            OP_ADD => 0.0,
            OP_SUB => 1.0,
            OP_MUL => 2.0,
            _ => return Some(Err("host: this operator on an icon is not implemented".into())),
        };
        Some((|| {
            let copy = self.icon_new(std::slice::from_ref(a))?;
            self.icon_blend(&[copy.clone(), b.clone(), Value::Num(mode)])?;
            // An icon file's result is a new icon resource, not an /icon datum (host corpus `icon_resource_arithmetic`).
            if from_file {
                return Ok(Value::Res(self.icon_resource(&copy)?));
            }
            // The result is an /icon datum holding the new icon, as `icon()` gives (its procs, GetPixel, are called on it).
            let Some(ty) = self.types.by_path("/icon") else { return Ok(copy) };
            let d = self.create_object(ty);
            self.set_named(d, b"icon", copy);
            Ok(Value::Obj(d))
        })())
    }

    /// `I += x` / `I -= x` / `I *= x` on an /icon: blends the left icon itself (the same datum stays in the var; host corpus
    /// `icon_arithmetic`), where `I + x` makes a new icon.
    pub(crate) fn icon_operator_assign(&mut self, op: u32, a: &Value, b: &Value) -> Option<Result<Value, String>> {
        use rustydream_bvm::arith::{OP_ADD, OP_MUL, OP_SUB};
        let Value::Obj(o) = a else { return None };
        let is_icon = match self.obj(*o).kind {
            Kind::Icon(_) => true,
            Kind::Real => self.types.by_path("/icon").is_some_and(|i| self.is_type(*o, Some(i))),
            _ => false,
        };
        if !is_icon {
            return None;
        }
        let mode = match op {
            OP_ADD => 0.0,
            OP_SUB => 1.0,
            OP_MUL => 2.0,
            _ => return None,
        };
        Some(self.icon_blend(&[a.clone(), b.clone(), Value::Num(mode)]).map(|_| a.clone()))
    }

    /// `I.Crop(x1, y1, x2, y2)`: args `[I, x1, y1, x2, y2]`. 1-based, inclusive, from the bottom-left; outside the icon is
    /// transparent, and the icon takes the new size (host corpus `icon_crop_scale`).
    pub fn icon_crop(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let n = |k: usize| args.get(k).and_then(Value::as_num).unwrap_or(1.0) as i64;
        let (x1, y1, x2, y2) = (n(1), n(2), n(3), n(4));
        self.icon_pixels(i)?;
        let h = i64::from(self.icons[i].height);
        let (w2, h2) = ((x2 - x1 + 1).max(0) as u32, (y2 - y1 + 1).max(0) as u32);
        for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
            for f in frames.iter_mut() {
                // Rows run from the top in the image.
                *f = f.crop_byond(x1, h - y2 + 1, x2, h - y1 + 1, IconLimits::default()).map_err(|e| format!("icon Crop: {e}"))?;
            }
        }
        self.icons[i].width = w2;
        self.icons[i].height = h2;
        Ok(Value::Null)
    }

    /// `I.DrawBox(rgb, x1, y1, x2 = x1, y2 = y1)`: args `[I, rgb, x1, y1, x2, y2]`. Every pixel of the box (corners in either
    /// order, clipped to the icon, y from the bottom) of every frame becomes `rgb`; a null `rgb` clears it (host corpus
    /// `icon_draw_box`).
    pub fn icon_draw_box(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let color = match args.get(1) {
            None | Some(Value::Null) => [0, 0, 0, 0],
            Some(Value::Str(t)) => parse_color(t).ok_or_else(|| format!("icon DrawBox: bad color {:?}", String::from_utf8_lossy(t)))?,
            Some(other) => return Err(format!("icon DrawBox with a {} colour", other.kind_name())),
        };
        // An argument left out arrives as null.
        let n = |k: usize| args.get(k).filter(|v| !matches!(v, Value::Null)).and_then(Value::as_num).map(|v| v as i64);
        let x1 = n(2).unwrap_or(1);
        let y1 = n(3).unwrap_or(1);
        let x2 = n(4).unwrap_or(x1);
        let y2 = n(5).unwrap_or(y1);
        self.icon_pixels(i)?;
        let (w, h) = (i64::from(self.icons[i].width), i64::from(self.icons[i].height));
        let (lx, hx) = (x1.min(x2).max(1), x1.max(x2).min(w));
        let (ly, hy) = (y1.min(y2).max(1), y1.max(y2).min(h));
        if lx > hx || ly > hy {
            return Ok(Value::Null);
        }
        for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
            for f in frames.iter_mut() {
                // Rows run from the top in the image.
                f.draw_box(color, (lx - 1) as u32, (h - hy) as u32, (hx - lx + 1) as u32, (hy - ly + 1) as u32);
            }
        }
        Ok(Value::Null)
    }

    /// `I.Scale(width, height)`: args `[I, width, height]`. Nearest-neighbour (DreamDaemon's filter is not measured beyond
    /// whole-pixel sizes; host corpus `icon_crop_scale`).
    pub fn icon_scale(&mut self, args: &[Value]) -> Result<Value, String> {
        let i = self.icon_index(args.first().unwrap_or(&Value::Null))?;
        let w = args.get(1).and_then(Value::as_num).unwrap_or(0.0).max(0.0) as u32;
        let h = args.get(2).and_then(Value::as_num).unwrap_or(w as f32).max(0.0) as u32;
        self.icon_pixels(i)?;
        if self.icons[i].width == w && self.icons[i].height == h {
            return Ok(Value::Null);
        }
        for frames in self.icons[i].pixels.as_mut().into_iter().flatten() {
            for f in frames.iter_mut() {
                *f = f.scale_nearest(w, h, IconLimits::default()).map_err(|e| format!("icon Scale: {e}"))?;
            }
        }
        self.icons[i].width = w;
        self.icons[i].height = h;
        Ok(Value::Null)
    }

    /// `turn(icon, angle)`: a new icon turned clockwise by a multiple of 90 degrees (the holomap's minimap directions).
    /// Other angles raise (DreamDaemon rotates and resamples; not measured).
    pub(crate) fn icon_turn(&mut self, v: &Value, angle: f32) -> Result<Value, String> {
        let i = self.icon_index(v)?;
        let quarter = (angle / 90.0).round();
        if (angle - quarter * 90.0).abs() > f32::EPSILON {
            return Err(format!("turn() of an icon by {angle} degrees (not a multiple of 90) is not implemented"));
        }
        self.icon_pixels(i)?;
        let mut d = self.icons[i].clone();
        let turn = match (quarter as i32).rem_euclid(4) {
            0 => None,
            1 => Some(rustydream_resources::icon::QuarterTurn::Clockwise),
            2 => Some(rustydream_resources::icon::QuarterTurn::Half),
            _ => Some(rustydream_resources::icon::QuarterTurn::CounterClockwise),
        };
        if let Some(t) = turn {
            for frames in d.pixels.as_mut().into_iter().flatten() {
                for f in frames.iter_mut() {
                    *f = f.turn(t, IconLimits::default()).map_err(|e| format!("icon turn: {e}"))?;
                }
            }
            if t != rustydream_resources::icon::QuarterTurn::Half {
                std::mem::swap(&mut d.width, &mut d.height);
            }
        }
        self.icons.push(d);
        let id = self.icons.len() - 1;
        Ok(Value::Obj(self.push_obj(Kind::Icon(id))))
    }

    /// The icon as a DMI file: every state's images on one sheet (frame-major per state, as the DMI order is), with the
    /// state list in its Description (`fcopy_rsc(icon)` then `fcopy()` to a path: `human_dirs_mask`).
    pub(crate) fn icon_dmi_bytes(&mut self, i: usize) -> Result<Vec<u8>, String> {
        self.icon_pixels(i)?;
        let (w, h) = (self.icons[i].width.max(1), self.icons[i].height.max(1));
        let states = self.icons[i].states.clone();
        let px = self.icons[i].pixels.clone().unwrap_or_default();
        let cells: Vec<&IconImage> = px.iter().flatten().collect();
        let n = cells.len().max(1) as u32;
        let columns = (f64::from(n).sqrt().ceil() as u32).max(1);
        let rows = n.div_ceil(columns);
        let mut sheet = blank(w * columns, h * rows);
        for (k, img) in cells.iter().enumerate() {
            let k = k as u32;
            sheet.insert(img, ((k % columns) * w) as i32, ((k / columns) * h) as i32);
        }
        let mut desc = format!("# BEGIN DMI\nversion = 4.0\n\twidth = {w}\n\theight = {h}\n");
        for st in &states {
            desc.push_str(&format!("state = \"{}\"\n\tdirs = {}\n\tframes = {}\n", st.name, st.directions.max(1), st.frames.max(1)));
            if st.movement {
                desc.push_str("\tmovement = 1\n");
            }
        }
        desc.push_str("# END DMI\n");
        let meta = rustydream_resources::runtime::DmiMetadata {
            raw_description: desc,
            version: Some("4.0".into()),
            width: Some(w),
            height: Some(h),
            states: Vec::new(),
            unknown: Default::default(),
        };
        let icon = rustydream_resources::icon::DecodedIcon { image: sheet, source_dmi: Some(meta) };
        rustydream_resources::icon::encode_decoded_icon(&icon, IconLimits::default()).map_err(|e| format!("icon to DMI: {e}"))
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
        // A frame past the state's last reads null (host corpus `animated_blend_frames`).
        if self.icons[i].states.get(si).is_some_and(|st| frame > st.frames.max(1)) {
            return Ok(Value::Null);
        }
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

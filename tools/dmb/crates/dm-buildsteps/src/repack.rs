//! `tools/icon_repack/repack.py` (with `tools/dmi`'s `Dmi.to_file`), natively: a `.png` sprite sheet and its `.dmi.toml` into the
//! `.dmi` bytes. Pixels and the DMI description text are those of the Python repack (`tools/build/native_steps_parity.py` and
//! `tools/icon_repack/compare_outputs.py` decode both and compare); the container bytes are [`crate::png::encode_dmi`]'s canonical ones.
//!
//! What the Python does, step by step, reproduced here: cells are cut from the source sheet left to right, top to bottom, `cols`
//! per row, frame-major then dir (`for frame: for dir:`), a cell past the sheet's edge reading transparent black (Pillow's crop);
//! the output sheet is `ceil(sqrt(n))` cells wide and `ceil(n / that)` high, cells pasted in the same order on transparent black;
//! a state's delays are the TOML's padded with its last value (or `[1]`) to the frame count, and only when it has more than one
//! frame; hotspots fill from their frame to the end (a later run overriding), emitted as runs.

use crate::png::{self, Rgba};

/// Python's `str()` of a TOML number as `",".join(map(str, delays))` prints it.
fn py_num(v: &toml::Value) -> Result<String, String> {
    match v {
        toml::Value::Integer(i) => Ok(i.to_string()),
        toml::Value::Float(f) => Ok(py_float(*f)),
        other => Err(format!("delay {other} is not a number")),
    }
}

/// `repr(float)`: the shortest round-trip digits (Rust's `{:?}` finds the same ones), Python's exponent form (`1e-05`, `1e+16`).
pub fn py_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let s = format!("{f:?}");
    let Some((mant, exp)) = s.split_once('e') else { return s };
    let exp: i32 = exp.parse().unwrap_or(0);
    let mant = mant.strip_suffix(".0").unwrap_or(mant);
    format!("{mant}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
}

fn int(v: Option<&toml::Value>, default: i64, what: &str) -> Result<i64, String> {
    match v {
        None => Ok(default),
        Some(toml::Value::Integer(i)) => Ok(*i),
        Some(toml::Value::Float(f)) => Ok(f.trunc() as i64), // int(float)
        Some(toml::Value::Boolean(b)) => Ok(*b as i64),
        Some(other) => Err(format!("{what} = {other} is not an integer")),
    }
}

fn boolean(v: Option<&toml::Value>, what: &str) -> Result<bool, String> {
    match v {
        None => Ok(false),
        Some(toml::Value::Boolean(b)) => Ok(*b),
        Some(toml::Value::Integer(i)) => Ok(*i != 0),
        Some(toml::Value::Float(f)) => Ok(*f != 0.0),
        Some(toml::Value::String(s)) => Ok(!s.is_empty()),
        Some(other) => Err(format!("{what} = {other} is not a boolean")),
    }
}

fn escape(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The `.dmi` bytes for a `.dmi.toml` text and its `.png` bytes.
pub fn repack(toml_text: &str, png_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let data: toml::Table = toml_text.parse().map_err(|e| format!("TOML: {e}"))?;
    let need = |k: &str| int(Some(data.get(k).ok_or_else(|| format!("TOML has no `{k}`"))?), 0, k);
    let (width, height, cols) = (need("width")?, need("height")?, need("cols")?);
    if width <= 0 || height <= 0 || cols <= 0 {
        return Err(format!("bad geometry width {width} height {height} cols {cols}"));
    }
    let (w, h, cols) = (width as usize, height as usize, cols as usize);
    let states: Vec<toml::Table> = match data.get("state") {
        None => Vec::new(),
        Some(toml::Value::Array(a)) => a.iter().map(|s| s.as_table().cloned().ok_or("a [[state]] is not a table".to_string())).collect::<Result<_, _>>()?,
        Some(_) => return Err("`state` is not an array of tables".into()),
    };
    let sheet = png::decode_rgba(png_bytes)?;
    let (sw, sh) = (sheet.width as usize, sheet.height as usize);

    let mut comment = format!("# BEGIN DMI\nversion = 4.0\n\twidth = {width}\n\theight = {height}\n");
    let mut cells: Vec<usize> = Vec::new(); // source cell index of each output cell, in order
    let mut i = 0usize;
    for st in &states {
        let name = match st.get("name") {
            Some(toml::Value::String(s)) => s.clone(),
            _ => return Err("a state has no string `name`".into()),
        };
        let loop_ = int(st.get("loop"), 0, "loop")?;
        let rewind = boolean(st.get("rewind"), "rewind")?;
        let movement = boolean(st.get("movement"), "movement")?;
        let dirs = int(st.get("dirs"), 1, "dirs")?;
        let frames = int(Some(st.get("frames").ok_or_else(|| format!("state {name:?} has no `frames`"))?), 0, "frames")?;
        if dirs <= 0 {
            return Err(format!("state {name:?}: dirs = {dirs}"));
        }
        let frames_n = frames.max(0) as usize;
        let delays: Vec<String> = if frames > 1 {
            let given: Vec<String> = match st.get("delays") {
                None => Vec::new(),
                Some(toml::Value::Array(a)) => a.iter().map(py_num).collect::<Result<_, _>>()?,
                Some(other) => return Err(format!("state {name:?}: delays = {other}")),
            };
            let mut d = if given.is_empty() { vec!["1".to_string()] } else { given };
            while d.len() < frames_n {
                d.push(d.last().unwrap().clone());
            }
            d.truncate(frames_n);
            d
        } else {
            Vec::new()
        };
        let ncells = frames_n * dirs as usize;
        cells.extend(i..i + ncells);
        i += ncells;
        let framecount = ncells / dirs as usize;
        // Hotspots: State.hotspot(first_frame, x, y) fills hotspots[first_frame..framecount] (a Python list: a negative index counts
        // from the end; below -len it raises).
        let mut hotspots: Option<Vec<Option<(i64, i64)>>> = None;
        if let Some(hs) = st.get("hotspots").filter(|v| !matches!(v, toml::Value::Array(a) if a.is_empty())).or_else(|| st.get("hotspot")) {
            let entries: Vec<&toml::Value> = match hs {
                toml::Value::Array(a) => a.iter().collect(),
                one => vec![one],
            };
            for e in entries {
                let t = e.as_table().ok_or_else(|| format!("state {name:?}: a hotspot is not a table"))?;
                let get = |k: &str| int(Some(t.get(k).ok_or_else(|| format!("state {name:?}: hotspot without `{k}`"))?), 0, k);
                let (first, x, y) = (get("frame")? - 1, get("x")?, get("y")?);
                let list = hotspots.get_or_insert_with(|| vec![None; framecount]);
                let len = list.len() as i64;
                let mut k = first;
                while k < len {
                    let idx = if k < 0 { k + len } else { k };
                    if idx < 0 {
                        return Err(format!("state {name:?}: hotspot frame {} out of range", first + 1));
                    }
                    list[idx as usize] = Some((x, y));
                    k += 1;
                }
            }
        }
        comment.push_str(&format!("state = {}\n\tdirs = {dirs}\n\tframes = {framecount}\n", escape(&name)));
        if framecount > 1 && !delays.is_empty() {
            comment.push_str(&format!("\tdelay = {}\n", delays.join(",")));
        }
        if loop_ != 0 {
            comment.push_str(&format!("\tloop = {loop_}\n"));
        }
        if rewind {
            comment.push_str("\trewind = 1\n");
        }
        if movement {
            comment.push_str("\tmovement = 1\n");
        }
        if let Some(list) = hotspots.filter(|l| l.iter().any(Option::is_some)) {
            let mut current: Option<(i64, i64)> = None;
            for (k, v) in list.iter().enumerate() {
                if *v != current {
                    let (x, y) = v.ok_or_else(|| format!("state {name:?}: a hotspot run ends in no hotspot"))?;
                    comment.push_str(&format!("\thotspot = {x},{y},{}\n", k + 1));
                    current = *v;
                }
            }
        }
    }
    comment.push_str("# END DMI");

    let n = cells.len();
    if n == 0 {
        return Err("no frames (the Python repack divides by zero here)".into());
    }
    let across = (n as f64).sqrt().ceil() as usize;
    let down = n.div_ceil(across);
    let (ow, oh) = (across * w, down * h);
    let mut out = vec![0u8; ow * oh * 4];
    for (k, &src) in cells.iter().enumerate() {
        let (sx, sy) = ((src % cols) * w, (src / cols) * h);
        let (dx, dy) = ((k % across) * w, (k / across) * h);
        for row in 0..h {
            let y = sy + row;
            if y >= sh || sx >= sw {
                continue;
            }
            let run = w.min(sw - sx);
            let s = (y * sw + sx) * 4;
            let d = ((dy + row) * ow + dx) * 4;
            out[d..d + run * 4].copy_from_slice(&sheet.pixels[s..s + run * 4]);
        }
    }
    Ok(png::encode_dmi(&Rgba { width: ow as u32, height: oh as u32, pixels: out }, &comment))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_float_repr() {
        for (f, want) in [(0.5, "0.5"), (1.0, "1.0"), (0.1, "0.1"), (1e-5, "1e-05"), (1e16, "1e+16"), (1.5e16, "1.5e+16"), (12.25, "12.25")] {
            assert_eq!(py_float(f), want);
        }
    }
}

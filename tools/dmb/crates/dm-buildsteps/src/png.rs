//! The PNG reading and writing the icon repack needs, with one pinned encoder so a generated `.dmi` is the same bytes on every
//! machine: Pillow's output changed with its zlib (zlib-ng in Pillow 12 writes a different deflate stream at the same level) and
//! with its IDAT chunk size, so worktrees generated months apart kept different bytes for identical icons.
//!
//! * [`decode_rgba`]: 8-bit, non-interlaced PNG of any colour type, converted to RGBA the way Pillow's `convert("RGBA")` does
//!   (grey replicated, palette looked up, `tRNS` applied, otherwise opaque). Every icon source is 8-bit RGBA today; anything else
//!   (16-bit, sub-byte depths, Adam7) is refused with a message rather than guessed.
//! * [`encode_dmi`]: the canonical container: signature, `IHDR` (8-bit RGBA, no interlace), one `zTXt` (or `iTXt` when the text
//!   is not Latin-1, as Pillow chooses) holding the DMI description, ONE `IDAT`, `IEND`. Rows are filtered per row by the minimum
//!   sum of absolute signed bytes over the five PNG filters (ties to the lowest filter number), and every zlib stream is
//!   miniz_oxide at [`LEVEL`] (version pinned by Cargo.lock; [`GENERATOR`] names both, so a change regenerates every output once).
//! * [`validate`]: the cheap integrity check for an output: signature, every chunk's length and CRC, IHDR first, an IDAT, IEND last
//!   and nothing after it. A torn write (a page of zeros) or an all-zero file fails it.

/// Names the encoder and its settings. Stored in `<output>/.icons-record.json`; a different value regenerates every output.
pub const GENERATOR: &str = "dq-icons-native/1 miniz_oxide-0.9 level-9 minsum-filter single-idat";
pub const LEVEL: u8 = 9;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

struct Chunk<'a> {
    kind: [u8; 4],
    data: &'a [u8],
}

/// The chunks up to IEND, every CRC checked. `strict`: nothing may follow IEND (an output); a source may carry trailing bytes, which
/// Pillow ignores too.
fn chunks(bytes: &[u8], strict: bool) -> Result<Vec<Chunk<'_>>, String> {
    if bytes.len() < 8 || bytes[..8] != SIGNATURE {
        return Err("not a PNG (bad signature)".into());
    }
    let mut out = Vec::new();
    let mut i = 8usize;
    while i < bytes.len() {
        if bytes.len() - i < 12 {
            return Err(format!("truncated chunk header at byte {i}"));
        }
        let len = u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        if len > 0x7fff_ffff || bytes.len() - i - 12 < len {
            return Err(format!("chunk at byte {i} runs past the end of the file"));
        }
        let kind: [u8; 4] = bytes[i + 4..i + 8].try_into().unwrap();
        let body = &bytes[i + 4..i + 8 + len];
        let crc = u32::from_be_bytes(bytes[i + 8 + len..i + 12 + len].try_into().unwrap());
        if crc32fast::hash(body) != crc {
            return Err(format!("chunk {} at byte {i}: CRC mismatch", String::from_utf8_lossy(&kind)));
        }
        out.push(Chunk { kind, data: &bytes[i + 8..i + 8 + len] });
        i += 12 + len;
        if &kind == b"IEND" {
            break;
        }
    }
    if strict && i != bytes.len() {
        return Err(format!("{} bytes after IEND", bytes.len() - i));
    }
    Ok(out)
}

/// The integrity check for a generated output (see the module comment). Reads no pixel data.
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    let cs = chunks(bytes, true)?;
    if cs.first().map(|c| &c.kind) != Some(b"IHDR") || cs[0].data.len() != 13 {
        return Err("first chunk is not IHDR".into());
    }
    if cs.last().map(|c| &c.kind) != Some(b"IEND") {
        return Err("no IEND".into());
    }
    if !cs.iter().any(|c| &c.kind == b"IDAT") {
        return Err("no IDAT".into());
    }
    Ok(())
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

pub fn decode_rgba(bytes: &[u8]) -> Result<Rgba, String> {
    let cs = chunks(bytes, false)?;
    let ihdr = cs.first().filter(|c| &c.kind == b"IHDR" && c.data.len() == 13).ok_or("first chunk is not IHDR")?.data;
    let width = u32::from_be_bytes(ihdr[0..4].try_into().unwrap());
    let height = u32::from_be_bytes(ihdr[4..8].try_into().unwrap());
    let (depth, colour, interlace) = (ihdr[8], ihdr[9], ihdr[12]);
    if depth != 8 || interlace != 0 {
        return Err(format!("unsupported PNG: bit depth {depth}, interlace {interlace} (re-save the source as 8-bit, non-interlaced)"));
    }
    let channels: usize = match colour {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(format!("unsupported PNG colour type {colour}")),
    };
    let mut palette: &[u8] = &[];
    let mut trns: &[u8] = &[];
    let mut idat = Vec::new();
    for c in &cs {
        match &c.kind {
            b"PLTE" => palette = c.data,
            b"tRNS" => trns = c.data,
            b"IDAT" => idat.extend_from_slice(c.data),
            _ => {}
        }
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).map_err(|e| format!("IDAT does not inflate: {e:?}"))?;
    let (w, h) = (width as usize, height as usize);
    let stride = w * channels;
    if raw.len() < h * (stride + 1) {
        return Err(format!("IDAT holds {} bytes, {} expected", raw.len(), h * (stride + 1)));
    }
    let mut data = vec![0u8; h * stride];
    for y in 0..h {
        let filter = raw[y * (stride + 1)];
        let src = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let (done, rest) = data.split_at_mut(y * stride);
        let prev = if y > 0 { &done[(y - 1) * stride..] } else { &[][..] };
        let cur = &mut rest[..stride];
        for x in 0..stride {
            let a = if x >= channels { cur[x - channels] } else { 0 };
            let b = if y > 0 { prev[x] } else { 0 };
            let c = if y > 0 && x >= channels { prev[x - channels] } else { 0 };
            cur[x] = src[x].wrapping_add(match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => paeth(a, b, c),
                f => return Err(format!("row {y}: unknown filter type {f}")),
            });
        }
    }
    let pixels = match colour {
        6 => data,
        _ => {
            let mut out = Vec::with_capacity(w * h * 4);
            let key16 = |i: usize| trns.get(i..i + 2).map(|b| b[1]); // 8-bit image: the low byte of each 16-bit tRNS sample
            for px in data.chunks_exact(channels) {
                match colour {
                    0 => {
                        let a = if key16(0) == Some(px[0]) && trns.len() >= 2 { 0 } else { 255 };
                        out.extend_from_slice(&[px[0], px[0], px[0], a]);
                    }
                    2 => {
                        let opaque = !(trns.len() >= 6 && key16(0) == Some(px[0]) && key16(2) == Some(px[1]) && key16(4) == Some(px[2]));
                        out.extend_from_slice(&[px[0], px[1], px[2], if opaque { 255 } else { 0 }]);
                    }
                    3 => {
                        let i = px[0] as usize;
                        let rgb = palette.get(i * 3..i * 3 + 3).unwrap_or(&[0, 0, 0]);
                        out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], trns.get(i).copied().unwrap_or(255)]);
                    }
                    _ => out.extend_from_slice(&[px[0], px[0], px[0], px[1]]),
                }
            }
            out
        }
    };
    Ok(Rgba { width, height, pixels })
}

fn put_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32fast::hash(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn filter_rows(img: &Rgba) -> Vec<u8> {
    let stride = img.width as usize * 4;
    let h = img.height as usize;
    let mut out = Vec::with_capacity(h * (stride + 1));
    let mut cand: [Vec<u8>; 5] = std::array::from_fn(|_| vec![0u8; stride]);
    let zero = vec![0u8; stride];
    for y in 0..h {
        let cur = &img.pixels[y * stride..(y + 1) * stride];
        let prev = if y > 0 { &img.pixels[(y - 1) * stride..y * stride] } else { &zero[..] };
        for x in 0..stride {
            let a = if x >= 4 { cur[x - 4] } else { 0 };
            let b = prev[x];
            let c = if x >= 4 { prev[x - 4] } else { 0 };
            let v = cur[x];
            cand[0][x] = v;
            cand[1][x] = v.wrapping_sub(a);
            cand[2][x] = v.wrapping_sub(b);
            cand[3][x] = v.wrapping_sub(((a as u16 + b as u16) / 2) as u8);
            cand[4][x] = v.wrapping_sub(paeth(a, b, c));
        }
        let mut best = 0usize;
        let mut best_sum = u64::MAX;
        for (f, row) in cand.iter().enumerate() {
            let sum: u64 = row.iter().map(|&b| (b as i8).unsigned_abs() as u64).sum();
            if sum < best_sum {
                best = f;
                best_sum = sum;
            }
        }
        out.push(best as u8);
        out.extend_from_slice(&cand[best]);
    }
    out
}

/// The canonical `.dmi` bytes for an RGBA sheet and its DMI description text.
pub fn encode_dmi(img: &Rgba, description: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&img.width.to_be_bytes());
    ihdr.extend_from_slice(&img.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    put_chunk(&mut out, b"IHDR", &ihdr);
    // Pillow's add_text(zip=True): zTXt when the text is Latin-1, else a compressed iTXt (UTF-8).
    let latin1: Option<Vec<u8>> = description.chars().map(|c| u8::try_from(c as u32).ok()).collect();
    let mut text = b"Description\0".to_vec();
    match latin1 {
        Some(bytes) => {
            text.push(0);
            text.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(&bytes, LEVEL));
            put_chunk(&mut out, b"zTXt", &text);
        }
        None => {
            text.extend_from_slice(&[1, 0, 0, 0]); // compressed, method 0, empty language tag, empty translated keyword
            text.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(description.as_bytes(), LEVEL));
            put_chunk(&mut out, b"iTXt", &text);
        }
    }
    let idat = miniz_oxide::deflate::compress_to_vec_zlib(&filter_rows(img), LEVEL);
    put_chunk(&mut out, b"IDAT", &idat);
    put_chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_validate() {
        let pixels: Vec<u8> = (0..(7 * 5 * 4)).map(|i| (i * 37 % 251) as u8).collect();
        let img = Rgba { width: 7, height: 5, pixels: pixels.clone() };
        let bytes = encode_dmi(&img, "# BEGIN DMI\nversion = 4.0\n# END DMI");
        assert!(validate(&bytes).is_ok());
        assert_eq!(bytes, encode_dmi(&img, "# BEGIN DMI\nversion = 4.0\n# END DMI"), "two encodes, same bytes");
        let back = decode_rgba(&bytes).unwrap();
        assert_eq!((back.width, back.height), (7, 5));
        assert_eq!(back.pixels, pixels);
        let mut torn = bytes.clone();
        let mid = torn.len() / 2;
        torn[mid..mid + 8].fill(0);
        assert!(validate(&torn).is_err(), "a zero hole fails the CRC");
        assert!(validate(&vec![0u8; bytes.len()]).is_err(), "an all-zero file fails");
        assert!(validate(&bytes[..bytes.len() - 1]).is_err(), "a truncated file fails");
    }
}

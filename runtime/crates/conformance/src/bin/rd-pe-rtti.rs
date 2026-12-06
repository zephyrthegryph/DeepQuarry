//! Read-only MSVC x86 PE RTTI/vftable scanner for pinned protocol research.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Parser;

#[derive(Parser)]
struct Args {
    image: PathBuf,
    #[arg(required = true)]
    class: Vec<String>,
    #[arg(long, default_value_t = 96)]
    slots: usize,
    /// Annotate every vftable slot whose target equals this virtual address.
    #[arg(long, value_parser = parse_u32)]
    target_va: Vec<u32>,
    /// Always print these slot indices (useful when comparing a base and derived table).
    #[arg(long)]
    inspect_slot: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Section {
    rva: u32,
    virtual_size: u32,
    raw: u32,
    raw_size: u32,
    executable: bool,
}

struct Pe {
    bytes: Vec<u8>,
    base: u32,
    sections: Vec<Section>,
}

impl Pe {
    fn parse(bytes: Vec<u8>) -> Result<Self> {
        if bytes.get(..2) != Some(b"MZ") {
            bail!("not an MZ image")
        }
        let nt = u32_at(&bytes, 0x3c)? as usize;
        if bytes.get(nt..nt + 4) != Some(b"PE\0\0") {
            bail!("missing PE signature")
        }
        let section_count = u16_at(&bytes, nt + 6)? as usize;
        let optional_size = u16_at(&bytes, nt + 20)? as usize;
        let optional = nt + 24;
        if u16_at(&bytes, optional)? != 0x10b {
            bail!("only PE32 is supported")
        }
        let base = u32_at(&bytes, optional + 28)?;
        let table = optional + optional_size;
        let mut sections = Vec::with_capacity(section_count);
        for index in 0..section_count {
            let at = table + index * 40;
            sections.push(Section {
                virtual_size: u32_at(&bytes, at + 8)?,
                rva: u32_at(&bytes, at + 12)?,
                raw_size: u32_at(&bytes, at + 16)?,
                raw: u32_at(&bytes, at + 20)?,
                executable: u32_at(&bytes, at + 36)? & 0x2000_0000 != 0,
            });
        }
        Ok(Self {
            bytes,
            base,
            sections,
        })
    }
    fn rva_to_offset(&self, rva: u32) -> Option<usize> {
        self.sections.iter().find_map(|s| {
            let span = s.virtual_size.max(s.raw_size);
            (rva >= s.rva && rva < s.rva.checked_add(span)?).then(|| (s.raw + rva - s.rva) as usize)
        })
    }
    fn offset_to_rva(&self, offset: usize) -> Option<u32> {
        let offset = u32::try_from(offset).ok()?;
        self.sections.iter().find_map(|s| {
            (offset >= s.raw && offset < s.raw + s.raw_size).then(|| s.rva + offset - s.raw)
        })
    }
    fn va_to_offset(&self, va: u32) -> Option<usize> {
        self.rva_to_offset(va.checked_sub(self.base)?)
    }
    fn is_code_va(&self, va: u32) -> bool {
        let Some(rva) = va.checked_sub(self.base) else {
            return false;
        };
        self.sections
            .iter()
            .any(|s| s.executable && rva >= s.rva && rva < s.rva + s.virtual_size.max(s.raw_size))
    }
    fn refs(&self, value: u32) -> Vec<usize> {
        let needle = value.to_le_bytes();
        self.bytes
            .windows(4)
            .enumerate()
            .filter_map(|(i, w)| (w == needle).then_some(i))
            .collect()
    }
    fn va_of_offset(&self, offset: usize) -> Option<u32> {
        Some(self.base + self.offset_to_rva(offset)?)
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let bytes =
        std::fs::read(&args.image).with_context(|| format!("read {}", args.image.display()))?;
    let pe = Pe::parse(bytes)?;
    println!("image={} base=0x{:08x}", args.image.display(), pe.base);
    for class in &args.class {
        scan_class(&pe, class, args.slots, &args.target_va, &args.inspect_slot)?;
    }
    Ok(())
}

fn scan_class(
    pe: &Pe,
    class: &str,
    max_slots: usize,
    target_vas: &[u32],
    inspect_slots: &[usize],
) -> Result<()> {
    let decorated = format!(".?AV{class}@@\0");
    let names: Vec<_> = pe
        .bytes
        .windows(decorated.len())
        .enumerate()
        .filter_map(|(i, w)| (w == decorated.as_bytes()).then_some(i))
        .collect();
    if names.is_empty() {
        bail!("RTTI name not found: {class}")
    }
    for name_offset in names {
        let td_offset = name_offset
            .checked_sub(8)
            .context("invalid type descriptor")?;
        let td_va = pe
            .va_of_offset(td_offset)
            .context("type descriptor outside sections")?;
        println!("class={class} type_descriptor=0x{td_va:08x} file=0x{td_offset:x}");
        let bcds: Vec<_> = pe
            .refs(td_va)
            .into_iter()
            .filter(|&at| at + 28 <= pe.bytes.len())
            .collect();
        for bcd in bcds {
            let bcd_va = pe.va_of_offset(bcd).unwrap_or(0);
            let mdisp = u32_at(&pe.bytes, bcd + 8)? as i32;
            println!("  base_descriptor=0x{bcd_va:08x} mdisp={mdisp}");
            for chd in find_hierarchies_containing(pe, bcd_va) {
                let chd_va = pe.va_of_offset(chd).unwrap_or(0);
                println!("    hierarchy=0x{chd_va:08x}");
                for col in find_cols_for_hierarchy(pe, chd_va) {
                    let col_va = pe.va_of_offset(col).unwrap_or(0);
                    let complete_offset = u32_at(&pe.bytes, col + 4)?;
                    let owner_td = u32_at(&pe.bytes, col + 12)?;
                    println!(
                        "      col=0x{col_va:08x} object_offset=0x{complete_offset:x} owner_td=0x{owner_td:08x}"
                    );
                    for reference in pe.refs(col_va) {
                        let table = reference + 4;
                        let Some(table_va) = pe.va_of_offset(table) else {
                            continue;
                        };
                        let first = u32_at(&pe.bytes, table).unwrap_or(0);
                        if !pe.is_code_va(first) {
                            continue;
                        }
                        println!("        vftable=0x{table_va:08x} file=0x{table:x}");
                        for slot in 0..max_slots {
                            let Some(at) = table.checked_add(slot * 4) else {
                                break;
                            };
                            let Ok(target) = u32_at(&pe.bytes, at) else {
                                break;
                            };
                            if !pe.is_code_va(target) {
                                break;
                            }
                            let matched = target_vas.contains(&target);
                            let inspected = inspect_slots.contains(&slot);
                            if target_vas.is_empty() || matched || inspected {
                                let marker = if matched { " match=target-va" } else { "" };
                                println!(
                                    "          slot={slot:02} target=0x{target:08x} xrefs={}{}",
                                    pe.refs(target).len(),
                                    marker
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn parse_u32(text: &str) -> std::result::Result<u32, String> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).map_err(|error| error.to_string())
    } else {
        text.parse::<u32>().map_err(|error| error.to_string())
    }
}

fn find_hierarchies_containing(pe: &Pe, bcd_va: u32) -> Vec<usize> {
    let mut output = Vec::new();
    for section in &pe.sections {
        let start = section.raw as usize;
        let end = start
            .saturating_add(section.raw_size as usize)
            .min(pe.bytes.len());
        for at in (start..end.saturating_sub(16)).step_by(4) {
            if u32_at(&pe.bytes, at).ok() != Some(0) {
                continue;
            }
            let count = u32_at(&pe.bytes, at + 8).unwrap_or(0);
            if count == 0 || count > 256 {
                continue;
            }
            let array_va = u32_at(&pe.bytes, at + 12).unwrap_or(0);
            let Some(array) = pe.va_to_offset(array_va) else {
                continue;
            };
            if (0..count as usize).any(|i| u32_at(&pe.bytes, array + i * 4).ok() == Some(bcd_va)) {
                output.push(at);
            }
        }
    }
    output
}

fn find_cols_for_hierarchy(pe: &Pe, chd_va: u32) -> Vec<usize> {
    pe.refs(chd_va)
        .into_iter()
        .filter_map(|reference| {
            let col = reference.checked_sub(16)?;
            let owner = u32_at(&pe.bytes, col + 12).ok()?;
            let owner_offset = pe.va_to_offset(owner)?;
            let valid_owner = pe.bytes.get(owner_offset + 8..owner_offset + 12) == Some(b".?AV");
            (u32_at(&pe.bytes, col).ok() == Some(0)
                && u32_at(&pe.bytes, col + 16).ok() == Some(chd_va)
                && valid_owner)
                .then_some(col)
        })
        .collect()
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        bytes.get(at..at + 2).context("truncated PE")?.try_into()?,
    ))
}
fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        bytes.get(at..at + 4).context("truncated PE")?.try_into()?,
    ))
}

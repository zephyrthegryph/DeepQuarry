//! `coverage <opcode_histogram.md>`: share of the game's instructions the
//! interpreter runs, and the missing opcodes by frequency.
use rustydream_bvm::{route, Route};

fn main() {
    let path = std::env::args().nth(1).expect("usage: coverage <opcode_histogram.md>");
    let text = std::fs::read_to_string(path).unwrap();
    let (mut total, mut core, mut host) = (0u64, 0u64, 0u64);
    let (mut distinct, mut dcore, mut dhost) = (0, 0, 0);
    let mut missing = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() < 5 {
            continue;
        }
        let (Ok(count), Some(op)) = (cells[1].parse::<u64>(), cells[2].strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok())) else { continue };
        total += count;
        distinct += 1;
        match route(op) {
            Route::Core => {
                core += count;
                dcore += 1;
            }
            Route::Host => {
                host += count;
                dhost += 1;
            }
            Route::Missing => missing.push((count, op, cells[3].to_string())),
        }
    }
    let pct = |n: u64| 100.0 * n as f64 / total as f64;
    println!("instructions {total}: core {core} ({:.2}%), host-routed {host} ({:.2}%), missing {} ({:.3}%)", pct(core), pct(host), total - core - host, pct(total - core - host));
    println!("distinct opcodes {distinct}: core {dcore}, host-routed {dhost}, missing {}", missing.len());
    for (c, op, name) in missing {
        println!("{c} {op:#x} {name}");
    }
}

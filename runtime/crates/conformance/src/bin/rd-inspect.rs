use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use rustydream_conformance::{Capture, Direction, split_516_stream};

#[derive(Debug, Parser)]
#[command(about = "Inspect BYOND 516.1687 capture envelopes")]
struct Args {
    capture: PathBuf,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let input =
        std::fs::read(&args.capture).with_context(|| format!("read {}", args.capture.display()))?;
    let capture: Capture = serde_json::from_slice(&input)?;
    capture.validate()?;
    println!(
        "probe={} client={} server={} cache={}",
        capture.manifest.probe,
        capture.manifest.client_version,
        capture.manifest.server_version,
        capture.manifest.cache_state
    );

    for direction in [Direction::ClientToServer, Direction::ServerToClient] {
        println!("\n{direction:?}");
        let bytes = capture.directional_bytes(direction)?;
        for frame in split_516_stream(direction, &bytes)? {
            println!(
                "  offset={:06} seq={} type=0x{:04x} len={}",
                frame.offset,
                frame
                    .sequence
                    .map(|value| format!("0x{value:04x}"))
                    .unwrap_or_else(|| "none".into()),
                frame.packet_type,
                frame.payload_hex.len() / 2
            );
        }
    }
    Ok(())
}

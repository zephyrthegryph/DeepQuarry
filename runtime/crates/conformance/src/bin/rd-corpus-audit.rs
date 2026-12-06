use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Parser;
use rustydream_conformance::{
    Capture, DispatchCoverage, protocol_field_gap_summary_516_1687, selector_coverage_matrix,
    target_selector_coverage,
};

#[derive(Debug, Parser)]
#[command(about = "Decrypt and audit BYOND 516.1687 capture dispatch coverage")]
struct Args {
    /// Capture JSON file or directory containing capture JSON files.
    path: PathBuf,
    /// Fail when a packet requires contextual or extended-transport decoding.
    #[arg(long)]
    require_typed: bool,
    /// Emit a machine-readable JSON report instead of text.
    #[arg(long)]
    json: bool,
    /// Fail unless every selector in the pinned 516.1687 inventory has a retained raw capture.
    #[arg(long)]
    require_observed_selectors: bool,
    /// Fail while any field/variant gap can change implementation behavior.
    #[arg(long)]
    require_no_implementation_gaps: bool,
    /// Fail while any field/variant evidence gap remains, including evidence-only items.
    #[arg(long)]
    require_complete_field_evidence: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let paths = capture_paths(&args.path)?;
    anyhow::ensure!(!paths.is_empty(), "no capture JSON files found");
    let mut failed = false;
    let mut json_reports = Vec::new();
    let mut reports = Vec::new();
    for path in paths {
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let capture: Capture =
            serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))?;
        let report = capture
            .replay_516_1687()
            .with_context(|| format!("replay {}", path.display()))?;
        let unresolved: Vec<_> = report.unresolved_frames().collect();
        if args.json {
            json_reports.push(serde_json::json!({
                "path": path.display().to_string(),
                "frames": report.frames.len(),
                "families": report.packet_counts().len(),
                "unresolved": unresolved.iter().map(|frame| serde_json::json!({
                    "direction": format!("{:?}", frame.direction),
                    "packet_type": frame.packet_type,
                    "payload_len": frame.payload_len,
                    "dispatch": format!("{:?}", frame.dispatch),
                    "stateful_error": frame.stateful_error,
                })).collect::<Vec<_>>(),
                "stateful_semantic_frames": report.stateful_semantic_frames,
                "stateful_context_frames": report.stateful_context_frames,
                "stateful_rejected_frames": report.stateful_rejected_frames,
            }));
        } else {
            println!(
                "{}: frames={} families={} unresolved={} stateful={}/{} rejected={}",
                path.display(),
                report.frames.len(),
                report.packet_counts().len(),
                unresolved.len(),
                report.stateful_semantic_frames,
                report.stateful_context_frames,
                report.stateful_rejected_frames,
            );
            for frame in &unresolved {
                println!(
                    "  {:?} type=0x{:04x} len={} dispatch={:?}",
                    frame.direction, frame.packet_type, frame.payload_len, frame.dispatch
                );
                if let Some(error) = &frame.stateful_error {
                    println!("    stateful rejection: {error}");
                }
            }
        }
        for frame in unresolved {
            failed |= frame.dispatch == DispatchCoverage::Unknown || args.require_typed;
        }
        reports.push(report);
    }
    let selector_coverage = target_selector_coverage(&reports);
    let selector_matrix = selector_coverage_matrix(&reports);
    let field_gap_summary = protocol_field_gap_summary_516_1687();
    if args.require_observed_selectors {
        failed |= !selector_coverage.unobserved_target_selectors.is_empty();
    }
    if args.require_no_implementation_gaps {
        failed |= field_gap_summary.implementation_impact_count != 0;
    }
    if args.require_complete_field_evidence {
        failed |= field_gap_summary.total != 0;
    }
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "captures": json_reports,
                "aggregate_selector_coverage": selector_coverage,
                "selector_coverage_matrix": selector_matrix,
                "protocol_field_gap_summary": field_gap_summary,
            }))?
        );
    } else {
        println!(
            "aggregate target selectors observed={}/{} observation_gaps={} semantic_evidence_gaps={}",
            selector_coverage.observed_target_selector_count,
            selector_coverage.target_selector_count,
            selector_coverage.unobserved_target_selectors.len(),
            selector_coverage.semantic_evidence_gaps.len(),
        );
        for gap in &selector_coverage.unobserved_target_selectors {
            println!(
                "  unobserved {:?} type=0x{:04x} {}",
                gap.direction, gap.packet_type, gap.name
            );
        }
    }
    anyhow::ensure!(
        !failed,
        "capture corpus does not satisfy the requested coverage requirements"
    );
    Ok(())
}

fn capture_paths(path: &Path) -> Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_owned()]);
    }
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(path).with_context(|| format!("read {}", path.display()))? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::Args;
    use clap::Parser;

    #[test]
    fn coverage_gates_are_independent_and_opt_in() {
        let ordinary = Args::try_parse_from(["rd-corpus-audit", "captures"]).unwrap();
        assert!(!ordinary.require_observed_selectors);
        assert!(!ordinary.require_no_implementation_gaps);
        assert!(!ordinary.require_complete_field_evidence);

        let strict = Args::try_parse_from([
            "rd-corpus-audit",
            "captures",
            "--require-observed-selectors",
            "--require-no-implementation-gaps",
            "--require-complete-field-evidence",
        ])
        .unwrap();
        assert!(strict.require_observed_selectors);
        assert!(strict.require_no_implementation_gaps);
        assert!(strict.require_complete_field_evidence);
    }
}

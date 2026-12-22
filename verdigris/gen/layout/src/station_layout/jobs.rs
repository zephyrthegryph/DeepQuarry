//! Station-layout planning as a `vg-core` job (`rust_core.md` §10): the pure
//! side of the `verdigris_*_station_layout` binds. vg-ffi submits
//! [`plan_catalog_job`] to the DLL's job registry; DM polls it through the
//! generic job binds and reads the result in sections with [`plan_section`].

use super::contract::CatalogMapping;
use super::{
    LayoutError, LayoutRequest, StationLayout, decode_catalog, encode_plan, generate,
    generate_station_blueprint,
};
use vg_core::jobs::JobCtx;

/// The job name station planning runs under (and its metrics prefix).
pub const PLANNING_JOB: &str = "station_layout";

fn generate_catalog_layout(
    request: &LayoutRequest,
    mapping: &CatalogMapping,
) -> Result<StationLayout, LayoutError> {
    let layout = generate(request)?;
    if !mapping.architecture_choices.contains(&layout.archetype) {
        return Err(LayoutError(
            "generated architecture is excluded by the request".into(),
        ));
    }
    // The structural planner may deliberately give an authored room additional
    // breathing room after all required programs fit. `max_width/max_height`
    // describe the preferred content envelope, not a hard polygon-area limit;
    // the content blueprint owns density and circulation validation for the
    // resulting footprint.
    Ok(layout)
}

/// Plans a station from a catalog request: structure, content blueprint and
/// the encoded plan, merged into one JSON object. Checkpoints between
/// phases so frames keep priority and a cancel stops early.
///
/// # Errors
/// If the request is invalid, planning fails, or the job was cancelled.
pub fn plan_catalog_job(payload: &str, ctx: &JobCtx) -> Result<serde_json::Value, String> {
    let step = |p: f32| {
        ctx.set_progress(p);
        ctx.checkpoint().map_err(|e| e.to_string())
    };
    let catalog: serde_json::Value = serde_json::from_str(payload).map_err(|e| e.to_string())?;
    if let Some(route) = catalog.get("utility_route") {
        return utility_route(route, step);
    }
    if catalog["settings"]["expedition"] == 1 {
        return super::expedition::plan(&catalog, step);
    }
    let (request, mapping) = decode_catalog(payload).map_err(|error| error.to_string())?;
    step(0.05)?;
    let layout = generate_catalog_layout(&request, &mapping).map_err(|error| error.to_string())?;
    step(0.5)?;
    let blueprint =
        generate_station_blueprint(layout.clone(), &mapping).map_err(|error| error.to_string())?;
    step(0.85)?;
    let encoded = encode_plan(&layout, &mapping).map_err(|error| error.to_string())?;
    let mut root: serde_json::Value =
        serde_json::from_str(&encoded).map_err(|error| error.to_string())?;
    let object = root
        .as_object_mut()
        .ok_or_else(|| "encoded station plan is not an object".to_string())?;
    let mut put = |name: &str, value: Result<serde_json::Value, serde_json::Error>| {
        value
            .map(|v| {
                object.insert(name.into(), v);
            })
            .map_err(|error| error.to_string())
    };
    put("content_rooms", serde_json::to_value(&blueprint.rooms))?;
    put("fixtures", serde_json::to_value(&blueprint.fixtures))?;
    put("networks", serde_json::to_value(&blueprint.networks))?;
    put("content_quality", serde_json::to_value(&blueprint.quality))?;
    Ok(root)
}

/// Plan synchronously and return the encoded plan (`verdigris_generate_station_layout`).
pub fn generate_catalog_plan(payload: &str) -> eyre::Result<String> {
    let catalog: serde_json::Value = serde_json::from_str(payload)?;
    if catalog["settings"]["expedition"] == 1 {
        return super::expedition::plan(&catalog, |_| Ok(()))
            .map(|v| v.to_string())
            .map_err(eyre::Error::msg);
    }
    let (request, mapping) = decode_catalog(payload)?;
    let layout = generate_catalog_layout(&request, &mapping)
        .map_err(|error| eyre::eyre!(error.to_string()))?;
    encode_plan(&layout, &mapping)
}

/// One section of a finished plan: `header` (every non-array field) or a slice
/// `[offset, offset + limit)` of an array section.
pub fn plan_section(
    root: &serde_json::Value,
    section: &str,
    offset: usize,
    limit: usize,
) -> eyre::Result<serde_json::Value> {
    Ok(if section == "header" {
        let mut header = root
            .as_object()
            .ok_or_else(|| eyre::eyre!("station plan root is not an object"))?
            .clone();
        header.retain(|_, value| !value.is_array());
        serde_json::Value::Object(header)
    } else {
        let rows = root
            .get(section)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| eyre::eyre!("unknown station plan section"))?;
        let end = offset.saturating_add(limit).min(rows.len());
        let slice = if offset < rows.len() {
            rows[offset..end].to_vec()
        } else {
            Vec::new()
        };
        serde_json::Value::Array(slice)
    })
}

// Immutable floor indices are one-based positions in the station's tile table.
// Retain the DM search order so cable, supply and scrubber paths stay stable.
fn utility_route(
    req: &serde_json::Value,
    step: impl Fn(f32) -> Result<(), String>,
) -> Result<serde_json::Value, String> {
    use std::collections::{HashMap, HashSet, VecDeque};
    let cells = req["cells"].as_array().ok_or("missing cells")?;
    let targets = req["targets"].as_array().ok_or("missing targets")?;
    let mut floor = HashMap::with_capacity(cells.len());
    let point = |row: &serde_json::Value| -> Result<(i32, i32), String> {
        let n = |i: usize| {
            row[i]
                .as_i64()
                .filter(|v| (1..=65535).contains(v))
                .ok_or_else(|| "invalid coordinate".to_owned())
                .map(|v| v as i32)
        };
        Ok((n(0)?, n(1)?))
    };
    for (i, row) in cells.iter().enumerate() {
        floor.insert(point(row)?, i + 1);
    }
    let mut route = Vec::new();
    let mut tree = HashSet::new();
    let mut parents = HashMap::new();
    let mut queue = VecDeque::new();
    for (i, row) in targets.iter().enumerate() {
        step(i as f32 / targets.len() as f32)?;
        let target = point(row)?;
        if !floor.contains_key(&target) {
            return Err(format!("utility target {target:?} outside floor"));
        }
        if i == 0 {
            tree.insert(target);
            route.push(floor[&target]);
            continue;
        }
        queue.clear();
        parents.clear();
        parents.insert(target, target);
        queue.push_back(target);
        loop {
            let (x, y) = queue
                .pop_front()
                .ok_or_else(|| format!("disconnected utility target {target:?}"))?;
            if tree.contains(&(x, y)) {
                let mut p = (x, y);
                while p != target {
                    p = parents[&p];
                    tree.insert(p);
                    route.push(floor[&p]);
                }
                break;
            }
            for p in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if floor.contains_key(&p) && !parents.contains_key(&p) {
                    parents.insert(p, (x, y));
                    queue.push_back(p);
                }
            }
        }
    }
    Ok(serde_json::json!({"route":route}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_station_route() {
        let mut request = serde_json::json!({"cells":[[1,1],[1,2],[2,2],[2,1],[4,4]],"targets":[[1,1],[2,2],[2,1]]});
        assert_eq!(
            utility_route(&request, |_| Ok(())).unwrap()["route"],
            serde_json::json!([1, 2, 3, 4])
        );
        assert!(utility_route(&request, |_| Err("cancel".into())).is_err());
        request["targets"][1] = serde_json::json!([4, 4]);
        assert!(utility_route(&request, |_| Ok(())).is_err());
    }
    use vg_core::jobs::{JobRegistry, JobStatus};

    #[test]
    fn planning_runs_on_the_job_registry() {
        let jobs = JobRegistry::new(1).unwrap();
        let id = jobs.submit(PLANNING_JOB, None, |ctx| plan_catalog_job("not json", ctx));
        let start = std::time::Instant::now();
        let status = loop {
            match jobs.poll(id) {
                JobStatus::Pending { .. } if start.elapsed().as_secs() < 30 => {
                    std::thread::yield_now();
                }
                other => break other,
            }
        };
        assert!(matches!(status, JobStatus::Failed(_)), "{status:?}");
    }

    #[test]
    fn sections_slice_arrays_and_strip_the_header() {
        let root = serde_json::json!({"seed": 4, "rooms": [1, 2, 3]});
        assert_eq!(
            plan_section(&root, "header", 0, 0).unwrap(),
            serde_json::json!({"seed": 4})
        );
        assert_eq!(
            plan_section(&root, "rooms", 1, 5).unwrap(),
            serde_json::json!([2, 3])
        );
        assert!(plan_section(&root, "nope", 0, 1).is_err());
    }
}

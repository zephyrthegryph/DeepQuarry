use crate::{DmValue, EcsVmError, GeneratedRuntime};
use bevy_ecs::prelude::{Resource, World};
use rustydream_resources::icon::{
    DecodedIcon, DmiDirection, FlipAxis, IconImage, IconLimits, QuarterTurn, decode_png, encode_png,
};
use rustydream_resources::runtime::{ResourceLimits, parse_dmi};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use xxhash_rust::xxh64::xxh64;

const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SPRITES: usize = 65_536;
const MAX_TRANSFORMS: usize = 256;
const MAX_RECURSION: usize = 16;

#[derive(Resource, Default)]
pub(crate) struct Jobs {
    next_id: u64,
    completed: BTreeMap<String, String>,
}

fn sheet_limits() -> IconLimits {
    // rust-g lays each equal-sized group out as one horizontal strip. CHOMP's
    // vending sheet is currently 66,016 pixels wide, so ordinary DMI limits
    // are intentionally too small even though its total pixel count is modest.
    // PNG dimensions and insertion offsets remain signed-31-bit while the
    // aggregate pixel and encoded-byte limits bound actual allocation.
    IconLimits {
        max_dimension: i32::MAX as u32,
        max_pixels: 128 * 1024 * 1024,
        max_encoded_bytes: 256 * 1024 * 1024,
    }
}

fn text(value: &DmValue, name: &str) -> Result<String, EcsVmError> {
    match value {
        DmValue::String(value) | DmValue::TypePath(value) => Ok(value.clone()),
        other => Err(EcsVmError::Unsupported(format!(
            "iconforge {name} must be text, received {other:?}"
        ))),
    }
}

fn sandbox_path(runtime: &dyn GeneratedRuntime, relative: &str) -> Result<PathBuf, EcsVmError> {
    let relative = Path::new(relative);
    if relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(EcsVmError::Unsupported(
            "iconforge path escapes the project sandbox".into(),
        ));
    }
    let root = runtime.sandbox_root().ok_or_else(|| {
        EcsVmError::Unsupported("iconforge project sandbox is not configured".into())
    })?;
    Ok(root.join(relative))
}

fn existing_path(runtime: &dyn GeneratedRuntime, relative: &str) -> Result<PathBuf, EcsVmError> {
    let root = runtime
        .sandbox_root()
        .and_then(|path| path.canonicalize().ok())
        .ok_or_else(|| {
            EcsVmError::Unsupported("iconforge project sandbox is unavailable".into())
        })?;
    let path = sandbox_path(runtime, relative)?
        .canonicalize()
        .map_err(|error| {
            EcsVmError::Unsupported(format!("iconforge source {relative:?} failed: {error}"))
        })?;
    if !path.starts_with(root) {
        return Err(EcsVmError::Unsupported(
            "iconforge source resolves outside the project sandbox".into(),
        ));
    }
    Ok(path)
}

fn number(object: &Map<String, Value>, key: &str, default: f64) -> Result<f64, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(value)) => value
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{key} is not a finite number")),
        Some(other) => Err(format!("{key} is not numeric: {other}")),
    }
}

fn integer(object: &Map<String, Value>, key: &str, default: i64) -> Result<i64, String> {
    let value = number(object, key, default as f64)?;
    if value.fract() != 0.0 || value < i64::MIN as f64 || value > i64::MAX as f64 {
        return Err(format!("{key} is not an integer"));
    }
    Ok(value as i64)
}

fn direction(value: i64) -> Result<DmiDirection, String> {
    match value {
        0 | 2 => Ok(DmiDirection::South),
        1 => Ok(DmiDirection::North),
        4 => Ok(DmiDirection::East),
        8 => Ok(DmiDirection::West),
        6 => Ok(DmiDirection::Southeast),
        10 => Ok(DmiDirection::Southwest),
        5 => Ok(DmiDirection::Northeast),
        9 => Ok(DmiDirection::Northwest),
        _ => Err(format!("{value} is not a valid BYOND direction")),
    }
}

fn color(value: Option<&Value>) -> Result<[u8; 4], String> {
    let Some(Value::String(value)) = value else {
        return Ok([0, 0, 0, 0]);
    };
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 && hex.len() != 8 {
        return Err(format!("invalid IconForge color {value:?}"));
    }
    let byte = |offset| {
        u8::from_str_radix(&hex[offset..offset + 2], 16)
            .map_err(|_| format!("invalid IconForge color {value:?}"))
    };
    Ok([
        byte(0)?,
        byte(2)?,
        byte(4)?,
        if hex.len() == 8 { byte(6)? } else { 255 },
    ])
}

fn blend_mode(value: i64) -> Result<rustydream_resources::icon::BlendMode, String> {
    use rustydream_resources::icon::BlendMode;
    match value {
        0 => Ok(BlendMode::Add),
        1 => Ok(BlendMode::Subtract),
        2 => Ok(BlendMode::Multiply),
        3 => Ok(BlendMode::Overlay),
        4 => Ok(BlendMode::Underlay),
        _ => Err(format!("unsupported icon blend mode {value}")),
    }
}

fn read_source(runtime: &dyn GeneratedRuntime, relative: &str) -> Result<Vec<u8>, String> {
    let path = existing_path(runtime, relative).map_err(|error| error.to_string())?;
    let len = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if len > MAX_SOURCE_BYTES {
        return Err(format!(
            "source {relative:?} exceeds {MAX_SOURCE_BYTES} bytes"
        ));
    }
    std::fs::read(path).map_err(|error| format!("could not read {relative:?}: {error}"))
}

fn render_sprite(
    runtime: &dyn GeneratedRuntime,
    value: &Value,
    depth: usize,
) -> Result<IconImage, String> {
    if depth > MAX_RECURSION {
        return Err("nested BlendIcon recursion limit exceeded".into());
    }
    let object = value.as_object().ok_or("sprite must be a JSON object")?;
    let file = object
        .get("icon_file")
        .and_then(Value::as_str)
        .ok_or("sprite icon_file must be text")?;
    let bytes = read_source(runtime, file)?;
    let metadata = parse_dmi(&bytes, ResourceLimits::default())
        .map_err(|e| format!("invalid DMI {file:?}: {e}"))?;
    let state = object
        .get("icon_state")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| metadata.states.first().map(|state| state.name.clone()))
        .ok_or("DMI contains no states")?;
    let dir = direction(integer(object, "dir", 2)?)?;
    let frame = integer(object, "frame", 1)?;
    let frame = if frame <= 0 {
        0
    } else {
        u32::try_from(frame - 1).map_err(|_| "frame is too large")?
    };
    let decoded = DecodedIcon {
        image: decode_png(&bytes, IconLimits::default()).map_err(|e| e.to_string())?,
        source_dmi: Some(metadata),
    };
    let mut image = decoded
        .frame(&state, dir, frame, IconLimits::default())
        .map_err(|e| format!("{file:?} state {state:?}: {e}"))?;
    let transforms = object
        .get("transform")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if transforms.len() > MAX_TRANSFORMS {
        return Err("sprite transform limit exceeded".into());
    }
    for transform in transforms {
        image = apply_transform(runtime, image, transform, depth + 1)?;
    }
    Ok(image)
}

fn apply_transform(
    runtime: &dyn GeneratedRuntime,
    mut image: IconImage,
    value: &Value,
    depth: usize,
) -> Result<IconImage, String> {
    let object = value.as_object().ok_or("transform must be a JSON object")?;
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or("transform type must be text")?;
    match kind {
        "BlendColor" => {
            image.blend_color(
                color(object.get("color"))?,
                blend_mode(integer(object, "blend_mode", 3)?)?,
            );
            Ok(image)
        }
        "Scale" => image
            .scale_nearest(
                u32::try_from(integer(object, "width", 0)?).map_err(|_| "invalid scale width")?,
                u32::try_from(integer(object, "height", 0)?).map_err(|_| "invalid scale height")?,
                IconLimits::default(),
            )
            .map_err(|e| e.to_string()),
        "Crop" => {
            let x1 = integer(object, "x1", 1)?;
            let y1 = integer(object, "y1", 1)?;
            let x2 = integer(object, "x2", image.width() as i64)?;
            let y2 = integer(object, "y2", image.height() as i64)?;
            image
                .crop_byond(x1, y1, x2, y2, IconLimits::default())
                .map_err(|e| e.to_string())
        }
        "Flip" => Ok(image.flip(match integer(object, "dir", 2)? {
            4 | 8 => FlipAxis::Horizontal,
            1 | 2 => FlipAxis::Vertical,
            value => return Err(format!("unsupported flip direction {value}")),
        })),
        "Turn" => {
            let angle = integer(object, "angle", 0)?.rem_euclid(360);
            match angle {
                0 => Ok(image),
                90 => image
                    .turn(QuarterTurn::CounterClockwise, IconLimits::default())
                    .map_err(|e| e.to_string()),
                180 => image
                    .turn(QuarterTurn::Half, IconLimits::default())
                    .map_err(|e| e.to_string()),
                270 => image
                    .turn(QuarterTurn::Clockwise, IconLimits::default())
                    .map_err(|e| e.to_string()),
                _ => Err(format!(
                    "only quarter-turn IconForge angles are currently valid, got {angle}"
                )),
            }
        }
        "BlendIcon" => {
            let overlay = render_sprite(
                runtime,
                object.get("icon").ok_or("BlendIcon is missing icon")?,
                depth,
            )?;
            let x = integer(object, "x", 1)? - 1;
            let y = integer(object, "y", 1)? - 1;
            let blend = blend_mode(integer(object, "blend_mode", 3)?)?;
            image.blend(&overlay, x as i32, y as i32, blend);
            Ok(image)
        }
        "SwapColor" => {
            let source = color(object.get("src_color"))?;
            let target = color(object.get("dst_color"))?;
            image.map_colors(&[(source, target)]);
            Ok(image)
        }
        "DrawBox" => {
            let x1 = integer(object, "x1", 1)?;
            let y1 = integer(object, "y1", 1)?;
            let x2 = integer(object, "x2", x1)?;
            let y2 = integer(object, "y2", y1)?;
            if x1 < 1 || y1 < 1 || x2 < x1 || y2 < y1 {
                return Err("invalid DrawBox rectangle".into());
            }
            image.draw_box(
                color(object.get("color"))?,
                (x1 - 1) as u32,
                (y1 - 1) as u32,
                (x2 - x1 + 1) as u32,
                (y2 - y1 + 1) as u32,
            );
            Ok(image)
        }
        "Shift" => {
            let offset = i32::try_from(integer(object, "offset", 0)?)
                .map_err(|_| "shift offset is too large")?;
            let (dx, dy) = match integer(object, "dir", 0)? {
                1 => (0, -offset),
                2 => (0, offset),
                4 => (offset, 0),
                8 => (-offset, 0),
                5 => (offset, -offset),
                6 => (offset, offset),
                9 => (-offset, -offset),
                10 => (-offset, offset),
                value => return Err(format!("invalid shift direction {value}")),
            };
            Ok(image.shift(dx, dy, integer(object, "wrap", 0)? != 0))
        }
        "MapColors" => {
            let keys = [
                ["rr", "rg", "rb", "ra"],
                ["gr", "gg", "gb", "ga"],
                ["br", "bg", "bb", "ba"],
                ["ar", "ag", "ab", "aa"],
            ];
            let mut matrix = [[0.0; 4]; 4];
            for row in 0..4 {
                for column in 0..4 {
                    matrix[row][column] = number(
                        object,
                        keys[row][column],
                        if row == column { 1.0 } else { 0.0 },
                    )?;
                }
            }
            let offset = [
                number(object, "r0", 0.0)?,
                number(object, "g0", 0.0)?,
                number(object, "b0", 0.0)?,
                number(object, "a0", 0.0)?,
            ];
            image.map_pixels(|pixel| {
                let input = [
                    pixel[0] as f64 / 255.0,
                    pixel[1] as f64 / 255.0,
                    pixel[2] as f64 / 255.0,
                    pixel[3] as f64 / 255.0,
                ];
                let mut output = [0; 4];
                for channel in 0..4 {
                    let value = offset[channel]
                        + (0..4)
                            .map(|source| input[source] * matrix[source][channel])
                            .sum::<f64>();
                    output[channel] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                output
            });
            Ok(image)
        }
        other => Err(format!("unsupported IconForge transform {other:?}")),
    }
}

pub(crate) fn generate(
    runtime: &dyn GeneratedRuntime,
    arguments: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    let directory = text(&arguments[0], "output directory")?;
    let name = text(&arguments[1], "spritesheet name")?;
    let sprites_json = text(&arguments[2], "sprites JSON")?;
    if sprites_json.len() > MAX_INPUT_BYTES {
        return Err(EcsVmError::Unsupported(
            "iconforge sprites JSON exceeds limit".into(),
        ));
    }
    if name.is_empty() || name.contains(['/', '\\']) {
        return Err(EcsVmError::Unsupported(
            "iconforge spritesheet name is invalid".into(),
        ));
    }
    let sprites: BTreeMap<String, Value> = serde_json::from_str(&sprites_json)
        .map_err(|e| EcsVmError::Unsupported(format!("invalid iconforge sprites JSON: {e}")))?;
    if sprites.is_empty() || sprites.len() > MAX_SPRITES {
        return Err(EcsVmError::Unsupported(format!(
            "iconforge sprite count {} is outside 1..={MAX_SPRITES}",
            sprites.len()
        )));
    }
    let hash_icons = text(&arguments[3], "hash_icons")? == "1";
    let generate_dmi = text(&arguments[4], "generate_dmi")? == "1";
    if generate_dmi {
        return Err(EcsVmError::Unsupported(
            "iconforge DMI sheet output is not implemented".into(),
        ));
    }

    let mut rendered: BTreeMap<(u32, u32), Vec<(String, IconImage)>> = BTreeMap::new();
    let mut source_paths = BTreeSet::new();
    for (sprite_name, specification) in &sprites {
        if let Some(path) = specification.get("icon_file").and_then(Value::as_str) {
            source_paths.insert(path.to_owned());
        }
        let image = render_sprite(runtime, specification, 0).map_err(|e| {
            EcsVmError::Unsupported(format!("iconforge sprite {sprite_name:?}: {e}"))
        })?;
        rendered
            .entry((image.width(), image.height()))
            .or_default()
            .push((sprite_name.clone(), image));
    }
    let output_dir = sandbox_path(runtime, &directory)?;
    std::fs::create_dir_all(&output_dir).map_err(|e| {
        EcsVmError::Unsupported(format!("could not create iconforge output directory: {e}"))
    })?;
    let root = runtime
        .sandbox_root()
        .and_then(|p| p.canonicalize().ok())
        .ok_or_else(|| EcsVmError::Unsupported("iconforge sandbox unavailable".into()))?;
    if !output_dir
        .canonicalize()
        .map(|p| p.starts_with(&root))
        .unwrap_or(false)
    {
        return Err(EcsVmError::Unsupported(
            "iconforge output resolves outside sandbox".into(),
        ));
    }

    let mut sizes = Vec::new();
    let mut positions = Map::new();
    for ((width, height), entries) in rendered {
        let count = u32::try_from(entries.len())
            .map_err(|_| EcsVmError::Unsupported("too many sprites".into()))?;
        let sheet_width = width
            .checked_mul(count)
            .ok_or_else(|| EcsVmError::Unsupported("iconforge sheet width overflow".into()))?;
        let limits = sheet_limits();
        let pixel_count = usize::try_from(u64::from(sheet_width) * u64::from(height))
            .map_err(|_| EcsVmError::Unsupported("iconforge sheet allocation overflow".into()))?;
        if sheet_width > limits.max_dimension
            || height > limits.max_dimension
            || pixel_count > limits.max_pixels
        {
            return Err(EcsVmError::Unsupported(
                "iconforge sheet dimensions exceed bounded PNG limits".into(),
            ));
        }
        let byte_count = pixel_count
            .checked_mul(4)
            .ok_or_else(|| EcsVmError::Unsupported("iconforge sheet allocation overflow".into()))?;
        let mut sheet = IconImage::new(sheet_width, height, vec![0; byte_count], limits)
            .map_err(|e| EcsVmError::Unsupported(e.to_string()))?;
        let size_id = format!("{width}x{height}");
        sizes.push(Value::String(size_id.clone()));
        for (position, (sprite_name, image)) in entries.into_iter().enumerate() {
            sheet.insert(
                &image,
                i32::try_from(position as u64 * width as u64)
                    .map_err(|_| EcsVmError::Unsupported("iconforge position overflow".into()))?,
                0,
            );
            positions.insert(
                sprite_name,
                json!({"size_id": size_id, "position": position}),
            );
        }
        let bytes =
            encode_png(&sheet, limits).map_err(|e| EcsVmError::Unsupported(e.to_string()))?;
        std::fs::write(output_dir.join(format!("{name}_{size_id}.png")), bytes).map_err(|e| {
            EcsVmError::Unsupported(format!("could not write iconforge sheet: {e}"))
        })?;
    }
    let mut dmi_hashes = Map::new();
    if hash_icons {
        for path in source_paths {
            let bytes = read_source(runtime, &path).map_err(EcsVmError::Unsupported)?;
            dmi_hashes.insert(path, Value::String(format!("{:016x}", xxh64(&bytes, 0))));
        }
    }
    let result = json!({"sizes": sizes, "sprites": positions, "dmi_hashes": dmi_hashes, "sprites_hash": format!("{:016x}", xxh64(sprites_json.as_bytes(), 0)), "error": ""});
    Ok(DmValue::String(
        serde_json::to_string(&result).map_err(|e| EcsVmError::Unsupported(e.to_string()))?,
    ))
}

fn store_job(
    world: &mut World,
    result: Result<DmValue, EcsVmError>,
) -> Result<DmValue, EcsVmError> {
    let result = match result? {
        DmValue::String(value) => value,
        value => {
            return Err(EcsVmError::Unsupported(format!(
                "IconForge job returned {value:?}"
            )));
        }
    };
    let mut jobs = world.get_resource_or_insert_with(Jobs::default);
    jobs.next_id = jobs
        .next_id
        .checked_add(1)
        .ok_or_else(|| EcsVmError::Unsupported("IconForge job id overflow".into()))?;
    let id = jobs.next_id.to_string();
    jobs.completed.insert(id.clone(), result);
    Ok(DmValue::String(id))
}

pub(crate) fn generate_async(
    runtime: &dyn GeneratedRuntime,
    world: &mut World,
    arguments: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    // The Bevy world thread cannot be mutated concurrently. Execute the
    // bounded renderer now, but expose rust-g's job ABI so DM's yielding asset
    // scheduler observes the same completion contract.
    store_job(world, generate(runtime, arguments))
}

pub(crate) fn check(world: &mut World, arguments: &[DmValue]) -> Result<DmValue, EcsVmError> {
    let id = text(&arguments[0], "job id")?;
    Ok(DmValue::String(
        world
            .get_resource_mut::<Jobs>()
            .and_then(|mut jobs| jobs.completed.remove(&id))
            .unwrap_or_else(|| "NO RESULTS YET".into()),
    ))
}

pub(crate) fn cleanup(world: &mut World) -> DmValue {
    if let Some(mut jobs) = world.get_resource_mut::<Jobs>() {
        jobs.completed.clear();
    }
    DmValue::Null
}

pub(crate) fn cache_valid(
    runtime: &dyn GeneratedRuntime,
    arguments: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    let expected_input = text(&arguments[0], "cached sprites hash")?;
    let expected_dmis = text(&arguments[1], "cached DMI hashes")?;
    let sprites = text(&arguments[2], "sprites JSON")?;
    let current_input = format!("{:016x}", xxh64(sprites.as_bytes(), 0));
    let mut valid = current_input == expected_input;
    let mut reason = if valid {
        String::new()
    } else {
        "sprites input hash changed".into()
    };
    if valid {
        let hashes: BTreeMap<String, String> = serde_json::from_str(&expected_dmis)
            .map_err(|e| EcsVmError::Unsupported(format!("invalid cached DMI hashes: {e}")))?;
        for (path, expected) in hashes {
            let current =
                read_source(runtime, &path).map(|bytes| format!("{:016x}", xxh64(&bytes, 0)));
            if current.as_deref() != Ok(expected.as_str()) {
                valid = false;
                reason = format!("DMI hash changed for {path}");
                break;
            }
        }
    }
    Ok(DmValue::String(
        serde_json::to_string(&json!({
            "result": if valid { "1" } else { "0" },
            "fail_reason": reason,
        }))
        .map_err(|e| EcsVmError::Unsupported(e.to_string()))?,
    ))
}

pub(crate) fn cache_valid_async(
    runtime: &dyn GeneratedRuntime,
    world: &mut World,
    arguments: &[DmValue],
) -> Result<DmValue, EcsVmError> {
    store_job(world, cache_valid(runtime, arguments))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MetadataRuntime;
    use rustydream_ir::Program;
    use rustydream_resources::icon::encode_decoded_icon;
    use rustydream_resources::runtime::{DmiMetadata, DmiState};

    #[test]
    fn byond_crop_expands_with_transparent_padding() {
        let runtime = MetadataRuntime::from_program(&Program::default()).unwrap();
        let source = IconImage::new(
            2,
            1,
            vec![1, 2, 3, 255, 4, 5, 6, 255],
            IconLimits::default(),
        )
        .unwrap();
        let result = apply_transform(
            &runtime,
            source,
            &json!({"type": "Crop", "x1": 0, "y1": 1, "x2": 3, "y2": 1}),
            0,
        )
        .unwrap();
        assert_eq!((result.width(), result.height()), (4, 1));
        assert_eq!(result.pixel(0, 0), Some([0, 0, 0, 0]));
        assert_eq!(result.pixel(1, 0), Some([1, 2, 3, 255]));
        assert_eq!(result.pixel(2, 0), Some([4, 5, 6, 255]));
        assert_eq!(result.pixel(3, 0), Some([0, 0, 0, 0]));
    }

    #[test]
    fn sheet_limits_accept_chomps_wide_bounded_strip() {
        let image = IconImage::new(66_016, 1, vec![0; 66_016 * 4], sheet_limits()).unwrap();
        let encoded = encode_png(&image, sheet_limits()).unwrap();
        let decoded = decode_png(&encoded, sheet_limits()).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (66_016, 1));
    }

    #[test]
    fn generates_real_png_sheet_and_documented_coordinates() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("icons")).unwrap();
        let state = "idle".to_owned();
        let description = "# BEGIN DMI\nversion = 4.0\n\twidth = 32\n\theight = 32\nstate = \"idle\"\n\tdirs = 1\n\tframes = 1\n# END DMI\n";
        let metadata = DmiMetadata {
            raw_description: description.into(),
            version: Some("4.0".into()),
            width: Some(32),
            height: Some(32),
            states: vec![DmiState {
                name: state.clone(),
                directions: 1,
                frames: 1,
                delays: vec![],
                loop_count: None,
                rewind: false,
                movement: false,
                unknown: BTreeMap::new(),
            }],
            unknown: BTreeMap::new(),
        };
        let source = encode_decoded_icon(
            &DecodedIcon {
                image: IconImage::new(32, 32, vec![255; 32 * 32 * 4], IconLimits::default())
                    .unwrap(),
                source_dmi: Some(metadata),
            },
            IconLimits::default(),
        )
        .unwrap();
        std::fs::write(project.path().join("icons/probe.dmi"), &source).unwrap();
        let runtime = MetadataRuntime::from_program(&Program::default())
            .unwrap()
            .with_external_project_root(project.path())
            .unwrap();
        let specification = serde_json::to_string(&json!({
            "first": {"icon_file": "icons/probe.dmi", "icon_state": state, "dir": 2, "frame": 1, "transform": []},
            "second": {"icon_file": "icons/probe.dmi", "icon_state": state, "dir": 2, "frame": 1, "transform": [{"type": "Scale", "width": 16, "height": 16}]}
        }))
        .unwrap();
        let result = generate(
            &runtime,
            &[
                DmValue::String("out".into()),
                DmValue::String("sheet".into()),
                DmValue::String(specification),
                DmValue::String("1".into()),
                DmValue::String("0".into()),
                DmValue::String("1".into()),
            ],
        )
        .unwrap();
        let DmValue::String(result) = result else {
            panic!("iconforge did not return JSON text")
        };
        let result: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(result["error"], "");
        assert_eq!(result["sprites"]["first"]["position"], 0);
        assert_eq!(result["sprites"]["second"]["position"], 0);
        assert!(result["dmi_hashes"]["icons/probe.dmi"].as_str().is_some());
        for size in result["sizes"].as_array().unwrap() {
            let path = project
                .path()
                .join(format!("out/sheet_{}.png", size.as_str().unwrap()));
            let decoded = decode_png(&std::fs::read(path).unwrap(), sheet_limits()).unwrap();
            assert!(decoded.width() > 0);
            assert!(decoded.height() > 0);
        }
    }
}

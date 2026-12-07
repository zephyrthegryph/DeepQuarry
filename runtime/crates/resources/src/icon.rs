//! Bounded executable PNG/DMI icon operations.

use crate::runtime::{
    DmiMetadata, GeneratedIconPlan, GeneratedResourceUpdate, RegistryError, ResourceRegistry,
};
use crate::ResourceId;
use png::{BitDepth, ColorType, Transformations};
use std::fmt;
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconLimits {
    pub max_dimension: u32,
    pub max_pixels: usize,
    pub max_encoded_bytes: usize,
}

impl Default for IconLimits {
    fn default() -> Self {
        Self {
            max_dimension: 16_384,
            max_pixels: 64 * 1024 * 1024,
            max_encoded_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconError {
    Registry(RegistryError),
    Decode(String),
    Encode(String),
    Bounds,
    LimitExceeded,
    MissingDmiMetadata,
    UnknownState(String),
    InvalidDirection {
        directions: u32,
        direction: DmiDirection,
    },
    InvalidFrame {
        frames: u32,
        frame: u32,
    },
    InvalidPixelBuffer,
}

impl fmt::Display for IconError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Registry(error) => error.fmt(f),
            Self::Decode(error) => write!(f, "PNG decode failed: {error}"),
            Self::Encode(error) => write!(f, "PNG encode failed: {error}"),
            Self::Bounds => f.write_str("icon operation is outside image bounds"),
            Self::LimitExceeded => {
                f.write_str("icon dimensions or storage exceed configured limits")
            }
            Self::MissingDmiMetadata => f.write_str("resource has no DMI metadata"),
            Self::UnknownState(state) => write!(f, "unknown DMI state {state:?}"),
            Self::InvalidDirection {
                directions,
                direction,
            } => write!(
                f,
                "direction {direction:?} is invalid for dirs={directions}"
            ),
            Self::InvalidFrame { frames, frame } => {
                write!(f, "frame {frame} is invalid for frames={frames}")
            }
            Self::InvalidPixelBuffer => f.write_str("RGBA buffer length does not match dimensions"),
        }
    }
}

impl std::error::Error for IconError {}
impl From<RegistryError> for IconError {
    fn from(value: RegistryError) -> Self {
        Self::Registry(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl IconImage {
    pub fn new(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        limits: IconLimits,
    ) -> Result<Self, IconError> {
        validate_dimensions(width, height, limits)?;
        let expected = pixel_bytes(width, height)?;
        if rgba.len() != expected {
            return Err(IconError::InvalidPixelBuffer);
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = ((y as usize * self.width as usize) + x as usize) * 4;
        Some(self.rgba[at..at + 4].try_into().unwrap())
    }
    pub fn crop(
        &self,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        limits: IconLimits,
    ) -> Result<Self, IconError> {
        if width == 0
            || height == 0
            || x.checked_add(width).is_none_or(|end| end > self.width)
            || y.checked_add(height).is_none_or(|end| end > self.height)
        {
            return Err(IconError::Bounds);
        }
        validate_dimensions(width, height, limits)?;
        let mut rgba = Vec::with_capacity(pixel_bytes(width, height)?);
        for row in y..y + height {
            let start = ((row as usize * self.width as usize) + x as usize) * 4;
            rgba.extend_from_slice(&self.rgba[start..start + width as usize * 4]);
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
    /// Crop using BYOND's inclusive, one-based coordinates. Coordinates may
    /// extend beyond the source image; those pixels are transparent. This is
    /// also how DM expands an icon to make room for offset overlays.
    pub fn crop_byond(
        &self,
        x1: i64,
        y1: i64,
        x2: i64,
        y2: i64,
        limits: IconLimits,
    ) -> Result<Self, IconError> {
        let width = x2
            .checked_sub(x1)
            .and_then(|span| span.checked_add(1))
            .and_then(|span| u32::try_from(span).ok())
            .filter(|width| *width != 0)
            .ok_or(IconError::Bounds)?;
        let height = y2
            .checked_sub(y1)
            .and_then(|span| span.checked_add(1))
            .and_then(|span| u32::try_from(span).ok())
            .filter(|height| *height != 0)
            .ok_or(IconError::Bounds)?;
        validate_dimensions(width, height, limits)?;
        let mut rgba = vec![0; pixel_bytes(width, height)?];
        for target_y in 0..height {
            let source_y = y1 - 1 + i64::from(target_y);
            if !(0..i64::from(self.height)).contains(&source_y) {
                continue;
            }
            for target_x in 0..width {
                let source_x = x1 - 1 + i64::from(target_x);
                if !(0..i64::from(self.width)).contains(&source_x) {
                    continue;
                }
                let source = ((source_y as usize * self.width as usize) + source_x as usize) * 4;
                let target = ((target_y as usize * width as usize) + target_x as usize) * 4;
                rgba[target..target + 4].copy_from_slice(&self.rgba[source..source + 4]);
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
    pub fn scale_nearest(
        &self,
        width: u32,
        height: u32,
        limits: IconLimits,
    ) -> Result<Self, IconError> {
        validate_dimensions(width, height, limits)?;
        let mut rgba = vec![0; pixel_bytes(width, height)?];
        for y in 0..height {
            let source_y = (u64::from(y) * u64::from(self.height) / u64::from(height)) as u32;
            for x in 0..width {
                let source_x = (u64::from(x) * u64::from(self.width) / u64::from(width)) as u32;
                let source = ((source_y as usize * self.width as usize) + source_x as usize) * 4;
                let target = ((y as usize * width as usize) + x as usize) * 4;
                rgba[target..target + 4].copy_from_slice(&self.rgba[source..source + 4]);
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
    pub fn insert(&mut self, source: &Self, x: i32, y: i32) {
        self.apply_pixels(source, x, y, |_, source| source);
    }
    pub fn blend(&mut self, source: &Self, x: i32, y: i32, mode: BlendMode) {
        self.apply_pixels(source, x, y, |destination, source| {
            blend_pixel(destination, source, mode)
        });
    }
    pub fn blend_color(&mut self, color: [u8; 4], mode: BlendMode) {
        for pixel in self.rgba.chunks_exact_mut(4) {
            let destination = pixel.try_into().unwrap();
            pixel.copy_from_slice(&blend_pixel(destination, color, mode));
        }
    }
    pub fn map_pixels(&mut self, mut operation: impl FnMut([u8; 4]) -> [u8; 4]) {
        for pixel in self.rgba.chunks_exact_mut(4) {
            let source = pixel.try_into().unwrap();
            pixel.copy_from_slice(&operation(source));
        }
    }
    pub fn shift(&self, dx: i32, dy: i32, wrap: bool) -> Self {
        let mut result = Self {
            width: self.width,
            height: self.height,
            rgba: vec![0; self.rgba.len()],
        };
        let width = self.width as i32;
        let height = self.height as i32;
        for y in 0..height {
            for x in 0..width {
                let mut target_x = x + dx;
                let mut target_y = y + dy;
                if wrap {
                    target_x = target_x.rem_euclid(width);
                    target_y = target_y.rem_euclid(height);
                } else if !(0..width).contains(&target_x) || !(0..height).contains(&target_y) {
                    continue;
                }
                let source = ((y as usize * self.width as usize) + x as usize) * 4;
                let target = ((target_y as usize * self.width as usize) + target_x as usize) * 4;
                result.rgba[target..target + 4].copy_from_slice(&self.rgba[source..source + 4]);
            }
        }
        result
    }
    pub fn draw_box(&mut self, color: [u8; 4], x: u32, y: u32, width: u32, height: u32) {
        let end_x = x.saturating_add(width).min(self.width);
        let end_y = y.saturating_add(height).min(self.height);
        for py in y.min(self.height)..end_y {
            for px in x.min(self.width)..end_x {
                let at = ((py as usize * self.width as usize) + px as usize) * 4;
                self.rgba[at..at + 4].copy_from_slice(&color);
            }
        }
    }
    pub fn map_colors(&mut self, mapping: &[([u8; 4], [u8; 4])]) {
        for pixel in self.rgba.chunks_exact_mut(4) {
            if let Some((_, replacement)) = mapping.iter().find(|(source, _)| pixel == source) {
                pixel.copy_from_slice(replacement);
            }
        }
    }
    pub fn flip(&self, axis: FlipAxis) -> Self {
        let mut result = self.clone();
        for y in 0..self.height {
            for x in 0..self.width {
                let (source_x, source_y) = match axis {
                    FlipAxis::Horizontal => (self.width - 1 - x, y),
                    FlipAxis::Vertical => (x, self.height - 1 - y),
                };
                let target = ((y as usize * self.width as usize) + x as usize) * 4;
                let source = ((source_y as usize * self.width as usize) + source_x as usize) * 4;
                result.rgba[target..target + 4].copy_from_slice(&self.rgba[source..source + 4]);
            }
        }
        result
    }
    pub fn turn(&self, turn: QuarterTurn, limits: IconLimits) -> Result<Self, IconError> {
        if turn == QuarterTurn::Half {
            return Ok(self.flip(FlipAxis::Horizontal).flip(FlipAxis::Vertical));
        }
        let (width, height) = (self.height, self.width);
        validate_dimensions(width, height, limits)?;
        let mut rgba = vec![0; pixel_bytes(width, height)?];
        for y in 0..self.height {
            for x in 0..self.width {
                let (target_x, target_y) = match turn {
                    QuarterTurn::Clockwise => (self.height - 1 - y, x),
                    QuarterTurn::CounterClockwise => (y, self.width - 1 - x),
                    QuarterTurn::Half => unreachable!(),
                };
                let source = ((y as usize * self.width as usize) + x as usize) * 4;
                let target = ((target_y as usize * width as usize) + target_x as usize) * 4;
                rgba[target..target + 4].copy_from_slice(&self.rgba[source..source + 4]);
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
    fn apply_pixels(
        &mut self,
        source: &Self,
        x: i32,
        y: i32,
        apply: impl Fn([u8; 4], [u8; 4]) -> [u8; 4],
    ) {
        for sy in 0..source.height as i32 {
            let dy = y + sy;
            if !(0..self.height as i32).contains(&dy) {
                continue;
            }
            for sx in 0..source.width as i32 {
                let dx = x + sx;
                if !(0..self.width as i32).contains(&dx) {
                    continue;
                }
                let si = ((sy as usize * source.width as usize) + sx as usize) * 4;
                let di = ((dy as usize * self.width as usize) + dx as usize) * 4;
                let destination = self.rgba[di..di + 4].try_into().unwrap();
                let incoming = source.rgba[si..si + 4].try_into().unwrap();
                self.rgba[di..di + 4].copy_from_slice(&apply(destination, incoming));
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Overlay,
    Underlay,
    Add,
    Subtract,
    Multiply,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlipAxis {
    Horizontal,
    Vertical,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuarterTurn {
    Clockwise,
    CounterClockwise,
    Half,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DmiDirection {
    South,
    North,
    East,
    West,
    Southeast,
    Southwest,
    Northeast,
    Northwest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DmiFrameRegion {
    pub state: String,
    pub direction: DmiDirection,
    pub frame: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub delay: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedIcon {
    pub image: IconImage,
    /// Original metadata is retained even when an operation makes the original
    /// sheet layout inapplicable to the transformed pixels.
    pub source_dmi: Option<DmiMetadata>,
}

impl DecodedIcon {
    pub fn frame_region(
        &self,
        state_name: &str,
        direction: DmiDirection,
        frame: u32,
    ) -> Result<DmiFrameRegion, IconError> {
        let metadata = self
            .source_dmi
            .as_ref()
            .ok_or(IconError::MissingDmiMetadata)?;
        let cell_width = metadata.width.ok_or(IconError::MissingDmiMetadata)?;
        let cell_height = metadata.height.ok_or(IconError::MissingDmiMetadata)?;
        let state_index = metadata
            .states
            .iter()
            .position(|state| state.name == state_name)
            .ok_or_else(|| IconError::UnknownState(state_name.to_owned()))?;
        let state = &metadata.states[state_index];
        if frame >= state.frames {
            return Err(IconError::InvalidFrame {
                frames: state.frames,
                frame,
            });
        }
        let direction_index =
            direction_index(direction, state.directions).ok_or(IconError::InvalidDirection {
                directions: state.directions,
                direction,
            })?;
        let before: u64 = metadata.states[..state_index]
            .iter()
            .map(|state| u64::from(state.directions) * u64::from(state.frames))
            .sum();
        let index =
            before + u64::from(frame) * u64::from(state.directions) + u64::from(direction_index);
        let columns = self.image.width / cell_width;
        if columns == 0 {
            return Err(IconError::Bounds);
        }
        let x =
            u32::try_from(index % u64::from(columns)).map_err(|_| IconError::Bounds)? * cell_width;
        let y =
            u32::try_from(index / u64::from(columns)).map_err(|_| IconError::Bounds)? * cell_height;
        if x + cell_width > self.image.width || y + cell_height > self.image.height {
            return Err(IconError::Bounds);
        }
        Ok(DmiFrameRegion {
            state: state.name.clone(),
            direction,
            frame,
            x,
            y,
            width: cell_width,
            height: cell_height,
            delay: state.delays.get(frame as usize).copied(),
        })
    }
    pub fn frame(
        &self,
        state: &str,
        direction: DmiDirection,
        frame: u32,
        limits: IconLimits,
    ) -> Result<IconImage, IconError> {
        let region = self.frame_region(state, direction, frame)?;
        self.image
            .crop(region.x, region.y, region.width, region.height, limits)
    }
}

pub fn decode_icon(
    registry: &ResourceRegistry,
    id: ResourceId,
    limits: IconLimits,
) -> Result<DecodedIcon, IconError> {
    let resource = registry.get(id).ok_or(RegistryError::MissingResource(id))?;
    let image = decode_png(&resource.bytes, limits)?;
    Ok(DecodedIcon {
        image,
        source_dmi: resource.dmi.clone(),
    })
}

pub fn decode_png(bytes: &[u8], limits: IconLimits) -> Result<IconImage, IconError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|error| IconError::Decode(error.to_string()))?;
    validate_dimensions(reader.info().width, reader.info().height, limits)?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| IconError::Decode(error.to_string()))?;
    let source = &buffer[..info.buffer_size()];
    let mut rgba = Vec::with_capacity(pixel_bytes(info.width, info.height)?);
    match (info.color_type, info.bit_depth) {
        (ColorType::Rgba, BitDepth::Eight) => rgba.extend_from_slice(source),
        (ColorType::Rgb, BitDepth::Eight) => {
            for pixel in source.chunks_exact(3) {
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        (ColorType::Grayscale, BitDepth::Eight) => {
            for &value in source {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => {
            for pixel in source.chunks_exact(2) {
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        _ => {
            return Err(IconError::Decode(
                "unsupported decoded PNG color format".to_owned(),
            ))
        }
    }
    IconImage::new(info.width, info.height, rgba, limits)
}

pub fn encode_png(image: &IconImage, limits: IconLimits) -> Result<Vec<u8>, IconError> {
    encode_png_inner(image, None, limits)
}

/// Encode a whole-sheet icon while retaining its original DMI Description.
/// Callers that change sheet geometry should instead encode the resulting
/// `IconImage` as PNG or supply newly validated metadata.
pub fn encode_decoded_icon(icon: &DecodedIcon, limits: IconLimits) -> Result<Vec<u8>, IconError> {
    encode_png_inner(&icon.image, icon.source_dmi.as_ref(), limits)
}

fn encode_png_inner(
    image: &IconImage,
    metadata: Option<&DmiMetadata>,
    limits: IconLimits,
) -> Result<Vec<u8>, IconError> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, image.width, image.height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        // The DMI description goes in a compressed zTXt chunk before the image data, as BYOND writes it: rust-g's DMI reader
        // refuses a tEXt one (test `preview_async_matches_getflaticon` reads a runtime icon copied to disk).
        if let Some(metadata) = metadata {
            encoder
                .add_ztxt_chunk("Description".to_owned(), metadata.raw_description.clone())
                .map_err(|error| IconError::Encode(error.to_string()))?;
        }
        let mut writer = encoder
            .write_header()
            .map_err(|error| IconError::Encode(error.to_string()))?;
        writer
            .write_image_data(&image.rgba)
            .map_err(|error| IconError::Encode(error.to_string()))?;
    }
    if bytes.len() > limits.max_encoded_bytes {
        return Err(IconError::LimitExceeded);
    }
    Ok(bytes)
}

pub fn commit_generated_icon(
    registry: &mut ResourceRegistry,
    plan: &GeneratedIconPlan,
    path: impl Into<String>,
    image: &IconImage,
    limits: IconLimits,
) -> Result<GeneratedResourceUpdate, IconError> {
    let bytes = encode_png(image, limits)?;
    Ok(registry.commit_generated_icon(plan, path, bytes)?)
}

pub fn commit_generated_decoded_icon(
    registry: &mut ResourceRegistry,
    plan: &GeneratedIconPlan,
    path: impl Into<String>,
    icon: &DecodedIcon,
    limits: IconLimits,
) -> Result<GeneratedResourceUpdate, IconError> {
    let bytes = encode_decoded_icon(icon, limits)?;
    Ok(registry.commit_generated_icon(plan, path, bytes)?)
}

fn validate_dimensions(width: u32, height: u32, limits: IconLimits) -> Result<(), IconError> {
    if width == 0 || height == 0 || width > limits.max_dimension || height > limits.max_dimension {
        return Err(IconError::LimitExceeded);
    }
    let pixels = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| IconError::LimitExceeded)?;
    if pixels > limits.max_pixels {
        return Err(IconError::LimitExceeded);
    }
    Ok(())
}
fn pixel_bytes(width: u32, height: u32) -> Result<usize, IconError> {
    usize::try_from(u64::from(width) * u64::from(height) * 4).map_err(|_| IconError::LimitExceeded)
}
fn direction_index(direction: DmiDirection, directions: u32) -> Option<u32> {
    let index = match direction {
        DmiDirection::South => 0,
        DmiDirection::North => 1,
        DmiDirection::East => 2,
        DmiDirection::West => 3,
        DmiDirection::Southeast => 4,
        DmiDirection::Southwest => 5,
        DmiDirection::Northeast => 6,
        DmiDirection::Northwest => 7,
    };
    match directions {
        1 if direction == DmiDirection::South => Some(0),
        4 | 8 if index < directions => Some(index),
        _ => None,
    }
}
fn blend_pixel(destination: [u8; 4], source: [u8; 4], mode: BlendMode) -> [u8; 4] {
    if mode == BlendMode::Underlay {
        return blend_pixel(source, destination, BlendMode::Overlay);
    }
    if mode == BlendMode::Overlay {
        let sa = u32::from(source[3]);
        let da = u32::from(destination[3]);
        let out_a = sa + (da * (255 - sa) + 127) / 255;
        if out_a == 0 {
            return [0; 4];
        }
        let mut out = [0; 4];
        for channel in 0..3 {
            let premultiplied = u32::from(source[channel]) * sa
                + (u32::from(destination[channel]) * da * (255 - sa) + 127) / 255;
            out[channel] = ((premultiplied + out_a / 2) / out_a).min(255) as u8;
        }
        out[3] = out_a.min(255) as u8;
        return out;
    }
    let mut out = destination;
    // ICON_ADD and ICON_SUBTRACT keep the destination's alpha against an opaque source (DreamDaemon 516: a half-transparent
    // pixel stays half-transparent after `Blend("#4080c0", ICON_ADD)`; host corpus `icon_mapcolors_numbers`). The alphas
    // multiply, as ICON_MULTIPLY's do; a source that is not opaque is not measured.
    if matches!(mode, BlendMode::Add | BlendMode::Subtract) {
        for channel in 0..3 {
            out[channel] = match mode {
                BlendMode::Add => destination[channel].saturating_add(source[channel]),
                _ => destination[channel].saturating_sub(source[channel]),
            };
        }
        out[3] = ((u16::from(destination[3]) * u16::from(source[3]) + 127) / 255) as u8;
        return out;
    }
    for channel in 0..4 {
        out[channel] = match mode {
            BlendMode::Add => destination[channel].saturating_add(source[channel]),
            BlendMode::Subtract => destination[channel].saturating_sub(source[channel]),
            BlendMode::Multiply => {
                ((u16::from(destination[channel]) * u16::from(source[channel]) + 127) / 255) as u8
            }
            BlendMode::Overlay | BlendMode::Underlay => unreachable!(),
        };
    }
    out
}

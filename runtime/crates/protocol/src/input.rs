//! Capture-backed client input and command framing for desktop BYOND 516.1687.
use crate::codec::{WireDecode, WireEncode, WireError, WireReader, WireWriter};
use crate::typed_value::ClientTypedValue;
pub use crate::wire::VerbInputClass;

/// Strength of the pinned evidence relating a generic value to a registered
/// verb argument declaration. Unproven variants are intentionally not
/// rejection: the receiver applies contextual choice/file conversion after
/// generic decoding, and retained fixtures do not contain their non-null wire
/// forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbArgumentEvidence {
    ProvenCompatible,
    UnprovenChoiceRepresentation,
    UnprovenFileRepresentation,
    UnprovenDescriptorClass(u32),
    ProvenIncompatible,
}

/// Classify a value against the receiver-backed registered-verb input class.
/// This names only relationships established by captures or the shared
/// prompt/verb receiver. It does not guess a non-null choice or file encoding.
pub const fn classify_verb_argument(
    class: VerbInputClass,
    nullable: bool,
    value: ClientTypedValue<'_>,
) -> VerbArgumentEvidence {
    let tag = value.tag();
    if tag == 0 {
        return if nullable
            && matches!(
                value.semantic(),
                crate::typed_value::ClientTypedValueSemantic::Null
            ) {
            VerbArgumentEvidence::ProvenCompatible
        } else {
            VerbArgumentEvidence::ProvenIncompatible
        };
    }
    match class {
        VerbInputClass::Reference => {
            if tag == 3 {
                VerbArgumentEvidence::ProvenCompatible
            } else {
                VerbArgumentEvidence::ProvenIncompatible
            }
        }
        VerbInputClass::Text | VerbInputClass::Message | VerbInputClass::Color => {
            if tag == 2 {
                VerbArgumentEvidence::ProvenCompatible
            } else {
                VerbArgumentEvidence::ProvenIncompatible
            }
        }
        VerbInputClass::Number => {
            if tag == 1 {
                VerbArgumentEvidence::ProvenCompatible
            } else {
                VerbArgumentEvidence::ProvenIncompatible
            }
        }
        VerbInputClass::ChoiceList => VerbArgumentEvidence::UnprovenChoiceRepresentation,
        VerbInputClass::File => VerbArgumentEvidence::UnprovenFileRepresentation,
        VerbInputClass::Other(value) => VerbArgumentEvidence::UnprovenDescriptorClass(value),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewReady {
    pub opaque: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewReadyKind {
    PinnedInitializationReady,
    Unknown([u8; 4]),
}

impl ViewReady {
    pub const PINNED_516_1687: Self = Self { opaque: [0; 4] };

    pub fn kind(self) -> ViewReadyKind {
        if self.opaque == [0; 4] {
            ViewReadyKind::PinnedInitializationReady
        } else {
            ViewReadyKind::Unknown(self.opaque)
        }
    }
}
impl<'a> WireDecode<'a> for ViewReady {
    fn decode(r: &mut WireReader<'a>) -> Result<Self, WireError> {
        Ok(Self {
            opaque: r.read_array()?,
        })
    }
}
impl WireEncode for ViewReady {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        w.write_slice(&self.opaque);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputState {
    /// Opaque initialization profile bytes. Static receiver data flow proves
    /// neither per-bit flags nor a live movement/input-state interpretation.
    pub profile: [u8; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputStateKind {
    PinnedInitializationProfile,
    Unknown([u8; 2]),
}

impl InputState {
    pub const PINNED_516_1687: Self = Self { profile: [0x7f, 0] };

    pub fn kind(self) -> InputStateKind {
        if self.profile == Self::PINNED_516_1687.profile {
            InputStateKind::PinnedInitializationProfile
        } else {
            InputStateKind::Unknown(self.profile)
        }
    }

    pub const fn raw(self) -> [u8; 2] {
        self.profile
    }
}
impl<'a> WireDecode<'a> for InputState {
    fn decode(r: &mut WireReader<'a>) -> Result<Self, WireError> {
        Ok(Self {
            profile: r.read_array()?,
        })
    }
}
impl WireEncode for InputState {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        w.write_slice(&self.profile);
        Ok(())
    }
}

/// Registered-command form of client packet `0x0002`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerbInvocation<'a> {
    pub verb_index: u16,
    /// Values serialized by the shared desktop client-value codec. Captures
    /// prove number and text here; static serializer analysis proves the same
    /// tags 0 through 4 used by mouse and prompt values.
    pub arguments: Vec<ClientTypedValue<'a>>,
}
impl VerbInvocation<'static> {
    #[must_use]
    pub fn omitted(verb_index: u16) -> Self {
        Self {
            verb_index,
            arguments: Vec::new(),
        }
    }
}
impl<'a> WireDecode<'a> for VerbInvocation<'a> {
    fn decode(r: &mut WireReader<'a>) -> Result<Self, WireError> {
        let prefix = r.position();
        if r.read_u16_le()? != 2 {
            return Err(WireError::InvalidValue {
                offset: prefix,
                field: "verb invocation prefix",
            });
        }
        let verb_index = r.read_u16_le()?;
        let count = if r.remaining().starts_with(&[2, 0]) {
            r.read_u16_le()?;
            usize::try_from(r.read_u32_be()?).map_err(|_| WireError::LengthOverflow {
                length: usize::MAX,
                field: "verb argument count",
            })?
        } else {
            // `set instant` verbs use the desktop client's compact command
            // envelope: an opaque per-command word and byte, then a u8
            // argument count. Live packets prove the byte varies between
            // invocations (for example 0x11 and 0x05). The values use the
            // same shared typed codec.
            r.read_u32_le()?;
            r.read_u8()?;
            usize::from(r.read_u8()?)
        };
        if count > r.remaining_len() {
            return Err(WireError::LengthLimit {
                length: count,
                maximum: r.remaining_len(),
            });
        }
        let mut arguments = Vec::with_capacity(count);
        for _ in 0..count {
            arguments.push(ClientTypedValue::decode(r)?);
        }
        Ok(Self {
            verb_index,
            arguments,
        })
    }
}
impl WireEncode for VerbInvocation<'_> {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        let count = u32::try_from(self.arguments.len()).map_err(|_| WireError::LengthOverflow {
            length: self.arguments.len(),
            field: "verb argument count",
        })?;
        // Build the shared typed-value sequence transactionally. A malformed
        // later value (for example an interior NUL) must not leave a partial
        // invocation in the caller's writer.
        let mut encoded_arguments = WireWriter::new();
        for argument in &self.arguments {
            argument.encode(&mut encoded_arguments)?;
        }
        w.write_u16_le(2);
        w.write_u16_le(self.verb_index);
        w.write_u16_le(2);
        w.write_u32_be(count);
        w.write_slice(encoded_arguments.as_slice());
        Ok(())
    }
}

/// Directional movement form of client packet `0x0002`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementCommand {
    pub index: u16,
}

/// BYOND direction bits carried by the capture-backed movement command word.
/// Unknown high bits remain available through [`MovementDirection::raw`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementDirection(u16);

impl MovementDirection {
    pub const NORTH: u16 = 1;
    pub const SOUTH: u16 = 2;
    pub const EAST: u16 = 4;
    pub const WEST: u16 = 8;
    pub const CARDINAL_MASK: u16 = 0x0f;

    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }

    pub const fn is_known(self) -> bool {
        self.0 != 0 && self.0 & !Self::CARDINAL_MASK == 0
    }

    pub const fn is_diagonal(self) -> bool {
        self.is_known()
            && (self.0 & (Self::NORTH | Self::SOUTH) != 0)
            && (self.0 & (Self::EAST | Self::WEST) != 0)
    }
}

impl MovementCommand {
    pub const fn direction(self) -> MovementDirection {
        MovementDirection::from_raw(self.index)
    }
}

/// What can safely be inferred about a decoded physical-input command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalInputEvidence {
    /// One direction pulse produced by a macro/local-command path. It is not a
    /// persistent key-down state and has no demonstrated release companion.
    MovementPulse(MovementDirection),
    /// A statically proven mouse operation using the one-target generator.
    MouseOneTarget(MouseOperation),
    /// A statically proven drag/drop operation using the two-target generator.
    MouseSourceAndTarget(MouseOperation),
    /// The envelope is lossless, but the operation selector is unobserved.
    UnknownMouseOperation(u16),
    RegisteredVerb,
}

/// Pinned producer audit result: movement is a macro/local-command pulse, and
/// no generic key-down/up/release queue class has been connected to an outer
/// packet selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalKeyWireEvidence {
    MovementMacroPulseOnly,
}

pub const PHYSICAL_KEY_WIRE_EVIDENCE_516_1687: PhysicalKeyWireEvidence =
    PhysicalKeyWireEvidence::MovementMacroPulseOnly;

/// Mouse-event form of client packet `0x0002`.
///
/// Static analysis of desktop 516.1687 proves that the client queue emits
/// these records through the `0x0002` outer-packet serializer with the
/// little-endian operation selector. The remainder is BYOND's internal
/// typed-value encoding. Values are structurally validated by the shared
/// client-value codec. The pinned one-target producer also proves the six
/// typed-value roles exposed by [`MouseCommand::one_target_slots`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseCommand<'a> {
    /// Mouse operation selector (click, drag, wheel, and so on).
    pub operation: u16,
    /// Capture/static-analysis-backed command reference field.
    pub command_reference: u16,
    /// Client reference kind derived by `CidToRef` from the target value.
    pub target_reference_kind: u8,
    /// Kind-dependent client reference payload derived by `ValueToCid`.
    pub target_reference_payload: u32,
    /// Number of values represented by `encoded_values`.
    pub value_count: u8,
    pub encoded_values: &'a [u8],
}

/// Construction form for a physical mouse command at the proven client
/// queue-to-wire boundary.
///
/// DreamSeeker's internal queue class `0x42` is not an outer packet number.
/// The pinned client converts that record to outer packet `0x0002`, command
/// operation selector and fields represented here. The command reference's
/// allocation lifetime remains unresolved. The target kind/payload are the
/// proven outputs of `CidToRef`/`ValueToCid`. Values use the completely traced
/// shared typed-value serializer and are encoded and counted automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseCommandValues<'a> {
    pub operation: MouseOperation,
    pub command_reference: u16,
    pub target_reference_kind: u8,
    pub target_reference_payload: u32,
    pub values: &'a [ClientTypedValue<'a>],
}

/// The per-command field initialized by the pinned mouse-record constructor.
/// Every traced stock producer leaves the constructor's `0xffff` sentinel in
/// place; no allocation or connection-local registry mutation is involved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseCommandReference {
    StockSentinel,
    Other(u16),
}

impl MouseCommandReference {
    pub const fn from_raw(value: u16) -> Self {
        if value == u16::MAX {
            Self::StockSentinel
        } else {
            Self::Other(value)
        }
    }

    pub const fn raw(self) -> u16 {
        match self {
            Self::StockSentinel => u16::MAX,
            Self::Other(value) => value,
        }
    }
}

/// Fixed target reference projected by the stock `CidToRef` and `ValueToCid`
/// helpers before the counted generic-value tail is serialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseTargetReference {
    pub kind: u8,
    pub payload: u32,
}

impl MouseTargetReference {
    /// The pinned helper emits only 0 (null/unsupported) or 1 through 10.
    pub const fn is_stock_kind(self) -> bool {
        self.kind <= 10
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseOperation {
    Click,
    DoubleClick,
    MouseUp,
    MouseDown,
    Drop,
    Drag,
    MouseOver,
    MouseMove,
    DragMove,
    MouseWheel,
    Unknown(u16),
}

/// DM proc selected by the pinned DreamDaemon receiver for the receiver-proven
/// one-target operation subset. Other stock producer operations remain typed
/// as [`MouseOperation`] without guessing their server-side proc projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfficialMouseProc5161687 {
    Click,
    DblClick,
    MouseUp,
    MouseDown,
}

/// Number of independently constructed targets supplied to the pinned
/// client's internal mouse-event generator. This describes the static call
/// path, not the number of serialized generic values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseTargetShape {
    OneTarget,
    SourceAndTarget,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseReferenceRoles {
    /// The fixed header is the sole target.
    TargetHeader,
    /// The fixed header is the source; the destination remains in the tail.
    SourceHeaderAndTargetValue { target_value_index: usize },
}

/// Producer-proven value-array slots for drop, drag, and drag-move.
///
/// `byondcore.dll` 516.1687 VA `0x10018490` constructs these six values in
/// this order. The two coordinates are converted from signed integers to
/// tag-1 floats. Null targets/parameter strings use the shared null tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseSourceAndTargetSlots {
    pub source_x: usize,
    pub source_y: usize,
    pub target_reference: usize,
    pub target_parameters: usize,
    pub source_parameters: usize,
}

impl MouseSourceAndTargetSlots {
    pub const PINNED_516_1687: Self = Self {
        source_x: 0,
        source_y: 1,
        target_reference: 2,
        target_parameters: 3,
        source_parameters: 4,
    };
}

/// Validate and expose the fixed two-target producer prefix. Later
/// revision-gated values may follow these six slots and remain lossless.
pub fn mouse_source_and_target_slots(
    operation: MouseOperation,
    values: &[ClientTypedValue<'_>],
) -> Option<MouseSourceAndTargetSlots> {
    if operation.target_shape() != MouseTargetShape::SourceAndTarget || values.len() != 5 {
        return None;
    }
    let s = MouseSourceAndTargetSlots::PINNED_516_1687;
    let is_reference_or_null = |value: &ClientTypedValue<'_>| {
        matches!(
            value.semantic(),
            crate::typed_value::ClientTypedValueSemantic::Reference(_)
                | crate::typed_value::ClientTypedValueSemantic::Null
        )
    };
    let is_text_or_null = |value: &ClientTypedValue<'_>| {
        matches!(
            value.semantic(),
            crate::typed_value::ClientTypedValueSemantic::Text(_)
                | crate::typed_value::ClientTypedValueSemantic::Null
        )
    };
    (matches!(values[s.source_x], ClientTypedValue::NumberBits(_))
        && matches!(values[s.source_y], ClientTypedValue::NumberBits(_))
        && is_reference_or_null(&values[s.target_reference])
        && is_text_or_null(&values[s.target_parameters])
        && is_text_or_null(&values[s.source_parameters]))
    .then_some(s)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseWheelSlots<'a> {
    /// Interface-control selector: text, reference, or null in the producer.
    pub control: OneTargetMouseTarget<'a>,
    pub params: Option<&'a [u8]>,
    pub delta_x: f32,
    pub delta_y: f32,
}

pub fn mouse_wheel_slots<'a>(
    operation: MouseOperation,
    values: &[ClientTypedValue<'a>],
) -> Option<MouseWheelSlots<'a>> {
    if operation != MouseOperation::MouseWheel || values.len() != 4 {
        return None;
    }
    let target = |value: ClientTypedValue<'a>| match value.semantic() {
        crate::typed_value::ClientTypedValueSemantic::Reference(v) => {
            Some(OneTargetMouseTarget::Reference(v))
        }
        crate::typed_value::ClientTypedValueSemantic::Text(v) => {
            Some(OneTargetMouseTarget::ScreenLocation(v))
        }
        crate::typed_value::ClientTypedValueSemantic::Null => Some(OneTargetMouseTarget::Null),
        _ => None,
    };
    let number = |value: ClientTypedValue<'a>| match value {
        ClientTypedValue::NumberBits(v) => Some(f32::from_bits(v)),
        _ => None,
    };
    let params = match values[1].semantic() {
        crate::typed_value::ClientTypedValueSemantic::Text(v) => Some(v),
        crate::typed_value::ClientTypedValueSemantic::Null => None,
        _ => return None,
    };
    Some(MouseWheelSlots {
        control: target(values[0])?,
        params,
        delta_x: number(values[2])?,
        delta_y: number(values[3])?,
    })
}

pub fn validate_mouse_operation_values(
    operation: MouseOperation,
    values: &[ClientTypedValue<'_>],
) -> bool {
    match operation.target_shape() {
        MouseTargetShape::OneTarget if operation == MouseOperation::MouseWheel => {
            mouse_wheel_slots(operation, values).is_some()
        }
        MouseTargetShape::OneTarget => one_target_mouse_slots(operation, values).is_some(),
        MouseTargetShape::SourceAndTarget => {
            mouse_source_and_target_slots(operation, values).is_some()
        }
        MouseTargetShape::Unknown => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OneTargetMouseTarget<'a> {
    Reference(crate::typed_value::ClientReferenceValue<'a>),
    ScreenLocation(&'a [u8]),
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OneTargetMouseSlots<'a> {
    /// Icon-local horizontal coordinate, widened from a signed 16-bit input.
    pub icon_x: f32,
    /// Icon-local vertical coordinate, widened from a signed 16-bit input.
    pub icon_y: f32,
    /// Packed button/modifier byte, widened from a signed 8-bit input.
    pub button_modifiers: f32,
    /// Interface control name supplied separately from the target.
    pub control: &'a [u8],
    /// Mouse parameter string. The stock producer removes a leading `;`.
    pub params: &'a [u8],
}

/// Project the exact six-value form emitted by the pinned one-target mouse
/// producer. This deliberately rejects missing, extra, or differently typed
/// values instead of assigning roles to a merely lossless generic sequence.
pub fn one_target_mouse_slots<'a>(
    operation: MouseOperation,
    values: &[ClientTypedValue<'a>],
) -> Option<OneTargetMouseSlots<'a>> {
    if operation.target_shape() != MouseTargetShape::OneTarget
        || operation == MouseOperation::MouseWheel
        || values.len() != 5
    {
        return None;
    }
    let number = |value: ClientTypedValue<'a>| match value {
        ClientTypedValue::NumberBits(bits) => Some(f32::from_bits(bits)),
        _ => None,
    };
    let text = |value: ClientTypedValue<'a>| match value {
        ClientTypedValue::Text(bytes) => Some(bytes),
        _ => None,
    };
    Some(OneTargetMouseSlots {
        icon_x: number(values[0])?,
        icon_y: number(values[1])?,
        button_modifiers: number(values[2])?,
        control: text(values[3])?,
        params: text(values[4])?,
    })
}

impl MouseTargetShape {
    /// UI-generator target arity. This intentionally does not validate the
    /// generic value count: the static trace does not map targets to value
    /// array slots.
    pub const fn target_count(self) -> Option<u8> {
        match self {
            Self::OneTarget => Some(1),
            Self::SourceAndTarget => Some(2),
            Self::Unknown => None,
        }
    }
}

impl MouseOperation {
    pub const fn is_proven(self) -> bool {
        !matches!(self, Self::Unknown(_))
    }

    /// Headless official-server differential: only these operation words have
    /// successfully dispatched the named DM proc.
    pub const fn official_receiver_proc_516_1687(self) -> Option<OfficialMouseProc5161687> {
        match self {
            Self::Click => Some(OfficialMouseProc5161687::Click),
            Self::DoubleClick => Some(OfficialMouseProc5161687::DblClick),
            Self::MouseUp => Some(OfficialMouseProc5161687::MouseUp),
            Self::MouseDown => Some(OfficialMouseProc5161687::MouseDown),
            _ => None,
        }
    }
    pub const fn drives_hover_transition_516_1687(self) -> bool {
        matches!(self, Self::MouseOver)
    }
    /// Static 516.1687 analysis shows drop, drag, and drag-move use the
    /// two-target builder. Click-like operations use the one-target builder.
    /// Mouse wheel follows a separate, still-unresolved path.
    pub const fn target_shape(self) -> MouseTargetShape {
        match self {
            Self::Click
            | Self::DoubleClick
            | Self::MouseUp
            | Self::MouseDown
            | Self::MouseOver
            | Self::MouseMove
            | Self::MouseWheel => MouseTargetShape::OneTarget,
            Self::Drop | Self::Drag | Self::DragMove => MouseTargetShape::SourceAndTarget,
            Self::Unknown(_) => MouseTargetShape::Unknown,
        }
    }

    pub const fn raw(self) -> u16 {
        match self {
            Self::Click => 3,
            Self::DoubleClick => 4,
            Self::MouseUp => 5,
            Self::MouseDown => 6,
            Self::Drop => 7,
            Self::Drag => 8,
            Self::MouseOver => 9,
            Self::MouseMove => 0x1c,
            Self::DragMove => 0x1d,
            Self::MouseWheel => 0x1e,
            Self::Unknown(value) => value,
        }
    }
}
impl From<u16> for MouseOperation {
    fn from(value: u16) -> Self {
        match value {
            3 => Self::Click,
            4 => Self::DoubleClick,
            5 => Self::MouseUp,
            6 => Self::MouseDown,
            7 => Self::Drop,
            8 => Self::Drag,
            9 => Self::MouseOver,
            0x1c => Self::MouseMove,
            0x1d => Self::DragMove,
            0x1e => Self::MouseWheel,
            value => Self::Unknown(value),
        }
    }
}
impl From<MouseOperation> for u16 {
    /// The operation word on the wire (the inverse of `From<u16>`).
    fn from(value: MouseOperation) -> Self {
        match value {
            MouseOperation::Click => 3,
            MouseOperation::DoubleClick => 4,
            MouseOperation::MouseUp => 5,
            MouseOperation::MouseDown => 6,
            MouseOperation::Drop => 7,
            MouseOperation::Drag => 8,
            MouseOperation::MouseOver => 9,
            MouseOperation::MouseMove => 0x1c,
            MouseOperation::DragMove => 0x1d,
            MouseOperation::MouseWheel => 0x1e,
            MouseOperation::Unknown(word) => word,
        }
    }
}
impl<'a> MouseCommand<'a> {
    #[must_use]
    pub fn operation_kind(self) -> MouseOperation {
        self.operation.into()
    }

    #[must_use]
    pub const fn command_reference_kind(self) -> MouseCommandReference {
        MouseCommandReference::from_raw(self.command_reference)
    }

    #[must_use]
    pub const fn target_reference(self) -> MouseTargetReference {
        MouseTargetReference {
            kind: self.target_reference_kind,
            payload: self.target_reference_payload,
        }
    }

    pub fn typed_values(self) -> Result<Vec<crate::typed_value::ClientTypedValue<'a>>, WireError> {
        crate::typed_value::decode_client_typed_values(self.encoded_values, self.value_count)
    }

    /// Locate the stock producer's CID roles while allowing coordinate and
    /// parameter values to remain interleaved between them.
    pub fn reference_roles(self) -> Result<Option<MouseReferenceRoles>, WireError> {
        let values = self.typed_values()?;
        Ok(mouse_reference_roles(self.operation_kind(), &values))
    }

    pub fn one_target_slots(self) -> Result<Option<OneTargetMouseSlots<'a>>, WireError> {
        let values = self.typed_values()?;
        Ok(one_target_mouse_slots(self.operation_kind(), &values))
    }

    /// Validate the fixed six-slot producer prefix used by drag/drop events.
    pub fn source_and_target_slots(self) -> Result<Option<MouseSourceAndTargetSlots>, WireError> {
        let values = self.typed_values()?;
        Ok(mouse_source_and_target_slots(
            self.operation_kind(),
            &values,
        ))
    }

    pub fn wheel_slots(self) -> Result<Option<MouseWheelSlots<'a>>, WireError> {
        let values = self.typed_values()?;
        Ok(mouse_wheel_slots(self.operation_kind(), &values))
    }
}

#[must_use]
pub fn mouse_reference_roles(
    operation: MouseOperation,
    values: &[ClientTypedValue<'_>],
) -> Option<MouseReferenceRoles> {
    let mut references = values.iter().enumerate().filter_map(|(index, value)| {
        matches!(
            value.semantic(),
            crate::typed_value::ClientTypedValueSemantic::Reference(_)
        )
        .then_some(index)
    });
    match operation.target_shape() {
        MouseTargetShape::OneTarget => Some(MouseReferenceRoles::TargetHeader),
        MouseTargetShape::SourceAndTarget => {
            Some(MouseReferenceRoles::SourceHeaderAndTargetValue {
                target_value_index: references.next()?,
            })
        }
        MouseTargetShape::Unknown => None,
    }
}
impl<'a> WireDecode<'a> for MouseCommand<'a> {
    fn decode(r: &mut WireReader<'a>) -> Result<Self, WireError> {
        let operation = r.read_u16_le()?;
        let command_reference = r.read_u16_le()?;
        let target_reference_kind = r.read_u8()?;
        let target_reference_payload = r.read_u32_le()?;
        let value_count = r.read_u8()?;
        // Every value has at least a one-byte type tag. This prevents an
        // impossible count while retaining the unresolved value bodies.
        if usize::from(value_count) > r.remaining_len() {
            return Err(WireError::LengthLimit {
                length: usize::from(value_count),
                maximum: r.remaining_len(),
            });
        }
        let encoded_values = r.read_slice(r.remaining_len())?;
        crate::typed_value::decode_client_typed_values(encoded_values, value_count)?;
        Ok(Self {
            command_reference,
            operation,
            target_reference_kind,
            target_reference_payload,
            value_count,
            encoded_values,
        })
    }
}
impl WireEncode for MouseCommand<'_> {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        crate::typed_value::decode_client_typed_values(self.encoded_values, self.value_count)?;
        w.write_u16_le(self.operation);
        w.write_u16_le(self.command_reference);
        w.write_u8(self.target_reference_kind);
        w.write_u32_le(self.target_reference_payload);
        w.write_u8(self.value_count);
        w.write_slice(self.encoded_values);
        Ok(())
    }
}

impl WireEncode for MouseCommandValues<'_> {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        if !self.operation.is_proven() {
            return Err(WireError::InvalidValue {
                offset: 0,
                field: "mouse operation selector",
            });
        }
        if !validate_mouse_operation_values(self.operation, self.values) {
            return Err(WireError::InvalidValue {
                offset: 9,
                field: "mouse operation value shape",
            });
        }
        if !(MouseTargetReference {
            kind: self.target_reference_kind,
            payload: self.target_reference_payload,
        })
        .is_stock_kind()
        {
            return Err(WireError::InvalidValue {
                offset: 4,
                field: "mouse target reference kind",
            });
        }
        let value_count =
            u8::try_from(self.values.len()).map_err(|_| WireError::LengthOverflow {
                length: self.values.len(),
                field: "mouse typed-value count",
            })?;

        // Encode transactionally: a later invalid value (such as a string
        // containing NUL) cannot leave a partial command in the destination.
        let mut encoded_values = WireWriter::new();
        for value in self.values {
            value.encode(&mut encoded_values)?;
        }

        w.write_u16_le(self.operation.raw());
        w.write_u16_le(self.command_reference);
        w.write_u8(self.target_reference_kind);
        w.write_u32_le(self.target_reference_payload);
        w.write_u8(value_count);
        w.write_slice(encoded_values.as_slice());
        Ok(())
    }
}
const MOVEMENT_TRAILER: [u8; 6] = [0x00, 0xff, 0xff, 0x00, 0x00, 0x00];
impl<'a> WireDecode<'a> for MovementCommand {
    fn decode(r: &mut WireReader<'a>) -> Result<Self, WireError> {
        if r.read_u16_le()? != 0 {
            return Err(WireError::InvalidValue {
                offset: 0,
                field: "movement prefix",
            });
        }
        let index = r.read_u16_le()?;
        if r.read_array::<6>()? != MOVEMENT_TRAILER {
            return Err(WireError::InvalidValue {
                offset: 4,
                field: "movement suffix",
            });
        }
        Ok(Self { index })
    }
}
impl WireEncode for MovementCommand {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        w.write_u16_le(0);
        w.write_u16_le(self.index);
        w.write_slice(&MOVEMENT_TRAILER);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientCommand<'a> {
    Verb(VerbInvocation<'a>),
    Movement(MovementCommand),
    Mouse(MouseCommand<'a>),
}
impl<'a> WireDecode<'a> for ClientCommand<'a> {
    fn decode(r: &mut WireReader<'a>) -> Result<Self, WireError> {
        match r.remaining().get(..2) {
            Some([0, 0]) => MovementCommand::decode(r).map(Self::Movement),
            Some([2, 0]) => VerbInvocation::decode(r).map(Self::Verb),
            Some([3..=9 | 0x1c..=0x1e, 0]) => MouseCommand::decode(r).map(Self::Mouse),
            _ => Err(WireError::InvalidValue {
                offset: r.position(),
                field: "client command prefix",
            }),
        }
    }
}
impl WireEncode for ClientCommand<'_> {
    fn encode(&self, w: &mut WireWriter) -> Result<(), WireError> {
        match self {
            Self::Verb(v) => v.encode(w),
            Self::Movement(v) => v.encode(w),
            Self::Mouse(v) => v.encode(w),
        }
    }
}

impl ClientCommand<'_> {
    #[must_use]
    pub fn physical_input_evidence(&self) -> PhysicalInputEvidence {
        match self {
            Self::Verb(_) => PhysicalInputEvidence::RegisteredVerb,
            Self::Movement(value) => PhysicalInputEvidence::MovementPulse(value.direction()),
            Self::Mouse(value) => match value.operation_kind().target_shape() {
                MouseTargetShape::OneTarget => {
                    PhysicalInputEvidence::MouseOneTarget(value.operation_kind())
                }
                MouseTargetShape::SourceAndTarget => {
                    PhysicalInputEvidence::MouseSourceAndTarget(value.operation_kind())
                }
                MouseTargetShape::Unknown => {
                    PhysicalInputEvidence::UnknownMouseOperation(value.operation)
                }
            },
        }
    }
}

pub mod kind {
    pub const INVOKE_VERB: u16 = 0x0002;
    pub const VIEW_READY: u16 = 0x000b;
    pub const INPUT_STATE: u16 = 0x000d;
}

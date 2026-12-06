//! Client UI, output, prompt, stat, browser, and sound packet codecs.

use crate::codec::{WireDecode, WireEncode, WireError, WireReader, WireWriter};
use crate::typed_value::{
    ClientReferenceClassMask, ClientReferenceRegistry, ClientTypedValue, ClientTypedValueSemantic,
};
use std::collections::HashMap;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IncomingTextState {
    message_count: u64,
    latest: Vec<u8>,
    latest_had_markup: bool,
    latest_had_controls: bool,
}

impl IncomingTextState {
    pub fn apply(&mut self, text: crate::wire::IncomingText<'_>) {
        self.message_count = self.message_count.saturating_add(1);
        self.latest.clear();
        self.latest.extend_from_slice(text.bytes);
        self.latest_had_markup = text.contains_markup_delimiter();
        self.latest_had_controls = text.contains_control_bytes();
    }

    pub const fn message_count(&self) -> u64 {
        self.message_count
    }

    pub fn latest(&self) -> &[u8] {
        &self.latest
    }

    pub const fn latest_had_markup(&self) -> bool {
        self.latest_had_markup
    }

    pub const fn latest_had_controls(&self) -> bool {
        self.latest_had_controls
    }
}

#[cfg(test)]
mod incoming_text_tests {
    use super::IncomingTextState;
    use crate::wire::IncomingText;

    #[test]
    fn state_preserves_latest_binary_message_and_classification() {
        let mut state = IncomingTextState::default();
        state.apply(IncomingText {
            bytes: &[0xff, b'<', 0x01],
        });
        assert_eq!(state.message_count(), 1);
        assert_eq!(state.latest(), &[0xff, b'<', 0x01]);
        assert!(state.latest_had_markup());
        assert!(state.latest_had_controls());
    }
}

/// The value tag captured for a text response to server prompt `0x0062`.
pub const PROMPT_REPLY_TEXT_TAG: u8 = 2;

/// Capture-backed client response to server prompt `0x0062`.
///
/// Desktop BYOND 516.1687 sends one generic typed value followed by the
/// correlating prompt id. Tag 2 has a capture-proven NUL-terminated text body;
/// other tags are retained losslessly until their inner grammars are proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptReply<'a> {
    pub value_tag: u8,
    /// Text bytes without their terminator for tag 2; otherwise the lossless
    /// bytes following the unresolved value tag.
    pub value: &'a [u8],
    pub prompt_id: u32,
}

impl<'a> WireDecode<'a> for PromptReply<'a> {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        if reader.remaining_len() < 5 {
            return Err(WireError::UnexpectedEof {
                offset: reader.position(),
                needed: 5,
                remaining: reader.remaining_len(),
            });
        }
        let value_len = reader.remaining_len() - 4;
        let encoded = reader.read_slice(value_len)?;
        // The desktop client uses the shared typed-value serializer here.
        // Validate every tag eagerly rather than treating malformed non-text
        // values as arbitrary bytes.
        crate::typed_value::ClientTypedValue::decode_exact(encoded)?;
        let value_tag = encoded[0];
        let value = if value_tag == PROMPT_REPLY_TEXT_TAG {
            let mut value_reader = WireReader::new(&encoded[1..]);
            let text = value_reader.read_c_bytes()?;
            value_reader.finish()?;
            text
        } else {
            &encoded[1..]
        };
        Ok(Self {
            value_tag,
            value,
            prompt_id: reader.read_u32_le()?,
        })
    }
}

impl WireEncode for PromptReply<'_> {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        self.typed_value()?;
        if self.value_tag == PROMPT_REPLY_TEXT_TAG {
            validate_c_bytes(self.value)?;
            writer.write_u8(self.value_tag);
            writer.write_c_bytes(self.value)?;
        } else {
            writer.write_u8(self.value_tag);
            writer.write_slice(self.value);
        }
        writer.write_u32_le(self.prompt_id);
        Ok(())
    }
}

/// Encode a prompt reply from the shared typed-value representation.
pub fn encode_prompt_reply_payload(
    prompt_id: u32,
    value: crate::typed_value::ClientTypedValue<'_>,
) -> Result<Vec<u8>, WireError> {
    let mut writer = WireWriter::new();
    value.encode(&mut writer)?;
    writer.write_u32_le(prompt_id);
    Ok(writer.into_inner())
}

impl<'a> PromptReply<'a> {
    /// Interpret this reply using the shared desktop-client value serializer.
    pub fn typed_value(self) -> Result<crate::typed_value::ClientTypedValue<'a>, WireError> {
        use crate::typed_value::ClientTypedValue;
        match self.value_tag {
            0 if self.value.len() == 5 => Ok(ClientTypedValue::TaggedZero {
                discriminator: self.value[0],
                scalar_bits: u32::from_le_bytes(
                    self.value[1..5].try_into().expect("length checked"),
                ),
            }),
            1 if self.value.len() == 4 => Ok(ClientTypedValue::NumberBits(u32::from_le_bytes(
                self.value.try_into().expect("length checked"),
            ))),
            2 => Ok(ClientTypedValue::Text(self.value)),
            3 => {
                let mut reader = WireReader::new(self.value);
                let first = reader.read_u16_le()?;
                let second = reader.read_u16_le()?;
                let trailing = reader.read_c_bytes()?;
                reader.finish()?;
                Ok(ClientTypedValue::TaggedThree {
                    first,
                    second,
                    trailing,
                })
            }
            4 => {
                let mut reader = WireReader::new(self.value);
                let bytes = reader.read_c_bytes()?;
                reader.finish()?;
                Ok(ClientTypedValue::TaggedFour(bytes))
            }
            _ => Err(WireError::InvalidValue {
                offset: 0,
                field: "client typed value",
            }),
        }
    }
}

/// Capture-backed client response to server alert `0x0092`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertReply<'a> {
    pub prompt_id: u32,
    pub button: &'a [u8],
}

impl<'a> WireDecode<'a> for AlertReply<'a> {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        Ok(Self {
            prompt_id: reader.read_u32_le()?,
            button: reader.read_c_bytes()?,
        })
    }
}

impl WireEncode for AlertReply<'_> {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        validate_c_bytes(self.button)?;
        writer.write_u32_le(self.prompt_id);
        writer.write_c_bytes(self.button)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertReplySelection<'a> {
    Button(&'a [u8]),
    /// The wire grammar and pinned receiver accept an empty selected-button
    /// string. Static evidence associates it with dismiss/close, but retained
    /// traffic does not distinguish window-close from programmatic cancel.
    EmptyDismissal,
}

impl<'a> AlertReply<'a> {
    pub const fn selection(self) -> AlertReplySelection<'a> {
        if self.button.is_empty() {
            AlertReplySelection::EmptyDismissal
        } else {
            AlertReplySelection::Button(self.button)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PendingUiRequest {
    Prompt { constraints: Option<(u32, u16)> },
    Alert { buttons: Vec<Vec<u8>> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCorrelationError {
    DuplicatePromptId(u32),
    UnknownPromptId(u32),
    WrongReplyKind(u32),
    UnknownAlertButton(u32),
    InvalidPromptValue,
}

/// Correlates client UI replies with outstanding server prompt identifiers.
#[derive(Debug, Clone, Default)]
pub struct UiCorrelationState {
    pending: BTreeMap<u32, PendingUiRequest>,
}

impl UiCorrelationState {
    pub fn register_prompt(&mut self, prompt_id: u32) -> Result<(), UiCorrelationError> {
        if self.pending.contains_key(&prompt_id) {
            return Err(UiCorrelationError::DuplicatePromptId(prompt_id));
        }
        self.pending
            .insert(prompt_id, PendingUiRequest::Prompt { constraints: None });
        Ok(())
    }

    pub fn register_prompt_request(
        &mut self,
        request: &PromptRequest<'_>,
    ) -> Result<(), UiCorrelationError> {
        if self.pending.contains_key(&request.prompt_id) {
            return Err(UiCorrelationError::DuplicatePromptId(request.prompt_id));
        }
        self.pending.insert(
            request.prompt_id,
            PendingUiRequest::Prompt {
                constraints: Some((request.input_flags, request.descriptor_flags)),
            },
        );
        Ok(())
    }

    pub fn register_alert(&mut self, request: &AlertRequest<'_>) -> Result<(), UiCorrelationError> {
        let effective_count = request.effective_button_count();
        let buttons = if effective_count == 0 {
            vec![b"OK".to_vec()]
        } else {
            request
                .buttons
                .iter()
                .take(effective_count)
                .map(|button| button.to_vec())
                .collect()
        };
        let value = PendingUiRequest::Alert { buttons };
        if self.pending.contains_key(&request.prompt_id) {
            return Err(UiCorrelationError::DuplicatePromptId(request.prompt_id));
        }
        self.pending.insert(request.prompt_id, value);
        Ok(())
    }

    pub fn accept_prompt(&mut self, reply: PromptReply<'_>) -> Result<(), UiCorrelationError> {
        reply
            .typed_value()
            .map_err(|_| UiCorrelationError::InvalidPromptValue)?;
        match self.pending.get(&reply.prompt_id) {
            Some(PendingUiRequest::Prompt { constraints })
                if constraints.is_none_or(|(input_flags, descriptor_flags)| {
                    PromptRequest {
                        title: &[],
                        default_value: &[],
                        help: &[],
                        input_flags,
                        descriptor_flags,
                        prompt_id: reply.prompt_id,
                    }
                    .accepts_value_tag(reply.value_tag)
                }) =>
            {
                self.pending.remove(&reply.prompt_id);
                Ok(())
            }
            Some(PendingUiRequest::Prompt { .. }) => Err(UiCorrelationError::InvalidPromptValue),
            Some(PendingUiRequest::Alert { .. }) => {
                Err(UiCorrelationError::WrongReplyKind(reply.prompt_id))
            }
            None => Err(UiCorrelationError::UnknownPromptId(reply.prompt_id)),
        }
    }

    pub fn accept_alert(&mut self, reply: AlertReply<'_>) -> Result<(), UiCorrelationError> {
        match self.pending.get(&reply.prompt_id) {
            Some(PendingUiRequest::Alert { buttons })
                if reply.button.is_empty()
                    || buttons
                        .iter()
                        .any(|button| button.as_slice() == reply.button) =>
            {
                self.pending.remove(&reply.prompt_id);
                Ok(())
            }
            Some(PendingUiRequest::Alert { .. }) => {
                Err(UiCorrelationError::UnknownAlertButton(reply.prompt_id))
            }
            Some(PendingUiRequest::Prompt { .. }) => {
                Err(UiCorrelationError::WrongReplyKind(reply.prompt_id))
            }
            None => Err(UiCorrelationError::UnknownPromptId(reply.prompt_id)),
        }
    }
}

/// Capture-backed payload of server packet `0x0062` in BYOND 516.1687.
///
/// The byte strings are deliberately not treated as UTF-8: BYOND text on this
/// transport is an opaque NUL-terminated byte sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptInputFlags(pub u32);

impl PromptInputFlags {
    pub const MOB: u32 = 0x0000_0001;
    pub const OBJ: u32 = 0x0000_0002;
    pub const TEXT: u32 = 0x0000_0004;
    pub const NUMBER: u32 = 0x0000_0008;
    pub const FILE: u32 = 0x0000_0010;
    pub const TURF: u32 = 0x0000_0020;
    pub const KEY: u32 = 0x0000_0040;
    pub const NULLABLE: u32 = 0x0000_0080;
    pub const AREA: u32 = 0x0000_0100;
    pub const ICON: u32 = 0x0000_0200;
    pub const SOUND: u32 = 0x0000_0400;
    pub const MESSAGE: u32 = 0x0000_0800;
    pub const ANYTHING: u32 = 0x0000_1000;
    pub const PASSWORD: u32 = 0x0000_2000;
    pub const COMMAND_TEXT: u32 = 0x0000_4000;
    pub const COLOR: u32 = 0x0002_0000;
    pub const REFERENCE_CLASSES: u32 = Self::MOB | Self::OBJ | Self::TURF | Self::AREA;

    pub const fn nullable(self) -> bool {
        self.0 & Self::NULLABLE != 0
    }

    pub const fn value_classes(self) -> u32 {
        self.0 & !Self::NULLABLE
    }

    pub const fn contains(self, class: u32) -> bool {
        self.value_classes() & class != 0
    }

    pub const fn reference_only(self) -> bool {
        let classes = self.value_classes();
        classes != 0 && classes & !Self::REFERENCE_CLASSES == 0
    }

    #[must_use]
    pub const fn reference_class_mask(self) -> Option<ClientReferenceClassMask> {
        let classes = self.value_classes() & Self::REFERENCE_CLASSES;
        if classes == 0 {
            return None;
        }
        let mut mask = ClientReferenceClassMask::empty();
        if classes & Self::MOB != 0 {
            mask = mask.union(ClientReferenceClassMask::MOB);
        }
        if classes & Self::OBJ != 0 {
            mask = mask.union(ClientReferenceClassMask::OBJ);
        }
        if classes & Self::TURF != 0 {
            mask = mask.union(ClientReferenceClassMask::TURF);
        }
        if classes & Self::AREA != 0 {
            mask = mask.union(ClientReferenceClassMask::AREA);
        }
        Some(mask)
    }
}

/// How the prompt obtains its choices. The choice values themselves are not
/// serialized in `0x0062`; the receiver resolves them outside this packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptChoiceSource {
    None,
    ExternalList,
    Unknown(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptReplyDisposition<'a> {
    /// Native close and programmatic cancellation converge to this exact null
    /// value before the packet writer; their causes are not wire-visible.
    NullDismissal,
    Value(crate::typed_value::ClientTypedValueSemantic<'a>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptRequest<'a> {
    pub title: &'a [u8],
    pub default_value: &'a [u8],
    pub help: &'a [u8],
    pub input_flags: u32,
    pub descriptor_flags: u16,
    pub prompt_id: u32,
}

impl PromptRequest<'_> {
    pub const fn input(self) -> PromptInputFlags {
        PromptInputFlags(self.input_flags)
    }

    pub const fn choice_source(self) -> PromptChoiceSource {
        match self.descriptor_flags {
            0 => PromptChoiceSource::None,
            0x4000 if self.input_flags == 0 => PromptChoiceSource::ExternalList,
            value => PromptChoiceSource::Unknown(value),
        }
    }

    /// Resolve a tag-3 reply through the server's caller-populated client-
    /// visible table and the prompt's declared atom classes.
    #[must_use]
    pub fn resolve_reference_reply<'r, T>(
        self,
        value: ClientTypedValue<'_>,
        registry: &'r ClientReferenceRegistry<T>,
    ) -> Option<&'r T> {
        let mask = self.input().reference_class_mask()?;
        let ClientTypedValueSemantic::Reference(reference) = value.semantic() else {
            return None;
        };
        registry.resolve(reference, mask)
    }

    /// Whether a reply's shared typed-value tag is compatible with the
    /// statically proven prompt classes. Unknown unions remain forward-safe.
    pub const fn accepts_value_tag(self, tag: u8) -> bool {
        if tag > 4 {
            return false;
        }
        if tag == 0 {
            return self.input().nullable()
                || (self.descriptor_flags == 0x4000 && self.input_flags == 0);
        }
        if self.descriptor_flags == 0x4000 && self.input_flags == 0 {
            // External lists may contain arbitrary DM values. Live receiver
            // probes confirm tags 2, 3, and 4 reach contextual conversion.
            return true;
        }
        let classes = self.input().value_classes();
        if classes == PromptInputFlags::NUMBER {
            return tag == 1;
        }
        if classes == PromptInputFlags::TEXT
            || classes == PromptInputFlags::MESSAGE
            || classes == PromptInputFlags::PASSWORD
            || classes == PromptInputFlags::COMMAND_TEXT
            || classes == PromptInputFlags::COLOR
        {
            return tag == 2;
        }
        if self.input().reference_only() {
            return tag == 2 || tag == 3;
        }
        if classes == PromptInputFlags::FILE
            || classes == PromptInputFlags::ICON
            || classes == PromptInputFlags::SOUND
        {
            return tag == 2 || tag == 4;
        }
        true
    }

    pub fn classify_reply<'a>(
        self,
        reply: PromptReply<'a>,
    ) -> Result<PromptReplyDisposition<'a>, UiCorrelationError> {
        if reply.prompt_id != self.prompt_id || !self.accepts_value_tag(reply.value_tag) {
            return Err(UiCorrelationError::InvalidPromptValue);
        }
        let value = reply
            .typed_value()
            .map_err(|_| UiCorrelationError::InvalidPromptValue)?;
        match value.semantic() {
            crate::typed_value::ClientTypedValueSemantic::Null => {
                Ok(PromptReplyDisposition::NullDismissal)
            }
            semantic => Ok(PromptReplyDisposition::Value(semantic)),
        }
    }
}

impl<'a> WireDecode<'a> for PromptRequest<'a> {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        Ok(Self {
            title: reader.read_c_bytes()?,
            default_value: reader.read_c_bytes()?,
            help: reader.read_c_bytes()?,
            input_flags: reader.read_u32_le()?,
            descriptor_flags: reader.read_u16_le()?,
            prompt_id: reader.read_u32_le()?,
        })
    }
}

impl WireEncode for PromptRequest<'_> {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        // Validate all strings before mutating a caller-owned writer.
        validate_c_bytes(self.title)?;
        validate_c_bytes(self.default_value)?;
        validate_c_bytes(self.help)?;
        writer.write_c_bytes(self.title)?;
        writer.write_c_bytes(self.default_value)?;
        writer.write_c_bytes(self.help)?;
        writer.write_u32_le(self.input_flags);
        writer.write_u16_le(self.descriptor_flags);
        writer.write_u32_le(self.prompt_id);
        Ok(())
    }
}

/// Capture-backed payload of server packet `0x0092` in BYOND 516.1687.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertRequest<'a> {
    pub prompt_id: u32,
    pub help: &'a [u8],
    pub title: &'a [u8],
    pub buttons: Vec<&'a [u8]>,
}

impl AlertRequest<'_> {
    /// Number of buttons retained by the client after trimming empty trailing
    /// labels. Zero causes the stock client to synthesize one `OK` button.
    pub fn effective_button_count(&self) -> usize {
        self.buttons
            .iter()
            .rposition(|button| !button.is_empty())
            .map_or(0, |index| index + 1)
    }

    pub fn default_button(&self) -> &[u8] {
        if self.effective_button_count() == 0 {
            b"OK"
        } else {
            self.buttons[0]
        }
    }

    pub fn uses_synthesized_ok(&self) -> bool {
        self.effective_button_count() == 0
    }
}

impl<'a> WireDecode<'a> for AlertRequest<'a> {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        let prompt_id = reader.read_u32_le()?;
        let help = reader.read_c_bytes()?;
        let title = reader.read_c_bytes()?;
        let count = usize::from(reader.read_u16_le()?);
        if count > 3 {
            return Err(WireError::LengthLimit {
                length: count,
                maximum: 3,
            });
        }
        // Each button needs at least a terminator. This bounds allocation by
        // bytes actually present in the already transport-bounded payload.
        if count > reader.remaining_len() {
            return Err(WireError::LengthLimit {
                length: count,
                maximum: reader.remaining_len(),
            });
        }
        let mut buttons = Vec::with_capacity(count);
        for _ in 0..count {
            buttons.push(reader.read_c_bytes()?);
        }
        Ok(Self {
            prompt_id,
            help,
            title,
            buttons,
        })
    }
}

impl WireEncode for AlertRequest<'_> {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        if self.buttons.len() > 3 {
            return Err(WireError::LengthLimit {
                length: self.buttons.len(),
                maximum: 3,
            });
        }
        let count = u16::try_from(self.buttons.len()).map_err(|_| WireError::LengthOverflow {
            length: self.buttons.len(),
            field: "u16",
        })?;
        validate_c_bytes(self.help)?;
        validate_c_bytes(self.title)?;
        for button in &self.buttons {
            validate_c_bytes(button)?;
        }
        writer.write_u32_le(self.prompt_id);
        writer.write_c_bytes(self.help)?;
        writer.write_c_bytes(self.title)?;
        writer.write_u16_le(count);
        for button in &self.buttons {
            writer.write_c_bytes(button)?;
        }
        Ok(())
    }
}

fn validate_c_bytes(value: &[u8]) -> Result<(), WireError> {
    match value.iter().position(|byte| *byte == 0) {
        Some(offset) => Err(WireError::InteriorNul { offset }),
        None => Ok(()),
    }
}

pub const CLIENT_STAT_PANEL_SELECTION_TYPE: u16 = 0x006b;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatPanelSelection<'a> {
    pub panel_index: u16,
    pub generation: u8,
    pub panel_name: &'a [u8],
}

impl<'a> WireDecode<'a> for StatPanelSelection<'a> {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        Ok(Self {
            panel_index: reader.read_u16_le()?,
            generation: reader.read_u8()?,
            panel_name: reader.read_c_bytes()?,
        })
    }
}

impl WireEncode for StatPanelSelection<'_> {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        validate_c_bytes(self.panel_name)?;
        writer.write_u16_le(self.panel_index);
        writer.write_u8(self.generation);
        writer.write_c_bytes(self.panel_name)
    }
}

pub use crate::wire::{
    BROWSER_CONTENT_TYPE, BrowserContent, DEFAULT_MAX_BROWSER_HTML_LEN,
    DEFAULT_MAX_BROWSER_OPTIONS_LEN, DEFAULT_MAX_INTERFACE_DEFINITION_LEN,
    DEFAULT_MAX_TARGETED_OUTPUT_CONTROL_LEN, DEFAULT_MAX_TARGETED_OUTPUT_VALUE_LEN,
    DEFAULT_MAX_WINSET_CONTROL_LEN, DEFAULT_MAX_WINSET_PARAMETERS_LEN,
    INTERFACE_DEFINITION_RESERVED_WORD, INTERFACE_DEFINITION_TYPE, InterfaceDefinition,
    InterfaceDefinitionEncoding, InterfaceDefinitionMode, SERVER_ALERT_TYPE, SERVER_PROMPT_TYPE,
    SOUND_COMMAND_TYPE, ServerAlert, ServerTextPrompt, SoundCommand, SoundExtension,
    SoundSpatialExtension, StatPanelDelta, StatPanelRefresh, StatPanelUpdate, StatRow, StatValue,
    TARGETED_OUTPUT_TYPE, TargetedOutput, WINSET_TYPE, WinsetCommand, decode_browser_content,
    decode_browser_content_with_limits, decode_interface_definition,
    decode_interface_definition_with_limit, decode_server_alert, decode_server_text_prompt,
    decode_sound_command, decode_stat_panel_delta, decode_stat_panel_refresh,
    decode_stat_panel_update, decode_stat_rows, decode_targeted_output,
    decode_targeted_output_with_limits, decode_winset_command, decode_winset_command_with_limits,
    encode_browser_content_payload, encode_browser_content_payload_with_limits,
    encode_interface_definition_encoding_with_limit, encode_interface_definition_payload,
    encode_interface_definition_payload_with_limit, encode_sound_command_payload,
    encode_targeted_output_payload, encode_targeted_output_payload_with_limits,
    encode_winset_command_payload, encode_winset_command_payload_with_limits,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetedOutputValue<'a> {
    Text(&'a str),
    LegacyBytes(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetedOutputDestination<'a> {
    Default,
    Control(&'a [u8]),
    ControlProperty {
        control: &'a [u8],
        property: &'a [u8],
    },
}

impl TargetedOutput<'_> {
    /// The receiver consumes the first field as display bytes. Static paths do
    /// not expose a typed-value tag; non-text DM values are formatted by the
    /// server before this packet is emitted.
    pub fn value_kind(&self) -> TargetedOutputValue<'_> {
        std::str::from_utf8(self.text)
            .map(TargetedOutputValue::Text)
            .unwrap_or(TargetedOutputValue::LegacyBytes(self.text))
    }

    /// Split the receiver's `control[:property]` destination syntax without
    /// normalizing either component.
    pub fn destination(&self) -> TargetedOutputDestination<'_> {
        if self.control.is_empty() {
            return TargetedOutputDestination::Default;
        }
        match self.control.iter().position(|byte| *byte == b':') {
            Some(offset) if offset > 0 && offset + 1 < self.control.len() => {
                TargetedOutputDestination::ControlProperty {
                    control: &self.control[..offset],
                    property: &self.control[offset + 1..],
                }
            }
            _ => TargetedOutputDestination::Control(self.control),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TargetedOutputKey {
    pub control: Vec<u8>,
    pub property: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetedOutputEntry {
    pub value: Vec<u8>,
    pub update_count: u64,
}

/// Per-client latest-output state. Keeping only the latest value bounds state
/// independently of how many output packets a world emits.
#[derive(Debug, Clone, Default)]
pub struct TargetedOutputState {
    entries: HashMap<TargetedOutputKey, TargetedOutputEntry>,
}

impl TargetedOutputState {
    pub fn apply(&mut self, output: &TargetedOutput<'_>) -> &TargetedOutputEntry {
        let key = match output.destination() {
            TargetedOutputDestination::Default => TargetedOutputKey {
                control: Vec::new(),
                property: None,
            },
            TargetedOutputDestination::Control(control) => TargetedOutputKey {
                control: control.to_vec(),
                property: None,
            },
            TargetedOutputDestination::ControlProperty { control, property } => TargetedOutputKey {
                control: control.to_vec(),
                property: Some(property.to_vec()),
            },
        };
        let entry = self.entries.entry(key).or_insert(TargetedOutputEntry {
            value: Vec::new(),
            update_count: 0,
        });
        entry.value.clear();
        entry.value.extend_from_slice(output.text);
        entry.update_count = entry.update_count.saturating_add(1);
        entry
    }

    pub fn get(&self, control: &[u8], property: Option<&[u8]>) -> Option<&TargetedOutputEntry> {
        self.entries.get(&TargetedOutputKey {
            control: control.to_vec(),
            property: property.map(<[u8]>::to_vec),
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Losslessly encode the capture-backed stat-panel envelope. `rows` remains a
/// bounded raw section because its typed decoder is intentionally separate.
pub fn encode_stat_panel_update_payload(value: &StatPanelUpdate<'_>) -> Result<Vec<u8>, WireError> {
    let panel_count = u16::try_from(value.panels.len()).map_err(|_| WireError::LengthOverflow {
        length: value.panels.len(),
        field: "u16 stat panel count",
    })?;
    for panel in &value.panels {
        validate_c_bytes(panel)?;
    }
    let mut out = Vec::with_capacity(
        15 + value
            .panels
            .iter()
            .map(|panel| panel.len() + 1)
            .sum::<usize>()
            + 13
            + value.rows.len(),
    );
    out.extend_from_slice(&value.fixed_prefix);
    out.extend_from_slice(&panel_count.to_le_bytes());
    for panel in &value.panels {
        out.extend_from_slice(panel);
        out.push(0);
    }
    out.extend_from_slice(&value.control);
    out.extend_from_slice(&value.row_count.to_le_bytes());
    out.extend_from_slice(value.rows);
    Ok(out)
}

/// Encode the proven stat row grammar followed by its two-byte snapshot trailer.
pub fn encode_stat_rows_payload(
    rows: &[StatRow<'_>],
    trailer: [u8; 2],
) -> Result<Vec<u8>, WireError> {
    let mut out = Vec::new();
    for row in rows {
        validate_c_bytes(row.label)?;
        out.extend_from_slice(row.label);
        out.push(0);
        match row.value {
            StatValue::Null => out.push(0),
            StatValue::Text(text) => {
                validate_c_bytes(text)?;
                out.push(6);
                out.extend_from_slice(text);
                out.push(0);
            }
            StatValue::NumberBits(bits) => {
                out.push(0x2a);
                out.extend_from_slice(&bits.to_le_bytes());
            }
            StatValue::ReferenceType1(bytes) => {
                if bytes.len() != 8 {
                    return Err(WireError::InvalidValue {
                        offset: 0,
                        field: "stat reference type 1",
                    });
                }
                out.push(1);
                out.extend_from_slice(bytes);
            }
            StatValue::ReferenceType3(bytes) => {
                if bytes.len() != 10 {
                    return Err(WireError::InvalidValue {
                        offset: 0,
                        field: "stat reference type 3",
                    });
                }
                out.push(3);
                out.extend_from_slice(bytes);
            }
        }
        out.extend_from_slice(&row.row_id.to_le_bytes());
    }
    out.extend_from_slice(&trailer);
    Ok(out)
}

/// Encode the flag-zero incremental stat form, including its ordered deletion
/// indexes after the addition records.
pub fn encode_stat_panel_delta_payload(value: &StatPanelDelta<'_>) -> Result<Vec<u8>, WireError> {
    let addition_count =
        u16::try_from(value.additions.len()).map_err(|_| WireError::LengthOverflow {
            length: value.additions.len(),
            field: "u16 stat addition count",
        })?;
    let deletion_count =
        u16::try_from(value.deletions.len()).map_err(|_| WireError::LengthOverflow {
            length: value.deletions.len(),
            field: "u16 stat deletion count",
        })?;
    let mut out = vec![0, value.generation];
    out.extend_from_slice(&addition_count.to_le_bytes());
    out.extend_from_slice(&encode_stat_rows_payload(
        &value.additions,
        deletion_count.to_le_bytes(),
    )?);
    for deletion in &value.deletions {
        out.extend_from_slice(&deletion.to_le_bytes());
    }
    Ok(out)
}

pub fn encode_stat_panel_refresh_payload(
    value: &StatPanelRefresh<'_>,
) -> Result<Vec<u8>, WireError> {
    let panel_count = u16::try_from(value.panels.len()).map_err(|_| WireError::LengthOverflow {
        length: value.panels.len(),
        field: "u16 stat panel count",
    })?;
    let addition_count =
        u16::try_from(value.additions.len()).map_err(|_| WireError::LengthOverflow {
            length: value.additions.len(),
            field: "u16 stat addition count",
        })?;
    let deletion_count =
        u16::try_from(value.deletions.len()).map_err(|_| WireError::LengthOverflow {
            length: value.deletions.len(),
            field: "u16 stat deletion count",
        })?;
    let mut out = vec![0x06, value.generation];
    out.extend_from_slice(&panel_count.to_le_bytes());
    for panel in &value.panels {
        validate_c_bytes(panel)?;
        out.extend_from_slice(panel);
        out.push(0);
    }
    out.extend_from_slice(&value.selected_panel.to_le_bytes());
    out.extend_from_slice(&addition_count.to_le_bytes());
    out.extend_from_slice(&encode_stat_rows_payload(
        &value.additions,
        deletion_count.to_le_bytes(),
    )?);
    for deletion in &value.deletions {
        out.extend_from_slice(&deletion.to_le_bytes());
    }
    Ok(out)
}

/// Encode a stat snapshot from typed rows while checking that its declared
/// count and raw row section cannot diverge.
pub fn encode_typed_stat_panel_update_payload(
    value: &StatPanelUpdate<'_>,
    rows: &[StatRow<'_>],
) -> Result<Vec<u8>, WireError> {
    if value.fixed_prefix[..2] != [0x0f, 0x01] {
        return Err(WireError::InvalidValue {
            offset: 0,
            field: "full stat snapshot flags/generation",
        });
    }
    let row_count = u16::try_from(rows.len()).map_err(|_| WireError::LengthOverflow {
        length: rows.len(),
        field: "u16 stat row count",
    })?;
    if value.row_count != row_count {
        return Err(WireError::InvalidValue {
            offset: 0,
            field: "stat row count",
        });
    }
    let encoded_rows = encode_stat_rows_payload(rows, [0; 2])?;
    encode_stat_panel_update_payload(&StatPanelUpdate {
        rows: &encoded_rows,
        ..value.clone()
    })
}

/// Statically proven leading `0x006a` stat-update flag byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatUpdateFlags(u8);

impl StatUpdateFlags {
    pub const CLEAR_ROWS: u8 = 0x01;
    pub const REPLACE_PANELS: u8 = 0x02;
    pub const SELECT_PANEL: u8 = 0x04;
    pub const SET_LOCATION: u8 = 0x08;
    pub const KNOWN_MASK: u8 = 0x0f;

    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }
    pub const fn raw(self) -> u8 {
        self.0
    }
    pub const fn clears_rows(self) -> bool {
        self.0 & Self::CLEAR_ROWS != 0
    }
    pub const fn replaces_panels(self) -> bool {
        self.0 & Self::REPLACE_PANELS != 0
    }
    pub const fn selects_panel(self) -> bool {
        self.0 & Self::SELECT_PANEL != 0
    }
    pub const fn sets_location(self) -> bool {
        self.0 & Self::SET_LOCATION != 0
    }
    pub const fn unknown_bits(self) -> u8 {
        self.0 & !Self::KNOWN_MASK
    }
}

impl StatPanelUpdate<'_> {
    pub const fn update_flags(&self) -> StatUpdateFlags {
        StatUpdateFlags::from_raw(self.fixed_prefix[0])
    }

    pub const fn generation(&self) -> u8 {
        self.fixed_prefix[1]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedStatValue {
    Null,
    Text(Vec<u8>),
    NumberBits(u32),
    ReferenceType1([u8; 8]),
    ReferenceType3([u8; 10]),
}

impl From<StatValue<'_>> for OwnedStatValue {
    fn from(value: StatValue<'_>) -> Self {
        match value {
            StatValue::Null => Self::Null,
            StatValue::Text(text) => Self::Text(text.to_vec()),
            StatValue::NumberBits(bits) => Self::NumberBits(bits),
            StatValue::ReferenceType1(bytes) => {
                Self::ReferenceType1(bytes.try_into().expect("decoder guarantees width"))
            }
            StatValue::ReferenceType3(bytes) => {
                Self::ReferenceType3(bytes.try_into().expect("decoder guarantees width"))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedStatRow {
    pub label: Vec<u8>,
    pub value: OwnedStatValue,
    pub row_id: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatPanelStateError {
    InvalidRows,
    DuplicateRowId(u16),
    StaleGeneration { expected: u8, received: u8 },
    InvalidRowIndex(u16),
    InvalidPanelIndex(u16),
    PanelNameMismatch { index: u16 },
}

/// Validates snapshot row identity and retains the latest advertised panels.
#[derive(Debug, Clone, Default)]
pub struct StatPanelState {
    panels: Vec<Vec<u8>>,
    row_ids: BTreeSet<u16>,
    rows: Vec<OwnedStatRow>,
    generation: u8,
    selected_panel: Option<u16>,
}

impl StatPanelState {
    pub fn apply(&mut self, update: &StatPanelUpdate<'_>) -> Result<(), StatPanelStateError> {
        let rows = decode_stat_rows(update).map_err(|_| StatPanelStateError::InvalidRows)?;
        let mut ids = BTreeSet::new();
        for row in &rows {
            if !ids.insert(row.row_id) {
                return Err(StatPanelStateError::DuplicateRowId(row.row_id));
            }
        }
        self.panels = update.panels.iter().map(|panel| panel.to_vec()).collect();
        self.row_ids = ids;
        self.rows = rows
            .into_iter()
            .map(|row| OwnedStatRow {
                label: row.label.to_vec(),
                value: row.value.into(),
                row_id: row.row_id,
            })
            .collect();
        self.generation = update.fixed_prefix[1].max(1);
        self.selected_panel = None;
        Ok(())
    }

    pub fn apply_delta(&mut self, delta: &StatPanelDelta<'_>) -> Result<(), StatPanelStateError> {
        if delta.generation != 0 && self.generation != 0 && delta.generation != self.generation {
            return Err(StatPanelStateError::StaleGeneration {
                expected: self.generation,
                received: delta.generation,
            });
        }
        let mut rows = self.rows.clone();
        for row in &delta.additions {
            let index = usize::from(row.row_id);
            let owned = OwnedStatRow {
                label: row.label.to_vec(),
                value: row.value.into(),
                row_id: row.row_id,
            };
            if index < rows.len() {
                rows[index] = owned;
            } else if index == rows.len() {
                rows.push(owned);
            } else {
                return Err(StatPanelStateError::InvalidRowIndex(row.row_id));
            }
        }
        for deletion in &delta.deletions {
            let index = usize::from(*deletion);
            if index >= rows.len() {
                return Err(StatPanelStateError::InvalidRowIndex(*deletion));
            }
            rows.remove(index);
            for (index, row) in rows.iter_mut().enumerate().skip(index) {
                row.row_id = u16::try_from(index).expect("row indexes originate as u16");
            }
        }
        self.rows = rows;
        self.row_ids = self.rows.iter().map(|row| row.row_id).collect();
        if delta.generation == 0 {
            self.generation = 1;
        } else if self.generation == 0 {
            self.generation = delta.generation;
        }
        Ok(())
    }

    pub fn panels(&self) -> &[Vec<u8>] {
        &self.panels
    }

    pub fn apply_refresh(
        &mut self,
        refresh: &StatPanelRefresh<'_>,
    ) -> Result<(), StatPanelStateError> {
        let mut next = self.clone();
        next.apply_delta(&StatPanelDelta {
            generation: refresh.generation,
            additions: refresh.additions.clone(),
            deletions: refresh.deletions.clone(),
        })?;
        next.panels = refresh.panels.iter().map(|panel| panel.to_vec()).collect();
        next.selected_panel = Some(refresh.selected_panel);
        *self = next;
        Ok(())
    }

    pub fn has_row(&self, row_id: u16) -> bool {
        self.row_ids.contains(&row_id)
    }

    /// Rows in client display order. A full `0x0f 0x01` snapshot replaces
    /// this vector, so omission removes a row and packet order reorders it.
    pub fn rows(&self) -> &[OwnedStatRow] {
        &self.rows
    }

    pub const fn generation(&self) -> u8 {
        self.generation
    }

    pub const fn selected_panel(&self) -> Option<u16> {
        self.selected_panel
    }

    /// Validate a client `0x006b` selection against the latest advertised
    /// panel generation and name before committing it.
    pub fn accept_selection(
        &mut self,
        selection: StatPanelSelection<'_>,
    ) -> Result<(), StatPanelStateError> {
        if self.generation != 0 && selection.generation != self.generation {
            return Err(StatPanelStateError::StaleGeneration {
                expected: self.generation,
                received: selection.generation,
            });
        }
        let panel = self.panels.get(usize::from(selection.panel_index)).ok_or(
            StatPanelStateError::InvalidPanelIndex(selection.panel_index),
        )?;
        if panel.as_slice() != selection.panel_name {
            return Err(StatPanelStateError::PanelNameMismatch {
                index: selection.panel_index,
            });
        }
        self.selected_panel = Some(selection.panel_index);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinsetAssignment<'a> {
    pub property: &'a [u8],
    pub value: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedWinsetAssignment<'a> {
    pub raw: &'a [u8],
    pub property: &'a [u8],
    pub raw_value: &'a [u8],
    pub value: Vec<u8>,
    pub quoted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinsetParseError {
    MissingEquals { offset: usize },
    EmptyProperty { offset: usize },
    UnterminatedQuote { offset: usize },
    DanglingEscape { offset: usize },
}

fn winset_assignment_ranges(parameters: &[u8]) -> Result<Vec<(usize, usize)>, WinsetParseError> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (offset, byte) in parameters.iter().copied().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            quoted = !quoted;
        } else if byte == b';' && !quoted {
            if start != offset {
                ranges.push((start, offset));
            }
            start = offset + 1;
        }
    }
    if escaped {
        return Err(WinsetParseError::DanglingEscape {
            offset: parameters.len() - 1,
        });
    }
    if quoted {
        return Err(WinsetParseError::UnterminatedQuote { offset: start });
    }
    if start != parameters.len() {
        ranges.push((start, parameters.len()));
    }
    Ok(ranges)
}

fn decode_winset_value(value: &[u8], base: usize) -> Result<(Vec<u8>, bool), WinsetParseError> {
    let mut decoded = Vec::with_capacity(value.len());
    let mut quoted = false;
    let mut escaped = false;
    let mut had_quote = false;
    for (index, byte) in value.iter().copied().enumerate() {
        if escaped {
            decoded.push(byte);
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            quoted = !quoted;
            had_quote = true;
        } else {
            decoded.push(byte);
        }
        if index + 1 == value.len() && escaped {
            return Err(WinsetParseError::DanglingEscape {
                offset: base + index,
            });
        }
    }
    if quoted {
        return Err(WinsetParseError::UnterminatedQuote { offset: base });
    }
    Ok((decoded, had_quote))
}

impl WinsetCommand<'_> {
    pub fn assignments(&self) -> Result<Vec<ParsedWinsetAssignment<'_>>, WinsetParseError> {
        let mut parsed = Vec::new();
        for (start, end) in winset_assignment_ranges(self.parameters)? {
            let raw = &self.parameters[start..end];
            let equals = raw
                .iter()
                .position(|byte| *byte == b'=')
                .ok_or(WinsetParseError::MissingEquals { offset: start })?;
            if equals == 0 {
                return Err(WinsetParseError::EmptyProperty { offset: start });
            }
            let property = &raw[..equals];
            if property.iter().any(|byte| matches!(byte, b'"' | b'\\')) {
                return Err(WinsetParseError::EmptyProperty { offset: start });
            }
            let raw_value = &raw[equals + 1..];
            let (value, quoted) = decode_winset_value(raw_value, start + equals + 1)?;
            parsed.push(ParsedWinsetAssignment {
                raw,
                property,
                raw_value,
                value,
                quoted,
            });
        }
        Ok(parsed)
    }

    pub fn simple_assignments(&self) -> Option<Vec<WinsetAssignment<'_>>> {
        self.assignments()
            .ok()?
            .into_iter()
            .map(|assignment| {
                (!assignment.quoted && assignment.value == assignment.raw_value).then_some(
                    WinsetAssignment {
                        property: assignment.property,
                        value: assignment.raw_value,
                    },
                )
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WinsetStateKey {
    pub control: Vec<u8>,
    pub property: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinsetStateError {
    Parse(WinsetParseError),
    MissingQualifiedControl(Vec<u8>),
}

#[derive(Debug, Clone, Default)]
pub struct WinsetState {
    properties: HashMap<WinsetStateKey, Vec<u8>>,
}

impl WinsetState {
    pub fn apply(&mut self, command: &WinsetCommand<'_>) -> Result<(), WinsetStateError> {
        let assignments = command.assignments().map_err(WinsetStateError::Parse)?;
        let mut updates = Vec::with_capacity(assignments.len());
        for assignment in assignments {
            let (control, property) = if command.control.is_empty() {
                let separator = assignment
                    .property
                    .iter()
                    .rposition(|byte| *byte == b'.')
                    .ok_or_else(|| {
                        WinsetStateError::MissingQualifiedControl(assignment.property.to_vec())
                    })?;
                if separator == 0 || separator + 1 == assignment.property.len() {
                    return Err(WinsetStateError::MissingQualifiedControl(
                        assignment.property.to_vec(),
                    ));
                }
                (
                    &assignment.property[..separator],
                    &assignment.property[separator + 1..],
                )
            } else {
                (command.control, assignment.property)
            };
            updates.push((
                WinsetStateKey {
                    control: control.to_vec(),
                    property: property.to_vec(),
                },
                assignment.value,
            ));
        }
        for (key, value) in updates {
            self.properties.insert(key, value);
        }
        Ok(())
    }

    pub fn get(&self, control: &[u8], property: &[u8]) -> Option<&[u8]> {
        self.properties
            .get(&WinsetStateKey {
                control: control.to_vec(),
                property: property.to_vec(),
            })
            .map(Vec::as_slice)
    }
}

/// Capture-proven interpretation of the final byte in server browser packet
/// `0x0084`. Unknown values remain representable by [`BrowserOperation::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserOperation {
    InstallOrUpdate,
    Close,
    /// Operation byte one with content. The pinned close path requires an
    /// empty HTML field, so this is retained but cannot be applied as a close.
    CloseWithContent,
    Unknown(u8),
}

impl BrowserContent<'_> {
    pub const fn operation_kind(&self) -> BrowserOperation {
        match self.operation {
            0 => BrowserOperation::InstallOrUpdate,
            1 if self.html.is_empty() => BrowserOperation::Close,
            1 => BrowserOperation::CloseWithContent,
            value => BrowserOperation::Unknown(value),
        }
    }
}

pub fn encode_browser_install_or_update_payload(
    html: &[u8],
    options: &[u8],
) -> Result<Vec<u8>, crate::transport::DecodeError> {
    encode_browser_content_payload(html, options, 0)
}

pub fn encode_browser_close_payload(
    options: &[u8],
) -> Result<Vec<u8>, crate::transport::DecodeError> {
    encode_browser_content_payload(b"", options, 1)
}

/// Lossless view of one semicolon-delimited `browse()` option. Only fields
/// whose receiver syntax is established are promoted; everything else keeps
/// its original key/value bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserOptionField<'a> {
    Window(&'a [u8]),
    Size {
        width: u16,
        height: u16,
    },
    CanClose(bool),
    Cache(bool),
    File(&'a [u8]),
    Unknown {
        key: &'a [u8],
        value: Option<&'a [u8]>,
    },
}

fn browser_bool(value: &[u8]) -> Option<bool> {
    match value {
        b"0" | b"false" => Some(false),
        b"1" | b"true" => Some(true),
        _ => None,
    }
}

fn browser_size(value: &[u8]) -> Option<(u16, u16)> {
    let separator = value.iter().position(|byte| matches!(byte, b'x' | b'X'))?;
    let width = std::str::from_utf8(&value[..separator])
        .ok()?
        .parse()
        .ok()?;
    let height = std::str::from_utf8(&value[separator + 1..])
        .ok()?
        .parse()
        .ok()?;
    Some((width, height))
}

/// Parse options without normalization so re-encoding can continue using the
/// original `BrowserContent::options` bytes.
pub fn parse_browser_options(options: &[u8]) -> Vec<BrowserOptionField<'_>> {
    options
        .split(|byte| *byte == b';')
        .filter(|field| !field.is_empty())
        .map(|field| {
            let equals = field.iter().position(|byte| *byte == b'=');
            let (key, value) = match equals {
                Some(offset) => (&field[..offset], Some(&field[offset + 1..])),
                None => (field, None),
            };
            match (key, value) {
                (b"window", Some(value)) => BrowserOptionField::Window(value),
                (b"size", Some(value)) => browser_size(value)
                    .map(|(width, height)| BrowserOptionField::Size { width, height })
                    .unwrap_or(BrowserOptionField::Unknown {
                        key,
                        value: Some(value),
                    }),
                (b"can_close", Some(value)) => browser_bool(value)
                    .map(BrowserOptionField::CanClose)
                    .unwrap_or(BrowserOptionField::Unknown {
                        key,
                        value: Some(value),
                    }),
                (b"cache", Some(value)) => browser_bool(value)
                    .map(BrowserOptionField::Cache)
                    .unwrap_or(BrowserOptionField::Unknown {
                        key,
                        value: Some(value),
                    }),
                (b"file", Some(value)) => BrowserOptionField::File(value),
                _ => BrowserOptionField::Unknown { key, value },
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserWindowState {
    pub html: Vec<u8>,
    pub raw_options: Vec<u8>,
    pub size: Option<(u16, u16)>,
    pub can_close: Option<bool>,
    pub cache: Option<bool>,
    pub file: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserStateError {
    CloseWithContent,
    UnknownOperation(u8),
}

/// Per-client browser-window state. An absent `window=` targets BYOND's
/// unnamed/default browser, represented by an empty key.
#[derive(Debug, Clone, Default)]
pub struct BrowserStateTracker {
    windows: HashMap<Vec<u8>, BrowserWindowState>,
}

impl BrowserStateTracker {
    pub fn apply(&mut self, content: &BrowserContent<'_>) -> Result<(), BrowserStateError> {
        let fields = parse_browser_options(content.options);
        let mut window = Vec::new();
        let mut size = None;
        let mut can_close = None;
        let mut cache = None;
        let mut file = None;
        for field in fields {
            match field {
                BrowserOptionField::Window(value) => window = value.to_vec(),
                BrowserOptionField::Size { width, height } => size = Some((width, height)),
                BrowserOptionField::CanClose(value) => can_close = Some(value),
                BrowserOptionField::Cache(value) => cache = Some(value),
                BrowserOptionField::File(value) => file = Some(value.to_vec()),
                BrowserOptionField::Unknown { .. } => {}
            }
        }
        match content.operation_kind() {
            BrowserOperation::InstallOrUpdate => {
                self.windows.insert(
                    window,
                    BrowserWindowState {
                        html: content.html.to_vec(),
                        raw_options: content.options.to_vec(),
                        size,
                        can_close,
                        cache,
                        file,
                    },
                );
                Ok(())
            }
            BrowserOperation::Close => {
                self.windows.remove(&window);
                Ok(())
            }
            BrowserOperation::CloseWithContent => Err(BrowserStateError::CloseWithContent),
            BrowserOperation::Unknown(value) => Err(BrowserStateError::UnknownOperation(value)),
        }
    }

    pub fn window(&self, name: &[u8]) -> Option<&BrowserWindowState> {
        self.windows.get(name)
    }

    pub fn len(&self) -> usize {
        self.windows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }
}

/// Independently varied sound flags identified by 516.1687 captures.
pub const SOUND_FLAG_REPEAT: u32 = 0x0001_0000;
pub const SOUND_FLAG_WAIT: u32 = 0x0100_0000;

/// Target DM language values for `/sound.status`. They map to the properties
/// extension status byte, deliberately not to the packet's base flag word.
pub const DM_SOUND_STATUS_MUTE: u32 = 1;
pub const DM_SOUND_STATUS_PAUSED: u32 = 2;
pub const DM_SOUND_STATUS_STREAM: u32 = 4;
pub const DM_SOUND_STATUS_UPDATE: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmSoundStatus {
    Mute,
    Paused,
    Stream,
    Update,
}

impl DmSoundStatus {
    pub const fn value(self) -> u32 {
        match self {
            Self::Mute => DM_SOUND_STATUS_MUTE,
            Self::Paused => DM_SOUND_STATUS_PAUSED,
            Self::Stream => DM_SOUND_STATUS_STREAM,
            Self::Update => DM_SOUND_STATUS_UPDATE,
        }
    }

    pub const fn wire_mapping(self) -> SoundStatusWireMapping {
        SoundStatusWireMapping::PropertiesStatusByte(self.value() as u8)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmSoundSpatialAxis {
    X,
    Y,
    Z,
}

impl DmSoundSpatialAxis {
    pub const fn wire_mapping(self) -> SoundSpatialWireMapping {
        SoundSpatialWireMapping::MarkerTwoFloatVector
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundStatusWireMapping {
    PropertiesStatusByte(u8),
    NotInFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundStatusFlags(u8);

impl SoundStatusFlags {
    pub const KNOWN_MASK: u8 = DM_SOUND_STATUS_MUTE as u8
        | DM_SOUND_STATUS_PAUSED as u8
        | DM_SOUND_STATUS_STREAM as u8
        | DM_SOUND_STATUS_UPDATE as u8;

    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }
    pub const fn raw(self) -> u8 {
        self.0
    }
    pub const fn mute(self) -> bool {
        self.0 & DM_SOUND_STATUS_MUTE as u8 != 0
    }
    pub const fn paused(self) -> bool {
        self.0 & DM_SOUND_STATUS_PAUSED as u8 != 0
    }
    pub const fn stream(self) -> bool {
        self.0 & DM_SOUND_STATUS_STREAM as u8 != 0
    }
    pub const fn update(self) -> bool {
        self.0 & DM_SOUND_STATUS_UPDATE as u8 != 0
    }
    pub const fn unknown_bits(self) -> u8 {
        self.0 & !Self::KNOWN_MASK
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundSpatialWireMapping {
    MarkerTwoFloatVector,
}

/// Lossless sound flag view with independently varied repeat and wait bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundFlags(u32);

impl SoundFlags {
    pub const KNOWN_MASK: u32 = SOUND_FLAG_REPEAT | SOUND_FLAG_WAIT;

    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }

    pub const fn repeats(self) -> bool {
        self.0 & SOUND_FLAG_REPEAT != 0
    }

    pub const fn waits(self) -> bool {
        self.0 & SOUND_FLAG_WAIT != 0
    }

    pub const fn unknown_bits(self) -> u32 {
        self.0 & !Self::KNOWN_MASK
    }

    pub const fn status_mapping(self) -> SoundStatusWireMapping {
        SoundStatusWireMapping::NotInFlags
    }
}

/// Capture-backed interpretation of the extension's environment byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEnvironment {
    Default,
    Preset(u8),
}

/// Capture-backed interpretation of the extension's frequency word.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoundFrequency {
    Default,
    Hertz(f32),
}

/// Lossless view of the captured one-byte stereo pan field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundPan {
    Centered,
    Encoded(u8),
}

impl SoundPan {
    pub const fn wire(self) -> u8 {
        match self {
            Self::Centered => 0x80,
            Self::Encoded(value) => value,
        }
    }

    /// Approximate DM pan on its -100..100 scale.
    pub fn dm_approx(self) -> f32 {
        (f32::from(self.wire()) - 128.0) * (100.0 / 127.0)
    }
}

/// Exact conversion between DM's bounded volume scale and the wire byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundVolume(u8);

impl SoundVolume {
    pub const fn from_wire(wire: u8) -> Self {
        Self(wire)
    }

    pub fn from_dm(value: u8) -> Result<Self, WireError> {
        if value > 100 {
            return Err(WireError::InvalidValue {
                offset: 0,
                field: "DM sound volume (0..100)",
            });
        }
        let scaled = (u16::from(value) * 255 + 50) / 100;
        Ok(Self(u8::try_from(scaled).expect("bounded DM volume")))
    }

    pub const fn wire(self) -> u8 {
        self.0
    }

    pub fn dm_approx(self) -> f32 {
        f32::from(self.0) * (100.0 / 255.0)
    }
}

/// Meaning of the capture-backed base sound command fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundOperation {
    PlayOrUpdate,
    Stop,
}

/// Whether playback waits for the currently active sound on the selected
/// channel. The pinned receiver consumes the terminal byte as a boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundWait {
    Immediate,
    WaitForChannel,
}

impl SoundCommand {
    pub const fn operation(self) -> SoundOperation {
        if self.resource_index == u16::MAX {
            SoundOperation::Stop
        } else {
            SoundOperation::PlayOrUpdate
        }
    }

    pub const fn repeats(self) -> bool {
        self.sound_flags().repeats()
    }

    pub const fn sound_flags(self) -> SoundFlags {
        SoundFlags::from_raw(self.flags)
    }

    pub const fn spatial_mapping(self) -> SoundSpatialWireMapping {
        SoundSpatialWireMapping::MarkerTwoFloatVector
    }

    pub const fn volume(self) -> SoundVolume {
        SoundVolume::from_wire(self.volume_wire)
    }

    pub const fn wait(self) -> Option<SoundWait> {
        if self.trailing != 0 {
            None
        } else if self.sound_flags().waits() {
            Some(SoundWait::WaitForChannel)
        } else {
            Some(SoundWait::Immediate)
        }
    }

    /// Approximate DM volume on its 0..100 scale.
    ///
    /// The wire byte is capture-proven; the inverse scaling is intentionally
    /// labelled approximate because only a small number of source values have
    /// been isolated.
    pub fn volume_percent_approx(self) -> f32 {
        self.volume().dm_approx()
    }
}

impl SoundExtension {
    /// Decode the capture-backed IEEE-754 little-endian frequency field.
    pub const fn frequency(self) -> f32 {
        f32::from_bits(self.frequency_bits)
    }

    pub fn frequency_kind(self) -> SoundFrequency {
        if self.frequency_bits == 0 {
            SoundFrequency::Default
        } else {
            SoundFrequency::Hertz(self.frequency())
        }
    }

    pub const fn environment_kind(self) -> SoundEnvironment {
        if self.environment == u8::MAX {
            SoundEnvironment::Default
        } else {
            SoundEnvironment::Preset(self.environment)
        }
    }

    pub const fn pan_kind(self) -> SoundPan {
        if self.pan_wire == 0x80 {
            SoundPan::Centered
        } else {
            SoundPan::Encoded(self.pan_wire)
        }
    }

    /// FMOD priority passed through as the capture-proven little-endian word.
    pub const fn priority(self) -> u8 {
        self.priority
    }

    pub const fn status(self) -> u8 {
        self.status
    }

    pub const fn status_flags(self) -> SoundStatusFlags {
        SoundStatusFlags::from_raw(self.status)
    }
}

impl SoundSpatialExtension {
    pub const fn x(self) -> f32 {
        f32::from_bits(self.x_bits)
    }
    pub const fn y(self) -> f32 {
        f32::from_bits(self.y_bits)
    }
    pub const fn z(self) -> f32 {
        f32::from_bits(self.z_bits)
    }
    pub const fn falloff(self) -> f32 {
        f32::from_bits(self.falloff_bits)
    }
}

/// Encode the strictly capture-backed 9-, 19-, or 26-byte forms. This helper rejects
/// altered invariant bytes while [`encode_sound_command_payload`] remains the
/// lossless encoder for decoded or exploratory traffic.
pub fn encode_validated_sound_command_payload(value: SoundCommand) -> Result<Vec<u8>, WireError> {
    if value.wait().is_none() {
        return Err(WireError::InvalidValue {
            offset: 8,
            field: "sound trailing zero",
        });
    }
    if value.extension.is_some() && value.spatial_extension.is_some() {
        return Err(WireError::InvalidValue {
            offset: 9,
            field: "sound extension family",
        });
    }
    if let Some(extension) = value.extension
        && (extension.marker != 1
            || extension.reserved != 0
            || extension.status_flags().unknown_bits() != 0)
    {
        return Err(WireError::InvalidValue {
            offset: if extension.marker != 1 { 9 } else { 11 },
            field: "sound extension invariant",
        });
    }
    if let Some(extension) = value.spatial_extension
        && extension.marker != 2
    {
        return Err(WireError::InvalidValue {
            offset: 9,
            field: "sound spatial extension marker",
        });
    }
    if value.operation() == SoundOperation::Stop
        && (value.flags != 0
            || value.volume_wire != u8::MAX
            || value.trailing != 0
            || value.extension.is_some()
            || value.spatial_extension.is_some())
    {
        return Err(WireError::InvalidValue {
            offset: 0,
            field: "sound stop command",
        });
    }
    Ok(encode_sound_command_payload(value))
}

/// Observable occupancy transition for an explicitly numbered sound channel.
///
/// The protocol carries a complete play command both for a vacant channel and
/// for a collision. This reports occupancy without guessing whether Dream
/// Seeker restarts, replaces, or mutates an existing FMOD voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundChannelTransition {
    /// Structurally valid base flags beyond the mapped repeat/wait bits.
    UnclassifiedFlags {
        channel: u8,
        flags: u32,
    },
    /// Status command; serialization is mapped, but it does not create or
    /// replace tracked occupancy.
    Status {
        channel: u8,
        status: u8,
        occupied_resource_index: Option<u16>,
    },
    Started {
        channel: u8,
        resource_index: u16,
    },
    Occupied {
        channel: u8,
        previous_resource_index: u16,
        resource_index: u16,
    },
    Stopped {
        channel: u8,
        previous_resource_index: u16,
    },
    StopOnVacantChannel {
        channel: u8,
    },
}

/// Minimal per-client channel state for classifying play/collision/stop forms.
#[derive(Debug, Clone, Default)]
pub struct SoundChannelTracker {
    occupied: HashMap<u8, u16>,
}

impl SoundChannelTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resource_on_channel(&self, channel: u8) -> Option<u16> {
        self.occupied.get(&channel).copied()
    }

    pub fn apply(&mut self, command: SoundCommand) -> SoundChannelTransition {
        if command.sound_flags().unknown_bits() != 0 {
            return SoundChannelTransition::UnclassifiedFlags {
                channel: command.channel,
                flags: command.flags,
            };
        }
        if let Some(extension) = command.extension
            && extension.status != 0
        {
            return SoundChannelTransition::Status {
                channel: command.channel,
                status: extension.status,
                occupied_resource_index: self.occupied.get(&command.channel).copied(),
            };
        }
        if command.operation() == SoundOperation::Stop {
            return match self.occupied.remove(&command.channel) {
                Some(previous_resource_index) => SoundChannelTransition::Stopped {
                    channel: command.channel,
                    previous_resource_index,
                },
                None => SoundChannelTransition::StopOnVacantChannel {
                    channel: command.channel,
                },
            };
        }
        match self
            .occupied
            .insert(command.channel, command.resource_index)
        {
            Some(previous_resource_index) => SoundChannelTransition::Occupied {
                channel: command.channel,
                previous_resource_index,
                resource_index: command.resource_index,
            },
            None => SoundChannelTransition::Started {
                channel: command.channel,
                resource_index: command.resource_index,
            },
        }
    }
}

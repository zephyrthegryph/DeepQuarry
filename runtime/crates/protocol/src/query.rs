//! Stateless public `0x83` `world.Topic()` query protocol.

use std::{borrow::Cow, error::Error, fmt};

pub use crate::wire::{
    DEFAULT_MAX_FRAME_LEN, Frame, TOPIC_PACKET_ID, TopicResponse, decode_frame,
    decode_topic_request, decode_topic_response, encode_topic_number_response,
    encode_topic_request, encode_topic_text_response,
};

/// One ordered component of a BYOND Topic query. Raw slices are retained so
/// callers can reproduce the exact href, including delimiter and escape form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicParameter<'a> {
    /// Delimiter preceding this component (`&` or `;`), absent for the first.
    pub delimiter: Option<u8>,
    pub raw: &'a [u8],
    pub raw_key: &'a [u8],
    pub raw_value: Option<&'a [u8]>,
    pub key: Cow<'a, [u8]>,
    pub value: Option<Cow<'a, [u8]>>,
}

impl TopicParameter<'_> {
    /// Official DM semantics give decoded `src` special routing behavior: its
    /// value is an object reference handled by the default `client.Topic()`.
    /// The reference's opaque textual representation is deliberately retained.
    pub fn is_reference_target(&self) -> bool {
        self.key.as_ref() == b"src" && self.value.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTopic<'a> {
    pub had_question_mark: bool,
    pub parameters: Vec<TopicParameter<'a>>,
}

impl ParsedTopic<'_> {
    pub fn reference_targets(&self) -> impl Iterator<Item = &[u8]> {
        self.parameters
            .iter()
            .filter(|parameter| parameter.is_reference_target())
            .filter_map(|parameter| parameter.value.as_deref())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopicParameterError {
    InputTooLarge { length: usize, maximum: usize },
    TooManyParameters { maximum: usize },
    DecodedTooLarge { length: usize, maximum: usize },
    InvalidPercentEscape { offset: usize },
}

impl fmt::Display for TopicParameterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { length, maximum } => {
                write!(f, "Topic length {length} exceeds limit {maximum}")
            }
            Self::TooManyParameters { maximum } => {
                write!(f, "Topic has more than {maximum} parameters")
            }
            Self::DecodedTooLarge { length, maximum } => {
                write!(f, "decoded Topic length {length} exceeds limit {maximum}")
            }
            Self::InvalidPercentEscape { offset } => {
                write!(f, "invalid Topic percent escape at offset {offset}")
            }
        }
    }
}

impl Error for TopicParameterError {}

/// Parse the byte string shared by interactive `0x0081` and stateless `0x83`
/// requests. Both `&` and `;` are official delimiters. Ordering, duplicates,
/// empty components, raw spelling, and binary `%XX` escapes are preserved.
pub fn parse_topic_parameters(
    topic: &[u8],
    maximum_input: usize,
    maximum_parameters: usize,
    maximum_decoded: usize,
) -> Result<ParsedTopic<'_>, TopicParameterError> {
    if topic.len() > maximum_input {
        return Err(TopicParameterError::InputTooLarge {
            length: topic.len(),
            maximum: maximum_input,
        });
    }
    let had_question_mark = topic.first() == Some(&b'?');
    let body = topic.strip_prefix(b"?").unwrap_or(topic);
    let mut parameters = Vec::new();
    let mut decoded_total = 0usize;
    let mut start = 0usize;
    let mut delimiter = None;
    loop {
        if parameters.len() == maximum_parameters {
            return Err(TopicParameterError::TooManyParameters {
                maximum: maximum_parameters,
            });
        }
        let relative_end = body[start..]
            .iter()
            .position(|byte| matches!(byte, b'&' | b';'));
        let end = relative_end.map_or(body.len(), |offset| start + offset);
        let raw = &body[start..end];
        let (raw_key, raw_value) = raw
            .iter()
            .position(|byte| *byte == b'=')
            .map_or((raw, None), |equals| {
                (&raw[..equals], Some(&raw[equals + 1..]))
            });
        let key = decode_topic_component(raw_key, start, maximum_decoded, &mut decoded_total)?;
        let value = raw_value
            .map(|value| {
                decode_topic_component(
                    value,
                    start + raw_key.len() + 1,
                    maximum_decoded,
                    &mut decoded_total,
                )
            })
            .transpose()?;
        parameters.push(TopicParameter {
            delimiter,
            raw,
            raw_key,
            raw_value,
            key,
            value,
        });
        let Some(_) = relative_end else { break };
        delimiter = Some(body[end]);
        start = end + 1;
    }
    Ok(ParsedTopic {
        had_question_mark,
        parameters,
    })
}

fn decode_topic_component<'a>(
    raw: &'a [u8],
    base_offset: usize,
    maximum: usize,
    decoded_total: &mut usize,
) -> Result<Cow<'a, [u8]>, TopicParameterError> {
    let escaped = raw.iter().any(|byte| matches!(byte, b'%' | b'+'));
    let value = if escaped {
        let mut decoded = Vec::with_capacity(raw.len());
        let mut index = 0;
        while index < raw.len() {
            match raw[index] {
                b'+' => decoded.push(b' '),
                b'%' if index + 2 < raw.len() => {
                    let high = hex_nibble(raw[index + 1]);
                    let low = hex_nibble(raw[index + 2]);
                    let (Some(high), Some(low)) = (high, low) else {
                        return Err(TopicParameterError::InvalidPercentEscape {
                            offset: base_offset + index,
                        });
                    };
                    decoded.push(high << 4 | low);
                    index += 2;
                }
                b'%' => {
                    return Err(TopicParameterError::InvalidPercentEscape {
                        offset: base_offset + index,
                    });
                }
                byte => decoded.push(byte),
            }
            index += 1;
        }
        Cow::Owned(decoded)
    } else {
        Cow::Borrowed(raw)
    };
    *decoded_total =
        decoded_total
            .checked_add(value.len())
            .ok_or(TopicParameterError::DecodedTooLarge {
                length: usize::MAX,
                maximum,
            })?;
    if *decoded_total > maximum {
        return Err(TopicParameterError::DecodedTooLarge {
            length: *decoded_total,
            maximum,
        });
    }
    Ok(value)
}

const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

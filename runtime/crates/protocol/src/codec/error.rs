use core::fmt;

/// Failure while reading or constructing a wire-format value.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WireError {
    UnexpectedEof {
        offset: usize,
        needed: usize,
        remaining: usize,
    },
    MissingNul {
        offset: usize,
    },
    InvalidUtf8 {
        offset: usize,
    },
    LengthLimit {
        length: usize,
        maximum: usize,
    },
    LengthOverflow {
        length: usize,
        field: &'static str,
    },
    InteriorNul {
        offset: usize,
    },
    InvalidValue {
        offset: usize,
        field: &'static str,
    },
    TrailingBytes {
        offset: usize,
        remaining: usize,
    },
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof {
                offset,
                needed,
                remaining,
            } => write!(
                f,
                "unexpected end of packet at byte {offset}: need {needed} byte(s), have {remaining}"
            ),
            Self::MissingNul { offset } => {
                write!(f, "NUL-terminated field at byte {offset} has no terminator")
            }
            Self::InvalidUtf8 { offset } => {
                write!(f, "field at byte {offset} is not valid UTF-8")
            }
            Self::LengthLimit { length, maximum } => write!(
                f,
                "wire length {length} exceeds configured maximum {maximum}"
            ),
            Self::LengthOverflow { length, field } => {
                write!(f, "length {length} cannot be represented by {field}")
            }
            Self::InteriorNul { offset } => {
                write!(f, "string contains an interior NUL at byte {offset}")
            }
            Self::InvalidValue { offset, field } => {
                write!(f, "invalid value for {field} at byte {offset}")
            }
            Self::TrailingBytes { offset, remaining } => write!(
                f,
                "packet has {remaining} unconsumed byte(s) beginning at byte {offset}"
            ),
        }
    }
}

impl std::error::Error for WireError {}

//! Bounded executable host object for DM `/regex` values.
//!
//! BYOND regexes require look-around and backreferences, so this runtime uses a
//! bounded backtracking engine rather than silently rejecting valid patterns.

use fancy_regex::{Regex, RegexBuilder};

use crate::RegexConstruction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegexLimits {
    pub max_pattern_bytes: usize,
    pub max_compiled_bytes: usize,
    pub max_input_bytes: usize,
    pub max_replacement_bytes: usize,
    pub max_output_bytes: usize,
    pub max_captures: usize,
}

impl Default for RegexLimits {
    fn default() -> Self {
        Self {
            max_pattern_bytes: 64 * 1024,
            max_compiled_bytes: 16 * 1024 * 1024,
            max_input_bytes: 16 * 1024 * 1024,
            max_replacement_bytes: 1024 * 1024,
            max_output_bytes: 32 * 1024 * 1024,
            max_captures: 256,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegexMatchState {
    /// Complete matched text, corresponding to capture zero.
    pub text: Option<String>,
    /// One-based character index of the match, or zero when no match exists.
    pub index: usize,
    /// Capture groups excluding capture zero. Unmatched optional groups are null.
    pub groups: Vec<Option<String>>,
    /// One-based character position used for the next global search.
    pub next_search_position: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexReplaceResult {
    pub text: String,
    pub replacements: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegexExecutionError {
    #[error("regex pattern exceeds {limit} bytes (got {actual})")]
    PatternLimit { limit: usize, actual: usize },
    #[error("regex input exceeds {limit} bytes (got {actual})")]
    InputLimit { limit: usize, actual: usize },
    #[error("regex replacement exceeds {limit} bytes (got {actual})")]
    ReplacementLimit { limit: usize, actual: usize },
    #[error("regex output exceeds {limit} bytes")]
    OutputLimit { limit: usize },
    #[error("regex has {actual} captures, exceeding limit {limit}")]
    CaptureLimit { limit: usize, actual: usize },
    #[error("invalid regex flag `{0}`")]
    InvalidFlag(char),
    #[error("duplicate regex flag `{0}`")]
    DuplicateFlag(char),
    #[error("regex compilation failed: {0}")]
    Compile(String),
    #[error("regex position {position} is outside 1..={maximum}")]
    InvalidPosition { position: usize, maximum: usize },
}

/// Mutable host representation of one DM regex datum.
#[derive(Clone, Debug)]
pub struct RegexObject {
    regex: Regex,
    pattern: String,
    flags: String,
    global: bool,
    limits: RegexLimits,
    state: RegexMatchState,
    previous_input: Option<String>,
    dmm_scanner: bool,
}

const DMM_SCANNER_PATTERN: &str = r#""([a-zA-Z]+)" = (?:\(\n|\()((?:.|\n)*?)\)\n(?!\t)|\((\d+),(\d+),(\d+)\) = \{"([a-zA-Z\n]*)"\}"#;

impl RegexObject {
    pub fn compile(
        construction: &RegexConstruction,
        limits: RegexLimits,
    ) -> Result<Self, RegexExecutionError> {
        if construction.pattern.len() > limits.max_pattern_bytes {
            return Err(RegexExecutionError::PatternLimit {
                limit: limits.max_pattern_bytes,
                actual: construction.pattern.len(),
            });
        }
        let mut global = false;
        let mut case_insensitive = false;
        let mut multiline = false;
        let mut seen = Vec::new();
        for flag in construction.flags.chars() {
            if !matches!(flag, 'g' | 'i' | 'm') {
                return Err(RegexExecutionError::InvalidFlag(flag));
            }
            if seen.contains(&flag) {
                return Err(RegexExecutionError::DuplicateFlag(flag));
            }
            seen.push(flag);
            match flag {
                'g' => global = true,
                'i' => case_insensitive = true,
                'm' => multiline = true,
                _ => unreachable!(),
            }
        }
        let translated_pattern = translate_byond_escapes(&construction.pattern);
        let mut builder = RegexBuilder::new(&translated_pattern);
        builder
            .case_insensitive(case_insensitive)
            .multi_line(multiline)
            .backtrack_limit(limits.max_compiled_bytes);
        let regex = builder
            .build()
            .map_err(|error| RegexExecutionError::Compile(error.to_string()))?;
        let captures = regex.captures_len().saturating_sub(1);
        if captures > limits.max_captures {
            return Err(RegexExecutionError::CaptureLimit {
                limit: limits.max_captures,
                actual: captures,
            });
        }
        Ok(Self {
            regex,
            pattern: construction.pattern.clone(),
            flags: construction.flags.clone(),
            global,
            limits,
            state: RegexMatchState::default(),
            previous_input: None,
            dmm_scanner: construction.pattern == DMM_SCANNER_PATTERN,
        })
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub fn flags(&self) -> &str {
        &self.flags
    }

    pub fn state(&self) -> &RegexMatchState {
        &self.state
    }

    /// Find a match in the one-based, end-exclusive DM character range.
    /// When `start` is omitted on a global regex and the input is unchanged,
    /// searching resumes from `next_search_position`.
    pub fn find(
        &mut self,
        input: &str,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<bool, RegexExecutionError> {
        self.check_input(input)?;
        // DMM files and most DM source-generated regex inputs are ASCII. Avoid
        // repeatedly decoding the whole multi-megabyte input merely to turn
        // BYOND's character positions into byte offsets.
        let ascii = input.is_ascii();
        let char_len = if ascii {
            input.len()
        } else {
            input.chars().count()
        };
        let maximum = char_len + 1;
        let explicit_start = start.is_some();
        let start = start.unwrap_or_else(|| {
            if self.global && self.previous_input.as_deref() == Some(input) {
                self.state.next_search_position.max(1)
            } else {
                1
            }
        });
        let end = end.unwrap_or(maximum);
        if !explicit_start && start > maximum {
            self.clear_state();
            self.remember_input(input);
            return Ok(false);
        }
        if start == 0 || start > maximum {
            return Err(RegexExecutionError::InvalidPosition {
                position: start,
                maximum,
            });
        }
        if end == 0 || end > maximum {
            return Err(RegexExecutionError::InvalidPosition {
                position: end,
                maximum,
            });
        }
        if end < start {
            self.clear_state();
            self.remember_input(input);
            return Ok(false);
        }
        let start_byte = if ascii {
            start - 1
        } else {
            char_to_byte(input, start - 1)
        };
        let end_byte = if ascii {
            end - 1
        } else {
            char_to_byte(input, end - 1)
        };
        let slice = &input[start_byte..end_byte];
        if self.dmm_scanner && slice.is_ascii() {
            if let Some((relative_start, relative_end, groups)) = scan_dmm_record(slice) {
                let absolute_start = start_byte + relative_start;
                let absolute_end = start_byte + relative_end;
                self.state.text = Some(input[absolute_start..absolute_end].to_owned());
                self.state.index = absolute_start + 1;
                self.state.groups = groups;
                self.state.next_search_position = absolute_end + 1;
                self.remember_input(input);
                return Ok(true);
            }
            self.clear_state();
            self.remember_input(input);
            return Ok(false);
        }
        let Some(captures) = self
            .regex
            .captures(slice)
            .map_err(|error| RegexExecutionError::Compile(error.to_string()))?
        else {
            self.clear_state();
            self.remember_input(input);
            return Ok(false);
        };
        let matched = captures.get(0).expect("capture zero exists");
        let absolute_start = start_byte + matched.start();
        let absolute_end = start_byte + matched.end();
        self.state.text = Some(matched.as_str().to_owned());
        self.state.index = if ascii {
            absolute_start + 1
        } else {
            input[..absolute_start].chars().count() + 1
        };
        self.state.groups = (1..captures.len())
            .map(|index| captures.get(index).map(|value| value.as_str().to_owned()))
            .collect();
        let end_character = if ascii {
            absolute_end + 1
        } else {
            input[..absolute_end].chars().count() + 1
        };
        self.state.next_search_position = if absolute_start == absolute_end {
            end_character + 1
        } else {
            end_character
        };
        self.remember_input(input);
        Ok(true)
    }

    fn remember_input(&mut self, input: &str) {
        if self.previous_input.as_deref() != Some(input) {
            self.previous_input = Some(input.to_owned());
        }
    }

    /// Replace the first match, or every match when the regex has the `g` flag.
    /// `$name` and `$1` expansion follows Rust regex syntax; BYOND escape quirks
    /// beyond this portable subset remain intentionally unclaimed.
    pub fn replace(
        &mut self,
        input: &str,
        replacement: &str,
    ) -> Result<RegexReplaceResult, RegexExecutionError> {
        self.check_input(input)?;
        if replacement.len() > self.limits.max_replacement_bytes {
            return Err(RegexExecutionError::ReplacementLimit {
                limit: self.limits.max_replacement_bytes,
                actual: replacement.len(),
            });
        }
        let replacements = if self.global {
            self.regex
                .find_iter(input)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| RegexExecutionError::Compile(error.to_string()))?
                .len()
        } else {
            usize::from(
                self.regex
                    .find(input)
                    .map_err(|error| RegexExecutionError::Compile(error.to_string()))?
                    .is_some(),
            )
        };
        let output = self
            .regex
            .try_replacen(input, if self.global { 0 } else { 1 }, replacement)
            .map_err(|error| RegexExecutionError::Compile(error.to_string()))?;
        if output.len() > self.limits.max_output_bytes {
            return Err(RegexExecutionError::OutputLimit {
                limit: self.limits.max_output_bytes,
            });
        }
        // BYOND exposes the last successful match state after replacement. Keep
        // that useful boundary explicit while avoiding another replacement pass.
        if replacements == 0 {
            self.clear_state();
        } else {
            let last = if self.global {
                self.regex
                    .find_iter(input)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| RegexExecutionError::Compile(error.to_string()))?
                    .into_iter()
                    .last()
            } else {
                self.regex
                    .find(input)
                    .map_err(|error| RegexExecutionError::Compile(error.to_string()))?
            };
            if let Some(found) = last {
                let start = input[..found.start()].chars().count() + 1;
                let _ = self.find(input, Some(start), None)?;
            }
        }
        Ok(RegexReplaceResult {
            text: output.into_owned(),
            replacements,
        })
    }

    pub fn reset(&mut self) {
        self.clear_state();
        self.previous_input = None;
    }

    fn check_input(&self, input: &str) -> Result<(), RegexExecutionError> {
        if input.len() > self.limits.max_input_bytes {
            return Err(RegexExecutionError::InputLimit {
                limit: self.limits.max_input_bytes,
                actual: input.len(),
            });
        }
        Ok(())
    }

    fn clear_state(&mut self) {
        self.state = RegexMatchState::default();
    }
}

fn scan_dmm_record(input: &str) -> Option<(usize, usize, Vec<Option<String>>)> {
    let bytes = input.as_bytes();
    for start in 0..bytes.len() {
        if bytes[start] == b'"' {
            let mut cursor = start + 1;
            let key_start = cursor;
            while cursor < bytes.len() && bytes[cursor].is_ascii_alphabetic() {
                cursor += 1;
            }
            if cursor > key_start && bytes.get(cursor..cursor + 5) == Some(b"\" = (") {
                let body_start = cursor + 5 + usize::from(bytes.get(cursor + 5) == Some(&b'\n'));
                let mut end = body_start;
                while end + 1 < bytes.len() {
                    if bytes[end] == b')'
                        && bytes[end + 1] == b'\n'
                        && bytes.get(end + 2) != Some(&b'\t')
                    {
                        return Some((
                            start,
                            end + 2,
                            vec![
                                Some(input[key_start..cursor].to_owned()),
                                Some(input[body_start..end].to_owned()),
                                None,
                                None,
                                None,
                                None,
                            ],
                        ));
                    }
                    end += 1;
                }
            }
        } else if bytes[start] == b'(' {
            let mut cursor = start + 1;
            let mut coordinates = Vec::with_capacity(3);
            for separator in [b',', b',', b')'] {
                let number_start = cursor;
                while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                    cursor += 1;
                }
                if cursor == number_start || bytes.get(cursor) != Some(&separator) {
                    coordinates.clear();
                    break;
                }
                coordinates.push((number_start, cursor));
                cursor += 1;
            }
            if coordinates.len() == 3 && bytes.get(cursor..cursor + 5) == Some(b" = {\"") {
                let grid_start = cursor + 5;
                let mut end = grid_start;
                while end + 1 < bytes.len() {
                    if bytes[end] == b'"' && bytes[end + 1] == b'}' {
                        if bytes[grid_start..end]
                            .iter()
                            .all(|byte| byte.is_ascii_alphabetic() || *byte == b'\n')
                        {
                            return Some((
                                start,
                                end + 2,
                                vec![
                                    None,
                                    None,
                                    Some(input[coordinates[0].0..coordinates[0].1].to_owned()),
                                    Some(input[coordinates[1].0..coordinates[1].1].to_owned()),
                                    Some(input[coordinates[2].0..coordinates[2].1].to_owned()),
                                    Some(input[grid_start..end].to_owned()),
                                ],
                            ));
                        }
                        break;
                    }
                    end += 1;
                }
            }
        }
    }
    None
}

fn translate_byond_escapes(pattern: &str) -> String {
    let mut translated = String::with_capacity(pattern.len());
    let mut characters = pattern.chars().peekable();
    let mut inside_brackets = false;
    while let Some(character) = characters.next() {
        match character {
            '[' => {
                inside_brackets = true;
                translated.push(character);
            }
            ']' if inside_brackets => {
                inside_brackets = false;
                translated.push(character);
            }
            '\\' => match characters.next() {
                Some('l') => {
                    if !inside_brackets {
                        translated.push('[');
                    }
                    translated.push_str("A-Za-z");
                    if !inside_brackets {
                        translated.push(']');
                    }
                }
                Some('L') => {
                    if !inside_brackets {
                        translated.push('[');
                    }
                    translated.push_str("\\W0-9_");
                    if !inside_brackets {
                        translated.push(']');
                    }
                }
                Some('_') => translated.push('_'),
                Some(escaped) => {
                    translated.push('\\');
                    translated.push(escaped);
                }
                None => translated.push('\\'),
            },
            _ => translated.push(character),
        }
    }
    translated
}

fn char_to_byte(text: &str, character: usize) -> usize {
    text.char_indices()
        .nth(character)
        .map_or(text.len(), |(byte, _)| byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn construction(pattern: &str, flags: &str) -> RegexConstruction {
        RegexConstruction {
            pattern: pattern.into(),
            flags: flags.into(),
        }
    }

    #[test]
    fn dmm_scanner_specialization_preserves_model_and_coordinate_captures() {
        let mut regex = RegexObject::compile(
            &construction(DMM_SCANNER_PATTERN, "g"),
            RegexLimits::default(),
        )
        .unwrap();
        let input = "\"aa\" = (\n/turf,/area)\n\tignored\n)\n(1,2,3) = {\"aa\naA\"}";
        assert!(regex.find(input, Some(1), None).unwrap());
        assert_eq!(regex.state().groups[0].as_deref(), Some("aa"));
        assert_eq!(
            regex.state().groups[1].as_deref(),
            Some("/turf,/area)\n\tignored\n")
        );
        let next = regex.state().next_search_position;
        assert!(regex.find(input, Some(next), None).unwrap());
        assert_eq!(regex.state().groups[2].as_deref(), Some("1"));
        assert_eq!(regex.state().groups[3].as_deref(), Some("2"));
        assert_eq!(regex.state().groups[4].as_deref(), Some("3"));
        assert_eq!(regex.state().groups[5].as_deref(), Some("aa\naA"));
    }

    #[test]
    fn flags_captures_unicode_positions_and_global_progress_are_stateful() {
        let mut regex = RegexObject::compile(
            &construction(r"^(foo)-(\w+)$", "gim"),
            RegexLimits::default(),
        )
        .unwrap();
        assert!(regex.find("skip\nFOO-bär", Some(6), None).unwrap());
        assert_eq!(regex.state().index, 6);
        assert_eq!(regex.state().text.as_deref(), Some("FOO-bär"));
        assert_eq!(
            regex.state().groups,
            [Some("FOO".into()), Some("bär".into())]
        );
        assert!(!regex.find("skip\nFOO-bär", None, None).unwrap());
        assert_eq!(regex.state().index, 0);
    }

    #[test]
    fn byond_letter_and_escaped_underscore_sequences_are_translated() {
        let mut regex =
            RegexObject::compile(&construction(r"^[\l @]+\_x$", ""), RegexLimits::default())
                .unwrap();
        assert!(regex.find("Ab z_x", None, None).unwrap());
        assert!(!regex.find("9_x", None, None).unwrap());

        let mut non_letter =
            RegexObject::compile(&construction(r"^\L+$", ""), RegexLimits::default()).unwrap();
        assert!(non_letter.find("123_", None, None).unwrap());
        assert!(!non_letter.find("abc", None, None).unwrap());
    }

    #[test]
    fn replace_respects_global_flag_and_capture_expansion() {
        let mut first =
            RegexObject::compile(&construction(r"(a)(b)", ""), RegexLimits::default()).unwrap();
        assert_eq!(
            first.replace("ab ab", "$2$1").unwrap(),
            RegexReplaceResult {
                text: "ba ab".into(),
                replacements: 1
            }
        );
        let mut all =
            RegexObject::compile(&construction(r"(a)(b)", "g"), RegexLimits::default()).unwrap();
        assert_eq!(
            all.replace("ab ab", "$2$1").unwrap(),
            RegexReplaceResult {
                text: "ba ba".into(),
                replacements: 2
            }
        );
    }

    #[test]
    fn limits_fail_explicitly_and_byond_lookaround_is_supported() {
        let limits = RegexLimits {
            max_pattern_bytes: 3,
            max_compiled_bytes: 1024 * 1024,
            max_input_bytes: 3,
            max_replacement_bytes: 2,
            max_output_bytes: 3,
            max_captures: 1,
        };
        assert!(matches!(
            RegexObject::compile(&construction("abcd", ""), limits),
            Err(RegexExecutionError::PatternLimit { .. })
        ));
        let mut regex = RegexObject::compile(&construction("(.)", ""), limits).unwrap();
        assert!(matches!(
            regex.find("four", None, None),
            Err(RegexExecutionError::InputLimit { .. })
        ));
        assert!(matches!(
            regex.replace("abc", "long"),
            Err(RegexExecutionError::ReplacementLimit { .. })
        ));
        let mut lookahead =
            RegexObject::compile(&construction("(?=a)", ""), RegexLimits::default()).unwrap();
        assert!(lookahead.find("a", None, None).unwrap());
    }

    #[test]
    fn empty_global_matches_always_advance() {
        let mut regex =
            RegexObject::compile(&construction("", "g"), RegexLimits::default()).unwrap();
        assert!(regex.find("é", None, None).unwrap());
        assert_eq!(regex.state().index, 1);
        assert_eq!(regex.state().next_search_position, 2);
        assert!(regex.find("é", None, None).unwrap());
        assert_eq!(regex.state().index, 2);
        assert!(!regex.find("é", None, None).unwrap());
    }
}

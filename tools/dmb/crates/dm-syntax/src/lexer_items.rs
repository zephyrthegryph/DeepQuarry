use super::*;

/// DM identifiers are ASCII: `dm.exe` 516.1687 rejects any other character outside text and comments ("unexpected
/// character (ascii 208)" for a Cyrillic `а`, also inside a name like `xé`).
fn ident_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic()
}
pub(super) fn ident_continue(c: char) -> bool {
    ident_start(c) || c.is_ascii_digit()
}

/// End offset of a DM quoted string, including nested interpolation strings.
pub fn quoted_end(rest: &str, block: bool, raw: bool) -> Option<usize> {
    // Delimiters are ASCII. Searching bytes skips UTF-8 payloads without
    // decoding them, and every substring below starts at an ASCII delimiter.
    let bytes = rest.as_bytes();
    let mut at = if block { 2 } else { 1 };
    if raw {
        if block {
            return memchr::memmem::find(bytes.get(at..)?, b"\"}").map(|i| at + i + 2);
        }
        let i = at + memchr::memchr3(b'"', b'\r', b'\n', bytes.get(at..)?)?;
        return (bytes[i] == b'"').then_some(i + 1);
    }
    let mut depth = 0usize;
    while at < bytes.len() {
        if depth == 0 {
            at += memchr::memchr3(b'"', b'[', b'\\', &bytes[at..])?;
        }
        match bytes[at] {
            b'\\' => at += 2,
            b'[' => {
                depth += 1;
                at += 1;
            }
            b']' if depth > 0 => {
                depth -= 1;
                at += 1;
            }
            b'"' if depth > 0 => {
                at += quoted_end(&rest[at..], false, bytes[at - 1] == b'@')?;
            }
            b'\'' if depth > 0 => {
                let raw_resource = bytes[at - 1] == b'@';
                at += 1;
                loop {
                    at += memchr::memchr2(b'\'', b'\\', bytes.get(at..)?)?;
                    if bytes[at] == b'\'' {
                        at += 1;
                        break;
                    }
                    at += if raw_resource { 1 } else { 2 };
                }
            }
            b'"' if !block => return Some(at + 1),
            b'"' if bytes.get(at + 1) == Some(&b'}') => return Some(at + 2),
            _ => at += 1,
        }
    }
    None
}

/// Lex without discarding trivia. Token spans are UTF-8 byte offsets into `source`.
pub fn lex(source: &str) -> Lexed {
    let spanned = lex_spans(source);
    Lexed {
        tokens: spanned
            .tokens
            .into_iter()
            .map(|token| Token {
                kind: token.kind,
                span: token.span,
                text: token.text(source).into(),
            })
            .collect(),
        diagnostics: spanned.diagnostics,
    }
}

/// DreamMaker's wording for an unterminated literal or block comment.
fn unterminated_message(rest: &str) -> &'static str {
    if rest.starts_with("/*") {
        "unterminated comment"
    } else if rest.starts_with("{\"") || rest.starts_with("@{\"") {
        "unterminated text (expecting \"})"
    } else if rest.starts_with('"') && unclosed_embedding(rest.lines().next().unwrap_or("")) {
        "unterminated text expression (expecting ])"
    } else if rest.starts_with('\'') {
        "unterminated text (expecting ')"
    } else {
        "unterminated text (expecting \")"
    }
}

/// The text line opens an embedded expression (`[`) that it never closes.
fn unclosed_embedding(line: &str) -> bool {
    line.rfind('[')
        .is_some_and(|open| !line[open..].contains(']'))
}

/// Lex into source-backed spans. The caller must retain `source` while reading token text.
pub fn lex_spans(source: &str) -> SpannedLexed {
    let mut out = SpannedLexed::default();
    out.diagnostics = visit_tokens(source, |token| out.tokens.push(token));
    out
}

/// Visit source-backed tokens without retaining a whole-source token vector.
/// Asset discovery and other streaming consumers can keep only relevant tokens.
pub fn visit_tokens(source: &str, mut visitor: impl FnMut(SpanToken)) -> Vec<Diagnostic> {
    visit_tokens_while(source, |token| {
        visitor(token);
        true
    })
}

/// Same lexer with caller-controlled early completion; no token roster allocation.
pub fn visit_tokens_while(
    source: &str,
    mut visitor: impl FnMut(SpanToken) -> bool,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut pos = 0;
    while pos < source.len() {
        let rest = &source[pos..];
        let first = rest.as_bytes()[0];
        let c = if first.is_ascii() { char::from(first) } else { rest.chars().next().unwrap() };
        let (kind, end, unterminated) = if c == '\n' || c == '\r' {
            let n = if rest.starts_with("\r\n") {
                2
            } else {
                c.len_utf8()
            };
            (TokenKind::Newline, pos + n, false)
        } else if c == ' ' || c == '\t' {
            let n = rest
                .bytes()
                .take_while(|&b| b == b' ' || b == b'\t')
                .count();
            (TokenKind::Whitespace, pos + n, false)
        } else if let Some((kind, length, unterminated)) = match first {
            b'/' | b'@' | b'{' | b'"' | 39 => literal_or_comment(rest),
            _ => None,
        } {
            (kind, pos + length, unterminated)
        } else if ident_start(c) {
            let n = rest
                .bytes()
                .take_while(|&b| b.is_ascii_alphanumeric() || b == b'_')
                .count();
            (TokenKind::Ident, pos + n, false)
        } else if c.is_ascii_digit() {
            let mut n = 0;
            for (offset, ch) in rest.char_indices() {
                let exponent_sign = matches!(ch, '+' | '-')
                    && offset > 0
                    && matches!(rest.as_bytes()[offset - 1], b'e' | b'E')
                    && !rest.starts_with("0x")
                    && !rest.starts_with("0X")
                    && rest
                        .as_bytes()
                        .get(offset + 1)
                        .is_some_and(u8::is_ascii_digit);
                if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_') || exponent_sign {
                    n = offset + ch.len_utf8();
                } else {
                    break;
                }
            }
            if rest[..n].ends_with('.') && rest[n..].starts_with("#INF") {
                n += "#INF".len();
            }
            (TokenKind::Number, pos + n, false)
        } else {
            let kind = if matches!(c, '/' | '(' | ')' | '[' | ']' | '{' | '}' | '.' | ',' | ':' | ';' | '#' | '?') {
                TokenKind::Punctuation
            } else if matches!(c, '+' | '-' | '*' | '%' | '=' | '!' | '<' | '>' | '|' | '&' | '^' | '~') {
                TokenKind::Operator
            } else {
                if !c.is_ascii() {
                    diagnostics.push(Diagnostic {
                        span: Span::new(pos, pos + c.len_utf8()),
                        kind: DiagnosticKind::Lexical,
                        message: format!("unexpected character {c:?} (identifiers are ASCII)"),
                    });
                }
                TokenKind::Unknown
            };
            (kind, pos + c.len_utf8(), false)
        };
        if unterminated {
            diagnostics.push(Diagnostic {
                span: Span::new(pos, end),
                kind: DiagnosticKind::Lexical,
                message: unterminated_message(rest).into(),
            });
        }
        if !visitor(SpanToken {
            kind,
            span: Span::new(pos, end),
        }) {
            break;
        }
        pos = end;
    }
    diagnostics
}

/// First nontrivia lookahead token after an exact lexer boundary. Lexical errors
/// before that token decline the answer rather than inventing a cursor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LexerLookahead {
    Token(SpanToken),
    End,
    Unknown,
}
pub fn next_significant_token(source: &str, after: usize) -> Option<SpanToken> {
    match lookahead_after(source, after) {
        LexerLookahead::Token(token) => Some(token),
        _ => None,
    }
}
pub fn lookahead_after(source: &str, after: usize) -> LexerLookahead {
    let Some(suffix) = source.get(after..) else {
        return LexerLookahead::Unknown;
    };
    let mut found = None;
    let diagnostics = visit_tokens_while(suffix, |mut token| {
        if matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::Newline | TokenKind::Comment
        ) {
            return true;
        }
        token.span.start += after;
        token.span.end += after;
        found = Some(token);
        false
    });
    if !diagnostics.is_empty() {
        LexerLookahead::Unknown
    } else {
        found.map_or(LexerLookahead::End, LexerLookahead::Token)
    }
}

#[cfg(test)]
mod cursor_tests {
    use super::*;

    #[test]
    fn lookahead_uses_trivia_rules_and_stops_before_later_errors() {
        let source = "input\n // comment\n /* block */ return \"unterminated";
        let token = next_significant_token(source, "input".len()).unwrap();
        assert_eq!(&source[token.span.start..token.span.end], "return");
        assert!(next_significant_token("input /* unfinished", 5).is_none());
        assert!(next_significant_token("input\n // end", 5).is_none());
        assert!(next_significant_token("é", 1).is_none());
    }
}

#[inline]
fn literal_or_comment(rest: &str) -> Option<(TokenKind, usize, bool)> {
    let c = match *rest.as_bytes().first()? {
        b'/' if !matches!(rest.as_bytes().get(1), Some(b'/' | b'*')) => return None,
        ch @ (b'/' | b'@' | b'{' | b'"' | b'\'') => char::from(ch),
        _ => return None,
    };
    let result = if rest.starts_with("//") {
        (
            TokenKind::Comment,
            rest.find(['\r', '\n']).unwrap_or(rest.len()),
            false,
        )
    } else if rest.starts_with("/*") {
        let mut depth = 1usize;
        let mut cursor = 2usize;
        while depth > 0 && cursor + 1 < rest.len() {
            if rest[cursor..].starts_with("/*") {
                depth += 1;
                cursor += 2;
            } else if rest[cursor..].starts_with("*/") {
                depth -= 1;
                cursor += 2;
            } else {
                cursor += rest[cursor..].chars().next().unwrap().len_utf8();
            }
        }
        if depth == 0 {
            (TokenKind::Comment, cursor, false)
        } else {
            (TokenKind::Comment, rest.len(), true)
        }
    } else if let Some(stripped) = rest.strip_prefix("@'") {
        let close = stripped.find('\'').map(|at| at + 3);
        (
            TokenKind::String,
            close.unwrap_or(rest.len()),
            close.is_none(),
        )
    } else if rest.starts_with("@{\"") {
        let close = quoted_end(&rest[1..], true, true);
        (
            TokenKind::String,
            close.map_or(rest.len(), |end| end + 1),
            close.is_none(),
        )
    } else if rest.starts_with("{\"") {
        let close = quoted_end(rest, true, false);
        (
            TokenKind::String,
            close.unwrap_or(rest.len()),
            close.is_none(),
        )
    } else if rest.starts_with("@\"") {
        let close = quoted_end(&rest[1..], false, true);
        (
            TokenKind::String,
            close.map_or(rest.len(), |end| end + 1),
            close.is_none(),
        )
    } else if c == '"' || c == '\'' {
        let mut escape = false;
        let close = if c == '"' {
            quoted_end(rest, false, false)
        } else {
            let mut close = None;
            for (offset, ch) in rest.char_indices().skip(1) {
                if escape {
                    escape = false;
                    continue;
                }
                if ch == '\\' {
                    escape = true;
                    continue;
                }
                if ch == c {
                    close = Some(offset + ch.len_utf8());
                    break;
                }
            }
            close
        };
        let kind = if c == '\'' {
            TokenKind::Resource
        } else {
            TokenKind::String
        };
        (kind, close.unwrap_or(rest.len()), close.is_none())
    } else {
        return None;
    };
    Some(result)
}

/// Visit only comments, sharing exact literal boundaries with the full lexer.
/// Full lexical diagnostics remain available through `visit_tokens`.
pub fn visit_comment_spans(source: &str, mut visitor: impl FnMut(Span)) {
    scan_literals(source, |token, _| {
        if token.kind == TokenKind::Comment {
            visitor(token.span);
        }
    });
}

/// Visit the tokens that can mask delimiters or contain asset references.
/// All other ASCII tokens are inert for these consumers. Keep the full lexer
/// for non-ASCII input so invalid identifiers retain their exact diagnostics.
pub fn visit_literals_and_comments(source: &str, mut visitor: impl FnMut(SpanToken)) -> Vec<Diagnostic> {
    if !source.is_ascii() {
        return visit_tokens(source, |token| {
            if matches!(token.kind, TokenKind::Comment | TokenKind::String | TokenKind::Resource) {
                visitor(token);
            }
        });
    }
    let mut diagnostics = Vec::new();
    scan_literals(source, |token, unterminated| {
        if unterminated {
            diagnostics.push(Diagnostic {
                span: token.span,
                kind: DiagnosticKind::Lexical,
                message: unterminated_message(&source[token.span.start..]).into(),
            });
        }
        visitor(token);
    });
    diagnostics
}

fn scan_literals(source: &str, mut visitor: impl FnMut(SpanToken, bool)) {
    let bytes = source.as_bytes();
    let mut pos = 0;
    // The next '@' or '{' as an absolute offset, searched again only once `pos` passes it. Searching the whole rest of
    // the file on every iteration made a file without any such byte quadratic (14 s for the production tree).
    let mut raw_next: Option<usize> = None;
    let mut raw_searched = false;
    while pos < bytes.len() {
        // SIMD search skips ordinary runs. All five candidates are ASCII and
        // therefore safe UTF-8 slice boundaries; literal grammar stays shared.
        let rest = &bytes[pos..];
        let literal = memchr::memchr3(b'/', b'"', b'\'', rest);
        if !raw_searched || raw_next.is_some_and(|at| at < pos) {
            raw_next = memchr::memchr2(b'@', b'{', rest).map(|offset| pos + offset);
            raw_searched = true;
        }
        let raw_or_block = raw_next.map(|at| at - pos);
        let next = match (literal, raw_or_block) {
            (Some(left), Some(right)) => left.min(right),
            (Some(offset), None) | (None, Some(offset)) => offset,
            (None, None) => break,
        };
        pos += next;
        if let Some((kind, length, unterminated)) = literal_or_comment(&source[pos..]) {
            visitor(SpanToken { kind, span: Span::new(pos, pos + length) }, unterminated);
            pos += length;
        } else {
            pos += 1;
        }
    }
}
#[cfg(test)]
mod comment_tests {
    use super::*;
    #[test]
    fn selective_lexing_matches_full_tokens_and_errors() {
        for source in [
            r#"x = 0.5e-9 / a; @"raw"; /* comment */ 'path' // end"#,
            r#"a = {"multiline [foo("str")]"}; @'raw'"#,
            "test/unterminated /*",
            "x = 'unclosed",
            "x = \"oops",
            "é = 'x'",
        ] {
            let mut full = lex_spans(source);
            full.tokens.retain(|t| matches!(t.kind, TokenKind::Comment | TokenKind::String | TokenKind::Resource));
            let mut selected = Vec::new();
            let diagnostics = visit_literals_and_comments(source, |t| selected.push(t));
            assert_eq!(selected, full.tokens);
            assert_eq!(diagnostics, full.diagnostics);
        }
    }
    fn selective(source: &str) -> Vec<Span> {
        let mut spans = Vec::new();
        visit_comment_spans(source, |span| spans.push(span));
        spans
    }
    #[test]
    fn comments_exclude_literals_and_preserve_nested_extent() {
        let source = r#"alpha = "// not comment"; '/*resource*/'; @"/*raw*/"; {"//block"} /* outer /* inner */ end */ // tail
beta"#;
        let spans = selective(source);
        let texts: Vec<_> = spans.iter().map(|span| &source[span.range()]).collect();
        assert_eq!(texts, ["/* outer /* inner */ end */", "// tail"]);
    }
    #[test]
    fn boundary_search_handles_long_unicode_runs_and_adjacent_raw_markers() {
        let ordinary = "雪αidentifier123 ".repeat(513);
        let source = format!("{ordinary}@{{\"/* literal */\"}}@'// resource'@@/ /* nested /* inner */ end */\n{ordinary}// tail");
        let spans = selective(&source);
        assert_eq!(
            spans
                .iter()
                .map(|span| &source[span.range()])
                .collect::<Vec<_>>(),
            ["/* nested /* inner */ end */", "// tail"]
        );
        let mut expected = Vec::new();
        visit_tokens(&source, |token| {
            if token.kind == TokenKind::Comment {
                expected.push(token.span);
            }
        });
        assert_eq!(spans, expected);
    }
    #[test]
    fn selective_matches_full_lexer_at_every_utf8_prefix() {
        let fixtures = [
            "\u{3b1} / x // tail\r\n/* outer /* nested */ remaining */ \u{96ea}",
            r#""hello [list("nested ["deep"]", 'resource')] // text" // real"#,
            r#"@"regex [\] /*literal*/" @'raw/*resource*/' @{"raw // block"} /*yes*/"#,
            r#"{"multiline
["inner /* text */"]"} 'escaped\'//resource' // actual"#,
            "/* unterminated nested /* x */",
            "\"unterminated [\"nested\" // x",
            "ordinary identifiers_123 0xABC 1e-4 #INF /*end*/",
        ];
        for source in fixtures {
            for end in (0..=source.len()).filter(|end| source.is_char_boundary(*end)) {
                let prefix = &source[..end];
                let mut expected = Vec::new();
                visit_tokens(prefix, |token| {
                    if token.kind == TokenKind::Comment {
                        expected.push(token.span);
                    }
                });
                assert_eq!(selective(prefix), expected, "prefix {prefix:?}");
                let mut last = None;
                let mut depth = 0isize;
                let diagnostics = visit_tokens(prefix, |token| {
                    match token.text(prefix) {
                        "(" | "[" => depth += 1,
                        ")" | "]" => depth -= 1,
                        _ => {}
                    }
                    last = Some(token);
                });
                let expected_balance = LexicalBalance {
                    expression_depth: depth,
                    open_literal: last.is_some_and(|token| {
                        token.kind == TokenKind::String
                            && diagnostics
                                .iter()
                                .any(|diagnostic| diagnostic.span.start == token.span.start)
                    }),
                    open_block_string: last.is_some_and(|token| {
                        token.kind == TokenKind::String
                            && token.text(prefix).starts_with("{\"")
                            && token.span.end == prefix.len()
                            && !token.text(prefix).ends_with("\"}")
                    }),
                };
                assert_eq!(
                    lexical_balance(prefix),
                    expected_balance,
                    "balance prefix {prefix:?}"
                );
            }
        }
    }
}

/// Continuation facts from literal boundaries and punctuation, without full tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LexicalBalance {
    pub expression_depth: isize,
    pub open_literal: bool,
    pub open_block_string: bool,
}

pub fn lexical_balance(source: &str) -> LexicalBalance {
    BalanceCursor::default().extend(source)
}

/// Scanner state for an append-only logical line. Leave unfinished literals
/// and possible delimiter prefixes uncommitted until the next physical line.
#[derive(Clone, Copy, Default)]
pub struct BalanceCursor {
    offset: usize,
    depth: isize,
}

impl BalanceCursor {
    /// The previous input must be a prefix of source. Start a fresh cursor
    /// for each logical line and clone it for speculative continuations.
    pub fn extend(&mut self, source: &str) -> LexicalBalance {
        let mut balance = LexicalBalance {
            expression_depth: self.depth,
            ..Default::default()
        };
        let bytes = source.as_bytes();
        let mut pos = self.offset;
        while pos < bytes.len() {
            // The longest ambiguous opening is the three-byte raw block
            // delimiter. Never resume inside a literal, resource or comment.
            if bytes.len() - pos >= 3 {
                self.offset = pos;
                self.depth = balance.expression_depth;
            }
            // Every ordinary byte after a literal means it is no longer the last token.
            balance.open_literal = false;
            balance.open_block_string = false;
            if matches!(bytes[pos], b'/' | b'"' | b'\'' | b'@' | b'{') {
                if let Some((kind, length, unterminated)) = literal_or_comment(&source[pos..]) {
                    if kind == TokenKind::String && pos + length == source.len() {
                        balance.open_literal = unterminated;
                        let text = &source[pos..];
                        balance.open_block_string =
                            text.starts_with("{\"") && !text.ends_with("\"}");
                    }
                    pos += length;
                    continue;
                }
            }
            match bytes[pos] {
                b'(' | b'[' => balance.expression_depth += 1,
                b')' | b']' => balance.expression_depth -= 1,
                _ => {}
            }
            pos += 1;
        }
        balance
    }
}

#[cfg(test)]
mod balance_cursor_tests {
    use super::*;
    #[test]
    fn every_prefix_matches_full_scan() {
        for s in [
            "f(α, ['res)x'], \n[42])",
            "a /* [ /* */ ] */ (x)",
            "// (\nx()",
            "a@{\" [ \n\"} )",
            "x[\"[f(\"a\",'b')]\" ]",
            "a @'foo[bar' []",
            "f( \"a\\\"[x]\" )",
            "abc @\"foo\n[bar]",
            "abc {\"a\nb\"}()",
        ] {
            let mut cursor = BalanceCursor::default();
            for end in (0..=s.len()).filter(|&n| s.is_char_boundary(n)) {
                assert_eq!(
                    cursor.extend(&s[..end]),
                    lexical_balance(&s[..end]),
                    "{s:?} {end}"
                );
            }
        }
    }
}

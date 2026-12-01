use super::*;

pub(super) fn eval_condition(expr: &str, macros: &dyn MacroLookup) -> Result<bool, String> {
    // Evaluate defined() before expansion: its operand is a macro name, not its value.
    let tokens = lex_spans(expr)
        .tokens
        .into_iter()
        .filter(|token| {
            !matches!(
                token.kind,
                TokenKind::Whitespace | TokenKind::Newline | TokenKind::Comment
            )
        })
        .collect::<Vec<_>>();
    let mut protected = String::new();
    let mut cursor = 0;
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index].kind != TokenKind::Ident || tokens[index].text(expr) != "defined" {
            index += 1;
            continue;
        }
        let start = tokens[index].span.start;
        index += 1;
        let parenthesized = tokens
            .get(index)
            .is_some_and(|token| token.text(expr) == "(");
        if !parenthesized {
            // dm.exe: `#if defined X` is "expected (".
            return Err("expected ( after defined in #if".into());
        }
        index += 1;
        let name = tokens
            .get(index)
            .filter(|token| token.kind == TokenKind::Ident)
            .ok_or("expected identifier after defined")?;
        let yes = macro_defined(name.text(expr), macros);
        let mut end = name.span.end;
        index += 1;
        if parenthesized {
            let close = tokens
                .get(index)
                .filter(|token| token.text(expr) == ")")
                .ok_or("unclosed defined() in #if")?;
            end = close.span.end;
            index += 1;
        }
        protected.push_str(&expr[cursor..start]);
        protected.push(if yes { '1' } else { '0' });
        cursor = end;
    }
    protected.push_str(&expr[cursor..]);
    let expanded = expand(
        &protected,
        macros,
        0,
        ExpandLocation {
            line: 1,
            file_name: "",
        },
    )?;
    let expr = expanded.as_str();
    let mut parser = ConditionParser {
        tokens: lex(expr)
            .tokens
            .into_iter()
            .filter(|token| {
                !matches!(
                    token.kind,
                    TokenKind::Whitespace | TokenKind::Newline | TokenKind::Comment
                )
            })
            .collect(),
        index: 0,
        macros,
    };
    let value = parser.parse(0)?;
    if parser.index != parser.tokens.len() {
        return Err(format!("{} in #if expression: {expr}", parser.unexpected()));
    }
    Ok(value != 0.0)
}

/// The `#if` grammar DreamMaker 516.1687 (`dm.exe`) accepts, measured with probe `.dme` files (pinned by
/// `condition_grammar_matches_dreammaker` in `lib_tests_2.rs`):
/// - values are 32-bit floats: `7 / 2 == 3` is false, `#if 0.5` and `#if DM_VERSION >= 515.1` work, `1e40 > 1e39` is false
///   (both are infinite);
/// - binary `||`, `&&`, `==`, `!=`, `<>`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `/` with C precedence, left associative;
///   unary `!` and `-`; parentheses; `defined(NAME)` (the parentheses are required);
/// - `%`, `**`, `<<`, `>>`, `&`, `|`, `^`, `~`, unary `+` and `?:` are errors ("unexpected token"), as are `1_000`, an
///   identifier left after macro expansion (an undefined name, a bare function-like macro, a self-referential macro) and
///   division by zero.
struct ConditionParser<'a> {
    tokens: Vec<dm_syntax::Token>,
    index: usize,
    macros: &'a dyn MacroLookup,
}

impl ConditionParser<'_> {
    pub(super) fn peek(&self) -> Option<&str> {
        self.tokens.get(self.index).map(|token| token.text.as_str())
    }

    pub(super) fn take(&mut self, expected: &str) -> bool {
        if self.peek() == Some(expected) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn unexpected(&self) -> String {
        match self.tokens.get(self.index) {
            Some(token) => format!("unsupported #if token: {}", token.text),
            None => "missing #if operand".into(),
        }
    }

    // Preserve frozen precedence parser control flow and binding-power exit.
    #[allow(clippy::while_let_loop)]
    pub(super) fn parse(&mut self, min_bp: u8) -> Result<f32, String> {
        let mut lhs = if self.take("!") {
            f32::from(u8::from(self.parse(21)? == 0.0))
        } else if self.take("-") {
            -self.parse(21)?
        } else if self.take("(") {
            let value = self.parse(0)?;
            if !self.take(")") {
                return Err("unclosed parenthesis in #if".into());
            }
            value
        } else if self.take("defined") {
            if !self.take("(") {
                return Err("expected ( after defined in #if".into());
            }
            let name = self
                .tokens
                .get(self.index)
                .ok_or("missing identifier after defined")?;
            if name.kind != TokenKind::Ident {
                return Err("expected identifier after defined".into());
            }
            let name = name.text.clone();
            self.index += 1;
            if !self.take(")") {
                return Err("unclosed defined() in #if".into());
            }
            f32::from(u8::from(macro_defined(&name, self.macros)))
        } else {
            let token = self.tokens.get(self.index).ok_or("missing #if operand")?;
            if token.kind != TokenKind::Number {
                return Err(self.unexpected());
            }
            let value = parse_number(&token.text)?;
            self.index += 1;
            value
        };
        loop {
            let Some((op, width, left_bp, right_bp)) = self.binary_operator() else {
                break;
            };
            if left_bp < min_bp {
                break;
            }
            self.index += width;
            let rhs = self.parse(right_bp)?;
            let truth = |value: bool| f32::from(u8::from(value));
            lhs = match op {
                "||" => truth(lhs != 0.0 || rhs != 0.0),
                "&&" => truth(lhs != 0.0 && rhs != 0.0),
                "==" => truth(lhs == rhs),
                "!=" | "<>" => truth(lhs != rhs),
                "<" => truth(lhs < rhs),
                "<=" => truth(lhs <= rhs),
                ">" => truth(lhs > rhs),
                ">=" => truth(lhs >= rhs),
                "+" => lhs + rhs,
                "-" => lhs - rhs,
                "*" => lhs * rhs,
                "/" if rhs != 0.0 => lhs / rhs,
                "/" => return Err("division by 0 in #if".into()),
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    fn binary_operator(&self) -> Option<(&'static str, usize, u8, u8)> {
        const OPS: &[(&str, u8)] = &[
            ("||", 1),
            ("&&", 3),
            ("==", 11),
            ("!=", 11),
            ("<>", 11),
            ("<=", 13),
            (">=", 13),
            ("<", 13),
            (">", 13),
            ("+", 17),
            ("-", 17),
            ("*", 19),
            ("/", 19),
        ];
        // The longest spelling at the cursor decides: `<<` is not `<` then `<`, it is an operator dm.exe rejects.
        const REJECTED: &[&str] = &["**", "<<", ">>", "%", "&", "|", "^"];
        let first = self.tokens.get(self.index)?;
        let spelled = |op: &str| {
            let mut width = 0;
            let mut spelling = String::new();
            for token in self.tokens.iter().skip(self.index) {
                if token.span.start != first.span.start + spelling.len() || spelling.len() >= op.len() {
                    break;
                }
                spelling.push_str(&token.text);
                width += 1;
            }
            (spelling == op).then_some(width)
        };
        let best = OPS
            .iter()
            .filter_map(|(op, bp)| spelled(op).map(|width| (*op, width, *bp, bp + 1)))
            .max_by_key(|(op, _, _, _)| op.len())?;
        let rejected = REJECTED
            .iter()
            .filter(|op| spelled(op).is_some())
            .map(|op| op.len())
            .max()
            .unwrap_or(0);
        (rejected <= best.0.len()).then_some(best)
    }
}

/// A `#if` number: decimal or exponent notation read as a 32-bit float, or `0x` hex. `1_000` is an error in `dm.exe`.
fn parse_number(value: &str) -> Result<f32, String> {
    if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16)
            .map(|value| value as f32)
            .map_err(|_| format!("invalid #if number: {value}"));
    }
    if value.contains('_') {
        return Err(format!("unsupported #if token: {value}"));
    }
    value
        .parse::<f32>()
        .map_err(|_| format!("invalid #if number: {value}"))
}

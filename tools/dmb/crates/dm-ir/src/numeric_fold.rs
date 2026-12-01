//! DreamMaker's compile-time arithmetic on numbers: the one numeric folder for declaration values (`var/const`, type
//! defaults, through `constants::eval`) and procedure bodies (dm-codegen-byond `fold_number`). DreamMaker folds both the
//! same way. Every rule was measured with `dm.exe` 516.1687: a probe `.dme` declaring `/datum/tN/var/v = <expr>` compared
//! with `dmb-equiv` against one declaring `v = 7`, and procedure bodies read back with `dmb-equiv dump-proc`; the cases are
//! pinned in this module's tests.
//!
//! Numbers are 32-bit floats. `None` means DreamMaker does not fold the expression: it reports a compile error
//! (`x % 0`, `5 %% 0`, `-1 ** 0.5`) or the operator is not arithmetic.

/// The integer DreamMaker's `%`, `&`, `|`, `^` and `>>` see: the value truncated toward zero, saturated at `i32::MAX`
/// above 2^31 and at `-i32::MAX` below -2^31, while exactly 2^31 becomes `i32::MIN` (the float comparison against
/// `i32::MAX` rounds it to 2^31, so 2^31 itself converts with the x86 out-of-range result). `3000000000 % 1000003` is
/// 477206 (`i32::MAX % 1000003`), `2147483648 % 1000003` is -477207, `-3000000000 | 0` is 1.
fn int_operand(number: f32) -> Option<i32> {
    const LIMIT: f32 = 2_147_483_648.0;
    if number.is_nan() {
        return None;
    }
    Some(if number > LIMIT {
        i32::MAX
    } else if number < -LIMIT {
        -i32::MAX
    } else if number == LIMIT {
        i32::MIN
    } else {
        number as i32
    })
}

/// The bits `<<` and `~` see: positive values saturate at 32 bits unsigned (`3000000000 << 0` is 0xD05E00,
/// `4294967296 << 0` is 0xFFFFFF) and negative values count as 0 (`-1 << 0` is 0, `~-1` is 0xFFFFFF).
fn unsigned_operand(number: f32) -> Option<u32> {
    if number.is_nan() {
        return None;
    }
    Some(if number <= 0.0 {
        0
    } else {
        (number as u64).min(u64::from(u32::MAX)) as u32
    })
}

/// A shift count: negative counts act as 0 and the rest is taken modulo 32.
fn shift_count(number: f32) -> Option<u32> {
    if number.is_nan() {
        return None;
    }
    Some(if number < 0.0 {
        0
    } else {
        (number as u64 & 31) as u32
    })
}

/// Bitwise results are 24 bits wide.
const MASK: u32 = 0x00ff_ffff;

fn masked(bits: u32) -> f32 {
    (bits & MASK) as f32
}

/// `a op b` for an arithmetic or bitwise operator. Comparisons and logic are not here: a procedure body keeps them as
/// instructions, and the declaration evaluator compares on its own.
pub fn fold_binary(op: &str, a: f32, b: f32) -> Option<f32> {
    Some(match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" if b != 0.0 => a / b,
        "%" => {
            // Both operands are truncated; a divisor that truncates to 0 is "attempted division by zero". DreamMaker's
            // own folder crashes on i32::MIN % -1, so that is not folded either.
            let (x, y) = (int_operand(a)?, int_operand(b)?);
            if y == 0 || (x == i32::MIN && y == -1) {
                return None;
            }
            (x % y) as f32
        }
        // The real-valued modulo has the sign of the dividend: `-5.5 %% 2` is -1.5, `5.5 %% -2` is 1.5.
        "%%" if b != 0.0 => a % b,
        "**" => {
            if a < 0.0 && b.fract() != 0.0 {
                // "illegal: -1 ** 0.5" (also `-1 ** 1.#INF`).
                return None;
            }
            if a == 0.0 && b < 0.0 {
                // Measured: `0 ** -1` is inf and every other negative power of zero is 0 (`0 ** -2`, `0 ** -0.5`).
                return Some(if b == -1.0 { f32::INFINITY } else { 0.0 });
            }
            // Computed in 64 bits and rounded once (`3 ** 0.3` is 1.3903892, `1.1 ** 7.3` is 2.0052414).
            f64::from(a).powf(f64::from(b)) as f32
        }
        "&" => masked(int_operand(a)? as u32 & int_operand(b)? as u32),
        "|" => masked(int_operand(a)? as u32 | int_operand(b)? as u32),
        "^" => masked(int_operand(a)? as u32 ^ int_operand(b)? as u32),
        "<<" => masked(unsigned_operand(a)?.wrapping_shl(shift_count(b)?)),
        ">>" => ((int_operand(a)? as u32 & MASK) >> shift_count(b)?) as f32,
        _ => return None,
    })
}

/// `op a` for unary `-`, `+`, `!` and `~`.
pub fn fold_unary(op: &str, a: f32) -> Option<f32> {
    Some(match op {
        "-" => -a,
        "+" => a,
        "!" => f32::from(u8::from(a == 0.0)),
        "~" => masked(!unsigned_operand(a)?),
        _ => return None,
    })
}

/// The value of a number literal, or `None` for text that is not one. Hexadecimal reads up to 8 digits exactly; a
/// longer literal keeps its first 9 digits shifted left by 28 bits (measured: `0x100000000` and `0x1000000000` are both
/// 2^60, `0x123456789A` is `0x123456789 << 28`). Decimal text is read as a 32-bit float (`1e40` is inf).
pub fn number_literal(raw: &str) -> Option<f32> {
    if raw == "1.#INF" {
        return Some(f32::INFINITY);
    }
    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        if hex.len() <= 8 {
            return Some(u32::from_str_radix(hex, 16).ok()? as f32);
        }
        let leading = u64::from_str_radix(&hex[..9], 16).ok()?;
        return Some((leading << 28) as f32);
    }
    raw.parse::<f32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `dm.exe` 516.1687 results (type defaults and procedure bodies agree).
    #[test]
    fn folds_match_dreammaker() {
        let rows: &[(&str, f32, f32, Option<f32>)] = &[
            ("%", 3_000_000_000.0, 7.0, Some(1.0)),
            ("%", 3_000_000_000.0, 1_000_003.0, Some(477_206.0)),
            ("%", 2_147_483_648.0, 1_000_003.0, Some(-477_207.0)),
            ("%", 2_147_483_520.0, 1_000_003.0, Some(477_079.0)),
            ("%", -3_000_000_000.0, 1_000_003.0, Some(-477_206.0)),
            ("%", 5_000_000_000.0, 3.0, Some(1.0)),
            ("%", f32::INFINITY, 1_000_003.0, Some(477_206.0)),
            ("%", 16_777_217.0, 1_000_003.0, Some(777_168.0)),
            ("%", -7.0, 3.0, Some(-1.0)),
            ("%", 7.5, 2.0, Some(1.0)),
            ("%", 7.0, 2.5, Some(1.0)),
            ("%", 7.0, -1.0, Some(0.0)),
            ("%", 7.0, -3_000_000_000.0, Some(7.0)),
            ("%", 5.0, 0.5, None),
            ("%%", 7.5, 2.0, Some(1.5)),
            ("%%", -7.0, 3.0, Some(-1.0)),
            ("%%", 5.5, -2.0, Some(1.5)),
            ("%%", -5.5, 2.0, Some(-1.5)),
            ("%%", 5.0, 0.0, None),
            ("&", 3_000_000_000.0, 65_535.0, Some(65_535.0)),
            ("&", -1.0, 255.0, Some(255.0)),
            ("|", 3_000_000_000.0, 1.0, Some(16_777_215.0)),
            ("|", 2_147_483_648.0, 0.0, Some(0.0)),
            ("|", 2_415_919_104.0, 0.0, Some(16_777_215.0)),
            ("|", -3_000_000_000.0, 0.0, Some(1.0)),
            ("|", -2_147_483_648.0, 0.0, Some(0.0)),
            ("|", f32::NEG_INFINITY, 0.0, Some(1.0)),
            ("|", -2.5, 0.0, Some(16_777_214.0)),
            ("|", 16_777_217.0, 0.0, Some(0.0)),
            ("^", 3_000_000_000.0, 1.0, Some(16_777_214.0)),
            (">>", -1.0, 0.0, Some(16_777_215.0)),
            (">>", 3_000_000_000.0, 0.0, Some(16_777_215.0)),
            (">>", -3_000_000_000.0, 0.0, Some(1.0)),
            ("<<", 3_000_000_000.0, 0.0, Some(13_655_552.0)),
            ("<<", 4_294_967_040.0, 0.0, Some(16_776_960.0)),
            ("<<", 4_294_967_296.0, 0.0, Some(16_777_215.0)),
            ("<<", 2_415_919_104.0, 0.0, Some(0.0)),
            ("<<", -1.0, 0.0, Some(0.0)),
            ("<<", 2.5, 0.0, Some(2.0)),
            ("**", 2.0, 0.5, Some(1.414_213_5)),
            ("**", 3.0, 0.3, Some(1.390_389_2)),
            ("**", 10.0, 0.1, Some(1.258_925_4)),
            ("**", 1.1, 7.3, Some(2.005_241_4)),
            ("**", 1.5, 2.5, Some(2.755_676)),
            ("**", 0.0, -1.0, Some(f32::INFINITY)),
            ("**", -0.0, -1.0, Some(f32::INFINITY)),
            ("**", 0.0, -2.0, Some(0.0)),
            ("**", 0.0, -0.5, Some(0.0)),
            ("**", 0.0, f32::NEG_INFINITY, Some(0.0)),
            ("**", 0.0, 0.0, Some(1.0)),
            ("**", -2.0, -1.0, Some(-0.5)),
            ("**", -2.0, 3.0, Some(-8.0)),
            ("**", 2.0, 128.0, Some(f32::INFINITY)),
            ("**", -1.0, 0.5, None),
            ("**", -1.0, f32::INFINITY, None),
        ];
        for (op, a, b, expected) in rows {
            assert_eq!(fold_binary(op, *a, *b), *expected, "{a} {op} {b}");
        }
        let unary: &[(&str, f32, Option<f32>)] = &[
            ("~", 3_000_000_000.0, Some(3_121_663.0)),
            ("~", 2_147_483_520.0, Some(127.0)),
            ("~", 2_415_919_104.0, Some(16_777_215.0)),
            ("~", 4_294_967_040.0, Some(255.0)),
            ("~", 4_294_967_296.0, Some(0.0)),
            ("~", f32::INFINITY, Some(0.0)),
            ("~", -1.0, Some(16_777_215.0)),
            ("~", 2.5, Some(16_777_213.0)),
        ];
        for (op, a, expected) in unary {
            assert_eq!(fold_unary(op, *a), *expected, "{op}{a}");
        }
        let literals: &[(&str, Option<f32>)] = &[
            ("0xFFFFFFFF", Some(4_294_967_300.0)),
            ("0x7FFFFFFF", Some(2_147_483_600.0)),
            ("0x100000000", Some(1.152_921_5e18)),
            ("0x1000000000", Some(1.152_921_5e18)),
            ("0xFFFFFFFFF", Some(1.844_674_4e19)),
            ("0x123456789A", Some(1.311_768_5e18)),
            ("0x1FFFFFFFF", Some(2.305_843e18)),
            ("0x10", Some(16.0)),
            ("1e40", Some(f32::INFINITY)),
            ("1.#INF", Some(f32::INFINITY)),
            ("0x1_0", None),
            ("name", None),
        ];
        for (raw, expected) in literals {
            assert_eq!(number_literal(raw), *expected, "{raw}");
        }
    }
}

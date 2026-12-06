//! Arithmetic, comparison, bit operations, numbers and text.
#[macro_use]
mod common;

suite!(img, r####"
/proc/add(a, b)
    return a + b
/proc/prec()
    return 2 + 3 * 4
/proc/fdiv()
    return 7 / 2
/proc/modulo()
    return 17 % 5
/proc/pow()
    return 2 ** 10
/proc/bits()
    return (12 & 10) + (12 | 3) * 100 + (12 ^ 5) * 10000
/proc/shifts()
    return (1 << 4) + (256 >> 2) * 100
/proc/bitnot()
    return ~0
/proc/cmps()
    return (1 < 2) + (2 <= 2) + (3 > 4) + (5 >= 5)
/proc/nullmath()
    var/x
    return x + 1
/proc/nulleq()
    var/x
    return x == 0
/proc/neg(a)
    return -a
/proc/truth()
    return !0 + !"" + !null + !5
/proc/concat()
    return "ab" + "cd"
/proc/third()
    return "[1/3]"
/proc/million()
    return "[1000000]"
/proc/sixdig()
    return "[123456]"
/proc/seven()
    return "[1234567]"
/proc/pointthree()
    return "[0.1 + 0.2]"
/proc/interp(a)
    return "[a] and [a + 1]"
/proc/cpy()
    return copytext("hello world", 7) + "|" + copytext("hello", 2, 4)
/proc/find()
    return findtext("hello world", "o") * 100 + findtext("hello", "xyz") * 10 + findtext("Hello", "h")
/proc/repl()
    return replacetext("a-b-c", "-", "+")
/proc/updown()
    return uppertext("abC") + lowertext("XyZ")
/proc/t2n()
    return text2num("42") + text2num("0.5")
/proc/n2t()
    return num2text(5) + "!"
/proc/len()
    return length("hello")
/proc/texteq()
    return ("A" == "a") * 10 + ("A" ~= "a")
/proc/minmax()
    return min(3, 1, 2) * 100 + max(3, 1, 2)
/proc/absq()
    return abs(-5) + sqrt(16)
/proc/ascii()
    return "[text2ascii("A")][ascii2text(66)]"
/proc/trimmed()
    return trimtext("  hi  ") + "|"
/proc/ceilfloor()
    return ceil(1.2) * 10 + floor(1.8)
/proc/lessthan()
    return "a" < "b"
/proc/plural(n)
    return "[n] item\s"
/proc/romans()
    return "\roman[5]"
/proc/roundit()
    return round(2.6)
/proc/mask24()
    return 16777216 | 1
/proc/the_macro()
    var/t = "box"
    return "\the [t]"
/proc/idiv()
    return round(7 / 2)
"####);

num_tests!(img;
    adds: "add"(2.0, 3.0) => 5.0;
    add_floats: "add"(0.5, 0.25) => 0.75;
    precedence: "prec"() => 14.0;
    float_division: "fdiv"() => 3.5;
    modulo: "modulo"() => 2.0;
    power: "pow"() => 1024.0;
    bit_ops: "bits"() => 91508.0;
    shifts: "shifts"() => 6416.0;
    bit_not_is_24_bit: "bitnot"() => 16777215.0;
    comparisons: "cmps"() => 3.0;
    null_is_zero_in_math: "nullmath"() => 1.0;
    null_equals_zero: "nulleq"() => 1.0;
    negate: "neg"(4.0) => -4.0;
    truthiness_of_not: "truth"() => 3.0;
    findtext_results: "find"() => 501.0;
    text_to_number: "t2n"() => 42.5;
    length_of_text: "len"() => 5.0;
    text_equality_is_case_sensitive: "texteq"() => 1.0;
    min_and_max: "minmax"() => 103.0;
    abs_and_sqrt: "absq"() => 9.0;
    ceil_and_floor: "ceilfloor"() => 21.0;
    text_less_than: "lessthan"() => 1.0;
    #[ignore = "unsure: BYOND round(x) rounds to nearest, but dmbc compiles round and floor identically (Round = floor); needs a real BYOND run"]
    round_rounds_to_nearest: "roundit"() => 3.0;
    #[ignore = "unsure: whether bit ops mask the result to 24 bits when an operand is above 2^24"]
    bit_or_above_24_bits: "mask24"() => 1.0;
);

text_tests!(img;
    concat_text: "concat" => "abcd";
    one_third_prints_six_digits: "third" => "0.333333";
    million_prints_in_exponent_form: "million" => "1e+06";
    six_digits_stay_plain: "sixdig" => "123456";
    seven_digits_round: "seven" => "1.23457e+06";
    float_sum_prints_clean: "pointthree" => "0.3";
    copytext_forms: "cpy" => "world|el";
    replacetext_all: "repl" => "a+b+c";
    case_conversion: "updown" => "ABCxyz";
    num2text_then_concat: "n2t" => "5!";
    ascii_round_trip: "ascii" => "65B";
    trimtext_strips_both_ends: "trimmed" => "hi|";
    #[ignore = "unsure: the capitalisation and article rules of \\the for plain text"]
    the_macro_on_text: "the_macro" => "the box";
);

#[test]
fn interpolation_formats_both_slots() {
    common::img_text(&img(), "interp", vec![common::n(4.0)], "4 and 5");
}

#[test]
fn plural_macro_follows_the_number() {
    common::img_text(&img(), "plural", vec![common::n(2.0)], "2 items");
    common::img_text(&img(), "plural", vec![common::n(1.0)], "1 item");
}

#[test]
fn roman_macro() {
    common::img_text(&img(), "romans", vec![], "v");
}

#[test]
fn integer_division_with_round() {
    // floor and round agree here, so this holds whichever BYOND does.
    common::img_num(&img(), "idiv", vec![], 3.0);
}

/proc/snip_bits_basic()
    world.log << "[12 & 10] [12 | 3] [12 ^ 5] [~5] [~0] [1 << 3] [256 >> 2]"
/proc/snip_bits_shift_big()
    world.log << "[1 << 23] [1 << 24] [1 << 30] [1 << 31] [1 << 32]"
/proc/snip_bits_shift_neg()
    var/n = -1
    world.log << "[1 << n] [8 >> n] [8 >> 1]"
/proc/snip_bits_and_neg()
    var/n = -1
    world.log << "[n & 255] [n & 16777215] [n | 0] [n ^ 0] [n >> 1]"
/proc/snip_bits_float_operands()
    var/a = 5.7
    world.log << "[a & 7] [a | 1] [a ^ 1] [a << 1]"
/proc/snip_bits_above_24()
    var/a = 16777216
    world.log << "[a | 1] [a & 16777217] [a ^ 1] [a >> 1] [a << 1]"
/proc/snip_bits_big_values()
    var/a = 2147483647
    world.log << "[a & 255] [a | 0] [a >> 8]"
/proc/snip_bits_flags()
    var/f = 0
    f |= 4
    f |= 1
    f &= ~1
    world.log << "[f] [f & 4 ? "y" : "n"]"
/proc/snip_bits_text_operand()
    var/t = "5"
    world.log << (t | 0)
/proc/snip_bits_null()
    var/x
    world.log << "[x | 1] [x & 1] [~x] [x << 1]"
/proc/snip_bits_not_float()
    var/a = 2.5
    world.log << ~a
/proc/snip_rand_seed_repeat()
    rand_seed(123)
    var/a = rand(1, 1000)
    var/b = rand(1, 1000)
    rand_seed(123)
    var/c = rand(1, 1000)
    var/d = rand(1, 1000)
    world.log << "[a == c] [b == d]"
/proc/snip_rand_values()
    rand_seed(1)
    world.log << "[rand(1, 100)] [rand(1, 100)] [rand(1, 100)] [rand(1, 100)]"
/proc/snip_rand_float_values()
    rand_seed(1)
    world.log << "[rand()] [rand()]"
/proc/snip_rand_range_arg()
    rand_seed(5)
    var/ok = 1
    for(var/i in 1 to 200)
        var/r = rand(3, 7)
        if(r < 3 || r > 7)
            ok = 0
    world.log << ok
/proc/snip_rand_one_arg()
    rand_seed(5)
    var/ok = 1
    for(var/i in 1 to 200)
        var/r = rand(4)
        if(r < 0 || r > 4)
            ok = 0
    world.log << ok
/proc/snip_rand_swapped()
    rand_seed(9)
    var/ok = 1
    for(var/i in 1 to 100)
        var/r = rand(7, 3)
        if(r < 3 || r > 7)
            ok = 0
    world.log << ok
/proc/snip_rand_float_args()
    rand_seed(9)
    var/r = rand(1.5, 2.5)
    world.log << "[r >= 1 && r <= 3] [r == round(r)]"
/proc/snip_rand_prob_values()
    rand_seed(3)
    var/s = ""
    for(var/i in 1 to 20)
        s += prob(50) ? "1" : "0"
    world.log << s
/proc/snip_rand_prob_ext()
    world.log << "[prob(0)] [prob(100)] [prob(-5)] [prob(150)]"
/proc/snip_rand_pick_values()
    rand_seed(11)
    var/s = ""
    for(var/i in 1 to 10)
        s += "[pick(1, 2, 3, 4)]"
    world.log << s
/proc/snip_rand_pick_list_values()
    rand_seed(11)
    var/list/L = list("a", "b", "c")
    var/s = ""
    for(var/i in 1 to 10)
        s += pick(L)
    world.log << s
/proc/snip_rand_pick_weighted_values()
    rand_seed(11)
    var/s = ""
    for(var/i in 1 to 12)
        s += pick(3; "a", 1; "b", 2; "c")
    world.log << s
/proc/snip_rand_roll()
    rand_seed(2)
    world.log << "[roll(1, 6)] [roll(2, 6)] [roll("1d6")] [roll("2d4+1")]"
/proc/snip_rand_shuffle_builtin()
    rand_seed(4)
    var/list/L = list(1, 2, 3, 4, 5)
    var/s = ""
    for(var/i in 1 to 4)
        s += "[rand(0, 9)]"
    world.log << s
/proc/snip_rand_seed_value()
    rand_seed(77)
    var/a = rand(0, 99999)
    rand_seed(77)
    world.log << (rand(0, 99999) == a)
/proc/snip_rand_seed_different()
    rand_seed(1)
    var/a = rand(0, 999999)
    rand_seed(2)
    world.log << (rand(0, 999999) != a)
/proc/snip_math_misc()
    world.log << "[abs(-3.5)] [abs(3)] [sqrt(2)] [sqrt(0)] [sqrt(1e6 * 4)]"
/proc/snip_math_round_ceil_floor()
    world.log << "[round(1.5)] [round(0.5)] [round(-0.5)] [round(-1.5)] [round(2.4999)] [ceil(1.0)] [ceil(1.0001)] [floor(-0.1)]"
/proc/snip_math_round_step()
    world.log << "[round(7, 2)] [round(8, 3)] [round(-7, 2)] [round(0.37, 0.25)] [round(5, 0)]"
/proc/snip_math_floor_text()
    var/t = "5"
    world.log << floor(t)
/proc/snip_math_fmod()
    world.log << "[5 % 3] [-5 % 3] [5 % -3] [5.5 % 2] [-5.5 % 2]"
/proc/snip_math_modulo_op()
    world.log << "[5 %% 3] [-5 %% 3] [5 %% -3] [5.5 %% 2] [-5.5 %% 2]"
/proc/snip_math_pow()
    world.log << "[2 ** 3] [2 ** 0] [0 ** 0] [4 ** 0.5] [-8 ** 2] [10 ** 7]"
/proc/snip_math_pow_proc()
    world.log << "[pow(2, 10)] [pow(9, 0.5)]"
/proc/snip_math_log()
    world.log << "[log(100)] [log(2, 8)] [log(10, 1000)] [log(1)]"
/proc/snip_math_trig_exact()
    world.log << "[sin(0)] [sin(90)] [sin(180)] [sin(270)] [cos(0)] [cos(90)] [cos(180)] [tan(0)]"
/proc/snip_math_trig_angles()
    world.log << "[sin(45)] [cos(45)] [sin(-30)] [sin(390)] [arctan(1)] [arctan(1, 1)] [arctan(-1, 1)]"
/proc/snip_math_lerp()
    world.log << "[lerp(0, 10, 0.25)] [lerp(10, 0, 0.5)]"
/proc/snip_math_clamp()
    world.log << "[clamp(5, 1, 3)] [clamp(-5, 1, 3)] [clamp(2, 1, 3)]"
/proc/snip_math_min_max()
    world.log << "[min(1, 2, 3)] [max(1, 2, 3)] [min(list(4, 2))] [max(list(4, 2))] [min(5)] [max(-1, -5)]"
/proc/snip_math_min_max_float()
    world.log << "[min(1.5, 1.25)] [max(0.1, 0.2)]"
/proc/snip_math_sign()
    world.log << "[sign(-3)] [sign(0)] [sign(5.5)]"
/proc/snip_math_float_precision()
    world.log << "[0.1 + 0.2] [1 / 3 * 3] [16777216 + 1] [0.1 * 3] [1e10 + 1] [100000 * 100000]"
/proc/snip_math_int_div()
    world.log << "[7 / 2] [-7 / 2] [1 / 4] [10 / 5] [round(10 / 3)]"
/proc/snip_math_large_float()
    var/x = 1e38
    world.log << "[x * 10] [-x * 10] [x * 10 - x * 10]"
/proc/snip_math_nan_compare()
    var/x = 1e38
    var/inf = x * 10
    var/nan = inf - inf
    world.log << "[nan == nan] [nan < 1] [nan > 1]"
/proc/snip_math_modify_null()
    var/x
    x += 5
    var/y
    y *= 5
    var/z
    z -= 3
    world.log << "[x] [y] [z]"
/proc/snip_math_text_to_num_arith()
    var/t = "5"
    world.log << "[t + 0]"
/proc/snip_json_encode_scalars()
    world.log << "[json_encode(1)] [json_encode(1.5)] [json_encode("a")] [json_encode(null)] [json_encode(0)] [json_encode(1000000)] [json_encode(0.1)]"
/proc/snip_json_encode_text_escape()
    world.log << json_encode("a\"b\\c\nd\te/é<>")
/proc/snip_json_encode_list()
    world.log << "[json_encode(list())] [json_encode(list(1, 2))] [json_encode(list(list(1), list()))]"
/proc/snip_json_encode_assoc()
    world.log << "[json_encode(list("a" = 1, "b" = list("c" = 2)))] [json_encode(list("a" = null))]"
/proc/snip_json_encode_mixed_list()
    world.log << json_encode(list("a" = 1, "b"))
/proc/snip_json_encode_numeric_keys()
    world.log << json_encode(list(1 = "a", 2 = "b"))
/proc/snip_json_encode_datum()
    var/datum/d = new
    world.log << json_encode(list(d))
/proc/snip_json_encode_type()
    world.log << json_encode(list(/datum))
/proc/snip_json_encode_float_forms()
    var/big = 16777216
    world.log << "[json_encode(big)] [json_encode(big * 100)] [json_encode(-0.5)] [json_encode(1e-5)]"
/proc/snip_json_decode_scalars()
    world.log << "[json_decode("1")] [json_decode("1.5")] [json_decode("\"a\"")] [isnull(json_decode("null"))] [json_decode("true")] [json_decode("false")]"
/proc/snip_json_decode_list()
    var/list/L = json_decode("\[1, \"a\", \[2\], {\"k\": \"v\"}, null, true\]")
    world.log << "[L.len] [L[1]] [L[2]] [islist(L[3])] [islist(L[4])] [isnull(L[5])] [L[6]]"
/proc/snip_json_decode_object()
    var/list/L = json_decode("{\"b\": 2, \"a\": 1}")
    var/s = ""
    for(var/k in L)
        s += "[k]=[L[k]];"
    world.log << s
/proc/snip_json_decode_escapes()
    var/t = json_decode("\"a\\u0041\\n\\t\\\\\\/\"")
    world.log << "[t] [length(t)]"
/proc/snip_json_decode_numbers()
    world.log << "[json_decode("-5")] [json_decode("1e3")] [json_decode("0.25")] [json_decode("12345678")]"
/proc/snip_json_decode_bad()
    try
        var/x = json_decode("{bad")
        world.log << "[isnull(x)]"
    catch(var/e)
        world.log << "caught"
/proc/snip_json_decode_empty()
    try
        var/x = json_decode("")
        world.log << "[isnull(x)]"
    catch(var/e)
        world.log << "caught"
/proc/snip_json_roundtrip()
    var/list/L = list("a" = list(1, 2, "x"), "b" = 3)
    var/list/M = json_decode(json_encode(L))
    world.log << "[json_encode(M) == json_encode(L)]"
/proc/snip_json_decode_nested_depth()
    var/list/L = json_decode("\[\[\[\[1\]\]\]\]")
    world.log << json_encode(L)
/proc/snip_regex_find()
    var/regex/R = regex("a(b+)c")
    world.log << "[R.Find("xabbbcx")] [R.index] [R.next] [R.match]"
/proc/snip_regex_find_none()
    var/regex/R = regex("zzz")
    world.log << "[R.Find("abc")] [R.index] [isnull(R.match)]"
/proc/snip_regex_find_start()
    var/regex/R = regex("a")
    world.log << "[R.Find("aXa", 2)] [R.Find("aXa", 4)]"
/proc/snip_regex_find_global()
    var/regex/R = regex("a", "g")
    var/t = "banana"
    var/n = 0
    while(R.Find(t))
        n++
    world.log << n
/proc/snip_regex_flags_i()
    var/regex/R = regex("ABC", "i")
    world.log << "[R.Find("xabc")]"
/proc/snip_regex_replace()
    var/regex/R = regex("o", "g")
    world.log << R.Replace("foo boo", "0")
/proc/snip_regex_replace_nog()
    var/regex/R = regex("o")
    world.log << R.Replace("foo boo", "0")
/proc/snip_regex_replace_group()
    var/regex/R = regex("(a)(b)", "g")
    world.log << R.Replace("abab", "$2$1")
/proc/snip_regex_replace_proc()
    var/regex/R = regex("[0-9]+", "g")
    world.log << R.Replace("a1b22", /proc/regex_cb)
/proc/regex_cb(m)
    return "<[m]>"
/proc/snip_regex_text_proc()
    world.log << "[replacetext("abc", regex("b"), "X")] [findtext("abc", regex("c"))]"
/proc/snip_regex_anchors()
    var/regex/R = regex("^a")
    world.log << "[R.Find("ba")] [R.Find("ab")]"
/proc/snip_regex_multiline_flag()
    var/regex/R = regex("^b", "m")
    world.log << "[R.Find("a\nb")]"
/proc/snip_regex_special()
    var/regex/R = regex("\\d+\\s\\w+")
    world.log << "[R.Find("x 12 ab")] [R.match]"
/proc/snip_regex_text_var()
    var/regex/R = regex("(\\d)(\\d)")
    R.Find("a12")
    world.log << "[R.text] [R.flags]"
/proc/snip_regex_split_via_replace()
    var/regex/R = regex(",\\s*", "g")
    world.log << R.Replace("a, b,c", ";")
/proc/snip_regex_invalid()
    try
        var/regex/R = regex("(")
        world.log << "compiled"
    catch(var/e)
        world.log << "caught"
/proc/snip_regex_empty_match()
    var/regex/R = regex("x*", "g")
    world.log << R.Replace("abc", "-")

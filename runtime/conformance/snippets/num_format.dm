/proc/snip_numfmt_int_million()
    world.log << "[1000000]"
/proc/snip_numfmt_int_ten_million()
    world.log << "[10000000]"
/proc/snip_numfmt_int_2_24()
    world.log << "[16777216]"
/proc/snip_numfmt_int_2_24_plus_1()
    world.log << "[16777217]"
/proc/snip_numfmt_int_1e9()
    world.log << "[1000000000]"
/proc/snip_numfmt_big_mul()
    var/x = 100000
    world.log << "[x * x]"
/proc/snip_numfmt_1e15()
    var/x = 1000000
    world.log << "[x * x * x]"
/proc/snip_numfmt_1e20()
    var/x = 1000000
    world.log << "[x * x * x * x]"
/proc/snip_numfmt_neg_million()
    world.log << "[-1000000]"
/proc/snip_numfmt_third()
    world.log << "[1 / 3]"
/proc/snip_numfmt_two_thirds()
    world.log << "[2 / 3]"
/proc/snip_numfmt_small()
    world.log << "[0.00001]"
/proc/snip_numfmt_small2()
    world.log << "[0.0001]"
/proc/snip_numfmt_tiny()
    world.log << "[0.000001234]"
/proc/snip_numfmt_pi()
    world.log << "[3.14159265]"
/proc/snip_numfmt_float_big()
    world.log << "[123456.789]"
/proc/snip_numfmt_float_big2()
    world.log << "[1234567.89]"
/proc/snip_numfmt_one_point_five()
    world.log << "[1.5]"
/proc/snip_numfmt_neg_zero()
    var/x = 0
    world.log << "[-x]"
/proc/snip_numfmt_div_zero()
    try
        var/x = 0
        world.log << "[1 / x]"
    catch(var/e)
        world.log << "caught"
/proc/snip_numfmt_direct_log_big()
    world.log << 123456789
/proc/snip_numfmt_direct_log_frac()
    world.log << 1234.5678
/proc/snip_numfmt_direct_log_small()
    world.log << 0.000012345
/proc/snip_numfmt_num2text_default()
    world.log << num2text(1234567)
/proc/snip_numfmt_num2text_digits()
    world.log << num2text(1234567, 8)
/proc/snip_numfmt_num2text_digits3()
    world.log << num2text(3.14159, 3)
/proc/snip_numfmt_num2text_float()
    world.log << num2text(0.1 + 0.2, 17)
/proc/snip_numfmt_num2text_small_digits()
    world.log << num2text(12, 1)
/proc/snip_numfmt_num2text_hex()
    world.log << num2text(255, 8, 16)
/proc/snip_numfmt_text_concat_num()
    world.log << "n=" + 5
/proc/snip_numfmt_text_concat_float()
    world.log << "n=" + 0.5
/proc/snip_numfmt_round_half()
    world.log << round(2.5)
/proc/snip_numfmt_round_neg_half()
    world.log << round(-2.5)
/proc/snip_numfmt_round_up()
    world.log << round(2.6)
/proc/snip_numfmt_round_step()
    world.log << round(17, 5)
/proc/snip_numfmt_round_step2()
    world.log << round(12.34, 0.1)
/proc/snip_numfmt_floor_neg()
    world.log << floor(-1.5)
/proc/snip_numfmt_ceil_neg()
    world.log << ceil(-1.5)
/proc/snip_numfmt_trunc()
    world.log << trunc(-1.5)
/proc/snip_numfmt_fract()
    world.log << fract(2.75)
/proc/snip_numfmt_sign()
    world.log << "[sign(-4)][sign(0)][sign(9)]"
/proc/snip_numfmt_mod_neg()
    world.log << (-7 % 3)
/proc/snip_numfmt_mod_float()
    world.log << (7.5 % 2)
/proc/snip_numfmt_modulus_op()
    world.log << (-7 %% 3)
/proc/snip_numfmt_pow_frac()
    world.log << (2 ** 0.5)
/proc/snip_numfmt_pow_neg()
    world.log << (2 ** -1)
/proc/snip_numfmt_sqrt_neg()
    try
        var/m1 = -1
        world.log << sqrt(m1)
    catch(var/e)
        world.log << "caught [e:name]"
/proc/snip_numfmt_log_values()
    world.log << "[log(10, 1000)] [log(2.718281828)]"
/proc/snip_numfmt_trig()
    world.log << "[sin(30)] [cos(60)] [tan(45)]"
/proc/snip_numfmt_arc()
    world.log << "[arcsin(0.5)] [arccos(0.5)]"
/proc/snip_numfmt_abs_neg_zero()
    world.log << abs(-0)
/proc/snip_numfmt_min_mixed()
    world.log << min(3, null, 2)
/proc/snip_numfmt_max_text()
    world.log << max("a", "b")
/proc/snip_numfmt_min_list()
    world.log << min(list(5, 2, 9))
/proc/snip_numfmt_int_overflow_add()
    var/x = 16777216
    world.log << (x + 1)
/proc/snip_numfmt_large_mult_text()
    var/x = 3000000
    world.log << "[x * 7]"
/proc/snip_numfmt_hundred_k()
    world.log << "[123456]"
/proc/snip_numfmt_999999()
    world.log << "[999999.5]"
/proc/snip_numfmt_neg_frac()
    world.log << "[-0.5]"
/proc/snip_numfmt_pin_computed_million()
    var/x = 1000
    var/y = x * x
    world.log << "[y]"
/proc/snip_numfmt_pin_var_1234567()
    var/x = 1234567
    world.log << "[x]"
    world.log << x
/proc/snip_numfmt_pin_float_million()
    var/x = 1000000.5
    world.log << "[x]"
/proc/snip_numfmt_pin_json_million()
    var/x = 1000
    world.log << json_encode(list(x * x, 1234567.5))
/proc/snip_numfmt_pin_text_concat()
    var/x = 1234567
    world.log << ("n=" + "[x]")

// Seeded generator probes: BYOND's generator is MT19937, one 32-bit draw per call.
/proc/snip_rng_one_arg_values()
    rand_seed(7)
    world.log << "[rand(10)] [rand(10)] [rand(10)] [rand(1)] [rand(0)]"
/proc/snip_rng_big_range()
    rand_seed(7)
    world.log << "[rand(1, 100000)] [rand(-50, 50)] [rand(0, 16777216)] [rand(0, 1000000000)]"
/proc/snip_rng_float_range()
    rand_seed(7)
    world.log << "[rand(1.5, 4.5)] [rand(0.2, 0.9)] [rand(-1, 1.5)]"
/proc/snip_rng_swapped_values()
    rand_seed(7)
    world.log << "[rand(9, 3)] [rand(9, 3)] [rand(9, 3)]"
/proc/snip_rng_prob_edges()
    rand_seed(7)
    world.log << "[prob(1)][prob(99)][prob(50)][prob(50)][prob(50)][prob(25)][prob(75)]"
/proc/snip_rng_prob_float()
    rand_seed(7)
    var/s = ""
    for(var/i in 1 to 12)
        s += prob(33.3) ? "1" : "0"
    world.log << s
/proc/snip_rng_pick_two()
    rand_seed(21)
    var/s = ""
    for(var/i in 1 to 12)
        s += "[pick("p", "q")]"
    world.log << s
/proc/snip_rng_pick_five()
    rand_seed(21)
    var/s = ""
    for(var/i in 1 to 12)
        s += "[pick(1, 2, 3, 4, 5)]"
    world.log << s
/proc/snip_rng_pick_list_single()
    rand_seed(21)
    world.log << "[pick(list("only"))] [pick("only")]"
/proc/snip_rng_pick_weighted_const()
    rand_seed(21)
    var/s = ""
    for(var/i in 1 to 16)
        s += "[pick(1; "a", 5; "b", 2; "c")]"
    world.log << s
/proc/snip_rng_pick_weighted_zero()
    rand_seed(21)
    var/s = ""
    for(var/i in 1 to 10)
        s += "[pick(0; "a", 1; "b")]"
    world.log << s
/proc/snip_rng_roll_forms()
    rand_seed(9)
    world.log << "[roll("3d6")] [roll("d20")] [roll("1d4+2")] [roll("2d8-1")] [roll(3, 4)] [roll("5")]"
/proc/snip_rng_roll_zero()
    rand_seed(9)
    world.log << "[roll(0, 6)] [roll(2, 0)] [roll(-1, 6)] [roll("0d6")]"
/proc/snip_rng_seed_text()
    rand_seed(1)
    var/a = rand(1, 1000000)
    rand_seed("1")
    var/b = rand(1, 1000000)
    world.log << "[a] [b]"
/proc/snip_rng_seed_float()
    rand_seed(1.9)
    var/a = rand(1, 1000000)
    rand_seed(1)
    world.log << "[a == rand(1, 1000000)]"
/proc/snip_rng_seed_neg()
    rand_seed(-1)
    world.log << "[rand(1, 1000000)] [rand(1, 1000000)]"
/proc/snip_rng_seed_zero()
    rand_seed(0)
    world.log << "[rand(1, 1000000)] [rand(1, 1000000)]"
/proc/snip_rng_seed_big()
    rand_seed(4294967297)
    world.log << "[rand(1, 1000000)] [rand(1, 1000000)]"
/proc/snip_rng_seed_ret()
    world.log << "[isnull(rand_seed(3))]"
/proc/snip_rng_sequence_long()
    rand_seed(12345)
    var/s = ""
    for(var/i in 1 to 700)
        s += "[rand(0, 9)]"
    world.log << md5(s)
/proc/snip_rng_rand_float_many()
    rand_seed(31)
    var/s = ""
    for(var/i in 1 to 5)
        s += "[rand()] "
    world.log << s
/proc/snip_rng_rand_float_precise()
    rand_seed(31)
    var/r = rand()
    world.log << "[r * 4294967296]"
/proc/snip_rng_range_unseeded()
    var/ok = 1
    for(var/i in 1 to 300)
        var/r = rand(5, 9)
        if(r < 5 || r > 9 || r != round(r))
            ok = 0
        var/f = rand()
        if(f < 0 || f >= 1)
            ok = 0
        var/p = pick(10, 20, 30)
        if(p != 10 && p != 20 && p != 30)
            ok = 0
    world.log << ok
/proc/snip_rng_distribution_unseeded()
    var/lo = 0
    var/hi = 0
    for(var/i in 1 to 2000)
        if(rand(1, 10) <= 5)
            lo++
        else
            hi++
    world.log << "[lo > 800] [hi > 800]"

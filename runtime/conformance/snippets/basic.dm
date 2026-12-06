/proc/basic_f()
    return 42
/proc/basic_log()
    world.log << "hi"
    world.log << 3
/proc/basic_sub(a, b)
    return a - b
/proc/snip_basic_return_constant()
    world.log << basic_f()
/proc/snip_basic_log_capture()
    basic_log()
/proc/snip_basic_args_are_passed()
    world.log << basic_sub(10, 4)

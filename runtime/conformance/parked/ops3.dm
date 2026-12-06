// Probes of the least-sure opcodes (PickProb, RgbEx, CallLib, CallExt, savefile Index/Read, icons, image, generator, browse_rsc).
/proc/snip_op_pickprob_vars()
    rand_seed(5)
    var/a = 3
    var/b = 1
    var/s = ""
    for(var/i in 1 to 16)
        s += pick(a; "x", b; "y")
    world.log << s
/proc/snip_op_pickprob_three()
    rand_seed(8)
    var/a = 1
    var/b = 2
    var/c = 3
    var/s = ""
    for(var/i in 1 to 16)
        s += pick(a; "x", b; "y", c; "z")
    world.log << s
/proc/snip_op_pickprob_zero()
    var/a = 0
    var/b = 0
    world.log << "[pick(a; "x", b; "y")]"
/proc/snip_op_pickprob_neg()
    rand_seed(3)
    var/a = -5
    var/b = 2
    var/s = ""
    for(var/i in 1 to 8)
        s += pick(a; "x", b; "y")
    world.log << s
/proc/snip_op_calllib_missing()
    var/r = call("zz_nolib.dll", "zz_fn")("a", 1)
    world.log << "[isnull(r)]"
/proc/snip_op_calllib_noargs()
    var/r = call("zz_nolib.dll", "zz_fn")()
    world.log << "[isnull(r)]"
/proc/snip_op_calllib_arglist()
    var/list/L = list("a", 1)
    var/r = call("zz_nolib.dll", "zz_fn")(arglist(L))
    world.log << "[isnull(r)]"
/proc/snip_op_callext_missing()
    var/r = call_ext("zz_nolib.dll", "zz_fn")("a")
    world.log << "[isnull(r)]"
/proc/snip_op_callext_arglist()
    var/list/L = list("a", 1)
    var/r = call_ext("zz_nolib.dll", "zz_fn")(arglist(L))
    world.log << "[isnull(r)]"
/proc/snip_op_callext_noargs()
    var/r = call_ext("zz_nolib.dll", "zz_fn")()
    world.log << "[isnull(r)]"
/proc/snip_op_savefile_roundtrip()
    var/savefile/S = new
    S["a"] << 5
    var/v
    S["a"] >> v
    world.log << "[v]"
/proc/snip_op_savefile_text()
    var/savefile/S = new
    S["k"] << "hello"
    var/t
    S["k"] >> t
    world.log << "[t]"
/proc/snip_op_savefile_missing()
    var/savefile/S = new
    var/v = 7
    S["nope"] >> v
    world.log << "[isnull(v)]"
/proc/snip_op_savefile_list()
    var/savefile/S = new
    S["l"] << list(1, 2, 3)
    var/list/L
    S["l"] >> L
    world.log << "[L.len] [L[3]]"
/proc/snip_op_savefile_overwrite()
    var/savefile/S = new
    S["a"] << 1
    S["a"] << 2
    var/v
    S["a"] >> v
    world.log << "[v]"
/proc/snip_op_savefile_dir_names()
    var/savefile/S = new
    S["a"] << 1
    S["b"] << 2
    world.log << "[S.dir.len] [S.dir[1]] [S.dir[2]]"
/proc/snip_op_savefile_index_value()
    var/savefile/S = new
    S["a"] << 1
    var/x = S["a"]
    world.log << "[x]"
/proc/snip_op_savefile_numkey()
    var/savefile/S = new
    S["3"] << "z"
    var/v
    S["3"] >> v
    world.log << "[v]"
/proc/snip_op_image_two_arg()
    var/image/I = image(null, null)
    world.log << "[istype(I, /image)] [isnull(I.icon)]"
/proc/snip_op_image_one_arg()
    var/image/I = image(null)
    world.log << "[istype(I, /image)]"
/proc/snip_op_image_args()
    var/image/I = image(null, null, "st", 3, SOUTH)
    world.log << "[I.icon_state] [I.layer] [I.dir]"
/proc/snip_op_browse_rsc_world()
    world << browse_rsc(file("zz_none.txt"), "zz.txt")
    world.log << "done"
/proc/snip_op_browse_world()
    world << browse("<b>x</b>", "window=zz")
    world.log << "done"
/proc/snip_op_browse_opt()
    world << browse("<b>x</b>", "window=zz;size=10x10")
    world << browse(null, "window=zz")
    world.log << "done"
/proc/snip_op_rgba_four()
    world.log << "[rgb(10, 20, 30, 40)] [rgb(255, 255, 255, 255)] [rgb(0, 0, 0, 0)] [rgb(300, -5, 1.9, 128)]"
/proc/snip_op_rgb_three()
    world.log << "[rgb(10, 20, 30)] [rgb(300, -5, 1.9)]"

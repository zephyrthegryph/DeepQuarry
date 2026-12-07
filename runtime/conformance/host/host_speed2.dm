// The recursion limit on the main thread (runtime_speed_2): world/New, the driver and the snippet are three of its 200 frames.
var/global/sp2h_deepest = 0
/proc/sp2h_dive(n)
    sp2h_deepest = max(sp2h_deepest, n)
    sp2h_dive(n + 1)
/proc/snip_sp2h_recursion_limit()
    sp2h_deepest = 0
    try
        sp2h_dive(1)
    catch(var/exception/e)
        world.log << "[sp2h_deepest] [e.name]"
    // The fiber carries on normally after the limit unwound it.
    world.log << "after [sp2h_deepest]"

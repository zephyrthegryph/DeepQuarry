// Lane 6 (runtime/docs/STATUS.md, "Where lane 6 stopped"): built-ins the whole-tier test census reached.

/obj/match6_thing
    name = "thing"
    var/match6_board = /obj/match6_board
/obj/match6_board
    var/match6_builds = /obj/match6_thing

// A type path read as `path.var` gives the type's initial value (all_default_circuits_must_match_machines:
// `machine_path.circuit` over subtypesof()).
/proc/snip_type_path_var_read()
    var/obj/match6_thing/P = /obj/match6_thing
    world.log << "[P.name] [P.match6_board]"
    var/obj/match6_board/B = P.match6_board
    world.log << "[B.match6_builds] [isnull(P.desc)]"
    try
        P.name = "x"
        world.log << "write: [P.name]"
    catch(var/exception/e2)
        world.log << "write: [e2.name]"

/obj/match6_mover
/obj/match6_mover/Move(NewLoc, Dir)
    . = ..()
    world.log << "Move [Dir ? "dir" : "nodir"] [.]"
/obj/match6_wall
    density = 1

// step_rand(A): one Move() to an adjacent turf; the direction is random (not compared), the step and the flag are.
/proc/snip_step_rand_moves_once()
    var/obj/match6_mover/M = new(locate(3, 3, 1))
    for(var/i in 1 to 6)
        var/turf/was = M.loc
        var/r = step_rand(M)
        world.log << "[r] [get_dist(was, M.loc)] [M.loc != was]"
        if(M.x != 3 || M.y != 3)
            M.loc = locate(3, 3, 1)
    del(M)

// Browse to a receiver without a client: nothing happens (asset flushes and admin windows in the tests).
/datum/match6_target
/proc/snip_browse_no_client()
    var/datum/match6_target/T = new
    T << browse("<b>x</b>", "window=w;size=10x10")
    T << browse_rsc('conf_icon.dmi', "conf_icon.png")
    T << browse(null, "window=w")
    world.log << "ok"

// initial(T.vars[name]) of a type path T (variant_initial), and a plain T.vars read.
/proc/snip_type_path_initial_vars_index()
    var/atom/A = /obj/match6_thing
    var/n = "name"
    world.log << "[initial(A.vars[n])] [initial(A.vars["match6_board"])]"
    try
        var/list/L = A.vars
        world.log << "vars: [islist(L)] [L ? length(L) : "null"]"
    catch(var/exception/e)
        world.log << "vars: [e.name]"

/mob/match6_mob/proc/match6_ability()
    set name = "Match Ability"
    set category = "Abilities"
    set desc = "an ability"
/mob/match6_mob/verb/match6_verb()
    set category = "IC"
/proc/match6_plain()

/procpath
    var/name as text
    var/desc as text
    var/category as text
    var/invisibility as num

// A proc path's verb settings read through a /procpath var (verb_panel_listed: `istext(P.category)`).
/proc/snip_proc_path_settings()
    var/procpath/P = /mob/match6_mob/proc/match6_ability
    world.log << "[P.name] [P.category] [P.desc]"
    P = /mob/match6_mob/verb/match6_verb
    world.log << "[P.name] [P.category] [isnull(P.desc)] [istext(P.category)]"
    P = /proc/match6_plain
    world.log << "[P.name] [isnull(P.category)] [istext(P.category)]"

// icon.DrawBox(): a filled box, corners in either order, clipped; null clears; an alpha colour replaces (clothing tests).
/proc/match6_row(icon/I, y)
    var/list/out = list()
    for(var/x in 1 to I.Width())
        out += "[I.GetPixel(x, y) || "_"]"
    return jointext(out, ",")
/proc/snip_icon_draw_box()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.DrawBox("#123456", 2, 3, 4, 1)
    world.log << match6_row(I, 1)
    world.log << match6_row(I, 3)
    world.log << match6_row(I, 4)
    I.DrawBox(null, 1, 1)
    I.DrawBox("#ff000080", 3, 2)
    world.log << match6_row(I, 1)
    world.log << match6_row(I, 2)
    I.DrawBox("#00ff00", -5, -5, 100, 1)
    world.log << match6_row(I, 1)
    world.log << "[I.Width()] [I.Height()]"

// Output to null does nothing; output to a list reaches each item (here world.log twice).
/proc/snip_output_to_null_and_list()
    var/mob/M = null
    try
        M << "to null"
        world.log << "null ok"
    catch(var/exception/e)
        world.log << "null: [e.name]"
    var/list/L = list(world.log, world.log)
    L << "to list"
    world.log << "done"

/obj/match6_caller/proc/match6_whisper(x)
    set name = "Match Whisper"
    world.log << "whisper [x]"
    return 7
/obj/match6_caller/proc/match6_plain_named(x)
    return x + 1

// call(obj, "proc_name") of a proc with `set name`: found by its path name (command_panel invoke_command).
/proc/snip_call_by_name_set_name()
    var/obj/match6_caller/O = new
    world.log << "[call(O, "match6_whisper")(3)]"
    world.log << "[call(O, "match6_plain_named")(3)]"
    try
        world.log << "[call(O, "Match Whisper")(4)]"
    catch(var/exception/e)
        world.log << "display: [e.name]"

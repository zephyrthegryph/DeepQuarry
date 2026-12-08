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
    var/hidden as num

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

/obj/match6_iconned
    icon = 'conf_icon.dmi'

// "[resource]" is the resource's path (universal_icon's check of a spritesheet's DMI).
/proc/snip_resource_text()
    var/r = 'conf_icon.dmi'
    world.log << "[r] [length("[r]")]"
    var/obj/match6_iconned/O = new
    world.log << "[O.icon]"
    var/icon/I = icon('conf_icon.dmi', "a")
    var/c = fcopy_rsc(I)
    world.log << "[length("[c]")] [isfile(c)]"

// transform = null reads back as a matrix (identity); initial(transform) of an atom.
/proc/snip_transform_set_null()
    var/obj/match6_thing/O = new
    var/matrix/M = O.transform
    world.log << "[istype(M, /matrix)] [M ? M.a : "-"] [isnull(initial(O.transform))]"
    O.transform = matrix(2, 0, 0, 0, 2, 0)
    O.transform = null
    M = O.transform
    world.log << "[istype(M, /matrix)] [M ? "[M.a] [M.e]" : "null"]"
    O.transform = initial(O.transform)
    M = O.transform
    M = M.Translate(1, 2)
    world.log << "[M.c] [M.f]"

// Output to a file in folders that do not exist makes them.
/proc/snip_file_output_makes_folders()
    fdel("data/match6_dir/")
    file("data/match6_dir/sub/out.txt") << "line"
    world.log << "[fexists("data/match6_dir/sub/out.txt")] [file2text("data/match6_dir/sub/out.txt")]"
    file("data/match6_dir/sub/out.txt") << "two"
    var/t = file2text("data/match6_dir/sub/out.txt")
    world.log << "len [length(t)] cr [findtext(t, ascii2text(13))]"
    fdel("data/match6_dir/")

// turn(matrix, angle) is a new matrix; the argument is unchanged.
/proc/snip_turn_matrix()
    var/matrix/M = matrix(1, 0, 3, 0, 1, 4)
    var/matrix/T = turn(M, 90)
    world.log << "[T == M] [round(T.a, 0.001)] [round(T.b, 0.001)] [round(T.c, 0.001)] [round(T.d, 0.001)] [round(T.e, 0.001)] [round(T.f, 0.001)]"
    world.log << "[M.a] [M.c] [M.f]"
    T = turn(matrix(), 8)
    world.log << "[round(T.a, 0.0001)] [round(T.b, 0.0001)] [round(T.d, 0.0001)]"

/proc/match6_at(turf/T)
    return T ? "[T.x],[T.y]" : "null"

// get_step_to/towards/away in the open: the direct step; null within min (to) or beyond max (away).
/proc/snip_get_step_family()
    var/obj/match6_thing/A = new(locate(2, 2, 1))
    var/turf/T = locate(5, 4, 1)
    world.log << "towards [match6_at(get_step_towards(A, T))] to [match6_at(get_step_to(A, T))] to3 [match6_at(get_step_to(A, T, 3))] to2 [match6_at(get_step_to(A, T, 2))]"
    world.log << "away [match6_at(get_step_away(A, T))] away2 [match6_at(get_step_away(A, T, 2))] away3 [match6_at(get_step_away(A, T, 3))]"
    world.log << "self [match6_at(get_step_towards(A, A.loc))] [match6_at(get_step_to(A, A.loc))] [get_dist(get_step_away(A, A.loc), A)]"
    var/obj/match6_thing/B = new(locate(1, 1, 1))
    world.log << "edge [match6_at(get_step_away(B, T))] [match6_at(get_step_towards(B, locate(1, 5, 1)))]"
    del(A)
    del(B)

// The same around a dense wall: what DreamDaemon picks when the direct step is blocked (recorded; bworld takes the direct step).
/proc/snip_get_step_walls()
    var/obj/match6_wall/W1 = new(locate(3, 3, 1))
    var/obj/match6_wall/W2 = new(locate(3, 2, 1))
    var/obj/match6_wall/W3 = new(locate(3, 4, 1))
    var/obj/match6_thing/A = new(locate(2, 3, 1))
    world.log << "to [match6_at(get_step_to(A, locate(5, 3, 1)))] towards [match6_at(get_step_towards(A, locate(5, 3, 1)))]"
    world.log << "away [match6_at(get_step_away(A, locate(1, 3, 1)))]"
    var/r = step_to(A, locate(5, 3, 1))
    world.log << "step_to [r] [A.x],[A.y]"
    r = step_towards(A, locate(5, 3, 1))
    world.log << "step_towards [r] [A.x],[A.y]"
    del(W1)
    del(W2)
    del(W3)
    del(A)

// text2num() of a number is the number; of null, a list or a datum null. ref() of a number.
/proc/snip_text2num_of_number()
    world.log << "[text2num(0)] [text2num(3.5)] [isnull(text2num(null))] [isnull(text2num(list()))]"
    try
        world.log << "ref [ref(5)]"
        world.log << "refs [ref(0)] [ref(1)] [ref(-2.5)] [ref(1000000)] [ref(0.1)]"
    catch(var/exception/e)
        world.log << "ref: [e.name]"

/area/match6_zone

// `A.contents += T` moves a turf into an area (assign_area); `O.contents += X` / `-= X` move a movable in and out.
/proc/snip_contents_augmented()
    var/area/match6_zone/Z = new
    var/turf/T = locate(4, 4, 1)
    var/area/old = T.loc
    Z.contents += T
    world.log << "[T.loc == Z] [(T in Z.contents)] [(T in old.contents)]"
    old.contents += T
    world.log << "[T.loc == old]"
    var/obj/match6_thing/box = new(locate(2, 2, 1))
    var/obj/match6_thing/item = new(locate(2, 2, 1))
    box.contents += item
    world.log << "[item.loc == box] [length(box.contents)]"
    box.contents -= item
    world.log << "[isnull(item.loc)] [length(box.contents)]"
    del(box)
    del(item)

// icon(file, state, dir): only that direction; a one-direction state has none but SOUTH (and 0 means every direction).
/proc/snip_icon_dir_argument()
    world.log << "[length(icon_states(icon('conf_icon.dmi', "a", NORTH)))] [length(icon_states(icon('conf_icon.dmi', "a", SOUTH)))] [length(icon_states(icon('conf_icon.dmi', "a", 0)))] [length(icon_states(icon('conf_icon.dmi', null, EAST)))] [length(icon_states(icon('conf_icon.dmi', null, SOUTH)))]"
    var/icon/I = icon('conf_icon.dmi', "a")
    I.Insert(icon('conf_icon.dmi', "b"), "d", NORTH)
    var/icon/N = icon(I, "d", NORTH)
    var/icon/E = icon(I, "d", EAST)
    var/icon/W = icon(I, "", WEST)
    world.log << "[length(icon_states(I))] [length(icon_states(N))] [length(icon_states(E))] [length(icon_states(W))]"

// world.icon_size of a world that does not set it.
/proc/snip_world_icon_size()
    world.log << "[world.icon_size] [isnum(world.icon_size)]"

// I.SetIntensity(r, g, b): each colour channel scaled (rounding), alpha kept; one argument scales all three.
/proc/snip_icon_set_intensity()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.DrawBox("#80604080", 1, 1, 8, 8)
    I.SetIntensity(0.5)
    world.log << "[I.GetPixel(1, 1)]"
    I.SetIntensity(3, 1, 0.33)
    world.log << "[I.GetPixel(1, 1)]"
    I.DrawBox("#ffffff", 1, 1)
    I.SetIntensity(0.7, 0.01)
    world.log << "[I.GetPixel(1, 1)] [I.GetPixel(2, 2)]"

// walk_to(A, 0) / walk_towards(A, null) / walk_away(A, 0) stop a walk and return null.
/proc/snip_walk_stop()
    var/obj/match6_thing/A = new(locate(2, 2, 1))
    world.log << "[isnull(walk_to(A, 0))] [isnull(walk_towards(A, null))] [isnull(walk_away(A, 0))] [A.x],[A.y]"
    del(A)

/obj/match6_tool
    var/list/qualities = list("welder")
/obj/match6_tool/advanced
    qualities = list("welder" = 2)

// A subtype's assoc list default over its parent's plain one; json_encode of each.
/proc/snip_assoc_list_default_override()
    var/obj/match6_tool/T = new
    var/obj/match6_tool/advanced/A = new
    world.log << "[json_encode(T.qualities)] [json_encode(A.qualities)] [A.qualities["welder"]] [isnull(T.qualities["welder"])]"
    del(T)
    del(A)

// ispath() of proc paths (GLOBAL_PROC_REF is `/proc/x`), of types, of a prototype and of text.
/proc/snip_ispath_kinds()
    world.log << "[ispath(/proc/match6_at)] [ispath(/obj/match6_caller/proc/match6_whisper)] [ispath(/obj)] [ispath(/obj/match6_thing)] [ispath("/obj")] [ispath(null)] [ispath(5)]"
    world.log << "[ispath(/proc/match6_at, /datum)] [ispath(/obj/match6_thing, /obj)] [ispath(/obj, /obj/match6_thing)] [ispath(/list)] [ispath(/datum)]"

// icon + colour, icon - colour, icon * colour: a new icon blended; `+=` stores the new one.
/proc/snip_icon_arithmetic()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.DrawBox("#10203080", 1, 1, 8, 8)
    var/icon/J = I + "#010203"
    world.log << "[J == I] [J.GetPixel(1, 1)] [I.GetPixel(1, 1)] [istype(J, /icon)]"
    var/icon/K = I
    I += "#100000"
    world.log << "[K == I] [I.GetPixel(1, 1)] [K.GetPixel(1, 1)]"
    I -= "#000010"
    world.log << "[I.GetPixel(1, 1)]"
    I *= "#808080"
    world.log << "[I.GetPixel(1, 1)]"

// block() with numbers: a missing x2/y2/z2 defaults; out-of-map corners.
/proc/snip_block_coordinates_defaults()
    var/x2 = 2
    world.log << "[length(block(1, 1, 1, x2, 2))] [length(block(2, 2, 1))] [length(block(1, 1, 1, 3))] [length(block(1, 1, 1, 3, 3, 1))] [length(block(0, 0, 1, 100, 2, 1))]"

// length() of a file() value and of a compiled resource is its size in bytes; of a missing file 0.
/proc/snip_file_length()
    fdel("data/match6_len.txt")
    text2file("abcdef", "data/match6_len.txt")
    world.log << "[length(file("data/match6_len.txt"))] [length(file("data/match6_missing.txt"))] [length('conf_icon.dmi') > 0]"
    fdel("data/match6_len.txt")

/obj/match6_caller/proc/match6_args(message, blind, range = 7, chat_type)
    return "[message]|[blind]|[range]|[chat_type]"

// Named arguments through `?.` and through arglist(): a text item with no association is positional.
/proc/snip_named_args_null_conditional()
    var/obj/match6_caller/C = new
    world.log << C?.match6_args("hi there", chat_type = 3)
    world.log << C.match6_args("hi there", chat_type = 3)
    world.log << call(C, "match6_args")(arglist(list("hi there", "chat_type" = 4)))
    world.log << call(C, "match6_args")(arglist(list("hi there", "range" = null)))
    try
        world.log << call(C, "match6_args")(arglist(list("hi there", "bogus" = 1)))
    catch(var/exception/e)
        world.log << "err [e.name]"
    del(C)

// new /list(a, b, 0): nested lists down to empty lists at the last level (rogueminer's asteroid map).
/proc/snip_new_list_zero_dimension()
    var/list/L = new/list(2, 3, 0)
    world.log << "[length(L)] [length(L[1])] [islist(L[1][2])] [length(L[1][2])] [L[1][2] == L[2][2]]"
    var/list/M = new/list(2, 0)
    world.log << "[length(M)] [islist(M[1])] [length(M[1])]"
    var/list/N = new/list(0, 3)
    world.log << "[length(N)]"
    var/list/P = new/list(2, 2)
    world.log << "[length(P)] [islist(P[1])] [isnull(P[1][1])]"

// The bytes text2file() and `file << x` write (line ends), and what file2text() reads back.
/proc/snip_file_line_ends()
    fdel("data/match6_le.txt")
    text2file("a[ascii2text(10)]b", "data/match6_le.txt")
    var/t = file2text("data/match6_le.txt")
    world.log << "t2f [length(file("data/match6_le.txt"))] read [length(t)] cr [findtext(t, ascii2text(13))]"
    fdel("data/match6_le.txt")
    file("data/match6_le.txt") << "xy"
    t = file2text("data/match6_le.txt")
    world.log << "out [length(file("data/match6_le.txt"))] read [length(t)] cr [findtext(t, ascii2text(13))]"
    fdel("data/match6_le.txt")
    text2file("p[ascii2text(13)][ascii2text(10)]q", "data/match6_le.txt")
    t = file2text("data/match6_le.txt")
    world.log << "crlf [length(file("data/match6_le.txt"))] read [length(t)] cr [findtext(t, ascii2text(13))]"
    fdel("data/match6_le.txt")

// List procs on an atom's contents move the objects, as `contents +=` does (the map reader's `area.contents.Add(turf)`).
/area/match6_contents_add
/proc/snip_contents_list_procs()
    var/area/match6_contents_add/A = new
    var/turf/T = locate(2, 2, 1)
    var/area/old = T.loc
    A.contents.Add(T)
    world.log << "add [T.loc == A] [(T in A.contents)] [length(A.contents) - length(T.contents)]"
    var/obj/O = new
    T.contents.Add(O)
    var/obj/inner = new(O)
    world.log << "obj [O.loc == T] [(O in A.contents)] [(inner in A.contents)]"
    var/list/L = T.contents
    L.Remove(O)
    world.log << "remove [isnull(O.loc)]"
    old.contents.Add(T)
    world.log << "back [T.loc == old] [length(A.contents)]"

// The order of an area's contents (its turfs and what stands on them) and what `for(x in area)` visits.
/area/match6_contents_order
/obj/match6_order_a
/obj/match6_order_b
/proc/snip_area_contents_order()
    var/area/match6_contents_order/A = new
    var/turf/T1 = locate(4, 4, 1)
    var/turf/T2 = locate(5, 4, 1)
    var/area/old = T1.loc
    A.contents += T1
    A.contents += T2
    var/obj/match6_order_a/OA = new(T1)
    var/obj/match6_order_b/OB = new(T2)
    var/list/names = list()
    for(var/atom/X in A.contents)
        if(X == T1) names += "T1"
        else if(X == T2) names += "T2"
        else if(X == OA) names += "a"
        else if(X == OB) names += "b"
    world.log << "list [jointext(names, ",")]"
    names = list()
    for(var/atom/X in A)
        if(X == T1) names += "T1"
        else if(X == T2) names += "T2"
        else if(X == OA) names += "a"
        else if(X == OB) names += "b"
    world.log << "in [jointext(names, ",")]"
    var/n = 0
    for(var/obj/match6_order_b/B in A)
        n++
    world.log << "typed [n]"
    del(OA)
    del(OB)
    old.contents += T1
    old.contents += T2

// A proc path's verb settings read through a typed var: `hidden`, with and without `set hidden`.
/mob/match6_verbs/verb/shown_verb()
    set category = "Match"
/mob/match6_verbs/verb/hidden_verb()
    set hidden = 1
/mob/match6_verbs/proc/plain_proc()
/proc/snip_proc_path_hidden()
    var/procpath/P = /mob/match6_verbs/verb/shown_verb
    var/procpath/H = /mob/match6_verbs/verb/hidden_verb
    var/procpath/Q = /mob/match6_verbs/proc/plain_proc
    world.log << "[P.hidden] [H.hidden] [Q.hidden] [P.category] [isnull(Q.category)] [P.invisibility] [Q.invisibility]"

// call(obj, name) with a name made at run time that no string of the program spells, for a proc with `set name`.
/obj/match6_caller/proc/match6_shout(x)
    set name = "Match Shout"
    return x * 2
/proc/snip_call_by_name_set_name_only()
    var/obj/match6_caller/O = new
    var/head = "match6_"
    var/tail = "sho"
    world.log << "[call(O, head + tail + "ut")(5)]"

// A dmi resource plus a colour is a new /icon (the chem puff tints its icon file that way).
/proc/snip_icon_resource_arithmetic()
    var/r = 'conf_icon.dmi'
    var/icon/I = r + "#ff000080"
    world.log << "[istype(I, /icon)] [isicon(r)] [r == 'conf_icon.dmi']"
    var/obj/O = new
    O.icon = 'conf_icon.dmi'
    O.icon += "#00ff00"
    world.log << "[istype(O.icon, /icon)] [isicon(O.icon)]"
    var/icon/M = r * "#808080"
    world.log << "[istype(M, /icon)]"

// An area's x, y, z: read from its turfs (the alarm handlers compare an area origin's z with the console's levels).
/area/match6_area_coords
/proc/snip_area_coords()
    var/area/match6_area_coords/A = new
    world.log << "empty [A.x] [A.y] [A.z]"
    var/turf/T1 = locate(4, 2, 1)
    var/turf/T2 = locate(2, 4, 1)
    var/turf/T3 = locate(5, 1, 1)
    var/area/old = T1.loc
    A.contents += T1
    world.log << "one [A.x] [A.y] [A.z]"
    A.contents += T2
    world.log << "two [A.x] [A.y] [A.z]"
    A.contents += T3
    world.log << "three [A.x] [A.y] [A.z]"
    old.contents += T1
    world.log << "less [A.x] [A.y] [A.z]"
    old.contents += T2
    old.contents += T3

// refcount() of an area: with no turfs, with one, and after the turf leaves (the slot-leak check counts an area's references).
/area/match6_refcount
/proc/snip_area_refcount()
    var/area/match6_refcount/A = new
    var/datum/D = new
    world.log << "fresh [refcount(A)] datum [refcount(D)]"
    var/turf/T = locate(3, 3, 1)
    var/area/old = T.loc
    A.contents += T
    world.log << "turf [refcount(A)]"
    old.contents += T
    world.log << "gone [refcount(A)]"

// Vars written right after animate() read back as written (the radial menu sets each slice's alpha after animating it in).
/proc/snip_animate_then_set()
    var/obj/O = new
    O.alpha = 0
    var/matrix/M = matrix()
    M.Scale(0.1, 0.1)
    O.transform = M
    animate(O, pixel_x = 5, pixel_y = 7, transform = matrix(), time = 5)
    O.alpha = 255
    world.log << "[O.alpha] [O.pixel_x] [O.pixel_y] [O.transform ? O.transform.a : "null"]"

// An icon written to a savefile and exported as text (icon2base64(): the look tests hash pictures that way): two different
// pictures give different text.
/proc/snip_icon_savefile_export()
    var/savefile/S = new
    var/icon/A = icon('conf_icon.dmi', "a")
    var/icon/B = icon('conf_icon.dmi', "b")
    S["dummy"] << A
    var/ta = S.ExportText("dummy")
    S["dummy"] << B
    var/tb = S.ExportText("dummy")
    var/list/pa = splittext(ta, "{")
    var/list/pb = splittext(tb, "{")
    world.log << "[length(pa)] [length(pb)] [ta == tb] [length(ta) > 40]"
    var/icon/C = icon('conf_icon.dmi', "a")
    C.Blend("#ff0000", ICON_MULTIPLY)
    S["dummy"] << C
    var/tc = S.ExportText("dummy")
    world.log << "[ta == tc]"

// Iterating global.vars and `in global.vars` (p2_apc night shift; stats recompute `if(ss_key in global.vars)`).
var/global/match6_gv_alpha = 3
var/global/match6_gv_beta = "b"
/proc/snip_global_vars_iterate()
    var/seen_a = 0
    var/seen_b = 0
    var/order = ""
    var/all_text = 1
    for(var/k in global.vars)
        if(!istext(k))
            all_text = 0
        if(k == "match6_gv_alpha")
            seen_a++
            order += "a"
        if(k == "match6_gv_beta")
            seen_b++
            order += "b"
    world.log << "[seen_a] [seen_b] [order] [all_text]"
    world.log << "[("match6_gv_alpha" in global.vars)] [("match6_gv_nope" in global.vars)] [(3 in global.vars)]"
    for(var/k in global.vars)
        if(k == "match6_gv_alpha")
            world.log << "value [global.vars[k]]"

// atom.color as text: a short or mixed-case colour read back (client lighting's base is `color = "#000"`).
/obj/match6_color
    color = "#000"
/proc/snip_color_text_normalised()
    var/obj/match6_color/O = new
    world.log << "default [O.color] [initial(O.color)]"
    for(var/c in list("#ABC", "#AbCdEf", "#ff000080", "#FF0000FF", "red", "#1234", "#ffffff", rgb(1, 2, 3), "#000000"))
        O.color = c
        world.log << "[c] -> [O.color]"
    O.color = null
    world.log << "null -> [isnull(O.color)]"
    O.color = "#ff000080"
    world.log << "alpha [O.alpha]"
    O.color = "#ABC"
    var/list/L = list(O.color)
    world.log << "stored [L[1]] [O.vars["color"]]"
    var/image/I = image('conf_icon.dmi', "a")
    I.color = "#ABC"
    world.log << "image [I.color]"
    var/mutable_appearance/M = new
    M.color = "#ABC"
    world.log << "ma [M.color]"
    del(O)

// initial() of a var read through an instance prototype held in a typed var (the wiki catalogue's `initial(O.name)`).
/obj/match6_proto
    name = "plain"
    desc = "plain desc"
/proc/snip_initial_of_instance()
    var/obj/match6_proto/O = /obj/match6_proto{name = "over"}
    world.log << "[initial(O.name)] [initial(O.desc)]"

// `x in` a container that is not a list (ntnet relay's `src in L ? 1 : 0` parses as `src in (L ? 1 : 0)`).
/proc/snip_in_non_list()
    var/n = 5
    var/t = "abc"
    var/datum/D = new
    try
        world.log << "num [(1 in n)] [(5 in n)]"
    catch(var/exception/e1)
        world.log << "num error [e1.name]"
    try
        world.log << "text [("a" in t)]"
    catch(var/exception/e2)
        world.log << "text error [e2.name]"
    try
        world.log << "datum [(1 in D)]"
    catch(var/exception/e3)
        world.log << "datum error [e3.name]"

// Two fresh mutable appearances compared var by var with `~=` (overlays.dm diff_appearances).
/proc/snip_appearance_vars_equivalent()
    var/mutable_appearance/A = new
    var/mutable_appearance/B = new
    A.icon = 'conf_icon.dmi'
    B.icon = 'conf_icon.dmi'
    A.icon_state = "a"
    B.icon_state = "a"
    var/list/av = A.vars
    var/list/bv = B.vars
    var/out = ""
    for(var/name in A.vars)
        var/x = av[name]
        var/y = bv[name]
        if(x ~= y)
            continue
        if((islist(x) || islist(y)) && length(x) == 0 && length(y) == 0)
            continue
        out += " [name]"
    world.log << "differ:[out]"
    var/matrix/M1 = matrix()
    var/matrix/M2 = matrix()
    world.log << "matrix [M1 ~= M2] [M1 == M2]"

// A positional text argument that spells the name of a named argument in the same call (sets_off("blast", blast = ...)).
/proc/match6_three(a, b, c)
    return "[isnull(a) ? "null" : a] [isnull(b) ? "null" : b] [isnull(c) ? "null" : c]"
/proc/snip_named_arg_spelled_positionally()
    try
        world.log << match6_three("b", b = 2)
    catch(var/exception/e1)
        world.log << "1 [e1.name]"
    try
        world.log << match6_three("b", 7, b = 2)
    catch(var/exception/e2)
        world.log << "2 [e2.name]"
    try
        world.log << match6_three("x", b = 2)
    catch(var/exception/e3)
        world.log << "3 [e3.name]"
    try
        world.log << match6_three(1, "c", c = 3)
    catch(var/exception/e4)
        world.log << "4 [e4.name]"
    try
        world.log << match6_three("c", "b", b = 5)
    catch(var/exception/e5)
        world.log << "5 [e5.name]"
    try
        world.log << match6_three("a", a = 9)
    catch(var/exception/e6)
        world.log << "6 [e6.name]"
    try
        world.log << match6_three("b", c = null)
    catch(var/exception/e7)
        world.log << "7 [e7.name]"
    try
        world.log << match6_three(null, c = 1)
    catch(var/exception/e8)
        world.log << "8 [e8.name]"
    try
        world.log << match6_three("q", "q", c = 1)
    catch(var/exception/e9)
        world.log << "9 [e9.name]"

// atom.color written as a colour name, and the alpha a short or long form carries.
/proc/snip_color_names()
    var/obj/O = new
    var/out = ""
    for(var/c in list("black", "silver", "gray", "grey", "white", "maroon", "red", "purple", "fuchsia", "magenta", "green", "lime", "olive", "yellow", "navy", "blue", "teal", "aqua", "cyan", "Red", "RED", "orange", "nosuch", "#12", "#ggg", ""))
        O.color = c
        out += " [c]=[isnull(O.color) ? "null" : O.color]"
    world.log << out
    out = ""
    for(var/c in list("#1234", "#ffffffff", "#ffffff80", "#abc", "#00000000"))
        O.alpha = 200
        O.color = c
        out += " [c]=[isnull(O.color) ? "null" : O.color]/[O.alpha]"
    world.log << out
    del(O)

// vis_contents holds each object once (the vis overlay cache hands the same overlay out twice; remove_vis_overlay takes it off once).
/proc/snip_vis_contents_unique()
    var/obj/A = new
    var/obj/B = new
    var/obj/C = new
    A.vis_contents += B
    A.vis_contents += B
    world.log << "twice [length(A.vis_contents)]"
    A.vis_contents += list(C, C, B)
    world.log << "list [length(A.vis_contents)]"
    A.vis_contents.Add(B)
    world.log << "add [length(A.vis_contents)]"
    A.vis_contents -= B
    world.log << "removed [length(A.vis_contents)] [(B in A.vis_contents)] [(C in A.vis_contents)]"
    A.overlays += B
    A.overlays += B
    world.log << "overlays [length(A.overlays)]"
    del(A)
    del(B)
    del(C)

// for(x in a?.list) with a typed loop var (pAI refresh_software_status walks hud_used?.other).
/datum/match6_holder
    var/list/other
/mob/match6_owner
    var/datum/match6_holder/held
/proc/snip_for_in_null_conditional()
    var/datum/match6_holder/H = new
    H.other = list(new /obj, new /datum, new /obj)
    var/mob/match6_owner/M = new
    M.held = H
    var/n = 0
    for(var/obj/O in M.held?.other)
        n++
    var/m = 0
    for(var/obj/O in M.held.other)
        m++
    var/k = 0
    for(var/x in M.held?.other)
        k++
    M.held = null
    var/z = 0
    for(var/obj/O in M.held?.other)
        z++
    world.log << "[n] [m] [k] [z]"
    del(M)

// A typed loop over a list holding plain movables (screen objects are /atom/movable, neither obj nor mob).
/atom/movable/match6_scr
/atom/movable/match6_scr/sub
/proc/snip_for_typed_plain_movable()
    var/list/L = list(new /atom/movable/match6_scr, new /atom/movable/match6_scr/sub, new /obj, new /mob, new /datum, locate(1, 1, 1))
    var/a = 0
    var/b = 0
    var/c = 0
    var/d = 0
    var/e = 0
    var/f = 0
    for(var/atom/movable/match6_scr/S in L)
        a++
    for(var/atom/movable/match6_scr/sub/S in L)
        b++
    for(var/atom/movable/A in L)
        c++
    for(var/atom/A in L)
        d++
    for(var/obj/O in L)
        e++
    for(var/mob/M in L)
        f++
    world.log << "[a] [b] [c] [d] [e] [f]"

// Articles before a proper name (sys messages: "\The [user] pries ..." where the user is "Alice Test").
/proc/snip_article_proper_names()
    var/obj/A = new
    A.name = "Alice Test"
    var/obj/B = new
    B.name = "closet"
    var/obj/C = new
    C.name = "\proper closet"
    var/obj/D = new
    D.name = "\improper Bob"
    var/obj/E = new
    E.name = "apple"
    var/obj/F = new
    F.name = "1st thing"
    world.log << "\The [A]|\the [A]|\A [A]|\a [A]"
    world.log << "\The [B]|\the [B]|\A [B]|\a [B]"
    world.log << "\The [C]|\the [C]|\a [C]"
    world.log << "\The [D]|\the [D]|\a [D]"
    world.log << "\a [E]|\An [E]|\the [F]"
    var/t = "Bob"
    var/u = "closet"
    world.log << "\The [t]|\the [u]|\a [t]|\a [u]"
    var/mob/M = new
    M.name = "Zed"
    world.log << "\The [M] waves.|\the [M]"
    del(A)
    del(B)
    del(C)
    del(D)
    del(E)
    del(F)
    del(M)

// mob/Logout()'s default (`..()` from an override, with no client): does nothing (mob_state_keys calls it on a test mob).
/mob/match6_lo/Logout()
    . = ..()
    world.log << "logout parent [isnull(.) ? "null" : .]"
/proc/snip_logout_default()
    var/mob/match6_lo/M = new
    M.Logout()
    world.log << "after [isnull(M.loc)]"
    del(M)

// view(M) holds what M carries (tgui's `src_object in view(src)` for an item in the user's hand), not what a carried bag holds.
/proc/snip_view_includes_carried()
    var/turf/T = locate(3, 3, 1)
    var/mob/M = new(T)
    var/obj/held = new(M)
    var/obj/bag = new(M)
    var/obj/inbag = new(bag)
    var/obj/floor = new(T)
    var/obj/infloor = new(floor)
    world.log << "view [(held in view(M))] [(bag in view(M))] [(inbag in view(M))] [(floor in view(M))] [(infloor in view(M))] [(M in view(M))]"
    world.log << "oview [(held in oview(M))] [(M in oview(M))] [(floor in oview(M))]"
    world.log << "range [(held in range(1, M))] [(held in orange(1, M))] [(inbag in range(1, M))]"
    world.log << "view0 [(held in view(0, M))] [(floor in view(0, M))]"
    var/obj/item_center = new(T)
    var/obj/sub = new(item_center)
    world.log << "objcenter [(sub in view(item_center))]"
    del(inbag)
    del(bag)
    del(held)
    del(infloor)
    del(floor)
    del(sub)
    del(item_center)
    del(M)

// A subtype that sets a parent's list default to null keeps null (vending `premium = null`).
/obj/match6_lists
    var/list/a = list(1)
    var/list/b = list(1, 2)
    var/c = 5
/obj/match6_lists/nulled
    a = null
    c = null
/obj/match6_lists/nulled/deeper
/obj/match6_lists/other
    b = list(7)
/obj/match6_lists/other/deeper
    a = null
/proc/snip_list_default_overridden_null()
    var/obj/match6_lists/P = new
    var/obj/match6_lists/nulled/N = new
    var/obj/match6_lists/nulled/deeper/D = new
    var/obj/match6_lists/other/O = new
    var/obj/match6_lists/other/deeper/E = new
    world.log << "[length(P.a)] [length(P.b)] [P.c]"
    world.log << "[isnull(N.a)] [length(N.b)] [isnull(N.c)]"
    world.log << "[isnull(D.a)] [length(D.b)] [isnull(D.c)]"
    world.log << "[length(O.a)] [length(O.b)] [O.b[1]]"
    world.log << "[isnull(E.a)] [length(E.b)] [E.b[1]]"
    del(P)
    del(N)
    del(D)
    del(O)
    del(E)

// An atom's verbs list holds its type's verbs, inherited ones too (sys_grants: `/mob/verb/observe in H.verbs`).
/mob/match6_verbs/sub/verb/sub_verb()
/obj/match6_vobj/verb/use_it()
    set src in view()
/proc/snip_verbs_hold_type_verbs()
    var/mob/match6_verbs/sub/M = new
    var/obj/match6_vobj/O = new
    var/obj/P = new
    world.log << "[length(M.verbs)] [(/mob/match6_verbs/verb/shown_verb in M.verbs)] [(/mob/match6_verbs/verb/hidden_verb in M.verbs)] [(/mob/match6_verbs/sub/verb/sub_verb in M.verbs)] [(/mob/match6_verbs/proc/plain_proc in M.verbs)]"
    world.log << "[length(O.verbs)] [(/obj/match6_vobj/verb/use_it in O.verbs)] [length(P.verbs)]"
    M.verbs -= /mob/match6_verbs/verb/shown_verb
    world.log << "removed [length(M.verbs)] [(/mob/match6_verbs/verb/shown_verb in M.verbs)]"
    M.verbs += /mob/match6_verbs/verb/shown_verb
    world.log << "back [length(M.verbs)] [(/mob/match6_verbs/verb/shown_verb in M.verbs)]"
    M.verbs += /mob/match6_verbs/proc/plain_proc
    world.log << "proc [length(M.verbs)] [(/mob/match6_verbs/proc/plain_proc in M.verbs)]"
    var/mob/match6_verbs/sub/M2 = new
    world.log << "fresh [length(M2.verbs)]"
    var/out = ""
    for(var/v in M2.verbs)
        out += " [v]"
    world.log << "order[out]"
    del(M)
    del(M2)
    del(O)
    del(P)

// initial() of a variable whose default is built at creation (`= list()`, `= new`): ownership.dm tells an eager list from a lazy one with
// `isnull(initial(holder.vars[var_name]))`.
/obj/match6_eager
    var/list/eager = list()
    var/list/filled = list(1, 2)
    var/list/lazy
    var/datum/made = new
/proc/snip_initial_of_built_default()
    var/obj/match6_eager/O = new
    var/a = initial(O.eager)
    var/b = initial(O.vars["eager"])
    var/c = initial(O.vars["lazy"])
    var/d = initial(O.filled)
    var/e = initial(O.made)
    world.log << "[isnull(a)] [islist(a)] [isnull(b)] [islist(b)] [isnull(c)] [isnull(d)] [islist(d)] [length(d)] [isnull(e)]"
    world.log << "[a == O.eager] [b == O.eager]"
    var/obj/match6_eager/P = new
    world.log << "text \[[a]\] [initial(P.eager) == a] [isnum(a)] [istext(a)] [istype(a, /datum)]"
    del(P)
    del(O)

// initial() through a typed var that holds null (pipelayer: `initial(p_type.piping_layer)` before a pipe type is chosen).
/proc/snip_initial_of_null_typed()
    var/obj/match6_proto/O = null
    try
        var/v = initial(O.desc)
        world.log << "value [isnull(v) ? "null" : v]"
    catch(var/exception/e)
        world.log << "error [e.name]"

// An image's loc is the atom it is attached to: the image is not in that atom's contents (image_anchor does `I.loc = A`).
/proc/snip_image_loc_not_contents()
    var/turf/T = locate(2, 2, 1)
    var/n0 = length(T.contents)
    var/image/I = image('conf_icon.dmi', T, "a")
    var/image/J = image('conf_icon.dmi', "a")
    J.loc = T
    var/obj/O = new(T)
    var/image/K = image('conf_icon.dmi', O)
    world.log << "[I.loc == T] [J.loc == T] [K.loc == O] [(I in T.contents)] [(J in T.contents)] [(K in O.contents)] [length(T.contents) - n0] [length(O.contents)]"
    var/n = 0
    for(var/x in T)
        n++
    world.log << "iter [n - n0]"
    J.loc = null
    world.log << "cleared [isnull(J.loc)] [length(T.contents) - n0]"
    del(O)
    world.log << "owner gone [isnull(K.loc)]"

// atom.visibility (the old boolean form of invisibility), redeclared on a subtype as the cult rune does, keeps 0 or 1 whatever is
// written (runes write 15).
/obj/match6_vis
    var/visibility = 0
/proc/snip_visibility_boolean()
    var/obj/match6_vis/O = new
    var/out = "[O.visibility]"
    for(var/v in list(15, 0, 2.5, -1, "x", null))
        O.visibility = v
        out += " [isnull(O.visibility) ? "null" : O.visibility]"
    world.log << "[out] [O.invisibility]"
    del(O)

var/global/match6_walk_t0 = 0
/obj/match6_walker
/obj/match6_walker/Move(NewLoc, Dir)
    var/turf/T = NewLoc
    world.log << "move t[world.time - match6_walk_t0] to [T.x] dir [Dir]"
    return ..()

// walk_to(), walk() and walk_away() step the mover through its Move() on the world clock until stopped (chemsmoke walk_to(smoke, T),
// test ownership_chem_smoke_not_dropped).
/proc/snip_walk_family()
    var/obj/match6_walker/M = new(locate(1, 3, 1))
    var/obj/T = new(locate(5, 3, 1))
    match6_walk_t0 = world.time
    walk_to(M, T, 1, 2)
    world.log << "called at [M.x]"
    sleep(9)
    world.log << "walk_to t[world.time - match6_walk_t0] at [M.x]"
    match6_walk_t0 = world.time
    walk(M, WEST)
    sleep(3)
    walk(M, 0)
    world.log << "walk t[world.time - match6_walk_t0] at [M.x]"
    match6_walk_t0 = world.time
    walk_away(M, T, 3, 0)
    sleep(4)
    walk(M, 0)
    world.log << "away t[world.time - match6_walk_t0] at [M.x]"
    match6_walk_t0 = world.time
    walk_towards(M, T, 1)
    sleep(2)
    del(T)
    sleep(2)
    world.log << "towards deleted t[world.time - match6_walk_t0] at [M.x]"
    walk(M, 0)
    del(M)

// `for(var/k, v in L)` walks the keys with their values, over an associative list and an alist (gravity generator update_areas
// over GLOB.areas_by_type; test round2_gravity_teardown).
/proc/snip_for_key_value()
    var/list/L = list("a" = 1, "b" = 2)
    L[/obj] = "o"
    var/out = ""
    for(var/k, v in L)
        out += "[k]=[v];"
    var/alist/A = alist("x" = 3)
    A[/turf] = 4
    for(var/k, v in A)
        out += "[k]=[v];"
    var/list/P = list(5, 6)
    for(var/k, v in P)
        out += "[k]=[isnull(v) ? "null" : v];"
    world.log << out

var/global/list/match6_areas_by_type = list()
/area/match6_reg
/area/match6_reg/New()
    match6_areas_by_type[type] = src
    return ..()
/area/match6_reg/sub
/obj/match6_discover
    var/list/levels
    var/list/areas

// An area registered by type in New() is found again by a key/value walk of the registry and `A.z in levels` (gravity generator
// update_areas; test round2_gravity_teardown).
/proc/snip_area_registry_discovery()
    var/area/match6_reg/sub/A = new(null)
    A.contents += locate(3, 3, 1)
    var/obj/match6_discover/G = new
    G.levels = list(1)
    for(var/type, area in match6_areas_by_type)
        var/area/R = area
        if(!istype(R, /area/match6_reg))
            continue
        if(R.z in G.levels)
            if(!G.areas)
                G.areas = list()
            G.areas += R
    world.log << "[length(match6_areas_by_type)] [length(G.areas)] [A in G.areas] [A.z]"
    var/path = text2path("/area/match6_reg/sub")
    world.log << "[match6_areas_by_type[path] == A] [match6_areas_by_type[/area/match6_reg/sub] == A] [(path in match6_areas_by_type)]"

var/global/match6_atom_news = 0
var/global/match6_atom_new_first
/atom/New(L)
    match6_atom_news += 1
    if(match6_atom_news <= 3)
        if(!match6_atom_new_first)
            match6_atom_new_first = list()
        match6_atom_new_first += "[type] loc=[L ? L : "null"] [world.time]"
    return ..()

// The map's atoms are made with New() before world/New() runs: each area once (no argument), each turf (its area as the argument)
// (area registration in /area/New; test round2_gravity_teardown). The count includes the atoms snippets before this one made.
/proc/snip_map_atoms_new()
    world.log << "[match6_atom_news > 25] [match6_atom_new_first ? jointext(match6_atom_new_first, ", ") : "none"]"

// `x in initial(T.list_var)` where the default is built: false, no error (unit_test_boot_skips over a test's boot_needs).
/proc/snip_in_initial_built_default()
    var/obj/match6_eager/O = new
    var/a = initial(O.filled)
    world.log << "[("x" in a)] [(1 in a)] [(null in a)]"
    del(O)

/area/match6_cached_a
/area/match6_cached_b
// An area's z read again and again in a loop (the field cache) stays its first turf's z (gravity generator update_areas).
/proc/snip_area_coords_cached()
    var/area/match6_cached_a/A = new
    var/area/match6_cached_b/B = new
    A.contents += locate(1, 1, 1)
    B.contents += locate(2, 5, 1)
    var/out = ""
    for(var/i in 1 to 3)
        for(var/area/R in list(A, B))
            out += "[R.x],[R.y],[R.z] "
    var/obj/O = new(locate(3, 3, 1))
    out += "| [O.z]"
    for(var/area/R in list(A, B))
        out += " [R.z]"
    world.log << out

// turn() of an icon file: a new icon resource (no /icon datum), turned (meteorite: set_icon(turn(icon, 90)), test a13_initialization/meteorite_rotation).
/proc/snip_turn_icon_file()
    var/I = turn('conf_icon.dmi', 90)
    world.log << "[isicon(I)] [istype(I, /icon)] [I == 'conf_icon.dmi'] [length(icon_states(I))]"

/obj/match6_stamp
    name = "rubber"
/obj/match6_stamp/zeta
    name = "zeta"
/obj/match6_stamp/alpha
/obj/match6_stamp/zeta/inner
    name = "rubber"
/obj/match6_stamp/beta
    name = "beta"
/obj/match6_stamp/alpha/deep

// typesof() order and the last type that keeps a label (chameleon stamp_choice_types; test interim_stamp_choice_metadata).
/proc/snip_typesof_label_order()
    var/list/labels = list()
    var/out = ""
    for(var/t in typesof(/obj/match6_stamp) - /obj/match6_stamp/beta)
        var/obj/O = t
        labels[initial(O.name)] = t
        out += "[t] "
    world.log << out
    for(var/k in labels)
        world.log << "[k]=[labels[k]]"

/mob/match6_soul
/mob/match6_soul/verb/nme_soul(message as message)
    set name = "NMe"
    set category = "Soul"
    world.log << "verb ran [isnull(message) ? "null" : message] [src.type]"
    return 5
/mob/match6_soul/proc/via_typed(mob/user)
    var/mob/match6_soul/CS = user
    if(!istype(CS))
        world.log << "not a soul"
        return
    var/r = CS.nme_soul()
    world.log << "returned [r]"

// A verb called as a proc through a typed var (soulcatcher HUD button: CS.nme_brain(); test interim_soulcatcher_hud_prompt_actor).
/proc/snip_verb_called_as_proc()
    var/mob/match6_soul/M = new
    M.via_typed(M)
    M.nme_soul("hi")
    del(M)

// turn() of no direction and get_step() with no direction (table flip: straight_table_check(turn(get_cardinal_dir(...), 90)) with the
// actor on the table's turf; test dx_menu_order). turn() of anything but the eight directions by a non-zero angle is a random one
// of the eight (DreamDaemon gave 10 then 8 for turn(0, 90) in two runs), so only that it is one of them is compared.
/proc/snip_step_no_direction()
    var/obj/O = new(locate(2, 2, 1))
    var/turf/S = get_step(O, 0)
    world.log << "[isnull(S) ? "null" : "[S.x],[S.y]"] [turn(0, 0)] [turn(3, 0)] [turn(16, 0)] [turn(1, 90)] [turn(5, -45)]"
    var/out = ""
    for(var/d in list(0, 3, 12, 15, 16, 32, -1))
        for(var/a in list(45, 90, 180, -90, -45))
            out += "[(turn(d, a) in list(1, 2, 4, 8, 5, 6, 9, 10))]"
        out += " "
    world.log << out
    del(O)

// An object put inside what it holds (directly or deeper): what loc reads after (cracker pull: onTransitZ recursed over contents;
// test round2_cracker_pull_request).
/proc/snip_loc_cycle()
    var/obj/A = new(locate(1, 1, 1))
    var/obj/B = new(A)
    var/obj/C = new(B)
    A.loc = C
    world.log << "[A.loc == C] [isturf(A.loc)] [isnull(A.loc)] [B.loc == A] [C.loc == B] [(A in C.contents)] [length(A.contents)]"
    A.loc = A
    world.log << "[A.loc == A] [A.loc == C] [isnull(A.loc)]"
    del(C)
    del(B)
    del(A)

/mob/match6_soul/sub
/mob/match6_soul/sub/nme_soul(message)
    world.log << "override ran"
    return ..()

// A subtype's override of a verb that has `set name`: calling the verb as a proc runs the override (the unit-test subject's
// cancel_camera() over /mob/verb/cancel_camera "Cancel Camera View"; test decl_cleanup_destroy/tunnel).
/proc/snip_verb_override_set_name()
    var/mob/match6_soul/sub/M = new
    var/mob/match6_soul/T = M
    var/r = T.nme_soul("x")
    world.log << "r=[r]"
    M.via_typed(M)
    del(M)

/obj/match6_vis/hidden
    invisibility = 30
// initial(visibility) of a redeclared visibility is its declared default while it reads 1 (state serializer: `value == initial(D.vars[name])`; test
// state_vore_belly_round_trip).
/proc/snip_initial_visibility()
    var/obj/match6_vis/O = new
    var/obj/match6_vis/hidden/H = new
    var/obj/P = new
    world.log << "[initial(O.visibility)] [initial(H.visibility)] [H.visibility] [initial(O.vars["visibility"])] [O.vars["visibility"] == initial(O.vars["visibility"])]"
    O.visibility = 0
    world.log << "[initial(O.visibility)] [O.visibility] [("visibility" in P.vars)] [P.vars["visibility"]] [initial(P.vars["visibility"])]"
    del(O)
    del(H)
    del(P)

// `call(O, "name")()` runs a verb of that name when no proc has it (the game's `after(src, delay, VERB_REF(fit_viewport))`
// on a /client verb), with arguments; the most derived override runs.
/obj/match6_verbs/verb/match6_fit(n as num)
    return "verb [n]"
/obj/match6_verbs/sub/match6_fit(n as num)
    return "sub [n]"
/obj/match6_verbs/verb/match6_named()
    set name = "Match Named"
    return "named"
/proc/snip_call_by_name_verb()
    var/obj/match6_verbs/O = new
    var/obj/match6_verbs/sub/S = new
    world.log << "[call(O, "match6_fit")(1)] [call(S, "match6_fit")(2)] [call(O, "match6_named")()]"

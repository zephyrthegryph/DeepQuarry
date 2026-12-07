// Host answers the boot's runtime census found differing (runtime_boot_4). Each snippet is the smallest DM that shows the
// built-in's behaviour; the golden is DreamDaemon's.
/obj/census_probe
    name = "probe"
/turf/census_turf
// ref() of a compiled resource: a reference text like an object's (code/library/look look_icon_key keys its cache with it).
/proc/snip_census_ref_resource()
    var/r = ref('conf_icon.dmi')
    world.log << "[istext(r)] [copytext(r, 1, 4)] [length(r) > 4] [r == ref('conf_icon.dmi')]"
// An atom's vars list holds its builtin variables (change_condition: `cond in E.vars` decides a var read or a proc call).
/proc/snip_census_vars_builtins_atom()
    var/obj/census_probe/O = new
    world.log << "[("density" in O.vars)] [("color" in O.vars)] [("alpha" in O.vars)] [("transform" in O.vars)] [("render_source" in O.vars)] [("verbs" in O.vars)] [("type" in O.vars)]"
// A datum's vars list holds type, parent_type, tag and vars only.
/proc/snip_census_vars_builtins_datum()
    var/datum/D = new
    var/s = ""
    for(var/v in D.vars)
        s += "[v],"
    world.log << s
// The builtin defaults of an obj (BYOND's own values, never declared in DM).
/proc/snip_census_atom_builtin_defaults()
    var/obj/census_probe/O = new
    world.log << "[O.alpha] [isnull(O.color)] [O.pixel_x] [O.pixel_y] [O.pixel_w] [O.pixel_z] [O.invisibility] [O.blend_mode] [O.plane] [O.mouse_opacity] [O.appearance_flags] [O.layer] [isnull(O.render_source)] [isnull(O.render_target)]"
/proc/snip_census_atom_builtin_defaults2()
    var/obj/census_probe/O = new
    world.log << "[isnull(O.maptext)] [O.maptext_width] [O.maptext_height] [O.vis_flags] [O.step_size] [O.glide_size] [O.bound_width] [O.bound_height] [isnull(O.tag)] [isnull(O.screen_loc)] [O.infra_luminosity]"
/proc/snip_census_atom_transform_default()
    var/obj/census_probe/O = new
    var/matrix/M = O.transform
    world.log << "[istype(M, /matrix)] [M.a] [M.b] [M.c] [M.d] [M.e] [M.f]"
/proc/snip_census_atom_verbs_list()
    var/obj/census_probe/O = new
    world.log << "[islist(O.verbs)] [length(O.verbs)]"
/proc/snip_census_movable_locs()
    var/obj/census_probe/O = new(locate(1, 1, 1))
    world.log << "[islist(O.locs)] [length(O.locs)] [O.locs[1] == O.loc]"
// matrix operations (update_transform: Scale; build_spacecash_note_layouts: Turn, Translate).
/proc/snip_census_matrix_scale()
    var/matrix/M = matrix()
    M.Scale(2, 3)
    world.log << "[M.a] [M.b] [M.c] [M.d] [M.e] [M.f]"
/proc/snip_census_matrix_translate()
    var/matrix/M = matrix()
    M.Translate(4, -2)
    world.log << "[M.a] [M.b] [M.c] [M.d] [M.e] [M.f]"
/proc/snip_census_matrix_turn()
    var/matrix/M = matrix()
    M.Turn(90)
    world.log << "[round(M.a, 0.001)] [round(M.b, 0.001)] [round(M.c, 0.001)] [round(M.d, 0.001)] [round(M.e, 0.001)] [round(M.f, 0.001)]"
/proc/snip_census_matrix_chain()
    var/matrix/M = matrix(2, 0, 1, 0, 2, 3)
    var/matrix/N = M.Scale(0.5)
    world.log << "[N == M] [M.a] [M.c] [M.e] [M.f]"
/proc/snip_census_matrix_multiply()
    var/matrix/A = matrix(1, 2, 3, 4, 5, 6)
    var/matrix/B = matrix(2, 0, 1, 0, 2, -1)
    var/matrix/C = A * B
    world.log << "[C.a] [C.b] [C.c] [C.d] [C.e] [C.f] [A.a]"
// initial() of a var read through a text name on a type path (datum/gear/New: initial(path.var) forms).
/obj/census_probe/colored
    color = "#ff0000"
/proc/snip_census_initial_of_typed()
    var/obj/census_probe/colored/P = /obj/census_probe/colored
    world.log << "[initial(P.color)] [initial(P.name)]"
// Icons (conf_icon.dmi: 8x8, states "a" opaque red and "b" half-transparent blue).
/proc/snip_census_icon_states()
    var/list/S = icon_states('conf_icon.dmi')
    world.log << "[length(S)] [S[1]] [S[2]]"
/proc/snip_census_icon_new_size()
    var/icon/I = icon('conf_icon.dmi', "a")
    world.log << "[I.Width()] [I.Height()] [length(icon_states(I))]"
/proc/snip_census_icon_blend_keeps_size()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.Blend(icon('conf_icon.dmi', "b"), ICON_OVERLAY)
    world.log << "[I.Width()] [I.Height()] [I.GetPixel(1, 1)]"
/proc/snip_census_icon_blend_color()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.Blend("#00ff00", ICON_ADD)
    world.log << "[I.GetPixel(1, 1)]"
/proc/snip_census_icon_blend_multiply()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.Blend("#808080", ICON_MULTIPLY)
    world.log << "[I.GetPixel(1, 1)]"
/proc/snip_census_icon_insert_state()
    var/icon/I = new
    I.Insert(icon('conf_icon.dmi', "a"), "x")
    I.Insert(icon('conf_icon.dmi', "b"), "y")
    var/list/S = icon_states(I)
    world.log << "[length(S)] [S[1]] [S[2]] [I.Width()]"
/proc/snip_census_icon_getpixel()
    var/icon/I = icon('conf_icon.dmi', "b")
    world.log << "[I.GetPixel(1, 1)] [I.GetPixel(8, 8)]"
// initial() of a var through a variable holding a path as text (datum/gear/New: path = VARIANT(/obj/x) is "/obj/x").
/proc/snip_census_initial_of_text_path()
    var/obj/census_probe/colored/P = "/obj/census_probe/colored"
    world.log << "[initial(P.color)] [initial(P.name)]"
/proc/snip_census_initial_of_text_path_bad()
    var/obj/census_probe/colored/P = "/obj/no_such_type"
    world.log << "[isnull(initial(P.color))]"
// Language: text + null (atmospherics add_underlay: "exposed" + icon_connect_type, which is null for most pipes).
/proc/snip_census_text_plus_null()
    var/n
    var/t = "exposed"
    world.log << "[t + n]|[n + t]"
    t += n
    world.log << "[t]"
// initial(D.vars[name]): the declared default, not the current value (datum_signature skips the vars still at their default).
/datum/census_sig
    var/x = 1
    var/t = "a"
    var/list/l = list(1)
    var/n
/proc/snip_census_initial_of_vars_entry()
    var/datum/census_sig/D = new
    D.x = 5
    D.t = "b"
    D.n = 3
    world.log << "[initial(D.vars["x"])] [initial(D.vars["t"])] [isnull(initial(D.vars["n"]))] [islist(initial(D.vars["l"]))] [initial(D.vars["type"])]"
/proc/snip_census_initial_of_vars_atom_builtin()
    var/obj/census_probe/colored/O = new
    O.color = "#00ff00"
    O.name = "renamed"
    world.log << "[initial(O.vars["color"])] [initial(O.vars["name"])] [initial(O.vars["alpha"])]"
// `var/L[n]` makes a list of n nulls, for a local, an instance var and a global (walls' `var/global/damage_overlays[16]`).
/datum/census_sized
    var/isized[3]
var/global/census_gsized[4]
/proc/snip_census_sized_list()
    var/list/L[5]
    var/n = 2
    var/list/M[n]
    var/datum/census_sized/D = new
    world.log << "[length(L)] [isnull(L[1])] [length(M)] [length(census_gsized)] [length(D.isized)]"
// initial(typed.parent_type) of a path held in a var (type_parent_of() in code/host/helpers/type2type.dm), and text2path() of an inherited proc.
/obj/census_tree
/obj/census_tree/proc/census_handler()
/obj/census_tree/leaf
/obj/census_tree/leaf/deep
/proc/census_parent_of(child)
    var/datum/typed = child
    return initial(typed.parent_type)
/proc/snip_census_parent_type_initial()
    world.log << "[census_parent_of(/obj/census_tree/leaf/deep)] [census_parent_of(/obj/census_tree)] [census_parent_of(/datum)] [text2path("/obj/census_tree/proc/census_handler") ? 1 : 0] [text2path("/obj/census_tree/leaf/proc/census_handler") ? 1 : 0]"
// `list + object` appends the object (flooring_decals.dm floor_decal_apply: `T.decals + I`); `list += object` too.
/proc/snip_census_list_plus_object()
    var/datum/census_sig/D = new
    var/list/L = list(1)
    var/list/M = L + D
    L += D
    var/list/N = M - D
    world.log << "[length(M)] [M[2] == D] [length(L)] [length(N)]"
// The built-in event procs of an atom that no type overrides (atoms_movable.dm doMove(): `thing.Uncrossed(src)`).
/obj/census_plain
/proc/snip_census_builtin_event_procs()
    var/obj/census_plain/A = new
    var/obj/census_plain/B = new
    world.log << "[isnull(A.Crossed(B))] [isnull(A.Uncrossed(B))] [A.Cross(B)] [A.Uncross(B)] [isnull(A.Bump(B))]"
// walk(A, 0) stops a walk that never started (transaction.dm lifecycle_teardown).
/proc/snip_census_walk_stop()
    var/obj/census_plain/A = new(locate(2, 2, 1))
    walk(A, 0)
    world.log << "[A.x] [A.y]"
// Iterating a built-in directly: `for(T in block(x1, y1, z1, x2, y2, z2))` (RANGE_TURFS), `in block(A, B)`, `in range(d, A)`,
// `in orange(d, A)`; the loop's own stack is balanced afterwards (a value after the loops still reads right).
/proc/snip_census_iter_builtins()
    var/turf/C = locate(3, 3, 1)
    var/a = 0
    for(var/turf/T in block(C.x - 1, C.y - 1, C.z, C.x + 1, C.y + 1, C.z))
        a++
    var/b = 0
    for(var/turf/T in block(locate(1, 1, 1), locate(2, 2, 1)))
        b++
    var/c = 0
    for(var/turf/T in range(1, C))
        c++
    var/d = 0
    for(var/turf/T in orange(1, C))
        d++
    var/e = 0
    for(var/turf/T in block(4, 4, 1, 9, 9, 1))
        e++
    world.log << "[a] [b] [c] [d] [e]"
// animate() is an expression: its value is popped after a statement call (update_transform: Animate then Pop), and reads as null.
/proc/snip_census_animate_value()
    var/obj/census_plain/A = new(locate(2, 2, 1))
    var/matrix/M = matrix()
    animate(A, transform = M, time = 10)
    var/r = animate(A, alpha = 0, time = 5)
    var/s = animate(A)
    world.log << "[isnull(r)] [isnull(s)] [A.alpha]"
// islist() of an alist (alist_semantics: relation code asks REL_LISTLIKE() for an alist).
/proc/snip_census_islist_alist()
    var/alist/L = alist("a" = 1)
    world.log << "[islist(L)] [islist(list())] [istype(L, /alist)] [istype(L, /list)] [length(L)]"
// ReadRGB (code/host/helpers/icons.dm), verbatim: the DNA UI reads "#ffffff" through it (ResetUIFrom indexed its null result).
/proc/census_read_rgb(rgb)
    if(!rgb)
        return

    // interpret the HSV or HSVA value
    var/i=1,start=1
    if(text2ascii(rgb) == 35) ++start // skip opening #
    var/ch,which=0,r=0,g=0,b=0,alpha=0,usealpha
    var/digits=0
    for(i=start, i<=length(rgb), ++i)
        ch = text2ascii(rgb, i)
        if(ch < 48 || (ch > 57 && ch < 65) || (ch > 70 && ch < 97) || ch > 102)
            break
        ++digits
        if(digits == 8)
            break

    var/single = digits < 6
    if(digits != 3 && digits != 4 && digits != 6 && digits != 8)
        return
    if(digits == 4 || digits == 8)
        usealpha = 1
    for(i=start, digits>0, ++i)
        ch = text2ascii(rgb, i)
        if(ch >= 48 && ch <= 57)
            ch -= 48
        else if(ch >= 65 && ch <= 70)
            ch -= 55
        else if(ch >= 97 && ch <= 102)
            ch -= 87
        else
            break
        --digits
        switch(which)
            if(0)
                r = (r << 4) | ch
                if(single)
                    r |= r << 4
                    ++which
                else if(!(digits & 1))
                    ++which
            if(1)
                g = (g << 4) | ch
                if(single)
                    g |= g << 4
                    ++which
                else if(!(digits & 1))
                    ++which
            if(2)
                b = (b << 4) | ch
                if(single)
                    b |= b << 4
                    ++which
                else if(!(digits & 1))
                    ++which
            if(3)
                alpha = (alpha << 4) | ch
                if(single)
                    alpha |= alpha << 4

    . = list(r, g, b)
    if(usealpha)
        . += alpha
/proc/snip_census_read_rgb()
    var/list/a = census_read_rgb("#ffffff")
    var/list/b = census_read_rgb("#12345678")
    var/list/c = census_read_rgb("abc")
    world.log << "[islist(a) ? jointext(a, ",") : "null"] [islist(b) ? jointext(b, ",") : "null"] [islist(c) ? jointext(c, ",") : "null"]"
// Copy() of an alist is an alist with every key (alist_semantics), including one whose value is null.
/proc/snip_census_alist_copy()
    var/alist/A = alist()
    A[5] = "five"
    A["t"] = null
    var/alist/B = A.Copy()
    world.log << "[istype(B, /alist)] [istype(B, /list)] [length(B)] [B[5]] [("t" in B)] [isnull(B["t"])]"
// fcopy_rsc() of a compiled resource is the resource (sound() passes its file through it); fcopy() writes a resource's bytes to a path
// (md5asfile).
/proc/snip_census_fcopy_rsc()
    var/sound/S = sound('conf_icon.dmi')
    var/r = fcopy_rsc('conf_icon.dmi')
    var/ok = fcopy('conf_icon.dmi', "data/census_fcopy.dmi")
    var/same = fexists("data/census_fcopy.dmi")
    fdel("data/census_fcopy.dmi")
    world.log << "[S.file == 'conf_icon.dmi'] [r == 'conf_icon.dmi'] [isnull(fcopy_rsc(null))] [ok] [same]"
// `filters = null` empties an atom's filters; `filters += filter(...)` then adds to an empty list (update_filters). The same for overlays.
/proc/snip_census_filters_cleared()
    var/obj/census_plain/A = new(locate(2, 2, 1))
    A.filters = null
    A.filters += filter(type = "blur", size = 1)
    A.filters += filter(type = "outline", size = 2)
    var/a = length(A.filters)
    A.overlays = null
    A.overlays += "x"
    A.filters = null
    world.log << "[a] [islist(A.filters)] [length(A.filters)] [length(A.overlays)]"
// A list literal mixing pairs and plain items (integrated circuits' `inputs = list("Condition" = type, "True", "False")`): the plain items
// are elements, not number keys.
/proc/snip_census_mixed_list_literal()
    var/list/L = list("a" = 1, "b", "c")
    var/s = ""
    for(var/k in L)
        s += "[k]=[L[k]],"
    world.log << "[length(L)] [L[1]] [L[2]] [L[3]] [L["a"]] [isnull(L["b"])] [s]"
/datum/census_mixed
    var/list/pins = list("Condition" = 7, "True", "False")
/proc/snip_census_mixed_list_var()
    var/datum/census_mixed/D = new
    var/s = ""
    for(var/k in D.pins)
        s += "[k]=[D.pins[k]],"
    world.log << "[length(D.pins)] [s]"
// flist(): a directory's files and subdirectories (with "/"), by a name prefix (asset_cache_build_key, holomap_cache_key).
/proc/snip_census_flist()
    text2file("1", "data/census_flist/b.txt")
    text2file("1", "data/census_flist/a.txt")
    text2file("1", "data/census_flist/sub/c.txt")
    text2file("1", "data/census_flist/ab.dm")
    var/list/all = flist("data/census_flist/")
    var/list/some = flist("data/census_flist/a")
    var/list/none = flist("data/census_flist_missing/")
    fdel("data/census_flist/")
    world.log << "[jointext(all, ",")] | [jointext(some, ",")] | [islist(none)] [length(none)]"
// `new /type{var = value}` (get_tgui_plane_masters: `new /atom/movable/screen/plane_master{plane = X}`): the override is set before New().
/obj/census_inst
    var/a = 1
    var/b = 2
    var/seen
/obj/census_inst/New()
    seen = "[a]-[b]-[plane]"
/proc/snip_census_new_instance()
    var/obj/census_inst/O = new /obj/census_inst{a = 5; plane = 3}
    var/list/L = list()
    L += new /obj/census_inst{b = 7}
    var/obj/census_inst/P = L[1]
    world.log << "[O.a] [O.b] [O.plane] [O.seen] [P.a] [P.b] [P.seen]"

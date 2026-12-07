// Boot errors of lane 5 (runtime/docs/STATUS.md): L[null], regex \l \L \u \U, fcopy_rsc of a file outside the .rsc, icon
// SwapColor and MapColors, savefiles.
/proc/snip_null_key_set()
    var/list/L = list()
    L[null] = list()
    world.log << "[length(L)] [islist(L[null])] [isnull(L[1])] [(null in L)]"
    L[null] = 5
    world.log << "[length(L)] [L[null]]"
    var/list/M = list("a" = 1)
    M[null] = 2
    world.log << "[length(M)] [M[null]] [M[2] == null]"
/proc/boot5_rx(p, t)
    var/regex/R = new(p, "g")
    var/list/hits = list()
    var/guard = 0
    while(R.Find(t) && guard < 20)
        hits += R.match
        guard++
    return jointext(hits, "|")
/proc/snip_regex_letter_classes()
    var/t = "aZ_9 é-Q\tx"
    world.log << boot5_rx(@"\l", t)
    world.log << boot5_rx(@"\L", t)
    world.log << boot5_rx(@"[\l]+", t)
    world.log << boot5_rx(@"[\l @]+", "ab cd@e 9f")
    world.log << boot5_rx(@"[^\l]+", t)
    world.log << boot5_rx(@"[\L]+", t)
/proc/snip_regex_upper_escapes()
    var/t = "aZ_9"
    try
        world.log << boot5_rx(@"\u", t)
    catch(var/exception/e)
        world.log << "u: [e.name]"
    try
        world.log << boot5_rx(@"\U", t)
    catch(var/exception/e2)
        world.log << "U: [e2.name]"
    try
        world.log << boot5_rx(@"[\u]", t)
    catch(var/exception/e3)
        world.log << "class u: [e3.name]"
/proc/snip_regex_admin_ranks()
    var/regex/R = new(@"^Name\s*=\s*(.+?)\s*\n+Include\s*=\s*([\l @]*?)\s*\n+Exclude\s*=\s*([\l @]*?)\s*\n+Edit\s*=\s*([\l @]*?)\s*\n*$", "gm")
    var/t = "Name = Host\nInclude = @ ADMIN BAN\nExclude = \nEdit = \n\nName = Mod\nInclude = MOD\nExclude = BAN\nEdit = \n"
    var/guard = 0
    while(R.Find(t) && guard < 5)
        guard++
        world.log << "[R.group[1]]|[R.group[2]]|[R.group[3]]|[R.group[4]]"
/proc/snip_fcopy_rsc_file()
    var/f = "data/boot5_fcopy.json"
    fdel(f)
    text2file("{\"a\":1}", f)
    var/r = fcopy_rsc(f)
    fdel(f)
    world.log << "[isfile(r)] [isnull(r)] [fexists(f)]"
    fdel("data/boot5_copy.json")
    world.log << "[fcopy(r, "data/boot5_copy.json")] [file2text("data/boot5_copy.json")]"
    fdel("data/boot5_copy.json")
    world.log << "[r == fcopy_rsc(r)]"
/proc/boot5_px(icon/I)
    return "[I.GetPixel(1, 1)] [I.GetPixel(8, 8)]"
/proc/boot5_tint(state, col)
    var/icon/I = icon('conf_icon.dmi', state)
    I.Blend("#000000", ICON_MULTIPLY)
    I.Blend(col, ICON_ADD)
    return I
/proc/snip_icon_swapcolor()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.SwapColor("#ff0000", "#00ff00")
    world.log << boot5_px(I)
    I = icon('conf_icon.dmi', "a")
    I.SwapColor("#ff0000", null)
    world.log << boot5_px(I)
    I = icon('conf_icon.dmi', "b")
    world.log << boot5_px(I)
    I.SwapColor("#0000ff", "#00ff00")
    world.log << boot5_px(I)
    I = icon('conf_icon.dmi', "b")
    I.SwapColor("#0000ff80", "#00ff00ff")
    world.log << boot5_px(I)
    I = icon('conf_icon.dmi', "b")
    I.SwapColor(rgb(0, 0, 255, 128), rgb(0, 255, 0, 64))
    world.log << boot5_px(I)
    I = icon('conf_icon.dmi', "a")
    I.SwapColor("#00000000", "#FFFFFFFF")
    world.log << boot5_px(I)
    I = new
    I.SwapColor("#000000", null)
    world.log << "[I.Width()]"
/proc/snip_icon_mapcolors_numbers()
    var/icon/I = boot5_tint("a", "#4080c0")
    world.log << boot5_px(I)
    I.MapColors(0,0,0, 0,0,0, 0,0,0, 1,1,1)
    world.log << boot5_px(I)
    I = boot5_tint("a", "#4080c0")
    I.MapColors(0.3,0.3,0.3, 0.59,0.59,0.59, 0.11,0.11,0.11)
    world.log << boot5_px(I)
    I = boot5_tint("b", "#4080c0")
    world.log << boot5_px(I)
    I.MapColors(0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0, 1,1,1,1)
    world.log << boot5_px(I)
    I = boot5_tint("b", "#4080c0")
    I.MapColors(0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0)
    world.log << boot5_px(I)
    I = boot5_tint("a", "#4080c0")
    I.MapColors(0.5,0,0, 0,0.5,0, 0,0,0.5, 0.1,0.2,0.3)
    world.log << boot5_px(I)
    I = boot5_tint("a", "#4080c0")
    I.MapColors(2,0,0, 0,2,0, 0,0,2)
    world.log << boot5_px(I)
    I = boot5_tint("b", "#4080c0")
    I.MapColors(1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,0.5)
    world.log << boot5_px(I)
/proc/snip_icon_mapcolors_colors()
    var/icon/I = boot5_tint("a", "#4080c0")
    I.MapColors(rgb(77,77,77), rgb(150,150,150), rgb(28,28,28), rgb(0,0,0))
    world.log << boot5_px(I)
    I = boot5_tint("a", "#4080c0")
    I.MapColors(rgb(77,77,77), rgb(150,150,150), rgb(28,28,28))
    world.log << boot5_px(I)
    I = boot5_tint("b", "#4080c0")
    I.MapColors(rgb(0xff,0x0c,0,0), rgb(0,0,0,0), rgb(0,0,0,0), rgb(0,0,0,0xff))
    world.log << boot5_px(I)
    I = boot5_tint("b", "#4080c0")
    I.MapColors(rgb(0,0,0,0), rgb(0,0,0,0), rgb(0,0,0,0), rgb(0,0,0,0xff), rgb(10,20,30,0))
    world.log << boot5_px(I)
    I = boot5_tint("a", "#4080c0")
    I.MapColors("#ff000000", "#00ff0000", "#0000ff00", "#000000ff", "#10203000")
    world.log << boot5_px(I)
/proc/snip_savefile_roundtrip_fresh()
    fdel("data/boot5.sav")
    var/savefile/S = new("data/boot5.sav")
    S["a"] << 5
    S["b"] << "t"
    S.cd = "/sub"
    S["c"] << list(1, "x")
    var/savefile/T = new("data/boot5.sav")
    var/a
    var/b
    var/list/c
    T["a"] >> a
    world.log << "[isnull(a)] [T.cd] [jointext(T.dir, ",")]"
    T["b"] >> b
    T.cd = "/sub"
    T["c"] >> c
    world.log << "[a] [b] [length(c)] [c[2]]"
    fdel("data/boot5.sav")
/proc/snip_savefile_dir_order()
    var/savefile/S = new
    for(var/k in list("bb", "a", "c", "zz", "b", "aaa", "d"))
        S[k] << 1
    world.log << jointext(S.dir, ",")
/proc/snip_list_add_null()
    var/list/L = list()
    L += 1
    L += null
    L += 0
    L.Add(null)
    world.log << "[length(L)]"
    var/list/M = list(null)
    M += list(null, 2)
    world.log << "[length(M)]"
    L -= null
    world.log << "[length(L)]"
/proc/snip_profile_sendmaps_json()
    var/j = world.Profile(PROFILE_REFRESH, type = "sendmaps", format = "json")
    world.log << "[istext(j)]"
    var/list/L = json_decode(j)
    world.log << "[islist(L)] [length(L)]"
    var/list/names = list()
    for(var/list/e in L)
        var/list/keys = list()
        for(var/k in e)
            keys += k
        names += "[e["name"]]:[jointext(keys, "/")]"
    world.log << jointext(names, ",")
    var/p = world.Profile(PROFILE_REFRESH, format = "json")
    world.log << "[istext(p)] [islist(json_decode(p))]"
/proc/snip_text2file_newline()
    var/f = "data/boot5_t2f.txt"
    fdel(f)
    text2file("ab", f)
    text2file("cd", f)
    var/t = file2text(f)
    world.log << "[length(t)] [replacetext(t, "\n", "N")]"
    fdel(f)
/proc/snip_savefile_reopen_variants()
    fdel("data/boot5b.sav")
    var/savefile/S = new("data/boot5b.sav")
    S["a"] << 5
    S["b"] << 6
    var/savefile/T = new("data/boot5b.sav")
    var/a
    var/b
    T["a"] >> a
    T["b"] >> b
    world.log << "[isnull(a)] [b]"
    T["a"] >> a
    world.log << "[isnull(a)] [a]"
    S = null
    T = null
    var/savefile/U = new("data/boot5b.sav")
    U["a"] >> a
    U["b"] >> b
    world.log << "[a] [b]"
    fdel("data/boot5b.sav")
/proc/snip_regex_unicode_escape()
    var/regex/R = regex(@{"([^\u0020-\u8000]+)"})
    world.log << "[R.Find("ab\tc")] [R.Find("abc")]"
    world.log << boot5_rx(@"\u0041+", "xAAy")
/proc/snip_icon_crop_scale()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.Crop(1, 1, 16, 8)
    world.log << "[I.Width()] [I.Height()] [I.GetPixel(1, 1)] [I.GetPixel(8, 8)] [I.GetPixel(9, 1)] [I.GetPixel(16, 8)]"
    I = icon('conf_icon.dmi', "a")
    I.Crop(3, 3, 6, 6)
    world.log << "[I.Width()] [I.Height()] [I.GetPixel(1, 1)] [I.GetPixel(4, 4)]"
    I = icon('conf_icon.dmi', "b")
    I.Scale(16, 16)
    world.log << "[I.Width()] [I.Height()] [I.GetPixel(1, 1)] [I.GetPixel(16, 16)]"
    I = icon('conf_icon.dmi', "a")
    I.Scale(4, 4)
    world.log << "[I.Width()] [I.Height()] [I.GetPixel(4, 4)]"
/proc/snip_fcopy_rsc_icon()
    var/icon/I = icon('conf_icon.dmi', "a")
    I.Blend("#00ff00", ICON_ADD)
    var/r = fcopy_rsc(I)
    world.log << "[isfile(r)] [isicon(r)]"
    fdel("data/boot5_icon.dmi")
    world.log << "[fcopy(r, "data/boot5_icon.dmi")]"
    var/icon/J = icon(file("data/boot5_icon.dmi"))
    var/list/S = icon_states(J)
    world.log << "[J.Width()] [J.Height()] [length(S)] [J.GetPixel(1, 1, "a")]"
    fdel("data/boot5_icon.dmi")
/proc/snip_isicon_kinds()
    var/icon/I = icon('conf_icon.dmi', "a")
    world.log << "[isicon('conf_icon.dmi')] [isicon(I)] [isicon(new /icon)] [isicon("conf_icon.dmi")] [isicon(file("conf_icon.dmi"))] [isicon(null)] [isicon(new /datum)]"
    var/list/S = icon_states(I)
    world.log << "[length(S)] [S[1]] [I.GetPixel(1, 1)] [I.GetPixel(1, 1, "a")] [I.GetPixel(1, 1, "")]"
/proc/snip_savefile_export_text()
    var/savefile/S = new
    S["n"] << 5
    S["t"] << "hi"
    S["d/x"] << 1.5
    world.log << replacetext(S.ExportText("n"), "\n", "N")
    world.log << replacetext(S.ExportText("t"), "\n", "N")
    world.log << replacetext(S.ExportText("/"), "\n", "N")
    var/savefile/O = new
    O["zz"] << 1
    O["b"] << 2
    O["a/x"] << 3
    O["c"] << 4
    O["y"] << 5
    world.log << replacetext(O.ExportText("/"), "\n", "N")
    var/icon/I = icon('conf_icon.dmi', "a")
    S["i"] << I
    var/e = S.ExportText("i")
    // The DMI bytes differ between encoders: the length and crc are not compared.
    var/regex/R = new("length=\\d+;crc32=0x\[0-9a-f]+")
    e = R.Replace(e, "length=L;crc32=C")
    var/list/parts = splittext(e, "{")
    world.log << "[copytext(e, 1, findtext(e, "{"))]|[length(parts)]|[copytext(parts[2], 1, 3)]|[copytext(parts[2], -5)]"
    world.log << "[length(e) > 100]"

/proc/snip_list_equiv_assoc()
    var/list/a = list("k" = 1, "j" = 2)
    var/list/sub = list(1)
    world.log << "[a ~= list("k" = 1, "j" = 2)] [a ~= list("k" = 1, "j" = 3)] [a ~= list("k", "j")] [list("k", "j") ~= a]"
    world.log << "[list(1, 2) ~= list(2, 1)] [list("k" = sub) ~= list("k" = sub)] [list("k" = sub) ~= list("k" = list(1))]"
    world.log << "[list("k" = null) ~= list("k")] [list("x" = 1) ~! list("x" = 2)]"

// ref() of a text (REF() of a sprite accessory's name: sprite_accessory_thumbs).
/proc/snip_ref_text()
    var/a = ref("abc")
    var/t = "ab"
    var/b = ref(t + "c")
    world.log << "[length(a) > 4] [copytext(a, 1, 4)] [a == b] [a == ref("abd")] [findtext(a, "]") == length(a)]"

// icon_states() of an /image reads its icon's states (build_icon_state_set of an image: photo_copy_outlives_original).
/proc/snip_icon_states_image()
    var/image/I = image('conf_icon.dmi', "a")
    var/list/L = icon_states(I)
    world.log << "[islist(L)] [length(L)] [L ? jointext(L, ",") : "null"]"

/obj/boot5_mover
/obj/boot5_mover/Move(NewLoc, Dir)
    world.log << "Move [NewLoc == locate(3, 2, 1)] [Dir]"
    return ..()

// step_to(), step_towards(), step() and step_away() call the mover's Move (gibs streak_step: step_to(src, get_step(src, dir), 0)).
/proc/snip_step_builtins()
    var/obj/boot5_mover/M = new(locate(2, 2, 1))
    var/r = step_to(M, locate(3, 2, 1), 0)
    world.log << "to [r] [M.x] [M.y]"
    r = step_to(M, locate(4, 2, 1), 1)
    world.log << "to-min [r] [M.x] [M.y]"
    r = step_towards(M, locate(2, 2, 1))
    world.log << "towards [r] [M.x] [M.y]"
    r = step(M, EAST)
    world.log << "step [r] [M.x] [M.y]"
    r = step_away(M, locate(4, 2, 1), 5)
    world.log << "away [r] [M.x] [M.y]"

/obj/boot5_template
    icon = 'conf_icon.dmi'
    icon_state = "b"
    layer = 7
    pixel_x = 3

// image(template): an image or an atom as the first argument is a template, not an icon (flatten of an overlay's image).
/proc/snip_image_template()
    var/image/a = image('conf_icon.dmi', "a", layer = 5)
    a.pixel_x = 2
    a.color = "#ff0000"
    var/image/b = image(a)
    world.log << "b [istype(b.icon, /image)] [isicon(b.icon)] [b.icon == 'conf_icon.dmi'] [b.icon_state] [b.layer] [b.pixel_x] [b.color]"
    var/image/c = image(a, icon_state = "b")
    world.log << "c [c.icon == 'conf_icon.dmi'] [c.icon_state] [c.layer]"
    var/obj/boot5_template/O = new
    var/image/d = image(O)
    world.log << "d [d.icon == 'conf_icon.dmi'] [d.icon_state] [d.layer] [d.pixel_x]"
    var/image/e = image(/obj/boot5_template)
    world.log << "e [e.icon == 'conf_icon.dmi'] [e.icon_state] [e.layer] [e.pixel_x]"
    var/image/f = image(icon('conf_icon.dmi', "a"))
    world.log << "f [isicon(f.icon)] [istype(f.icon, /icon)] [f.icon_state]"

// A filter's icon argument (an organ's alpha mask; look_icon_key keys it by REF): what it holds and whether equal icons share it.
/proc/snip_filter_icon_resource()
    var/icon/I = icon('conf_icon.dmi', "a")
    var/icon/J = icon('conf_icon.dmi', "a")
    var/icon/K = icon('conf_icon.dmi', "a")
    K.Blend("#00ff00", ICON_ADD)
    var/obj/O = new
    O.filters += filter(type = "alpha", icon = I)
    O.filters += filter(type = "alpha", icon = J)
    O.filters += filter(type = "alpha", icon = K)
    var/dm_filter/A = O.filters[1]
    var/dm_filter/B = O.filters[2]
    var/dm_filter/C = O.filters[3]
    world.log << "[isfile(A.icon)] [isicon(A.icon)] [istype(A.icon, /icon)] [length("[A.icon]")] [ref(A.icon) == ref(B.icon)] [A.icon == B.icon] [ref(A.icon) == ref(C.icon)]"
    var/dm_filter/F = filter(type = "alpha", icon = I)
    world.log << "[isfile(F.icon)] [istype(F.icon, /icon)] [F.icon == I]"
    var/r = fcopy_rsc(I)
    world.log << "[length("[r]")] [ref(r) == ref(A.icon)] [r == A.icon]"
    world.log << "[length("[A.icon]") ? "named" : "unnamed"] [copytext(ref(A.icon), 1, 5)]"

// matrix(M) alone copies M.
/proc/snip_matrix_copy()
    var/matrix/M = matrix(2, 0, 3, 0, 4, 5)
    var/matrix/N = matrix(M)
    N.a = 9
    world.log << "[N != M] [M.a] [N.a] [N.c] [N.e] [N.f]"

/image/boot5_echo
/image/boot5_echo/New(icon, loc, icon_state, layer, dir)
    . = ..()

// new /image/subtype(icon, loc, state, layer, dir) through an overriding New's ..() (motion echoes).
/proc/snip_image_subtype_new()
    var/turf/T = locate(2, 3, 1)
    var/image/boot5_echo/E = new /image/boot5_echo('conf_icon.dmi', T, "a", 7, EAST)
    world.log << "[E.loc == T] [E.icon == 'conf_icon.dmi'] [E.icon_state] [E.layer] [E.dir] [E.loc ? E.loc.x : 0]"

// S["key"] read as a value (RemoveBan: `key == banlist["key"]`), with S.cd set.
/proc/snip_savefile_index_value()
    var/savefile/S = new
    S["k"] << 5
    S["d/x"] << "y"
    S.cd = "/d"
    world.log << "[S["x"]] [isnull(S["missing"])] [S["/k"]]"

// generator() makes a /generator (particle types set them as var defaults).
/proc/snip_generator_make()
    var/generator/G = generator("num", 1, 5)
    world.log << "[istype(G, /generator)] [isnull(G)]"

// An overlay added as a state name reads back, through a mutable_appearance, as that state of the atom's icon (structure_overlays()).
/proc/snip_overlay_text_state()
    var/obj/boot5_template/O = new
    O.overlays += "a"
    O.overlays += image('conf_icon.dmi', "b")
    var/list/out = list()
    for(var/o in O.overlays)
        var/mutable_appearance/MA = new(o)
        out += "[MA.icon_state]:[MA.icon == 'conf_icon.dmi']:[MA.layer]"
    world.log << jointext(out, " ")
    var/mutable_appearance/T = new("a")
    world.log << "[T.icon_state] [isnull(T.icon)]"

// A text first argument: image("a") and new /image("a"); a .dmi path text.
/proc/snip_image_text_first()
    var/image/I = image("a")
    var/image/J = new /image("a", null, "b")
    var/image/K = image("conf_icon.dmi", "b")
    world.log << "[isnull(I.icon)] [I.icon_state] [isnull(J.icon)] [J.icon_state] [isnull(K.icon)] [K.icon_state] [K.icon == 'conf_icon.dmi']"

// sortAssoc's pieces: Copy(0, m), L & L[i] keeps the association, result += that list.
/proc/snip_list_and_assoc()
    var/list/L = list("b" = 1, "a" = 2, "c" = 3)
    var/list/C = L.Copy(0, 2)
    world.log << "[length(C)] [C[1]] [C["b"]]"
    var/list/I = L & L[2]
    world.log << "[length(I)] [I[1]] [I["a"]]"
    var/list/R = list()
    R += L & L[3]
    R += L & L[1]
    world.log << "[length(R)] [R[1]]=[R["c"]] [R[2]]=[R["b"]]"
    var/list/M = L.Copy(1.5)
    world.log << "[length(M)]"

// | and ^ of associative lists: which associations the result keeps.
/proc/snip_list_or_xor_assoc()
    var/list/A = list("a" = 1, "b" = 2)
    var/list/B = list("b" = 3, "c" = 4)
    var/list/O = A | B
    var/list/X = A ^ B
    world.log << "[length(O)] [O["a"]] [O["b"]] [O["c"]] | [length(X)] [X["a"]] [X["c"]]"

// x.appearance reads a snapshot (iconstate2appearance reuses one static image); writing it copies the look.
/proc/snip_appearance_snapshot()
    var/image/I = new
    I.icon = 'conf_icon.dmi'
    I.icon_state = "a"
    I.layer = 4
    var/A = I.appearance
    I.icon_state = "b"
    var/mutable_appearance/MA = new(A)
    world.log << "[isnull(A)] [A == I] [MA.icon_state] [MA.layer] [MA.icon == 'conf_icon.dmi']"
    var/obj/O = new
    O.appearance = A
    world.log << "[O.icon_state] [O.layer] [O.icon == 'conf_icon.dmi']"
    O.overlays += A
    O.overlays += I.appearance
    var/list/out = list()
    for(var/o in O.overlays)
        var/mutable_appearance/M = new(o)
        out += M.icon_state
    world.log << jointext(out, ",")

// Appearances are shared: two reads of the same look are one value (portrait_request keys by ref(A.appearance)).
/proc/snip_appearance_interned()
    var/obj/boot5_template/O = new
    var/obj/boot5_template/P = new
    var/a = O.appearance
    world.log << "[a == O.appearance] [ref(a) == ref(O.appearance)] [O.appearance == P.appearance]"
    P.icon_state = "a"
    world.log << "[O.appearance == P.appearance]"
    P.icon_state = "b"
    world.log << "[O.appearance == P.appearance] [ref(a) == ref(P.appearance)]"

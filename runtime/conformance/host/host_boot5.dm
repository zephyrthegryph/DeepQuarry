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

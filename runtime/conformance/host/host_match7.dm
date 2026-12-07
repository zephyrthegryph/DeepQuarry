// Lane 7 (runtime/docs/STATUS.md, "Where lane 7 stopped"): built-ins behind the last single-cause census tests.

// When a savefile's file exists: after new, after a write, after Flush(), after the handle goes; fdel() removes it and a new
// handle on the path reads nothing (interim_player_notes_delete_actor: `fixture.Flush()` then `fexists(path)`).
/proc/snip_savefile_flush_exists()
    fdel("data/match7.sav")
    var/savefile/S = new("data/match7.sav")
    world.log << "new [fexists("data/match7.sav")]"
    S["a"] << list(1, "x")
    world.log << "write [fexists("data/match7.sav")]"
    world.log << "flush [isnull(S.Flush())] [fexists("data/match7.sav")]"
    S = null
    world.log << "dropped [fexists("data/match7.sav")]"
    var/savefile/T = new("data/match7.sav")
    var/list/L
    T["a"] >> L
    world.log << "read [length(L)] [L[2]]"
    T = null
    world.log << "fdel [fdel("data/match7.sav")] [fexists("data/match7.sav")]"
    var/savefile/U = new("data/match7.sav")
    var/list/M
    U["a"] >> M
    world.log << "after fdel [isnull(M)]"
    U = null
    fdel("data/match7.sav")

// `x.vis_locs`: the atoms whose vis_contents hold x; removing x from one takes that atom out (an atom's destroy walks it:
// interim_particle_parent_cleanup/attached). The order is not compared: DreamDaemon's follows its own object ids (an atom made
// last can come between two older ones).
/obj/match7_vis
/proc/snip_vis_locs_owners()
    var/obj/match7_vis/A = new
    var/obj/match7_vis/B = new
    var/obj/match7_vis/C = new
    A.name = "A"
    B.name = "B"
    world.log << "fresh [length(C.vis_locs)]"
    B.vis_contents += C
    A.vis_contents += C
    var/list/names = list()
    for(var/obj/O in C.vis_locs)
        names += O.name
    world.log << "held [length(names)] [("A" in names)] [("B" in names)]"
    for(var/obj/O in C.vis_locs)
        O.vis_contents -= C
    world.log << "after [length(C.vis_locs)] [length(A.vis_contents)] [length(B.vis_contents)]"
    A.vis_contents += C
    B.vis_contents += C
    names = list()
    for(var/obj/O in C.vis_locs)
        names += O.name
    world.log << "again [length(names)] [("A" in names)] [("B" in names)]"
    var/obj/match7_vis/D = new
    D.name = "D"
    D.vis_contents += C
    names = list()
    for(var/obj/O in C.vis_locs)
        names += O.name
    world.log << "newer [length(names)] [("D" in names)]"

// Two reads of `vis_locs` give the same list on DreamDaemon (`==` of lists is identity).
/proc/snip_vis_locs_same_list()
    var/obj/match7_vis/A = new
    var/obj/match7_vis/C = new
    A.vis_contents += C
    var/list/L1 = C.vis_locs
    var/list/L2 = C.vis_locs
    world.log << "same [L1 == L2] [length(L1)]"

// range()/view() without a centre use usr (storage pickup: `for(var/mob/M in range(1))`); usr is set by assignment here, as the
// game's with_actor() does.
/mob/match7_viewer
/proc/snip_range_default_usr()
    var/turf/T = locate(2, 2, 1)
    var/mob/match7_viewer/M = new(T)
    M.name = "viewer"
    var/obj/match7_vis/O = new(locate(3, 2, 1))
    O.name = "near"
    var/obj/match7_vis/F = new(locate(5, 5, 1))
    F.name = "far"
    usr = M
    var/list/names = list()
    for(var/atom/movable/A in range(1))
        names += A.name
    world.log << "range [jointext(names, ",")]"
    names = list()
    for(var/atom/movable/A in orange(1))
        names += A.name
    world.log << "orange [jointext(names, ",")]"
    var/list/R = range(1)
    world.log << "list [(M in R)] [(O in R)] [(F in R)]"
    usr = null
    world.log << "no usr [length(range(1))]"
    del(M)
    del(O)
    del(F)

// `S << v` / `S >> v` write and read the current directory's own value (the player notes keep their list at the root).
/proc/snip_savefile_root_value()
    var/savefile/S = new
    S.cd = "/"
    S << list("a", "b")
    S["k"] << 3
    var/list/L
    S >> L
    world.log << "root [length(L)] [L[2]] [jointext(S.dir, ",")]"
    S.cd = "/sub"
    S << 7
    var/v
    S >> v
    S.cd = "/"
    var/w
    S["sub"] >> w
    world.log << "sub [v] [w] [jointext(S.dir, ",")]"

// A type that sets a variable twice (the loadout's halo is declared in two blocks; a tablet sets display_name on two lines): the
// last value is the default, for instances and for initial() of the path (loadout_swap_evicts keys gear by initial()).
/datum/match7_dup
    var/v = "base"
/datum/match7_dup/sub
    v = "first"
/datum/match7_dup/sub
    v = "second"
/datum/match7_dup/two
    v = "one"
    v = "two"
/proc/snip_initial_duplicate_override()
    var/datum/match7_dup/sub/S = /datum/match7_dup/sub
    var/datum/match7_dup/two/T = /datum/match7_dup/two
    var/datum/match7_dup/sub/s = new S
    var/datum/match7_dup/two/t = new T
    world.log << "[initial(S.v)] [s.v] [initial(s.v)] [initial(T.v)] [t.v] [initial(t.v)]"

// locate() of a resource's ref() gives the resource back; as text it is the file's path (get_icon_dmi_path:
// `"[locate(REF(icon))]"`; vending_product_forge_matches).
/proc/snip_locate_ref_resource()
    var/icon/I = 'conf_icon.dmi'
    var/r = ref(I)
    var/x = locate(r)
    world.log << "[x == I] [x] [isicon(x)] [isfile(x)]"

// The built-in sqlite: open (makes the file), a table, items bound to `?`, rows, columns, errors (sqlite_tests_insert,
// sqlite_tests_cooldown).
/proc/snip_database_rows()
    fdel("data/match7.db")
    var/database/D = new("data/match7.db")
    world.log << "open [fexists("data/match7.db")] [D.Error()] [isnull(D.ErrorMsg())]"
    var/database/query/Q = new("CREATE TABLE IF NOT EXISTS t (id INTEGER PRIMARY KEY, name TEXT NOT NULL, score REAL)")
    world.log << "create [Q.Execute(D)] [Q.Error()] [isnull(Q.ErrorMsg())] [Q.ErrorMsg()]"
    Q = new("INSERT INTO t (name, score) VALUES (?, ?)", "alice", 2.5)
    world.log << "insert [Q.Execute(D)] [Q.RowsAffected()]"
    Q = new("INSERT INTO t (name, score) VALUES (?, ?)", "bob's", 7)
    Q.Execute(D)
    Q = new("SELECT * FROM t WHERE name == ? OR name == ? ORDER BY id", "alice", "bob's")
    world.log << "select [Q.Execute(D)]"
    while(Q.NextRow())
        var/list/R = Q.GetRowData()
        world.log << "row [R["id"]] [R["name"]] [R["score"]] [Q.GetColumn(1)] [length(R)]"
    world.log << "after [Q.NextRow()] [Q.GetRowData() == null] [jointext(Q.Columns(), ",")] [Q.Columns(2)]"
    Q = new("SELECT julianday('2026-01-02') - julianday(?) AS 'datediff'", "2026-01-01")
    Q.Execute(D)
    Q.NextRow()
    var/list/J = Q.GetRowData()
    world.log << "diff [J["datediff"]]"
    Q = new("SELECT nope FROM missing")
    world.log << "error [Q.Execute(D)] [Q.Error()] [Q.ErrorMsg()]"
    var/database/query/E = new("SELECT 1 AS one")
    E.Add(", 2 AS two")
    world.log << "add [E.Execute(D)] [E.NextRow()] [json_encode(E.GetRowData())]"
    D.Close()
    fdel("data/match7.db")

// `L |= null` and `null in L` (a clientless mob's null ckey kept in a beacon's warned list: round2_tele_beacon_native_warning).
/proc/snip_list_or_null()
    var/list/L = list()
    L |= null
    world.log << "or [length(L)] [(null in L)]"
    L |= null
    world.log << "again [length(L)]"
    var/list/M
    if(!M)
        M = list()
    M |= list(null)
    world.log << "list [length(M)] [(null in M)]"
    var/list/N = list(1)
    N += null
    world.log << "plus [length(N)] [(null in N)]"
    var/list/O = list(1, null)
    O |= null
    world.log << "dup [length(O)]"
/proc/snip_list_or_null_binary()
    var/list/P = list(1) | null
    var/list/Q = list(1) & null
    var/list/R = list(1, null) ^ null
    var/list/S = list(1, null) & null
    var/list/T = list(1, null)
    T ^= null
    var/list/U = list(1, null)
    U &= null
    world.log << "[length(P)] [length(Q)] [length(R)] [length(S)] [length(T)] [length(U)]"

// image(template) and new /mutable_appearance(template): the template's overlays and underlays are copied into lists of the new image's own.
/proc/snip_image_template_overlays()
    var/image/G = image('conf_icon.dmi', "a")
    var/image/A = image('conf_icon.dmi', "b")
    A.color = "#ff0000"
    G.overlays += A
    G.underlays += image('conf_icon.dmi', "b")
    var/mutable_appearance/M = new(G)
    var/image/I = image(G)
    var/image/J = new(G)
    var/image/K = image(G, icon_state = "b")
    world.log << "[length(M.overlays)] [length(M.underlays)] [length(I.overlays)] [length(I.underlays)] [length(J.overlays)] [length(K.overlays)] [K.icon_state]"
    var/image/o = I.overlays[1]
    world.log << "[o.icon_state] [o.color]"
    I.overlays.Cut()
    world.log << "[length(I.overlays)] [length(G.overlays)]"
    var/obj/O = new
    O.icon = 'conf_icon.dmi'
    O.overlays += A
    var/image/P = image(O)
    var/mutable_appearance/Q = new(O)
    world.log << "[length(P.overlays)] [length(Q.overlays)]"

// An /icon an object's own proc writes to its icon (the cached field write) is kept as a cache resource too.
/obj/m7_icon_holder
    var/dummy = 1

/obj/m7_icon_holder/proc/take(icon/I)
    icon = I

/mob/m7_mob/proc/take(icon/I)
    icon = I

/proc/snip_icon_datum_written_by_own_proc()
    var/icon/I = icon('conf_icon.dmi', "a")
    var/obj/m7_icon_holder/O = new
    O.take(I)
    var/mob/m7_mob/M = new
    M.take(I)
    M.icon = I
    O.icon = I
    world.log << "[istype(O.icon, /icon)] [isicon(O.icon)] [isfile(O.icon)] [istype(M.icon, /icon)] [isfile(M.icon)]"

// Blend with an animated icon: the state grows to the other's frames (its own first frame repeated), each frame blended with
// the other's same frame; GetPixel of a frame past the last is null.
/proc/m7_p(icon/I, f)
    return "[I.GetPixel(1, 1, "", null, f) || "_"]"

/proc/m7_anim(list/states)
    var/icon/anim = new
    for(var/i in 1 to length(states))
        anim.Insert(icon('conf_icon.dmi', states[i]), "s", SOUTH, i, 0, i)
    return icon(anim, "s", SOUTH)

/proc/snip_animated_blend_frames()
    var/icon/flat = icon('conf_icon.dmi', "a")
    flat.Blend(m7_anim(list("a", "b")), ICON_OVERLAY, 1, 1)
    world.log << "1+2: [m7_p(flat, 1)] [m7_p(flat, 2)] [m7_p(flat, 3)]"
    var/icon/two = m7_anim(list("a", "b"))
    two.Blend(m7_anim(list("b", "a", "b")), ICON_OVERLAY, 1, 1)
    world.log << "2+3: [m7_p(two, 1)] [m7_p(two, 2)] [m7_p(two, 3)] [m7_p(two, 4)]"
    var/icon/three = m7_anim(list("a", "b", "a"))
    three.Blend(m7_anim(list("b", "a")), ICON_OVERLAY, 1, 1)
    world.log << "3+2: [m7_p(three, 1)] [m7_p(three, 2)] [m7_p(three, 3)] [m7_p(three, 4)]"
    var/icon/m = icon('conf_icon.dmi', "b")
    m.Blend(m7_anim(list("a", "b")), ICON_MULTIPLY)
    world.log << "mul: [m7_p(m, 1)] [m7_p(m, 2)]"
    var/icon/u = icon('conf_icon.dmi', "b")
    u.Blend(m7_anim(list("a", "b")), ICON_UNDERLAY)
    world.log << "under: [m7_p(u, 1)] [m7_p(u, 2)]"
    var/icon/s = icon('conf_icon.dmi', "a")
    s.Blend(m7_anim(list("b", "b")), ICON_OVERLAY, 1, 1)
    world.log << "same: [m7_p(s, 1)] [m7_p(s, 2)] [length(icon_states(s))]"
    var/icon/F = new
    F.Insert(flat, "", SOUTH, 1, 0)
    world.log << "ins: [m7_p(F, 1)] [m7_p(F, 2)]"
    var/icon/G = icon(flat, "", SOUTH)
    world.log << "icon: [m7_p(G, 1)] [m7_p(G, 2)]"

// icon ops on an animated icon apply to every frame; icon(I, null, null, frame) keeps that frame alone.
/icon/proc/m7_tone(tone)
    MapColors(0.3,0.3,0.3, 0.59,0.59,0.59, 0.11,0.11,0.11, 0,0,0)
    var/list/TONE = rgb2num(tone)
    var/gray = round(TONE[1]*0.3 + TONE[2]*0.59 + TONE[3]*0.11, 1)
    var/icon/upper = (255-gray) ? new(src) : null
    MapColors(255/gray,0,0, 0,255/gray,0, 0,0,255/gray, 0,0,0)
    Blend(tone, ICON_MULTIPLY)
    upper.Blend(rgb(gray,gray,gray), ICON_SUBTRACT)
    upper.MapColors((255-TONE[1])/(255-gray),0,0,0, 0,(255-TONE[2])/(255-gray),0,0, 0,0,(255-TONE[3])/(255-gray),0, 0,0,0,0, 0,0,0,1)
    Blend(upper, ICON_ADD)

/proc/snip_animated_icon_ops()
    var/icon/I = m7_anim(list("a", "b"))
    var/icon/C = new(I)
    world.log << "copy: [m7_p(C, 1)] [m7_p(C, 2)] [m7_p(C, 3)]"
    var/icon/M = icon('conf_icon.dmi', "b")
    M.Blend("#ffffff", ICON_SUBTRACT)
    var/icon/D = new(I)
    D.Blend(M, ICON_ADD)
    world.log << "mask: [m7_p(D, 1)] [m7_p(D, 2)] [m7_p(D, 3)]"
    var/icon/T = new(D)
    T.m7_tone("#40c0ff")
    world.log << "tone: [m7_p(T, 1)] [m7_p(T, 2)] [m7_p(T, 3)]"
    var/icon/S = new(I)
    S.SetIntensity(0.5)
    S.MapColors(1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,0.5, 0,0,0,0)
    world.log << "map: [m7_p(S, 1)] [m7_p(S, 2)]"
    var/icon/X = icon(I, "", SOUTH)
    var/icon/Y = icon(I)
    world.log << "icon(): [m7_p(X, 2)] [m7_p(Y, 2)] [m7_p(icon(I, null, null, 2), 1)] [m7_p(icon(I, null, null, 2), 2)]"

// An animated /icon stored as an object's icon keeps its frames.
/proc/snip_animated_icon_resource()
    var/icon/I = m7_anim(list("a", "b"))
    var/obj/O = new
    O.icon = I
    var/icon/R = icon(O.icon)
    world.log << "res: [m7_p(R, 1)] [m7_p(R, 2)] [m7_p(R, 3)] [length(icon_states(R))]"
    var/icon/F = getFlat_m7(I)
    world.log << "flat: [m7_p(F, 1)] [m7_p(F, 2)]"
    O.icon = F
    var/icon/R2 = icon(O.icon)
    world.log << "res2: [m7_p(R2, 1)] [m7_p(R2, 2)] [m7_p(R2, 3)]"

/proc/getFlat_m7(icon/I)
    var/icon/flat = icon('conf_icon.dmi', "a")
    flat.Blend(I, ICON_OVERLAY, 1, 1)
    var/icon/cleaned = new /icon()
    cleaned.Insert(flat, "", SOUTH, 1, 0)
    return icon(flat, "", SOUTH)

// An atom's overlays hold appearances, not the images added: an equal image removes one (`-=`, Remove()), a copy of the list
// compares equal item by item, `in` and Find() with the image itself do not find it. (Known difference: bworld keeps the image.)
/proc/snip_overlays_appearance_values()
    var/obj/O = new
    O.overlays += image('conf_icon.dmi', "a")
    O.overlays += image('conf_icon.dmi', "b")
    var/list/before = O.overlays.Copy()
    O.overlays.Cut()
    O.overlays += image('conf_icon.dmi', "a")
    var/image/B = image('conf_icon.dmi', "b")
    O.overlays += B
    world.log << "[length(O.overlays ^ before)] [length(before)] [O.overlays[1] == before[1]] [before[1] in O.overlays] [B in O.overlays]"
    O.overlays -= image('conf_icon.dmi', "a")
    world.log << "[length(O.overlays)] [O.overlays.Find(B)]"
    O.overlays.Add(image('conf_icon.dmi', "a"))
    O.overlays.Remove(image('conf_icon.dmi', "a"))
    world.log << "[length(O.overlays)]"

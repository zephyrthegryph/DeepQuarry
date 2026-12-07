// Host-made values the boot depends on (runtime_boot_3, step 3). Parked until a DreamDaemon golden run measures them.
// isfile() of a file("path") value: the map reader (code/content/maps/reader.dm parse_begin) reads the text only when it is true.
/proc/snip_isfile_file_value()
    world.log << "[isfile(file("x.txt"))] [isfile("x.txt")] [isfile(null)] [isfile(new /datum)]"
// world.view compiled from a square "WxH" text reads back as the radius (instant.dm flash_powder: range = world.view, isnum()).
/proc/snip_world_view_reads_radius()
    world.log << "[world.view] [isnum(world.view)]"
// world.maxz++ makes a level of world.turf in world.area (code/world/world.dm increment_max_z, load_new_z()).
/proc/snip_world_maxz_grows()
    var/before = world.maxz
    world.maxz++
    var/turf/T = locate(1, 1, world.maxz)
    world.log << "[world.maxz - before] [!isnull(T)] [T?.type] [T?.loc?.type]"
// A savefile's cd and dir: dir lists the children of cd, dir.Add() makes one, cd moves into it (new_ban.dm LoadBans()).
/proc/snip_savefile_cd_dir()
    var/savefile/S = new
    world.log << "[S.cd] [length(S.dir)]"
    S.dir.Add("base")
    world.log << "[S.dir.Find("base")]"
    S.cd = "/base"
    S["k"] << 5
    world.log << "[S.cd] [length(S.dir)] [S.dir[1]]"
    S.cd = ".."
    world.log << "[S.cd] [S.dir.Find("base")]"
// L[null] on a plain list: a missing key, read as null (code/engine/actions/hooks.dm observe() reads interned[shapes[new_shape]]).
/proc/snip_list_index_null_reads_null()
    var/list/L = list("a" = 1, 2)
    world.log << "[isnull(L[null])] [length(L)]"
// for(var/area/A in world) yields areas only (IterLoad's category mask 256); a typed loop over a list skips other categories.
/proc/snip_typed_loop_filters_category()
    var/n = 0
    for(var/area/A in world)
        if(!istype(A, /area))
            n++
    var/list/L = list(new /datum, 5, "x", null)
    var/seen = 0
    for(var/obj/O in L)
        seen++
    world.log << "[n] [seen]"
// new /obj/x(loc) puts the object in loc before New() runs: an /atom/New that never calls ..() still finds itself placed.
/obj/snip_placed_probe
    var/seen_loc
/obj/snip_placed_probe/New(loc)
    seen_loc = src.loc
/proc/snip_new_places_before_new()
    var/turf/T = locate(1, 1, 1)
    var/obj/snip_placed_probe/P = new(T)
    world.log << "[P.seen_loc == T] [P.loc == T] [(P in T.contents)]"
// new /turf/x(T) replaces the turf in place: the same reference, the new type, what it held kept.
/turf/snip_replacement
/proc/snip_new_turf_replaces_in_place()
    var/turf/T = locate(2, 1, 1)
    var/obj/O = new(T)
    var/turf/W = new /turf/snip_replacement(T)
    world.log << "[W == T] [T.type] [W.x],[W.y],[W.z] [(O in W.contents)] [W == locate(2, 1, 1)]"

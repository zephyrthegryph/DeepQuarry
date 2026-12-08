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
// for(var/atom/A in world) yields mobs, then objs, then areas, then turfs, each kind in creation order, whatever order they
// were made in (code/world/systems/atoms.dm CreateAtoms(): the boot's world scan initializes a compiled map's landmarks before
// its turfs; Southern Cross's map_data landmark links the decks before the open turfs check the level below).
/obj/wik_thing
/mob/wik_mob
/proc/snip_world_iter_kind_order()
    var/obj/wik_thing/A = new(locate(1, 1, 1))
    A.name = "objA"
    var/mob/wik_mob/M = new(locate(2, 2, 1))
    M.name = "mobM"
    var/obj/wik_thing/B = new(locate(3, 3, 1))
    B.name = "objB"
    var/obj/wik_thing/N = new
    N.name = "objNull"
    var/list/kinds = list()
    var/list/mine = list()
    for(var/atom/X as anything in world)
        var/k = ismob(X) ? "mob" : isobj(X) ? "obj" : isarea(X) ? "area" : isturf(X) ? "turf" : "other"
        if(!length(kinds) || kinds[length(kinds)] != k)
            kinds += k
        if(istype(X, /obj/wik_thing) || istype(X, /mob/wik_mob))
            mine += X.name
    world.log << "[jointext(kinds, " ")]"
    world.log << "[jointext(mine, " ")]"
    for(var/atom/movable/X in list(A, M, B, N))
        del(X)
// locate(/area/x) with no area of that type makes one: no location, no turfs, its New() run; a second locate finds it; other
// types answer null (code/content/shuttles/shuttle.dm /datum/shuttle/New: a shuttle area no map places, the Space Bus).
/area/lat_unplaced
    var/newed = 0
/area/lat_unplaced/New()
    ..()
    newed++
/area/lat_unplaced/sub
/obj/lat_never
/proc/snip_locate_area_type_makes_one()
    var/before = 0
    for(var/area/lat_unplaced/X in world)
        before++
    var/area/lat_unplaced/A = locate(/area/lat_unplaced)
    world.log << "[before] [A?.type] [A?.newed] [isnull(A?.loc)] [A?.x] [length(A?.contents)]"
    var/area/lat_unplaced/B = locate(/area/lat_unplaced)
    var/after = 0
    for(var/area/lat_unplaced/X in world)
        after++
    world.log << "[A == B] [after] [isnull(locate(/obj/lat_never))]"

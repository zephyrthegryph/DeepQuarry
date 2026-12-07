// The sight corpus: view(), oview(), viewers(), oviewers(), hearers(), ohearers() against DreamDaemon (runtime_boot_5 step 1).
// The map (sight_map.dmm) is 21x21 with two levels: z1 in a lit area, z2 in a dark one (area luminosity 0). Scenes are built
// around the centre (11, 11); every snippet resets its level first.
/area/sight_lit
    luminosity = 1
/area/sight_dark
    luminosity = 0
/turf/sight_floor
/obj/sight_thing
    name = "thing"
/mob/sight_eye
    name = "eye"

var/global/sight_seed = 1

// A generator of our own (not rand()): the scene is the same on every host. Products stay under 2^24 (exact in a float).
/proc/sight_rand(n)
    sight_seed = (sight_seed * 75 + 74) % 65537
    return sight_seed % n

/proc/sight_reset(z)
    for(var/turf/T in block(1, 1, z, world.maxx, world.maxy, z))
        T.opacity = 0
        T.luminosity = 0
        for(var/atom/movable/M in T)
            M.loc = null

/proc/sight_at(dx, dy, z)
    return locate(11 + dx, 11 + dy, z)

/proc/sight_wall(dx, dy, z)
    var/turf/T = sight_at(dx, dy, z)
    T.opacity = 1

/proc/sight_walls(list/walls, z)
    for(var/w in walls)
        var/list/p = splittext(w, ",")
        sight_wall(text2num(p[1]), text2num(p[2]), z)

/proc/sight_obj(dx, dy, z, nm, opaque = 0)
    var/obj/sight_thing/O = new(sight_at(dx, dy, z))
    O.name = nm
    O.opacity = opaque
    return O

/proc/sight_mob(dx, dy, z, nm)
    var/mob/sight_eye/M = new(sight_at(dx, dy, z))
    M.name = nm
    return M

// Rows from the top: @ the centre turf seen, ! not seen; X an opaque turf seen, # unseen; o a clear turf seen, . unseen.
/proc/sight_grid(list/L, z, d, cx = 11, cy = 11)
    for(var/y = cy + d, y >= cy - d, y--)
        var/row = ""
        for(var/x = cx - d, x <= cx + d, x++)
            var/turf/T = locate(x, y, z)
            if(!T)
                row += " "
                continue
            var/seen = (T in L)
            if(x == cx && y == cy)
                row += seen ? "@" : "!"
            else if(T.opacity)
                row += seen ? "X" : "#"
            else
                row += seen ? "o" : "."
        world.log << row

/proc/sight_name(atom/A, cx = 11, cy = 11)
    if(isarea(A))
        return "A"
    if(isturf(A))
        return "[A.x - cx],[A.y - cy]"
    if(ismob(A))
        return "M:[A.name]"
    return "O:[A.name]"

// The list in its order: turfs as offsets from the centre, areas as A, objs O:name, mobs M:name; other values as ?.
/proc/sight_order(list/L, cx = 11, cy = 11)
    var/s = "[length(L)]:"
    for(var/x in L)
        if(istype(x, /atom))
            s += " [sight_name(x, cx, cy)]"
        else
            s += " ?"
    world.log << s

// Only the movables of the list, in order.
/proc/sight_movables(list/L)
    var/s = "movables:"
    for(var/atom/movable/A in L)
        s += " [sight_name(A)]"
    world.log << s

/proc/sight_bbox(list/L, cx = 11, cy = 11)
    var/minx = 99
    var/maxx = -99
    var/miny = 99
    var/maxy = -99
    var/n = 0
    for(var/turf/T in L)
        n++
        minx = min(minx, T.x - cx)
        maxx = max(maxx, T.x - cx)
        miny = min(miny, T.y - cy)
        maxy = max(maxy, T.y - cy)
    world.log << "[length(L)] items, [n] turfs, x [minx]..[maxx], y [miny]..[maxy]"

// One line of sight scene on the lit level: walls at the offsets, then the grid of view(d) from the centre turf.
/proc/sight_los(list/walls, d = 4)
    sight_reset(1)
    sight_walls(walls, 1)
    sight_grid(view(d, sight_at(0, 0, 1)), 1, d)

// Random walls (density pct) within d of the centre, the centre itself clear, then the grid of view(d).
/proc/sight_random_scene(seed, pct, d, z = 1)
    sight_seed = seed
    sight_reset(z)
    for(var/dy = -d, dy <= d, dy++)
        for(var/dx = -d, dx <= d, dx++)
            if((dx || dy) && sight_rand(100) < pct)
                sight_wall(dx, dy, z)
    world.log << "scene [seed] [pct]%"
    sight_grid(view(d, sight_at(0, 0, z)), z, d)

// A dark-level scene: random walls, two light sources (a turf and an obj), a mob centre with a random see_in_dark.
/proc/sight_random_dark(seed, d)
    sight_seed = seed
    sight_reset(2)
    for(var/dy = -d, dy <= d, dy++)
        for(var/dx = -d, dx <= d, dx++)
            if((dx || dy) && sight_rand(100) < 20)
                sight_wall(dx, dy, 2)
    var/turf/L1 = sight_at(sight_rand(2 * d + 1) - d, sight_rand(2 * d + 1) - d, 2)
    L1.luminosity = 1 + sight_rand(4)
    var/obj/O = sight_obj(sight_rand(2 * d + 1) - d, sight_rand(2 * d + 1) - d, 2, "lamp")
    O.luminosity = 1 + sight_rand(4)
    var/turf/C = sight_at(0, 0, 2)
    C.opacity = 0
    var/mob/M = sight_mob(0, 0, 2, "me")
    M.see_in_dark = sight_rand(4)
    world.log << "dark [seed]: turf light [L1.x - 11],[L1.y - 11] lum [L1.luminosity] opaque [L1.opacity]; lamp [O.x - 11],[O.y - 11] lum [O.luminosity]; see_in_dark [M.see_in_dark]"
    sight_grid(view(d, M), 2, d)
/area/sight_lit/strip

// A dark-level scene for see_in_dark alone: random walls, a mob centre with the given see_in_dark, no light.
/proc/sight_random_sid(seed, d, sid, pct = 25)
    sight_seed = seed
    sight_reset(2)
    for(var/dy = -d, dy <= d, dy++)
        for(var/dx = -d, dx <= d, dx++)
            if((dx || dy) && sight_rand(100) < pct)
                sight_wall(dx, dy, 2)
    var/mob/M = sight_mob(0, 0, 2, "me")
    M.see_in_dark = sid
    world.log << "sid [seed]: see_in_dark [sid]"
    sight_grid(view(d, M), 2, d)

// The game's lighting: a lit turf has luminosity 1 (code/content/lighting/lighting_turf.dm). Random walls, random lit turfs,
// a mob centre with see_in_dark 2 (the mob default).
/proc/sight_random_lum1(seed, d, pct_lit)
    sight_seed = seed
    sight_reset(2)
    var/lits = ""
    for(var/dy = -d, dy <= d, dy++)
        for(var/dx = -d, dx <= d, dx++)
            var/turf/T = sight_at(dx, dy, 2)
            if((dx || dy) && sight_rand(100) < 25)
                T.opacity = 1
            if(sight_rand(100) < pct_lit)
                T.luminosity = 1
                lits += "[dx],[dy];"
    var/mob/M = sight_mob(0, 0, 2, "me")
    world.log << "lum1 [seed]: lit [lits]"
    sight_grid(view(d, M), 2, d)

// One light source of luminosity lum at (sx, sy) on the dark level with walls at the offsets; the grid of view(d) from a turf
// centre that is itself lit by area luminosity off: the centre sees only what the light reaches.
/proc/sight_light(sx, sy, lum, list/walls, d = 5)
    sight_reset(2)
    sight_walls(walls, 2)
    var/turf/L = sight_at(sx, sy, 2)
    L.luminosity = lum
    var/mob/M = sight_mob(0, 0, 2, "me")
    M.see_in_dark = 0
    M.luminosity = 0
    sight_grid(view(d, M), 2, d)

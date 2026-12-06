world
    name = "RustyDream combined object update probe"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
obj/probe
    name = "combined object"
mob/probe/Login()
    ..()
    loc = locate(2, 2, 1)
    spawn(5)
        var/obj/probe/O = new(locate(1, 1, 1))
        spawn(5)
            O.dir = NORTH
            O.loc = locate(2, 1, 1)
        spawn(10)
            O.dir = EAST
            O.loc = locate(2, 2, 1)
        spawn(15)
            O.dir = WEST
            O.loc = locate(3, 2, 1)

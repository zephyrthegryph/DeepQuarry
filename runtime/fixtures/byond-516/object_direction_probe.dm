world
    name = "RustyDream object direction probe"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
obj/probe
    name = "direction object"
mob/probe/Login()
    ..()
    loc = locate(2, 2, 1)
    spawn(5)
        var/obj/probe/O = new(locate(1, 1, 1))
        spawn(5) O.dir = NORTH
        spawn(10) O.dir = EAST
        spawn(15) O.dir = WEST
        spawn(20) O.alpha = 99
        spawn(25) O.color = "#abcdef"
        spawn(30) O.name = "changed object"
        spawn(35)
            O.dir = SOUTH
            O.loc = locate(2, 2, 1)

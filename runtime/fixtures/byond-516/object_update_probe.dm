world
    name = "RustyDream object update probe"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
obj/probe
    name = "object before"
mob/probe
    Login()
        ..()
        loc = locate(2, 2, 1)
        spawn(5)
            var/obj/probe/O = new(locate(1, 1, 1))
            spawn(5)
                O.loc = locate(2, 1, 1)
            spawn(10)
                O.dir = NORTH
            spawn(15)
                O.name = "object after"
                O.layer = 8.5
            spawn(20)
                O.loc = null
            spawn(25)
                O.loc = locate(2, 2, 1)
            spawn(30)
                del O

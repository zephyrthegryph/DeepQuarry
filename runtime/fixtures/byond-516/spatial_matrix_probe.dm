world
    name = "RustyDream spatial matrix probe"
    maxx = 3
    maxy = 3
    maxz = 2
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
obj/alpha
    name = "alpha object"
obj/beta
    name = "beta object"
mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        spawn(5)
            loc = locate(2, 1, 1)
        spawn(10)
            loc = locate(2, 2, 1)
        spawn(15)
            loc = locate(2, 2, 2)
        spawn(20)
            dir = NORTH
        spawn(25)
            loc = null
        spawn(30)
            loc = locate(3, 3, 1)
        spawn(35)
            var/obj/alpha/A = new(locate(1, 1, 1))
            var/obj/beta/B = new(locate(2, 2, 1))
            spawn(5)
                del A
                del B

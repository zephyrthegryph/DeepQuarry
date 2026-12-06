world
    name = "RustyDream creation record probe"
    maxx = 3
    maxy = 3
    maxz = 2
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
obj/alpha
    name = "alpha"
obj/beta
    name = "beta"
    dir = NORTH
mob/probe
    Login()
        ..()
        loc = locate(2, 2, 1)
        spawn(5)
            var/obj/alpha/A1 = new(locate(1, 1, 1))
            spawn(3) del A1
        spawn(12)
            var/obj/alpha/A2 = new(locate(2, 1, 1))
            spawn(3) del A2
        spawn(19)
            var/obj/alpha/A3 = new(locate(2, 2, 1))
            spawn(3) del A3
        spawn(26)
            var/obj/alpha/A4 = new(locate(2, 2, 2))
            spawn(3) del A4
        spawn(33)
            var/obj/beta/B = new(locate(2, 2, 1))
            spawn(3) del B

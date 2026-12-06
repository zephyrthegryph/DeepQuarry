world
    name = "RustyDream post-init mutation probe"
    maxx = 3
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
    name = "mutation turf"
obj/probe
    name = "created object"
    layer = 4.5
mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        spawn(5)
            loc = locate(2, 1, 1)
        spawn(10)
            name = "renamed mob"
            layer = 6.5
        spawn(15)
            var/obj/probe/O = new(locate(2, 1, 1))
            spawn(5)
                del O
        spawn(25)
            loc = locate(3, 1, 1)

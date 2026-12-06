world
    name = "RustyDream map checker probe"
    maxx = 2
    maxy = 2
    maxz = 1
    turf = /turf/a
    mob = /mob/probe
    New()
        ..()
        new /turf/b(locate(2, 1, 1))
        new /turf/b(locate(1, 2, 1))
client
    authenticate = 0
turf/a
    name = "checker a"
turf/b
    name = "checker b"
mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)

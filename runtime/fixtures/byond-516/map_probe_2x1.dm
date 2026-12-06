world
    name = "RustyDream map 2x1 probe"
    maxx = 2
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
    name = "map probe turf"
mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)

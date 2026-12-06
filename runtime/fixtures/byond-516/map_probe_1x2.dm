world
    name = "RustyDream map 1x2 probe"
    maxx = 1
    maxy = 2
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

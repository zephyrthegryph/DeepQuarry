world
    name = "RustyDream appearance layer probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
    name = "appearance probe turf"
    layer = 7.5
mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)

world
    name = "RustyDream map homogeneous 2x2 probe"
    maxx = 2
    maxy = 2
    maxz = 1
    turf = /turf/a
    mob = /mob/probe
client
    authenticate = 0
turf/a
    name = "checker a"
mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)

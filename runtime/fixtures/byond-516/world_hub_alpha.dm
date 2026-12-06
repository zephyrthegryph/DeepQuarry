world
    name = "RustyDream world hub alpha"
    hub = "rustydream.alpha"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)

world
    name = "RustyDream viewport probe"
    maxx = 7
    maxy = 7
    maxz = 2
    view = 2
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
mob/probe/Login()
    ..()
    loc = locate(4, 4, 1)
    spawn(5) client.view = 3
    spawn(10) client.view = "5x3"
    spawn(15) client.eye = locate(5, 4, 1)
    spawn(20) client.perspective = EYE_PERSPECTIVE
    spawn(25) client.eye = src
    spawn(30) client.perspective = MOB_PERSPECTIVE
    spawn(35) loc = locate(4, 4, 2)
    spawn(40) loc = null
    spawn(45) loc = locate(4, 4, 1)

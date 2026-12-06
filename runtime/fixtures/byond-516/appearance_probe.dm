world
    name = "RustyDream appearance probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
    name = "appearance probe turf"
    dir = EAST
    layer = 7.5
    plane = 3
    pixel_x = 5
    pixel_y = -4
    color = "#123456"
    alpha = 127
    invisibility = 9
    opacity = 1
mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)

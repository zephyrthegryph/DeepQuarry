world
    name = "Init Status"
    status = "controlled-status-marker"
    maxx = 3
    maxy = 3
    maxz = 1
    view = 2
    fps = 10
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)

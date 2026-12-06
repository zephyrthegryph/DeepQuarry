world
    name = PROBE_NAME
    maxx = PROBE_MAXX
    maxy = PROBE_MAXY
    maxz = 1
    view = PROBE_VIEW
    fps = PROBE_FPS
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)

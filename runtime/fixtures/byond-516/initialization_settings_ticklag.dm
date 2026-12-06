world
    name = "Init TickLag"
    maxx = 3
    maxy = 3
    maxz = 1
    view = 2
    tick_lag = 2
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)

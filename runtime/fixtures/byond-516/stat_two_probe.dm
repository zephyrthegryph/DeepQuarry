world
    name = "RustyDream Stat Two Probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
    Stat()
        statpanel("Probe Panel")
        stat("Label", "STAT alpha")
        stat("Second", "STAT beta")

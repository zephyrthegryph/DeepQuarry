world
    name = "RustyDream Stat Values Probe"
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
        statpanel("Values One")
        stat("Number", 42)
        stat("Reference", src)
        stat("Null", null)
        statpanel("Values Two")
        stat("Reference", src)

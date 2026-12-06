world
    name = "RustyDream Movement Input Probe"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
    North()
        src << "INPUT north"
        return ..()
    Click(object, location, control, params)
        src << "INPUT click object=[object] location=[location] control=[control] params=[params]"
turf/probe
mob/probe
    Login()
        ..()
        loc = locate(2, 2, 1)

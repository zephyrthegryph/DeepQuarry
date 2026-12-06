world
    name = "RustyDream 516.1687 Protocol Probe"
    maxx = 3
    maxy = 3
    maxz = 1
    view = 2
    turf = /turf/probe
    mob = /mob/probe

    New()
        ..()
        log << "PROBE world.New"

    Topic(T, Addr, Master)
        if(T == "status")
            return "name=official-probe"
        return ..()

client
    authenticate = 0

turf/probe
    name = "probe turf"

mob/probe
    name = "probe mob"

    Login()
        ..()
        loc = locate(2, 2, 1)
        src << "PROBE login"

    verb/probe_ping()
        set name = "Protocol Ping"
        src << "PROBE ping"

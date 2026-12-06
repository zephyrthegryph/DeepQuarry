world
    name = "RustyDream Prompt Num Probe"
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
        spawn(10)
            var/value = input(src, "Num help", "Num title", 7) as num|null
            src << "PROMPT num=[value]"

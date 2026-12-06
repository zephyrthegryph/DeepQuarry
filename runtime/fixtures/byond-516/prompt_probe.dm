world
    name = "RustyDream 516.1687 Prompt Probe"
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
        src << "PROMPT login"
        spawn(10)
            var/value = input(src, "Probe help", "Probe title", "fallback") as text|null
            src << "PROMPT result-null=[isnull(value)] value=[value]"

world
    name = "RustyDream Prompt File Probe"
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
            var/value = input(src, "File help", "File title") as file|null
            src << "PROMPT file-null=[isnull(value)]"

world
    name = "RustyDream Prompt Message Probe"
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
            var/value = input(src, "Message help", "Message title", "line") as message|null
            src << "PROMPT message=[value]"

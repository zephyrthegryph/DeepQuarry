world
    name = "RustyDream Prompt Double Probe"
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
            var/first = input(src, "First help", "First title", "one") as text|null
            src << "PROMPT first=[first]"
        spawn(12)
            var/second = input(src, "Second help", "Second title", "two") as text|null
            src << "PROMPT second=[second]"

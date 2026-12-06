world
    name = "RustyDream Prompt File Receiver Probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)
    spawn(8)
        var/value = input(src, "File help", "File title") as file|null
        src << "RESULT null=[isnull(value)] file=[isfile(value)] value=[value]"

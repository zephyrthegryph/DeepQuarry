world
    name = "RustyDream Prompt Reference Receiver Probe"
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
    name = "reference-probe-mob"
    loc = locate(1, 1, 1)
    spawn(8)
        var/value = input(src, "Reference help", "Reference title") as mob|null
        src << "RESULT null=[isnull(value)] mob=[istype(value,/mob)] value=[value] ref=\ref[value]"

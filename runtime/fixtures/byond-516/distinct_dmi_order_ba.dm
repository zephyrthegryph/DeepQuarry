world
    name = "RustyDream distinct DMI order BA"
    maxx = 2
    maxy = 1
    maxz = 1
    turf = /turf/b
    mob = /mob/probe

client
    authenticate = 0

turf/b
    icon = 'distinct-b.dmi'

obj/a
    icon = 'distinct-a.dmi'

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        new /obj/a(locate(2, 1, 1))
        src << browse_rsc('distinct-b.dmi', "distinct-b.dmi")
        src << browse_rsc('distinct-a.dmi', "distinct-a.dmi")

world
    name = "RustyDream distinct DMI order AB"
    maxx = 2
    maxy = 1
    maxz = 1
    turf = /turf/a
    mob = /mob/probe

client
    authenticate = 0

turf/a
    icon = 'distinct-a.dmi'

obj/b
    icon = 'distinct-b.dmi'

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        new /obj/b(locate(2, 1, 1))
        src << browse_rsc('distinct-a.dmi', "distinct-a.dmi")
        src << browse_rsc('distinct-b.dmi', "distinct-b.dmi")

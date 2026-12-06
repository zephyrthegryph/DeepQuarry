world
    name = "Init Interface Resources"
    maxx = 3
    maxy = 3
    maxz = 1
    view = 2
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe
mob/probe
    verb/send_resource()
        src << browse_rsc(file("probe-resource-v1.txt"))

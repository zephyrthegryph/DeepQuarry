world
    name = "RustyDream Resource ID Probe v2"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf
    mob = /mob/probe
client
    authenticate = 0
mob/probe/Login()
    ..()
    loc = locate(1,1,1)
    src << browse_rsc('probe-resource-v2.txt', "probe-resource-v2.txt")

world
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf
    mob = /mob/probe
client
    authenticate = 0
mob/probe/Login()
    ..()
    src << browse_rsc('probe-resource-v5.txt', "probe-resource-v5.txt")

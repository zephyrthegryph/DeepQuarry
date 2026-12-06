world
    name = "Init North Override"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
    North()
        return ..()
turf/probe
mob/probe

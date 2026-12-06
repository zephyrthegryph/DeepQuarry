world
    name = "Init Click Override"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
    Click(object, location, control, params)
        return ..()
turf/probe
mob/probe

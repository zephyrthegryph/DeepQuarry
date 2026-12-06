world
    name = "RustyDream reinsertion differential"
    maxx = 4
    maxy = 4
    maxz = 1
    turf = /turf/base
    mob = /mob/player

client
    authenticate = 0

turf/base
    icon = 'probe-icon.dmi'
    icon_state = "red"

obj/container
    icon = 'probe-icon.dmi'
    icon_state = "blue"

mob/player
    icon = 'probe-icon.dmi'
    icon_state = "red"

mob/player/Login()
    ..()
    loc = locate(1, 1, 1)

    spawn(5)
        src << "STAGE baseline-detach"
        loc = null
    spawn(10)
        src << "STAGE baseline-reinsert"
        loc = locate(1, 1, 1)
    spawn(15)
        src << "STAGE coordinate-detach"
        loc = null
    spawn(20)
        src << "STAGE coordinate-reinsert"
        loc = locate(3, 2, 1)
    spawn(25)
        src << "STAGE direction-detach"
        loc = null
    spawn(30)
        src << "STAGE direction-reinsert"
        dir = WEST
        loc = locate(3, 2, 1)
    spawn(35)
        src << "STAGE appearance-detach"
        loc = null
    spawn(40)
        src << "STAGE appearance-reinsert"
        color = "#00ff00"
        loc = locate(3, 2, 1)
    spawn(45)
        src << "STAGE density-detach"
        loc = null
    spawn(50)
        src << "STAGE density-reinsert"
        density = 1
        loc = locate(3, 2, 1)
    spawn(55)
        src << "STAGE opacity-detach"
        loc = null
    spawn(60)
        src << "STAGE opacity-reinsert"
        opacity = 1
        loc = locate(3, 2, 1)
    spawn(65)
        src << "STAGE container-detach"
        loc = null
    spawn(70)
        src << "STAGE container-reinsert"
        var/obj/container/C = new(locate(2, 4, 1))
        loc = C
    spawn(75)
        src << "STAGE turf-reinsert"
        loc = locate(4, 4, 1)

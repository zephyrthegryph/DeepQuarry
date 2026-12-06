world
    name = "RustyDream detached container matrix"
    maxx = 4
    maxy = 4
    maxz = 1
    turf = /turf/base
    mob = /mob/player
client
    authenticate = 0
    var/obj/container/c1
    var/obj/container/c2
    var/obj/container/c3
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
    loc = locate(1,1,1)
    client.c1 = new(locate(2,2,1))
    client.c2 = new(locate(2,2,1))
    client.c3 = new(locate(4,3,1))
    spawn(5)
        src << "STAGE detach-one"
        loc = null
    spawn(10)
        src << "STAGE detached-to-c1"
        loc = client.c1
    spawn(15)
        src << "STAGE detach-two"
        loc = null
    spawn(20)
        src << "STAGE detached-to-c2"
        loc = client.c2
    spawn(25)
        src << "STAGE detach-three"
        loc = null
    spawn(30)
        src << "STAGE detached-to-c3"
        loc = client.c3
    spawn(35)
        src << "STAGE detach-direction"
        loc = null
        dir = WEST
    spawn(40)
        src << "STAGE detached-direction-to-c3"
        loc = client.c3
    spawn(45)
        src << "STAGE detach-appearance"
        loc = null
        color = "#00ff00"
    spawn(50)
        src << "STAGE detached-appearance-to-c3"
        loc = client.c3
    spawn(55)
        src << "STAGE container-to-container"
        loc = client.c2
    spawn(60)
        src << "STAGE container-to-turf"
        loc = locate(1,1,1)
    spawn(65)
        src << "STAGE turf-to-container"
        loc = client.c1

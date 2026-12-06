world
    name = "RustyDream container reinsertion differential"
    maxx = 4
    maxy = 4
    maxz = 1
    turf = /turf/base
    mob = /mob/player

client
    authenticate = 0
    var/obj/container/active_container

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
        src << "STAGE container-one"
        loc = null
        var/obj/container/C = new(locate(2, 2, 1))
        client.active_container = C
        loc = C
    spawn(10)
        src << "STAGE container-two-same-coordinate"
        loc = null
        var/obj/container/C = new(locate(2, 2, 1))
        client.active_container = C
        loc = C
    spawn(15)
        src << "STAGE container-three-new-coordinate"
        loc = null
        var/obj/container/C = new(locate(4, 3, 1))
        client.active_container = C
        loc = C
    spawn(20)
        src << "STAGE child-direction"
        loc = null
        dir = WEST
        loc = client.active_container
    spawn(25)
        src << "STAGE child-appearance"
        loc = null
        color = "#00ff00"
        loc = client.active_container
    spawn(30)
        src << "STAGE turf-one"
        loc = locate(1, 1, 1)
    spawn(35)
        src << "STAGE return-container"
        loc = client.active_container
    spawn(40)
        src << "STAGE turf-two"
        loc = locate(4, 3, 1)
    spawn(45)
        src << "STAGE return-container-two"
        loc = client.active_container
    spawn(50)
        src << "STAGE turf-direction"
        dir = NORTH
        loc = locate(4, 3, 1)
    spawn(55)
        src << "STAGE return-container-three"
        loc = client.active_container
    spawn(60)
        src << "STAGE turf-appearance"
        color = "#0000ff"
        loc = locate(4, 3, 1)

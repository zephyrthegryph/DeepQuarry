world
    name = "RustyDream map lifecycle headless matrix"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/base
    mob = /mob/player

client
    authenticate = 0
    var/obj/item/matrix_object
    var/mob/npc/matrix_npc

area/base
area/alternate

turf/base
    icon = 'probe-icon.dmi'
    icon_state = "red"
turf/alternate
    icon = 'probe-icon.dmi'
    icon_state = "blue"

obj/item
    icon = 'probe-icon.dmi'
    icon_state = "red"

mob/npc
    icon = 'probe-icon.dmi'
    icon_state = "blue"

mob/player/Login()
    ..()
    loc = locate(2, 2, 1)

    spawn(5)
        src << "STAGE detach"
        loc = null
    spawn(10)
        src << "STAGE reinsert"
        loc = locate(2, 2, 1)
    spawn(15)
        src << "STAGE create-object"
        var/obj/item/O = new(locate(1, 1, 1))
        client.matrix_object = O
    spawn(20)
        src << "STAGE move-object"
        var/obj/item/O = client.matrix_object
        O.loc = locate(3, 1, 1)
    spawn(25)
        src << "STAGE visibility-add"
        var/obj/item/O = client.matrix_object
        vis_contents += O
    spawn(30)
        src << "STAGE visibility-remove"
        var/obj/item/O = client.matrix_object
        vis_contents -= O
    spawn(35)
        src << "STAGE create-npc"
        var/mob/npc/N = new(locate(1, 3, 1))
        client.matrix_npc = N
    spawn(40)
        src << "STAGE move-npc"
        var/mob/npc/N = client.matrix_npc
        N.loc = locate(3, 3, 1)
    spawn(45)
        src << "STAGE replace-turf"
        new /turf/alternate(locate(2, 1, 1))
    spawn(50)
        src << "STAGE replace-area"
        new /area/alternate
    spawn(55)
        src << "STAGE delete-object"
        var/obj/item/O = client.matrix_object
        del O
    spawn(60)
        src << "STAGE delete-npc"
        var/mob/npc/N = client.matrix_npc
        del N

world
    name = "RustyDream interactive protocol matrix"
    maxx = 5
    maxy = 5
    maxz = 1
    view = 2
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

obj/probe
    icon = 'probe-icon.dmi'
    icon_state = "red"
    Click(location, control, params)
        world.log << "MATRIX click params=[params]"
    MouseDrop(over_object, src_location, over_location, src_control, over_control, params)
        world.log << "MATRIX drop params=[params]"

mob/probe
    Login()
        ..()
        loc = locate(3, 3, 1)
        new /obj/probe(locate(2, 3, 1))
        new /obj/probe(locate(4, 3, 1))
        src << "MATRIX ready"
        spawn(10)
            var/text_reply = input(src, "Enter matrix-text", "Protocol matrix", "alpha") as text|null
            world.log << "MATRIX prompt text=[text_reply]"
            var/alert_reply = alert(src, "Choose a matrix button", "Protocol matrix", "One", "Two", "Three")
            world.log << "MATRIX alert=[alert_reply]"

    verb/matrix_text(value as text)
        set name = "Matrix Text"
        world.log << "MATRIX verb text=[value]"

    verb/matrix_number(value as num)
        set name = "Matrix Number"
        world.log << "MATRIX verb number=[value]"


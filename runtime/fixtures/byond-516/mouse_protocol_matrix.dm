world
    name = "RustyDream mouse protocol matrix"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

obj/mouse_probe
    icon = 'probe-icon.dmi'
    mouse_drag_pointer = MOUSE_ACTIVE_POINTER
    Click(location, control, params)
        world.log << "MOUSE click name=[name] params=[params]"
    MouseDrop(over_object, src_location, over_location, src_control, over_control, params)
        world.log << "MOUSE drop source=[name] target=[over_object] params=[params]"

obj/mouse_probe/left
    name = "LEFT RED"
    icon_state = "red"
    screen_loc = "CENTER-1,CENTER"

obj/mouse_probe/right
    name = "RIGHT BLUE"
    icon_state = "blue"
    screen_loc = "CENTER+1,CENTER"

mob/probe
    Login()
        ..()
        loc = locate(2, 2, 1)
        client.screen += new /obj/mouse_probe/left
        client.screen += new /obj/mouse_probe/right
        src << "Click LEFT RED, then drag LEFT RED onto RIGHT BLUE, then close."


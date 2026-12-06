world
    name = "RustyDream mouse receiver probe"
    maxx = 3
    maxy = 3
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0
    var/image/left_probe_image
    var/image/right_probe_image
    New()
        ..()
        var/obj/mouse_probe/left/left = locate() in world
        var/obj/mouse_probe/right/right = locate() in world
        left_probe_image = image(left.icon, left, left.icon_state)
        right_probe_image = image(right.icon, right, right.icon_state)
        images += left_probe_image
        images += right_probe_image
    MouseWheel(delta_x, delta_y, location, control, params)
        text2file("MouseWheel|dx=[delta_x]|dy=[delta_y]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")

turf/probe

obj/mouse_probe
    icon = 'probe-icon.dmi'
    Click(location, control, params)
        text2file("Click|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")
    DblClick(location, control, params)
        text2file("DblClick|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")
    MouseDown(location, control, params)
        text2file("MouseDown|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")
    MouseUp(location, control, params)
        text2file("MouseUp|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")
    MouseEntered(location, control, params)
        text2file("MouseEntered|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-entered-result.txt")
    MouseExited(location, control, params)
        text2file("MouseExited|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-exited-result.txt")
    MouseMove(location, control, params)
        text2file("MouseMove|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")
    MouseDrag(over_object, src_location, over_location, src_control, over_control, params)
        text2file("MouseDrag|src=[src]|over=[over_object]|src_location=[src_location]|over_location=[over_location]|src_control=[src_control]|over_control=[over_control]|params=[params]", "mouse-drag-result.txt")
    MouseDrop(over_object, src_location, over_location, src_control, over_control, params)
        text2file("MouseDrop|src=[src]|over=[over_object]|src_location=[src_location]|over_location=[over_location]|src_control=[src_control]|over_control=[over_control]|params=[params]", "mouse-drop-result.txt")

obj/mouse_probe/left
    name = "LEFT"
    icon_state = "red"
    screen_loc = "CENTER-1,CENTER"

obj/mouse_probe/right
    name = "RIGHT"
    icon_state = "blue"
    screen_loc = "CENTER+1,CENTER"

mob/probe
    Click(location, control, params)
        text2file("MobClick|src=[src]|location=[location]|control=[control]|params=[params]", "mouse-receiver-result.txt")
    MouseDrag(over_object, src_location, over_location, src_control, over_control, params)
        text2file("MobMouseDrag|src=[src]|over=[over_object]|src_location=[src_location]|over_location=[over_location]|src_control=[src_control]|over_control=[over_control]|params=[params]", "mouse-receiver-result.txt")
    MouseDrop(over_object, src_location, over_location, src_control, over_control, params)
        text2file("MobMouseDrop|src=[src]|over=[over_object]|src_location=[src_location]|over_location=[over_location]|src_control=[src_control]|over_control=[over_control]|params=[params]", "mouse-receiver-result.txt")
    Login()
        ..()
        loc = locate(2, 2, 1)
        new /obj/mouse_probe/left(locate(1, 2, 1))
        new /obj/mouse_probe/right(locate(3, 2, 1))

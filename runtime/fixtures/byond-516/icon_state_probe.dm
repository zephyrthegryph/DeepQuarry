world
    name="RustyDream icon state probe"; maxx=1; maxy=1; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    name="icon object"
mob/probe/Login()
    ..(); loc=locate(1,1,1)
    var/icon/red = icon()
    red.DrawBox(rgb(255,0,0),1,1,32,32)
    var/icon/blue = icon()
    blue.DrawBox(rgb(0,0,255),1,1,32,32)
    red.Insert(red,"red",SOUTH)
    red.Insert(blue,"blue",SOUTH)
    spawn(5)
        var/obj/probe/A = new(loc)
        A.icon = red
        A.icon_state = "red"
    spawn(10)
        var/obj/probe/B = new(loc)
        B.icon = red
        B.icon_state = "blue"
    spawn(15)
        var/obj/probe/C = new(loc)
        C.icon = red
        C.icon_state = "red"
        C.overlays += image(icon=red,icon_state="blue")
    spawn(20)
        var/obj/probe/D = new(loc)
        D.icon = red
        D.icon_state = "blue"
        D.underlays += image(icon=red,icon_state="red")
    spawn(25)
        var/obj/probe/E = new(loc)
        E.icon = red
        E.icon_state = "red"
        E.color = "#00ff00"
        E.transform = matrix(2,0,0,0,2,0)

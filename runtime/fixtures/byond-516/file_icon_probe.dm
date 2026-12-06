world
    name="RustyDream file icon probe"; maxx=1; maxy=1; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    name="file icon object"; icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(1,1,1)
    spawn(5) new /obj/probe(loc)
    spawn(10)
        var/obj/probe/A=new(loc); A.icon_state="blue"
    spawn(15)
        var/obj/probe/B=new(loc); B.overlays += image(icon='probe-icon.dmi',icon_state="blue")
    spawn(20)
        var/obj/probe/C=new(loc)
        C.overlays += image(icon='probe-icon.dmi',icon_state="blue")
        C.overlays += image(icon='probe-icon.dmi',icon_state="red")
    spawn(25)
        var/obj/probe/D=new(loc); D.underlays += image(icon='probe-icon.dmi',icon_state="blue")
    spawn(30)
        var/obj/probe/E=new(loc)
        E.color="#123456"; E.alpha=127; E.pixel_x=5; E.pixel_y=-4; E.plane=3
        E.transform=matrix(2,0,0,0,2,0)

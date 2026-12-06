world
    name="RustyDream client world features"; maxx=5; maxy=5; maxz=1; turf=/turf/probe; mob=/mob/probe; view=2
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
obj/screen_probe
    icon='probe-icon.dmi'; icon_state="blue"; screen_loc="CENTER"
mob/probe/Login()
    ..(); loc=locate(3,3,1)
    var/obj/screen_probe/S=new
    var/image/I=image(icon='probe-icon.dmi',icon_state="blue",loc=locate(4,3,1))
    var/obj/probe/O=new(locate(2,3,1))
    spawn(5) client.screen += S
    spawn(10) client.screen -= S
    spawn(15) client.images += I
    spawn(20) client.images -= I
    spawn(25) client.eye=locate(4,3,1)
    spawn(30) client.perspective=EYE_PERSPECTIVE
    spawn(35) see_invisible=20
    spawn(40) client.view=3
    spawn(45) animate(O,pixel_x=8,time=10)

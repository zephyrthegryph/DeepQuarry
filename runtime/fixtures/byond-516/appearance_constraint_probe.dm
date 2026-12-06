world
    name="RustyDream appearance constraint probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    spawn(5) O.filters=list(filter(type="blur",size=1e999))
    spawn(10) O.filters=list(filter(type="blur",size=1e999-1e999))
    spawn(15) O.filters=null
    spawn(25) O.alpha=-1
    spawn(30) O.alpha=0
    spawn(35) O.alpha=300
    spawn(40) O.invisibility=-1
    spawn(45) O.invisibility=0
    spawn(50) O.invisibility=300
    spawn(55) O.mouse_opacity=-1
    spawn(60) O.mouse_opacity=0
    spawn(65) O.mouse_opacity=3
    spawn(70) O.blend_mode=-1
    spawn(75) O.blend_mode=0
    spawn(80) O.blend_mode=99
    spawn(85) O.appearance_flags=-1
    spawn(90) O.appearance_flags=0
    spawn(95) O.appearance_flags=2147483647

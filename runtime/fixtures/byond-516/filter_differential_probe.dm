world
    name="RustyDream filter differential probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    spawn(5) O.filters=list(filter(type="outline",size=1,color="#112233"))
    spawn(10) O.filters=list(filter(type="outline",size=3,color="#112233"))
    spawn(15) O.filters=list(filter(type="outline",size=3,color="#aabbcc"))
    spawn(20) O.filters=list(filter(type="blur",size=1))
    spawn(25) O.filters=list(filter(type="blur",size=4))
    spawn(30) O.filters=list(filter(type="drop_shadow",x=1,y=2,size=3,color="#123456"))
    spawn(35) O.filters=list(filter(type="drop_shadow",x=-2,y=5,size=6,color="#123456"))
    spawn(40) O.filters=list(filter(type="drop_shadow",x=-2,y=5,size=6,color="#abcdef"))
    spawn(45) O.filters=list(filter(type="color",color="#123456"))
    spawn(50) O.maptext="A"
    spawn(55) O.maptext="ABCD"
    spawn(60) O.maptext_width=80
    spawn(65) O.maptext_height=40
    spawn(70) O.mouse_opacity=1
    spawn(75) O.mouse_opacity=2

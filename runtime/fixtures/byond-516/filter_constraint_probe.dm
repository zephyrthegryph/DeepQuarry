world
    name="RustyDream filter constraint probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    spawn(5) O.filters=list(filter(type="blur",size=-1))
    spawn(10) O.filters=list(filter(type="blur",size=0))
    spawn(15) O.filters=list(filter(type="blur",size=1.0e20))
    spawn(20) O.filters=list(filter(type="outline",size=-2,color="#123456",flags=-1))
    spawn(25) O.filters=list(filter(type="outline",size=0,color="#123456",flags=0))
    spawn(30) O.filters=list(filter(type="outline",size=2,color="#123456",flags=2147483647))
    spawn(35) O.filters=list(filter(type="wave",size=-3,offset=-4,flags=-1))
    spawn(40) O.filters=list(filter(type="wave",size=0,offset=0,flags=0))
    spawn(45) O.filters=list(filter(type="wave",size=1.0e20,offset=1.0e20,flags=2147483647))
    spawn(50) O.filters=list(filter(type="ripple",size=-3,offset=-4,repeat=-5,flags=-1))
    spawn(55) O.filters=list(filter(type="ripple",size=0,offset=0,repeat=0,flags=0))
    spawn(60) O.filters=list(filter(type="ripple",size=1.0e20,offset=1.0e20,repeat=2147483647,flags=2147483647))
    spawn(65) O.filters=null

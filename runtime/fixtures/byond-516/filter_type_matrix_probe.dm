world
    name="RustyDream filter type matrix probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    spawn(5) O.filters=list(filter(type="alpha"))
    spawn(10) O.filters=list(filter(type="angular_blur"))
    spawn(15) O.filters=list(filter(type="bloom"))
    spawn(20) O.filters=list(filter(type="blur"))
    spawn(25) O.filters=list(filter(type="color"))
    spawn(30) O.filters=list(filter(type="displace"))
    spawn(35) O.filters=list(filter(type="drop_shadow"))
    spawn(40) O.filters=list(filter(type="gaussian_blur"))
    spawn(45) O.filters=list(filter(type="layer"))
    spawn(50) O.filters=list(filter(type="motion_blur"))
    spawn(55) O.filters=list(filter(type="outline"))
    spawn(60) O.filters=list(filter(type="radial_blur"))
    spawn(65) O.filters=list(filter(type="rays"))
    spawn(70) O.filters=list(filter(type="ripple"))
    spawn(75) O.filters=list(filter(type="wave"))
    spawn(80) O.filters=null

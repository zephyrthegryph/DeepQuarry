world
    name="RustyDream filter animation probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    spawn(5) O.filters=list(filter(type="blur",size=1))
    spawn(10) animate(O.filters[1],size=5,time=12,easing=EASE_IN)
    spawn(30) O.filters += filter(type="outline",size=2,color="#123456")
    spawn(35) animate(O.filters[2],size=4,color="#abcdef",time=10)
    spawn(50) O.filters.Swap(1,2)
    spawn(55) O.filters.Cut(2,3)
    spawn(60) O.filters=null

world
    name="RustyDream two icon probe"; maxx=1; maxy=1; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/first
    name="first icon"; icon='probe-icon2.dmi'; icon_state="green"
obj/second
    name="second icon"; icon='probe-icon.dmi'; icon_state="red"
obj/scale
    name="matrix scale"; icon='probe-icon.dmi'; icon_state="red"; transform=matrix(2,0,0,0,2,0)
obj/translate
    name="matrix translate"; icon='probe-icon.dmi'; icon_state="red"; transform=matrix(1,0,5,0,1,-4)
obj/rotate
    name="matrix rotate"; icon='probe-icon.dmi'; icon_state="red"; transform=matrix(0,-1,0,1,0,0)
mob/probe/Login()
    ..(); loc=locate(1,1,1)
    spawn(5) new /obj/first(loc)
    spawn(10) new /obj/second(loc)
    spawn(15) new /obj/scale(loc)
    spawn(20) new /obj/translate(loc)
    spawn(25) new /obj/rotate(loc)

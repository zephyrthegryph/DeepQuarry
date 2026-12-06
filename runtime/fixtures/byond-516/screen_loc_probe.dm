world
    maxx=1; maxy=1; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/north
    icon='probe-icon.dmi'; screen_loc="NORTH"
obj/pixel
    icon='probe-icon.dmi'; screen_loc="1:5,2:-4"
obj/range
    icon='probe-icon.dmi'; screen_loc="1,1 to 2,2"
obj/map_control
    icon='probe-icon.dmi'; screen_loc="map1:1,1"
mob/probe/Login()
    ..(); loc=locate(1,1,1)
    spawn(5) client.screen += new /obj/north
    spawn(10) client.screen += new /obj/pixel
    spawn(15) client.screen += new /obj/range
    spawn(20) client.screen += new /obj/map_control

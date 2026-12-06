world
    name="RustyDream animation image owner probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    var/image/OnObject=image(icon='probe-icon.dmi',loc=O,icon_state="blue",layer=4,dir=NORTH)
    var/image/OnMob=image(icon='probe-icon.dmi',loc=src,icon_state="blue",layer=5,dir=WEST)
    spawn(5) client.images += OnObject
    spawn(10) client.images -= OnObject
    spawn(15) client.images += OnMob
    spawn(20) client.images -= OnMob
    spawn(25) animate(O,alpha=120,time=12,easing=EASE_OUT)
    spawn(30) animate(O,pixel_y=7,time=8,flags=ANIMATION_PARALLEL)
    spawn(45) animate(O,color="#abcdef",time=10,easing=EASE_IN|EASE_OUT)
    spawn(60) animate(O,transform=matrix(1,0,3,0,1,-2),time=20)
    spawn(65) animate(O,flags=ANIMATION_END_NOW)

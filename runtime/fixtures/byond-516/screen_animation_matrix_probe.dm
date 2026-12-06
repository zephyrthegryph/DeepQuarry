world
    name="RustyDream screen animation matrix"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
obj/screen_center
    icon='probe-icon.dmi'; icon_state="blue"; screen_loc="CENTER"
obj/screen_grid
    icon='probe-icon.dmi'; icon_state="red"; screen_loc="1,1"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/screen_center/A=new
    var/obj/screen_grid/B=new
    var/obj/probe/O=new(locate(1,1,1))
    var/image/I=image(icon='probe-icon.dmi',loc=locate(3,2,1),icon_state="blue",layer=5,dir=EAST)
    I.plane=2; I.color="#123456"
    spawn(5) client.screen += list(A,B)
    spawn(10) client.screen -= A
    spawn(15) client.screen -= B
    spawn(20) client.images += I
    spawn(25) client.images -= I
    spawn(30) animate(O,alpha=100,time=20)
    spawn(55) animate(O,pixel_x=8,time=15,easing=EASE_IN)
    spawn(75) animate(O,transform=matrix(2,0,0,0,2,0),time=10,loop=2)

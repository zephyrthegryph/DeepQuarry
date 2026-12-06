world
    name="RustyDream appearance effects probe"; maxx=3; maxy=3; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/probe
    icon='probe-icon.dmi'; icon_state="red"
mob/probe/Login()
    ..(); loc=locate(2,2,1)
    var/obj/probe/O=new(locate(1,1,1))
    var/obj/probe/V=new
    spawn(5) O.maptext="probe"
    spawn(10) O.maptext_width=96
    spawn(15) O.maptext_height=48
    spawn(20) O.mouse_opacity=0
    spawn(25) O.render_source="probe-source"
    spawn(30) O.render_target="*probe-target"
    spawn(35) O.vis_contents += V
    spawn(40) O.vis_contents -= V
    spawn(45) O.filters += filter(type="outline",size=2,color="#123456")
    spawn(50) O.filters = null
    spawn(55) O.filters += filter(type="blur",size=3)
    spawn(60) O.filters += filter(type="drop_shadow",x=2,y=-1,size=4,color="#abcdef")

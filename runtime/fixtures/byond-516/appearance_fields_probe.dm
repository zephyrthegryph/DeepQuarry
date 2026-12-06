world
    name="RustyDream appearance fields probe"; maxx=1; maxy=1; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
obj/base
    name="field base"
obj/dense
    name="field density"; density=1
obj/opaque
    name="field opacity"; opacity=1
obj/light
    name="field luminosity"; luminosity=3
obj/blend
    name="field blend"; blend_mode=BLEND_ADD
obj/transformed
    name="field transform"; transform=matrix(2,0,0,0,2,0)
obj/positioned
    name="field positioned"; plane=4; layer=7.5; pixel_x=5; pixel_y=-4
obj/tinted
    name="field tinted"; color="#123456"; alpha=127
obj/gendered
    name="field gender"; gender=FEMALE
mob/probe/Login()
    ..(); loc=locate(1,1,1)
    spawn(5) new /obj/base(loc)
    spawn(10) new /obj/dense(loc)
    spawn(15) new /obj/opaque(loc)
    spawn(20) new /obj/light(loc)
    spawn(25) new /obj/blend(loc)
    spawn(30) new /obj/transformed(loc)
    spawn(35) new /obj/positioned(loc)
    spawn(40) new /obj/tinted(loc)
    spawn(45) new /obj/gendered(loc)

world
    maxx=4; maxy=1; maxz=1; turf=/turf/a; area=/area/a; mob=/mob/probe
    New()
        ..(); new /area/b(locate(2,1,1)); new /area/c(locate(3,1,1)); new /area/d(locate(4,1,1))
client
    authenticate=0
turf/a
area/a
    name="area A"
area/b
    name="area B"
area/c
    name="area C"
area/d
    name="area D"
mob/probe/Login()
    ..(); loc=locate(1,1,1)

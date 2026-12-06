world
    maxx=4; maxy=1; maxz=1; turf=/turf/a; mob=/mob/probe
    New()
        ..(); new /turf/b(locate(2,1,1)); new /turf/b(locate(4,1,1))
client
    authenticate=0
turf/a
    name="A"
turf/b
    name="B"
mob/probe/Login()
    ..(); loc=locate(1,1,1)

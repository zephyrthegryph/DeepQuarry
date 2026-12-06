world
    name = "RustyDream Stat Delta Probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe
client
    authenticate = 0
turf/probe
mob/probe
    var/phase = 0
    var/number_value = 42

    Login()
        ..()
        loc = locate(1, 1, 1)
        spawn(25)
            number_value = 84
        spawn(45)
            phase = 1
        spawn(65)
            phase = 2

    Stat()
        statpanel(phase >= 2 ? "Renamed Panel" : "Delta Panel")
        stat("Number A", number_value)
        stat("Number B", 3.5)
        stat("Reference A", src)
        stat("Reference B", loc)
        if(phase == 0)
            stat("Removed", "gone later")
        else
            stat("Added", "new row")
        stat("Null A", null)
        stat("Null B", null)

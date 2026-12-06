world
    name = "RustyDream 516.1687 Extended Transport Probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        src << browse_rsc('target/debug/rd-headless-bootstrap.exe', "large-probe.bin")

world
    name = "RustyDream 516.1687 Resource Probe"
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
        src << browse_rsc('probe-resource-v1.txt', "probe-resource-v1.txt")
        src << browse({"<html><body>RESOURCE PROBE
            <a href='byond://?resource_probe=clicked'>click</a>
            </body></html>"}, "window=resource_probe;size=320x200")
        src << "RESOURCE probe-resource-v1.txt sent"

    verb/send_probe_resource()
        set name = "Send Probe Resource"
        src << browse_rsc('probe-resource-v1.txt', "probe-resource-v1.txt")


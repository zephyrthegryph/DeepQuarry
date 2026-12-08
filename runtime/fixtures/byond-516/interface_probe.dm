// Network lane 3 (runtime/docs/net-threads.md "Browser windows"): what DreamDaemon sends for a world's own interface
// (`0x00af`: the compiled .dmf text and world.hub), its client.script (`0x008d`) and its hub (`0x00ef`), and that a page
// browse()d into the skin's browser control calls back through byond:// (a Topic) once the files it loads by name
// (browse_rsc: a script and a PNG) reached it. interface_dd.dme (interface_capture.sh): DreamDaemon on loopback 17990
// behind rd-proxy, ending after both pages' Topics.
#include "interface_probe.dmf"

world
	name = "RustyDream Interface Probe"
	hub = "Probe.interfaceprobe"
	maxx = 3
	maxy = 3
	maxz = 1
	mob = /mob/ip
#ifdef DD_PROBE
	New()
		..()
		OpenPort(17990)
		log << "IP world.New port=[port]"
		spawn(900)
			log << "# end"
			del(world)
#endif

client
	authenticate = 0
	script = "<style>body{color:#123456}</style>"

	var/topics = 0

	Topic(href, list/href_list)
		world.log << "TOPIC|[href]"
#ifdef DD_PROBE
		if(++topics == 2)
			spawn(10)
				world.log << "# end"
				del(world)
#endif

// An icon on the mob: DreamDaemon names no icon (`0x00fe`), so its appearance references a registration only advertised.
mob/ip
	icon = 'interface_probe_icon.png'

	Login()
		..()
		src << browse_rsc('interface_probe.js', "probe.js")
		src << browse_rsc('interface_probe.png', "probe.png")
		src << browse("<html><body>probe<img src='probe.png'><script src='probe.js'></script></body></html>", "window=probe_browser")
		src << output('interface_probe_spy.html', "probe_spy")

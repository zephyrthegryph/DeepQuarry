// Network lane 2 (runtime/docs/net-threads.md "winget"): what DreamDaemon sends for winget() and what a real Dream Seeker
// answers; the bworld test answers the same queries. winget_dd.dme (winget_capture.sh): DreamDaemon on loopback 17993 behind
// rd-proxy, ending after the first client's wingets.
world
	name = "RustyDream Winget Probe"
	maxx = 3
	maxy = 3
	maxz = 1
	mob = /mob/wg
#ifdef DD_PROBE
	New()
		..()
		OpenPort(17993)
		log << "WG world.New port=[port]"
		spawn(900)
			log << "# end"
			del(world)
#endif

client
	authenticate = 0

mob/wg
	Login()
		..()
		spawn(20)
			var/a = winget(src, "mainwindow", "size")
			world.log << "WINGET1|[a]"
			var/b = winget(src, "mainwindow", "pos;is-visible")
			world.log << "WINGET2|[b]"
			var/c = winget(src, "nosuchcontrol", "size")
			world.log << "WINGET3|[c]"
			var/d = winget(src, null, "hwmode")
			world.log << "WINGET4|[d]"
			var/e = winexists(src, "mainwindow")
			world.log << "WINEXISTS|[e]"
#ifdef DD_PROBE
			world.log << "# end"
			del(world)
#endif

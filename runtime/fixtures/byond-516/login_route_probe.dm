// Network lane 2 (runtime/docs/net-threads.md "Logout, reconnect, bans"): world/IsBanned refuses one key; the first login of
// another is kicked (del client) a second after it logs in, and its reconnect gets the same mob back.
world
	name = "RustyDream Login Route Probe"
	maxx = 3
	maxy = 3
	maxz = 1
	turf = /turf/lr
	mob = /mob/lr
	view = "15x13"
#ifdef DD_PROBE
	// login_route_dd.dme: DreamDaemon opens its own loopback port and ends itself.
	New()
		..()
		OpenPort(17992)
		log << "LR world.New port=[port]"
		spawn(300)
			log << "# end"
			del(world)
#endif

	IsBanned(key, address, computer_id, type)
		world.log << "ISBANNED|[key]|[address]"
		if(key == "banned")
			return list("reason" = "probe", "message" = "you are banned")
		return FALSE

client
	authenticate = 0
	var/list/probe_list = list(1, 2)

turf/lr

mob/lr
	var/kicked = FALSE
	Login()
		..()
		loc = locate(2, 2, 1)
		world.log << "LOGIN|[key]|[ref(src)]"
		var/client/C = client
		world.log << "CLIENT|[istype(C)]|[C]|[istype(C, /client)]|[length(C.probe_list)]|[C.view]"
		if(!kicked)
			kicked = TRUE
			spawn(10)
				world.log << "KICK|[key]"
				del(client)
	Logout()
		world.log << "LOGOUT|[key]|[ref(src)]"
		..()

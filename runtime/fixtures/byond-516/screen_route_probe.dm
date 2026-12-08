// Network lane 2 (runtime/docs/net-threads.md "Screen objects"): two HUD objects added to client.screen, then one removed.
world
	name = "RustyDream Screen Route Probe"
	maxx = 3
	maxy = 3
	maxz = 1
	turf = /turf/sc
	mob = /mob/sc

client
	authenticate = 0

turf/sc

obj/hud
	name = "hud"
	screen_loc = "CENTER"

mob/sc
	Login()
		..()
		loc = locate(2, 2, 1)
		spawn(20)
			var/obj/hud/H1 = new
			var/obj/hud/H2 = new
			H2.screen_loc = "1:5,2:-4"
			client.screen += H1
			client.screen += H2
			world.log << "SCREEN|added"
			sleep(20)
			client.screen -= H1
			world.log << "SCREEN|removed"

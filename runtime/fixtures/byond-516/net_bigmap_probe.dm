// Network lane 3 (runtime/docs/net-threads.md "Big maps"): what DreamDaemon sends of a big map (100x100x2, a wall column
// every 10 x on z 1) to a client whose mob starts in nullspace (as the game's lobby mob: its Login() does not call ..()),
// is placed at (51,51,1) (as a joining player is), walks 30 steps east, north, west and south, jumps to (3,97,2), sees a turf change in view and
// one out of view, and returns to nullspace. Watched by the headless client; the world opens 17990 and ends itself.
#define BIGMAP_PORT 17990

world
	name = "RustyDream Big Map Probe"
	maxx = 100
	maxy = 100
	maxz = 2
	view = 7
	turf = /turf/big
	mob = /mob/big

	New()
		..()
		for(var/x in 1 to 100)
			if(x % 10 == 0)
				for(var/y in 1 to 100)
					new /turf/big/wall(locate(x, y, 1))
		OpenPort(BIGMAP_PORT)
		log << "BIGMAP world.New port=[port]"
		spawn(600)
			log << "# end"
			del(world)

client
	authenticate = 0

turf/big
	name = "floor"

// Not dense: the walk crosses the columns (bworld's default Move() does not refuse dense turfs yet; the walk is the same on both).
turf/big/wall
	name = "wall"
	opacity = 1

mob/big
	name = "big mob"

	Login()
		// No ..(): the mob stays in nullspace.
		world.log << "BIGMAP login at [x],[y],[z]"
		spawn(20)
			loc = locate(51, 51, 1)
			world.log << "BIGMAP placed at [x],[y],[z]"
			sleep(10)
			for(var/d in list(EAST, NORTH, WEST, SOUTH))
				for(var/i in 1 to 30)
					step(src, d)
					world.log << "BIGMAP stepped to [x],[y],[z]"
					sleep(2)
			loc = locate(3, 97, 2)
			world.log << "BIGMAP teleported to [x],[y],[z]"
			sleep(10)
			new /turf/big/wall(locate(4, 96, 2))
			world.log << "BIGMAP wall in view at 4,96,2"
			sleep(5)
			new /turf/big/wall(locate(90, 10, 2))
			world.log << "BIGMAP wall out of view at 90,10,2"
			sleep(5)
			loc = null
			world.log << "BIGMAP back to nullspace"
			sleep(10)
			world.log << "# end"
			del(world)

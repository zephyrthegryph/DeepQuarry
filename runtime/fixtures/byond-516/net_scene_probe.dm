// Network lane 2 scene probe (runtime/docs/net-threads.md): a scripted scene a headless synthetic client watches, so the map
// packets DreamDaemon sends for it can be captured and compared with ours. Everything moves from DM on the server; the
// client sends nothing after login. The world opens its own port (SCENE_PORT below) and ends itself (del world).
#define SCENE_PORT 17990

world
	name = "RustyDream Net Scene Probe"
	maxx = 20
	maxy = 20
	maxz = 1
	view = 3
	turf = /turf/scene
	mob = /mob/scene

	New()
		..()
		OpenPort(SCENE_PORT)
		log << "SCENE world.New port=[port]"
		spawn(600)
			log << "SCENE cap: no client finished the scene"
			log << "# end"
			del(world)

client
	authenticate = 0

turf/scene
	name = "scene turf"

turf/scene/wall
	name = "scene wall"
	opacity = 1
	density = 1

obj/thing
	name = "thing"

mob/scene
	name = "scene mob"

mob/npc
	name = "npc"

/proc/scene_log(t)
	world.log << "SCENE [world.time] [t]"

mob/scene/Login()
	..()
	loc = locate(5, 5, 1)
	src << "SCENE login"
	spawn(10) run_scene()

mob/scene/proc/run_scene()
	// 1. walk east five tiles (the view scrolls; new turfs enter it)
	for(var/i in 1 to 5)
		step(src, EAST)
		scene_log("step [x],[y]")
		sleep(5)
	// 2. an obj in view: made, moved, turned, changed, deleted
	var/obj/thing/T = new(locate(x + 1, y + 1, z))
	scene_log("thing made")
	sleep(5)
	T.loc = locate(x + 2, y + 1, z)
	scene_log("thing moved")
	sleep(5)
	T.dir = EAST
	scene_log("thing turned")
	sleep(5)
	T.name = "renamed thing"
	scene_log("thing renamed")
	sleep(5)
	del(T)
	scene_log("thing deleted")
	sleep(5)
	// 3. a second mob walks into view from outside it, then back out
	var/mob/npc/N = new(locate(x + 6, y, z))
	scene_log("npc made outside view")
	sleep(5)
	for(var/i in 1 to 4)
		step(N, WEST)
		scene_log("npc step [N.x],[N.y]")
		sleep(5)
	for(var/i in 1 to 4)
		step(N, EAST)
		scene_log("npc step [N.x],[N.y]")
		sleep(5)
	// 4. the mob turns, then walks north two tiles
	dir = WEST
	scene_log("mob turned")
	sleep(5)
	for(var/i in 1 to 2)
		step(src, NORTH)
		scene_log("step [x],[y]")
		sleep(5)
	scene_log("done")
	sleep(10)
	world.log << "# end"
	del(world)

// Network lane 2 (runtime/docs/net-threads.md "Mouse"): the world a bworld test clicks into. Every atom and the client
// log the mouse procs and links (Topic) they receive (src and arguments) to world.log, where the test reads them.
world
	name = "RustyDream Mouse Route Probe"
	maxx = 5
	maxy = 5
	maxz = 1
	view = 2
	turf = /turf/mr
	area = /area/mr
	mob = /mob/mr

	New()
		..()
		new /obj/mr/a(locate(2, 3, 1))
		new /obj/mr/b(locate(4, 3, 1))

client
	authenticate = 0
	Click(object, location, control, params)
		world.log << "CLIENT_CLICK|[describe_args(args)]"
		..()

proc/describe_args(list/L)
	var/out = ""
	for(var/i in 1 to L.len)
		var/v = L[i]
		var/t
		if(isnull(v))
			t = "null"
		else if(isnum(v))
			t = "num:[v]"
		else if(istext(v))
			t = "text:[v]"
		else
			t = "[v]"
		out += "[i]=[t];"
	return out

atom
	Click(location, control, params)
		world.log << "CLICK|src=[src]|usr=[usr]|[describe_args(args)]"
	DblClick(location, control, params)
		world.log << "DBLCLICK|src=[src]|[describe_args(args)]"
	MouseDown(location, control, params)
		world.log << "MOUSEDOWN|src=[src]|[describe_args(args)]"
	MouseUp(location, control, params)
		world.log << "MOUSEUP|src=[src]|[describe_args(args)]"
	MouseEntered(location, control, params)
		world.log << "ENTERED|src=[src]|[describe_args(args)]"
	MouseExited(location, control, params)
		world.log << "EXITED|src=[src]|[describe_args(args)]"
	MouseMove(location, control, params)
		world.log << "MOVE|src=[src]|[describe_args(args)]"
	Topic(href, href_list)
		world.log << "TOPIC|src=[src]|usr=[usr]|x=[href_list["x"]]"

turf/mr
	New()
		..()
		name = "turf [x],[y]"

area/mr
	name = "probe area"

obj/mr/a
	name = "obj A"
obj/mr/b
	name = "obj B"

mob/mr
	name = "client mob"
	Login()
		..()
		loc = locate(3, 3, 1)

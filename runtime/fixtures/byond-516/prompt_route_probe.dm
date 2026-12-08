// Network lane 2 (runtime/docs/net-threads.md "Prompts"): the world a bworld test answers prompts in. The mob asks an
// alert, a text input, a number input and a nullable input in turn and logs each answer to world.log.
world
	name = "RustyDream Prompt Route Probe"
	maxx = 3
	maxy = 3
	maxz = 1
	turf = /turf/pr
	mob = /mob/pr

client
	authenticate = 0

turf/pr

mob/pr
	Login()
		..()
		loc = locate(2, 2, 1)
		spawn(1)
			ask()

	proc/ask()
		var/a = alert(src, "Pick one", "Alert title", "Yes", "No")
		world.log << "ALERT|[a]"
		var/t = input(src, "Name?", "Text title", "fallback") as text
		world.log << "TEXT|[t]"
		var/n = input(src, "Number?", "Number title", 5) as num
		world.log << "NUM|[n + 1]"
		var/c = input(src, "Cancel me", "Null title") as null|text
		world.log << "NULL|[isnull(c)]"
		var/ch = input(src, "Pick a colour", "Choice title") in list("red", "blue")
		world.log << "CHOICE|[ch]"

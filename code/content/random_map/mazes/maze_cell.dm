GLOBAL_VAR_INIT(maze_cell_count, 0) //: num|null

/datum/maze_cell
	var/name as text|null
	var/uid as num|null
	var/x //: num|null
	var/y //: num|null
	var/ox //: num|null
	var/oy //: num|null

/datum/maze_cell/New(nx as num,ny as num,nox as num,noy as num)
	GLOB.maze_cell_count++
	uid = GLOB.maze_cell_count
	name = "cell #[uid]"
	x = nx
	y = ny
	ox = nox
	oy = noy

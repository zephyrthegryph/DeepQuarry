//	Observer Pattern Implementation: Moved
//		Registration type: /atom/movable
//
//		Raised when: An /atom/movable instance has moved using Move() or forceMove().
//
//		Arguments that the called proc should expect:
//			/atom/movable/moving_instance: The instance that moved
//			/atom/old_loc: The loc before the move.
//			/atom/new_loc: The loc after the move.

//Deprecated in favor of comsigs

/********************
* Movement Handling *
********************/
// Entered() typically lifts the moved event, but in the case of null-space we'll have to handle it.
/atom/movable/Move(atom/newloc, direct = 0 as num, movetime as num)
	var/old_loc = loc
	. = ..()
	if(. && !loc)
		PUBLISH(src, movable_attempted_move, old_loc = old_loc, new_loc = null)

/atom/movable/forceMove(atom/destination, direction as num, movetime as num) // pass movetime through
	var/old_loc = loc
	. = ..()
	if(. && !loc)
		PUBLISH(src, movable_attempted_move, old_loc = old_loc, new_loc = null)

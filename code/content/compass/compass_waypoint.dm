/datum/compass_waypoint
	var/name as text|null
	var/x as num|null
	var/y as num|null
	var/z as num|null
	var/color as text|null
	var/hidden = FALSE as num
	var/image/compass_overlay

/datum/compass_waypoint/proc/set_values(_name as text, _x as num, _y as num, _z as num, _color as text) as null
	name = _name
	x = _x
	y = _y
	z = _z
	color = _color
	compass_overlay = new /image/compass_marker
	image_anchor(compass_overlay, src)
	compass_overlay.maptext = "<center><font color = '[color]' size = '2px'>" + span_bold("|") + "\n[name]</font></center>"
	compass_overlay.filters = filter(type="drop_shadow", color = "[color]" + "aa", size = 2, offset = 1,x = 0, y = 0)
	compass_overlay.layer = LAYER_HUD_UNDER
	compass_overlay.plane = PLANE_PLAYER_HUD

/datum/compass_waypoint/proc/recalculate_heading(cx as num, cy as num) as null
	var/matrix/M = matrix()
	M.Translate(0, (name ? COMPASS_LABEL_OFFSET-4 : COMPASS_LABEL_OFFSET))
	M.Turn(ATAN2(cy-y, cx-x)+180)
	compass_overlay.transform = M


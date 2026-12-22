/proc/anim(turf/location as turf,target as mob|obj,a_icon /*: /file */,a_icon_state as text,flick_anim as text,sleeptime = 0 as num,direction as num) as null
//This proc throws up either an icon or an animation for a specified amount of time.
//The variables should be apparent enough.
	if(!location && target)
		location = get_turf(target)
	if(location && !target)
		target = location
	var/atom/movable/overlay/animation = new /atom/movable/overlay(location)
	if(direction)
		animation.set_dir(direction)
	animation.set_icon(a_icon)
	if(isatom(target))
		var/atom/A = target
		animation.set_layer(A.layer + 1)
	if(a_icon_state)
		animation.set_icon_state(a_icon_state)
	else
		animation.set_icon_state("blank")
		rel_set(animation, nameof(animation.master), target)
		flick(flick_anim, animation)
	animation.expire(max(sleeptime, 1.5 SECONDS))

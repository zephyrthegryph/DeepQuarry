/mob
	var/list/screens = null //: list(/atom/movable/screen)

/mob/proc/set_fullscreen(condition as num, screen_name as text, screen_type /*: path */, arg as num) as null
	condition ? overlay_fullscreen(screen_name, screen_type, arg) : clear_fullscreen(screen_name)

/mob/proc/overlay_fullscreen(category as text, type /*: path */, severity as num) as /atom/movable/screen/fullscreen
	var/atom/movable/screen/fullscreen/screen = LAZYACCESS(screens, category)
	if (!screen || screen.type != type)
		// needs to be recreated
		clear_fullscreen(category, FALSE)
		screen = new type()
		rel_add(src, nameof(screens), screen, category)
	else if ((!severity || severity == screen.severity) && (!client || screen.screen_loc != "CENTER-7,CENTER-7" || screen.view == client.view))
		// doesn't need to be updated
		return screen

	screen.set_icon_state("[initial(screen.icon_state)][severity]")
	screen.severity = severity
	if (client && screen.should_show_to(src))
		screen.update_for_view(client.view)
		client_screen_add(client, screen)

	return screen

/mob/proc/clear_fullscreen(category as text, animated = 10 as num) as null
	var/atom/movable/screen/fullscreen/screen = LAZYACCESS(screens, category)
	if(!screen)
		return

	own_take_member(src, nameof(screens), category)

	// A fade needs someone watching, and the watcher's screen list is what keeps the taken screen alive until the timer: its `with` is only a handle.
	if(animated && client)
		animate(screen, alpha = 0, time = animated)
		after(src, animated, PROC_REF(remove_faded_fullscreen), with = list(screen))
	else
		if(client)
			client_screen_remove(client, screen)
		spent(screen)

/mob/proc/clear_fullscreens() as null
	for(var/category in screens)
		clear_fullscreen(category)

/mob/proc/reload_fullscreen() as null
	if(client && stat != DEAD) //dead mob do not see any of the fullscreen overlays that he has.
		for(var/category in screens)
			client_screen_include(client, screens[category])

/atom/movable/screen/fullscreen
	icon = 'icons/mob/screen_full.dmi'
	icon_state = "default"
	screen_loc = "CENTER-7,CENTER-7"
	layer = FULLSCREEN_LAYER
	plane = PLANE_FULLSCREEN
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	var/view = 7 as num
	var/severity = 0 as num
	var/show_when_dead = FALSE as num

/atom/movable/screen/fullscreen/proc/update_for_view(client_view as num) as null
	if (screen_loc == "CENTER-7,CENTER-7" && view != client_view)
		var/list/actualview /*: list(num) */ = getviewsize(client_view)
		view = client_view
		transform = matrix(actualview[1]/15, 0, 0, 0, actualview[2]/15, 0)

/atom/movable/screen/fullscreen/proc/should_show_to(mob/mymob) as num
	if(!show_when_dead && mymob.stat == DEAD)
		return FALSE
	return TRUE

/atom/movable/screen/fullscreen/brute
	icon_state = "brutedamageoverlay"
	layer = DAMAGE_LAYER

/atom/movable/screen/fullscreen/oxy
	icon_state = "oxydamageoverlay"
	layer = DAMAGE_LAYER

/atom/movable/screen/fullscreen/crit
	icon_state = "passage"
	layer = CRIT_LAYER

/atom/movable/screen/fullscreen/blind
	icon_state = "blackimageoverlay"
	layer = BLIND_LAYER

/atom/movable/screen/fullscreen/impaired
	icon_state = "impairedoverlay"

/// The light tint of a lot of chem vapour on the breather's tile (code/content/mob/living/carbon/breathe.dm): a flat wash, coloured as the main reagent.
/atom/movable/screen/fullscreen/vapour
	icon = 'icons/mob/screen1.dmi'
	icon_state = "flash_static"
	alpha = 45
	layer = DAMAGE_LAYER
	screen_loc = "WEST,SOUTH to EAST,NORTH"

/atom/movable/screen/fullscreen/blurry
	icon = 'icons/mob/screen1.dmi'
	screen_loc = "WEST,SOUTH to EAST,NORTH"
	icon_state = "blurry"

/atom/movable/screen/fullscreen/flash
	icon = 'icons/mob/screen1.dmi'
	screen_loc = "WEST,SOUTH to EAST,NORTH"
	icon_state = "flash_static"

/atom/movable/screen/fullscreen/flash/noise
	icon_state = "noise"

/atom/movable/screen/fullscreen/high
	icon = 'icons/mob/screen1.dmi'
	screen_loc = "WEST,SOUTH to EAST,NORTH"
	icon_state = "druggy"

/atom/movable/screen/fullscreen/noise
	icon = 'icons/effects/static.dmi'
	icon_state = "1 light"
	screen_loc = ui_entire_screen
	layer = FULLSCREEN_LAYER

/atom/movable/screen/fullscreen/scanline
	icon = 'icons/effects/static.dmi'
	icon_state = "scanlines"
	screen_loc = ui_entire_screen
	alpha = 50
	layer = FULLSCREEN_LAYER

/atom/movable/screen/fullscreen/fishbed
	icon_state = "fishbed"

/atom/movable/screen/fullscreen/fear
	icon_state = "fear"

/atom/movable/screen/fullscreen/scrolls
	icon_state = "scrolls"
	show_when_dead = TRUE
	plane = PLANE_PLAYER_HUD_ABOVE

/atom/movable/screen/fullscreen/cinematic_backdrop
	icon = 'icons/hud/screen_gen.dmi'
	screen_loc = "WEST,SOUTH to EAST,NORTH"
	icon_state = "flash"
	plane = SPLASHSCREEN_PLANE
	layer = CINEMATIC_LAYER
	color = COLOR_BLACK
	show_when_dead = TRUE

/atom/movable/screen/fullscreen/lighting_backdrop
	icon = 'icons/mob/screen_gen.dmi'
	icon_state = "flash"
	transform = matrix(200, 0, 0, 0, 200, 0)
	plane = PLANE_LIGHTING
	blend_mode = BLEND_OVERLAY
	show_when_dead = TRUE

//Provides darkness to the back of the lighting plane
/atom/movable/screen/fullscreen/lighting_backdrop/lit
	invisibility = INVISIBILITY_LIGHTING
	layer = BACKGROUND_LAYER+21
	color = "#000"

//Provides whiteness in case you don't see lights so everything is still visible
/atom/movable/screen/fullscreen/lighting_backdrop/unlit
	layer = BACKGROUND_LAYER+20

/// A cleared fullscreen overlay leaves the screen once it has faded out.
/mob/proc/remove_faded_fullscreen(atom/movable/screen/fullscreen/screen) as null
	if(client)
		client_screen_remove(client, screen)
	lapsed(screen)

/mob/proc/hide_fullscreens() as null
	if(client)
		for(var/category in screens)
			client_screen_remove(client, screens[category])

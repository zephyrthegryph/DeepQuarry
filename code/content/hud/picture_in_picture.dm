/// Picture-in-picture window numbers: a window's skin name is "camera-" and its number.
SERIAL_DEF(pic_in_pic, 1, FALSE)

/atom/movable/screen/movable/pic_in_pic
	name = "Picture-in-picture"
	screen_loc = "CENTER"
	plane = PLANE_WORLD
	var/atom/center
	var/width = 0 as num
	var/height = 0 as num
	var/list/shown_to //: list(/client = num)
	/// The skin name of this window's popup ("camera-<number>"), set when its views are prepared.
	var/popup_name as text|null
	var/list/viewing_turfs //: list(/turf)
	var/atom/movable/screen/component_button/button_x
	var/atom/movable/screen/component_button/button_expand
	var/atom/movable/screen/component_button/button_shrink
	var/atom/movable/screen/component_button/button_pop
	var/atom/movable/screen/map_view_tg/popup_screen

	var/mutable_appearance/standard_background
	/// The scaled background drawn under the window (null while it has no size).
	var/mutable_appearance/background_overlay
	/// The move tab drawn above the window.
	var/mutable_appearance/move_tab_overlay

/// The window is its background and the move tab.
/atom/movable/screen/movable/pic_in_pic/draw(datum/look/look)
	..()
	look.overlay(background_overlay)
	look.overlay(move_tab_overlay)

CAPABILITIES(/atom/movable/screen/movable/pic_in_pic)
	ref_one(nameof(center))
	setup(PROC_REF(prepare_popup_views))
	owns_one(nameof(button_expand), /atom/movable/screen/component_button)
	owns_one(nameof(button_pop), /atom/movable/screen/component_button)
	owns_one(nameof(button_shrink), /atom/movable/screen/component_button)
	owns_one(nameof(button_x), /atom/movable/screen/component_button)
	owns_one(nameof(popup_screen), /atom/movable/screen/map_view_tg, starts = /atom/movable/screen/map_view_tg, starts_args = NO_LOC)

/atom/movable/screen/movable/pic_in_pic/proc/prepare_popup_views() as null
	popup_name = "camera-[next_serial(pic_in_pic)]"
	make_backgrounds()
	popup_screen.generate_view("[popup_name]_map")


// hides itself from every client it is shown to.
/atom/movable/screen/movable/pic_in_pic/on_destroy(force as num)
	for(var/C in shown_to)
		unshow_to(C)
	..()

/atom/movable/screen/movable/pic_in_pic/component_click(atom/movable/screen/component_button/component, params as text, mob/user)
	if(component == button_x)
		user?.client?.close_popup(popup_name)
		spent(src, user)
	else if(component == button_expand)
		set_view_size(width+1, height+1)
	else if(component == button_shrink)
		set_view_size(width-1, height-1)
	else if(component == button_pop)
		pop_to_screen(user)

/atom/movable/screen/movable/pic_in_pic/proc/make_backgrounds() as null
	standard_background = new /mutable_appearance()
	standard_background.icon = 'icons/hud/pic_in_pic.dmi'
	standard_background.icon_state = "background"
	standard_background.layer = DISPOSAL_LAYER
	standard_background.plane = PLATING_PLANE
	standard_background.appearance_flags = PIXEL_SCALE

/atom/movable/screen/movable/pic_in_pic/proc/add_buttons() as null
	var/matrix/M = matrix()
	M.Translate(0, (height + 0.25) * world.icon_size)
	set_move_tab_overlay(look_appearance('icons/hud/pic_in_pic.dmi', "move", plane = PLANE_PLAYER_HUD))
	move_tab_overlay.transform = M

	if(!button_x)
		rel_set(src, nameof(button_x), make(/atom/movable/screen/component_button, at = null, parent = src))
		var/mutable_appearance/MA = new /mutable_appearance()
		MA.name = "close"
		MA.icon = 'icons/hud/pic_in_pic.dmi'
		MA.icon_state = "x"
		MA.plane = PLANE_PLAYER_HUD
		button_x.appearance = MA
	M = matrix()
	M.Translate((max(4, width) - 0.75) * world.icon_size, (height + 0.25) * world.icon_size)
	button_x.transform = M
	vis_add(src, button_x)

	if(!button_expand)
		rel_set(src, nameof(button_expand), make(/atom/movable/screen/component_button, at = null, parent = src))
		var/mutable_appearance/MA = new /mutable_appearance()
		MA.name = "expand"
		MA.icon = 'icons/hud/pic_in_pic.dmi'
		MA.icon_state = "expand"
		MA.plane = PLANE_PLAYER_HUD
		button_expand.appearance = MA
	M = matrix()
	M.Translate(world.icon_size, (height + 0.25) * world.icon_size)
	button_expand.transform = M
	vis_add(src, button_expand)

	if(!button_shrink)
		rel_set(src, nameof(button_shrink), make(/atom/movable/screen/component_button, at = null, parent = src))
		var/mutable_appearance/MA = new /mutable_appearance()
		MA.name = "shrink"
		MA.icon = 'icons/hud/pic_in_pic.dmi'
		MA.icon_state = "shrink"
		MA.plane = PLANE_PLAYER_HUD
		button_shrink.appearance = MA
	M = matrix()
	M.Translate(2 * world.icon_size, (height + 0.25) * world.icon_size)
	button_shrink.transform = M
	vis_add(src, button_shrink)

	if(!button_pop)
		rel_set(src, nameof(button_pop), make(/atom/movable/screen/component_button, at = null, parent = src))
		var/mutable_appearance/MA = new /mutable_appearance()
		MA.name = "pop"
		MA.icon = 'icons/hud/pic_in_pic.dmi'
		MA.icon_state = "pop"
		MA.plane = PLANE_PLAYER_HUD
		button_pop.appearance = MA
	M = matrix()
	M.Translate((max(4, width) - 0.75) * ICON_SIZE_X, (height + 0.25) * ICON_SIZE_Y + 16)
	button_pop.transform = M
	vis_add(src, button_pop)

/atom/movable/screen/movable/pic_in_pic/proc/add_background() as null
	if((width > 0) && (height > 0))
		var/matrix/M = matrix()
		M.Scale(width + 0.5, height + 0.5)
		M.Translate((width-1)/2 * ICON_SIZE_X, (height-1)/2 * ICON_SIZE_Y)
		var/mutable_appearance/scaled_background = new(standard_background)
		scaled_background.transform = M
		set_background_overlay(scaled_background)

/atom/movable/screen/movable/pic_in_pic/proc/set_view_size(width as num, height as num, do_refresh = TRUE as num) as null
	width = CLAMP(width, 0, 10)
	height = CLAMP(height, 0, 10)
	src.width = width
	src.height = height

	y_off = (-height * ICON_SIZE_Y) - (ICON_SIZE_Y / 2)

	set_background_overlay(null)
	set_move_tab_overlay(null)
	add_background()
	add_buttons()
	if(do_refresh)
		refresh_view()

/atom/movable/screen/movable/pic_in_pic/proc/set_view_center(atom/target, do_refresh = TRUE as num) as null
	rel_set(src, nameof(center), target)
	if(do_refresh)
		refresh_view()

/atom/movable/screen/movable/pic_in_pic/proc/refresh_view() as null
	vis_remove(src, viewing_turfs)
	if(!width || !height)
		return
	viewing_turfs = get_visible_turfs()
	if(length(viewing_turfs)) vis_add(src, viewing_turfs)
	if(popup_screen)
		vis_clear(popup_screen)
		if(length(viewing_turfs)) vis_add(popup_screen, viewing_turfs)

/atom/movable/screen/movable/pic_in_pic/proc/get_visible_turfs() as /list /*returns: list(/turf)*/
	var/turf/T = get_turf(center())
	if(!T)
		return list()
	var/turf/lowerleft = locate(max(1, T.x - round(width/2)), max(1, T.y - round(height/2)), T.z)
	var/turf/upperright = locate(min(world.maxx, lowerleft.x + width - 1), min(world.maxy, lowerleft.y + height - 1), lowerleft.z)
	return block(lowerleft, upperright)

/atom/movable/screen/movable/pic_in_pic/proc/show_to(client/C) as null
	if(C)
		LAZYSET(shown_to, C, 1)
		C.screen += src

/atom/movable/screen/movable/pic_in_pic/proc/unshow_to(client/C) as null
	if(C)
		LAZYREMOVE(shown_to, C)
		C.screen -= src

/atom/movable/screen/movable/pic_in_pic/proc/pop_to_screen(mob/user) as null
	if(!user?.client)
		return
	if(user.client.screen_maps["[popup_name]_map"])
		return
	user.client.setup_popup(popup_name, width, height, 2, "1984")
	popup_screen.display_to(user)
	observe(user, /datum/notice/popup_cleared, src, then(PROC_REF(on_popup_clear)))

/atom/movable/screen/movable/pic_in_pic/proc/on_popup_clear(datum/notice/popup_cleared/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/mob/source = A.target
	if(A.window_id == popup_name)
		unobserve(source, /datum/notice/popup_cleared, src)
		popup_screen.hide_from(source)

/// The atom this view is centred on (a relation view: null once that is deleted).
/atom/movable/screen/movable/pic_in_pic/proc/center() as /atom
	return center


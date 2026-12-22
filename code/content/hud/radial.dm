#define NEXT_PAGE_ID "__next__"

/// Open prompt ring id -> its handle (a ring that was deleted without dismiss() resolves to null).
GLOBAL_LIST_EMPTY(radial_menus) //: list(text = null|num|text)

/atom/movable/screen/radial
	icon = 'icons/mob/radial.dmi'
	plane = PLANE_PLAYER_HUD_ABOVE
	vis_flags = VIS_INHERIT_PLANE
	var/click_on_hover = FALSE as num
	var/datum/radial_menu/parent

CAPABILITIES(/atom/movable/screen/radial)
	ref_one(nameof(parent))

/atom/movable/screen/radial/proc/set_parent(new_value /*: /datum */) as null
	rel_set(src, nameof(parent), new_value)

/atom/movable/screen/radial/slice
	icon_state = "radial_slice"
	var/choice //: text|null
	var/next_page = FALSE as num
	var/tooltips = FALSE as num
	/// The choice's picture (an icon_state, image or icon), drawn over the slice.
	var/choice_icon //: /image|/mutable_appearance|/icon|null

/// The slice shows the next-page arrow, or its choice's picture.
/atom/movable/screen/radial/slice/draw(datum/look/look)
	..()
	look.overlay("radial_next", when = next_page)
	look.overlay(choice_icon)

/atom/movable/screen/radial/slice/set_parent(new_value /*: /datum/radial_menu */)
	. = ..()
	if(parent())
		set_icon_state(parent().radial_slice_icon)

/// after() target: hovering clicks, once the entry animation has played.
/atom/movable/screen/radial/slice/proc/enable_hover_click() as null
	click_on_hover = TRUE

CAPABILITIES(/atom/movable/screen/radial/slice)
	hover(PROC_REF(hover_input))
	click_on(PROC_REF(click_input))

/// The native mouse-over's actor (hover(), code/engine/lifeforms/input.dm): the slice lights up, shows its name and, on a hover-click
/// menu, is chosen (its own native Click, still inside this mouse-over).
/atom/movable/screen/radial/slice/proc/hover_input(datum/act/input/A) as null
	var/mob/user = A.actor
	if(!A.entered)
		if(next_page || !parent())
			set_icon_state("radial_slice")
		else
			set_icon_state(parent().radial_slice_icon)
		if(tooltips)
			closeToolTip(user, src)
		return
	if(next_page || !parent())
		set_icon_state("radial_slice_focus")
	else
		set_icon_state("[parent().radial_slice_icon]_focus")
	if(tooltips)
		openToolTip(user, src, A.params, title = name)
	if(click_on_hover && !isnull(user) && !isnull(parent()))
		Click(A.native["location"], A.native["control"], A.params)

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm). Only the menu's own user chooses.
/atom/movable/screen/radial/slice/proc/click_input(datum/act/input/A) as num
	var/mob/user = A.actor
	if(user?.client == parent()?.current_user())
		if(next_page)
			parent().next_page()
		else
			parent().element_chosen(choice, user, A.params)
	return TRUE

/atom/movable/screen/radial/center
	name = "Close Menu"
	icon_state = "radial_center"

/// The centre lights up while the mouse is over it.
/atom/movable/screen/radial/center/proc/center_hovered(datum/act/input/A) as null
	set_icon_state(A.entered ? "radial_center_focus" : "radial_center")

/atom/movable/screen/radial/center/proc/center_clicked(datum/act/input/A) as null
	if(A.actor.client == parent().current_user())
		parent().close_menu()

/datum/radial_menu
	/// List of choice IDs
	var/list/choices //: list(null|text)

	/// choice_id -> icon
	var/list/choices_icons //: list(text = /mutable_appearance)

	/// choice_id -> choice
	var/list/choices_values //: list(text = text)

	/// choice_id -> /datum/radial_menu_choice
	var/list/choice_datums //: list(text = /image)

	var/list/page_data /* list of choices per page */ //: list(list(text|null)|null)

	var/selected_choice //: num|text|path|null
	var/list/atom/movable/screen/elements
	var/atom/movable/screen/radial/center/close_button
	var/client/current_user
	var/atom/anchor
	var/image/menu_holder
	var/finished = FALSE as num

	var/radius = 32 as num
	var/starting_angle = 0 as num
	var/ending_angle = 360 as num
	var/zone = 360 as num
	var/min_angle = 45 as num //Defaults are setup for this value, if you want to make the menu more dense these will need changes.
	var/max_elements as num|null
	var/pages = 1 as num
	var/current_page = 1 as num

	var/hudfix_method = TRUE as num //TRUE to change anchor to user, FALSE to shift by py_shift
	var/py_shift = 0 as num
	var/entry_animation = TRUE as num

	///A replacement icon state for the generic radial slice bg icon. Doesn't affect the next page nor the center buttons
	var/radial_slice_icon as text|null

CAPABILITIES(/datum/radial_menu)
	ref_one(nameof(anchor))
	owns_one(nameof(close_button), /atom/movable/screen/radial/center)
	owns_many(nameof(elements), /atom/movable/screen)
	ref_one(nameof(current_user))

//If we swap to vis_contens inventory these will need a redo
/datum/radial_menu/proc/check_screen_border(mob/user) as null
	var/atom/movable/AM = anchor()
	if(!istype(AM) || !AM.screen_loc)
		return
	if(AM in user.client.screen)
		if(hudfix_method)
			rel_set(src, nameof(anchor), user)
		else
			py_shift = 32
			restrict_to_dir(NORTH) //I was going to parse screen loc here but that's more effort than it's worth.
	else if(hudfix_method && AM.loc)
		rel_set(src, nameof(anchor), get_atom_on_turf(anchor()))

//Sets defaults
//These assume 45 deg min_angle
/datum/radial_menu/proc/restrict_to_dir(dir as num) as null
	switch(dir)
		if(NORTH)
			starting_angle = 270
			ending_angle = 135
		if(SOUTH)
			starting_angle = 90
			ending_angle = 315
		if(EAST)
			starting_angle = 0
			ending_angle = 225
		if(WEST)
			starting_angle = 180
			ending_angle = 45

/datum/radial_menu/proc/setup_menu(use_tooltips as num, set_page = 1 as num, click_on_hover = FALSE as num) as null
	if(ending_angle > starting_angle)
		zone = ending_angle - starting_angle
	else
		zone = 360 - starting_angle + ending_angle

	max_elements = round(zone / min_angle)
	var/paged = max_elements < length(choices)
	if(length(elements) < max_elements)
		var/elements_to_add = max_elements - length(elements)
		for(var/i in 1 to elements_to_add) //Create all elements
			var/atom/movable/screen/radial/slice/new_element = new /atom/movable/screen/radial/slice
			new_element.tooltips = use_tooltips
			new_element.set_parent(src)
			rel_add(src, nameof(elements), new_element)

	var/page = 1
	page_data = list(null)
	var/list/current = list()
	var/list/choices_left = LAZYCOPY(choices)
	while(choices_left.len)
		if(current.len == max_elements)
			LAZYSET(page_data, page, current)
			page++
			LAZYINITLIST(page_data); page_data.len++
			current = list()
		if(paged && current.len == max_elements - 1)
			current += NEXT_PAGE_ID
			continue
		else
			current += popleft(choices_left)
	if(paged && current.len < max_elements)
		current += NEXT_PAGE_ID

	LAZYSET(page_data, page, current)
	pages = page
	set_current_page(clamp(set_page, 1, pages))
	update_screen_objects(entry_animation, click_on_hover)

/datum/radial_menu/proc/update_screen_objects(anim = FALSE as num, click_on_hover = FALSE as num) as null
	var/list/page_choices /*: list(null|text) */ = LAZYACCESS(page_data, current_page)
	var/angle_per_element = round(zone / page_choices.len)
	for(var/i in 1 to length(elements))
		var/atom/movable/screen/radial/element = LAZYACCESS(elements, i)
		var/angle = WRAP(starting_angle + (i - 1) * angle_per_element,0,360)
		if(i > page_choices.len)
			HideElement(element)
			element.click_on_hover = FALSE
		else
			SetElement(element,page_choices[i],angle,anim = anim,anim_order = i)
			// Only activate click on hover after the animation plays
			if (!click_on_hover)
				continue
			if (anim)
				after(element, i * 0.5, TYPE_PROC_REF(/atom/movable/screen/radial/slice, enable_hover_click))
			else
				element.click_on_hover = TRUE

/datum/radial_menu/proc/HideElement(atom/movable/screen/radial/slice/E) as null
	E.set_choice_icon(null)
	vis_clear(E)
	E.set_alpha(0)
	E.name = "None"
	E.maptext = null
	E.mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	E.choice = null
	E.set_next_page(FALSE)

/datum/radial_menu/proc/SetElement(atom/movable/screen/radial/slice/E,choice_id,angle as num,anim as num,anim_order as num) as null
	//Position
	var/py = round(cos(angle) * radius) + py_shift
	var/px = round(sin(angle) * radius)
	if(anim)
		var/timing = anim_order * 0.5
		var/matrix/starting = matrix()
		starting.Scale(0.1,0.1)
		E.transform = starting
		var/matrix/TM = matrix()
		animate(E,pixel_x = px,pixel_y = py, transform = TM, time = timing)
	else
		E.set_pixel_y(py)
		E.set_pixel_x(px)

	//Visuals
	E.set_alpha(255)
	E.mouse_opacity = MOUSE_OPACITY_ICON
	E.set_choice_icon(null)
	vis_clear(E)
	if(choice_id == NEXT_PAGE_ID)
		E.name = "Next Page"
		E.set_next_page(TRUE)
		E.set_icon_state("radial_slice") // Resets the bg icon state to the default for next page buttons.
	else
		//This isn't granted to exist, so use the ?. operator for conditionals that use it.
		var/datum/radial_menu_choice/choice_datum = LAZYACCESS(choice_datums, choice_id)
		if(choice_datum?.name)
			E.name = choice_datum.name
		else if(istext(LAZYACCESS(choices_values, choice_id)))
			E.name = LAZYACCESS(choices_values, choice_id)
		else if(ispath(LAZYACCESS(choices_values, choice_id),/atom))
			var/atom/A = LAZYACCESS(choices_values, choice_id)
			E.name = initial(A.name)
		else
			var/atom/movable/AM = LAZYACCESS(choices_values, choice_id) //Movables only
			E.name = AM.name
		E.choice = choice_id
		E.maptext = null
		E.set_next_page(FALSE)
		E.set_choice_icon(LAZYACCESS(choices_icons, choice_id))
		if (choice_datum?.info)
			var/obj/effect/abstract/info/info_button = new(E, choice_datum.info)
			info_button.set_plane(PLANE_PLAYER_HUD_ABOVE)
			info_button.set_layer(RADIAL_CONTENT_LAYER)
			vis_add(E, info_button)

/datum/radial_menu/New()
	rel_set(src, nameof(close_button), new /atom/movable/screen/radial/center)
	close_button.set_parent(src)

/datum/radial_menu/proc/Reset() as null
	LAZYCLEARLIST(choices)
	LAZYCLEARLIST(choices_icons)
	LAZYCLEARLIST(choices_values)
	LAZYCLEARLIST(choice_datums)
	set_current_page(1)

/datum/radial_menu/proc/element_chosen(choice_id,mob/user) as null
	selected_choice = LAZYACCESS(choices_values, choice_id)

/datum/radial_menu/proc/get_next_id() as text
	return "c_[length(choices)]"

/datum/radial_menu/proc/set_choices(list/new_choices /*: list(text = /image) */, use_tooltips as num, click_on_hover = FALSE as num, set_page = 1 as num) as null
	if(length(choices))
		Reset()
	for(var/E in new_choices)
		var/id = get_next_id()
		LAZYADD(choices, id)
		LAZYSET(choices_values, id, E)
		if(new_choices[E])
			var/I = extract_image(new_choices[E])
			if(I)
				LAZYSET(choices_icons, id, I)

			if (istype(new_choices[E], /datum/radial_menu_choice))
				LAZYSET(choice_datums, id, new_choices[E])
	tracked_changed(src, nameof(choices))
	setup_menu(use_tooltips, set_page, click_on_hover)

/datum/radial_menu/proc/extract_image(to_extract_from /*: /datum/radial_menu_choice */) as /mutable_appearance
	if (istype(to_extract_from, /datum/radial_menu_choice))
		var/datum/radial_menu_choice/choice = to_extract_from
		to_extract_from = choice.image

	var/mutable_appearance/MA = new /mutable_appearance(to_extract_from)
	if(MA)
		MA.plane = PLANE_PLAYER_HUD_ABOVE
		MA.layer = RADIAL_CONTENT_LAYER
		MA.appearance_flags |= RESET_TRANSFORM
	return MA

/datum/radial_menu/proc/next_page() as null
	if(pages > 1)
		set_current_page(WRAP(current_page + 1,1,pages+1))
		update_screen_objects()

/// Builds the blank image the ring hangs on, with every slice and the centre button in its vis_contents. Returns the number of things it shows
/// (a ring that shows none is invisible to the client), 0 when there is no anchor.
/datum/radial_menu/proc/build_holder(offset_x = 0 as num, offset_y = 0 as num) as num
	if(!anchor())
		return 0
	menu_holder = image(icon='icons/effects/effects.dmi',loc=anchor(),icon_state="nothing", layer = RADIAL_BACKGROUND_LAYER, pixel_x = offset_x, pixel_y = offset_y)
	menu_holder.plane = PLANE_PLAYER_HUD_ABOVE
	menu_holder.appearance_flags |= KEEP_APART|RESET_ALPHA|RESET_COLOR|RESET_TRANSFORM
	return vis_image_add(menu_holder, elements + close_button)

/// Shows the ring to `M`. Returns TRUE when the client was given the ring; a ring that could not be shown says why in the world log.
/datum/radial_menu/proc/show_to(mob/M, offset_x = 0 as num, offset_y = 0 as num) as num
	if(current_user())
		hide()
	if(!M.client || !anchor())
		log_world("RADIAL: not shown to [key_name(M)]: [M.client ? "no anchor" : "no client"]")
		unshown(M)
		return FALSE
	rel_set(src, nameof(current_user), M.client)
	var/expected = length(elements) + 1
	var/shown = build_holder(offset_x, offset_y)
	if(shown < expected)
		log_world("RADIAL: not shown to [key_name(M)]: its image holds [shown] of [expected] parts")
		unshown(M)
		return FALSE
	current_user().images += menu_holder
	log_world("RADIAL: shown to [key_name(M)] on [anchor()]: [shown] parts, [length(choices)] choices")
	return TRUE

/// A ring nobody can see must not leave its question waiting: the player is told and the ring closes (a prompt ring cancels its question) on the next tick.
/datum/radial_menu/proc/unshown(mob/M) as null
	if(M?.client)
		to_chat(M, span_warning("The menu could not be shown."))
	after(src, 1 TICK, TYPE_PROC_REF(/datum/radial_menu, close_menu), key = "radial_unshown")

/datum/radial_menu/proc/hide() as null
	if(current_user())
		current_user().images -= menu_holder

/// The centre button: close without a choice.
/datum/radial_menu/proc/close_menu() as null
	finished = TRUE

/// Phase 1: take the menu off the user's screen while its holder image (owned) still exists.
/datum/radial_menu/lifecycle_unbind()
	hide()

// a menu drops its choice lists, whose keys are the offered atoms.
/datum/radial_menu/on_destroy(force as num)
	Reset()
	..()

/// The menu's slices, centre button, holder image and check callback are its own.


/// Can be provided to choices in radial menus if you want to provide more information
/datum/radial_menu_choice
	/// Required -- what to display for this button
	var/image //: /image|/icon|/mutable_appearance|null

	/// If provided, this will be the name the radial slice hud button. This has priority over everything else.
	var/name //: text|null

	/// If provided, will display an info button that will put this text in your chat
	var/info //: text|null


#undef NEXT_PAGE_ID

/// The radial menu this element belongs to (a relation view: null once that is deleted).
/atom/movable/screen/radial/proc/parent() as /datum/radial_menu
	return parent

/// The client the menu is shown to (a relation view: null once that is deleted).
/datum/radial_menu/proc/current_user() as /client
	return current_user

/// The atom the menu is anchored to (a relation view: null once that is deleted).
/datum/radial_menu/proc/anchor() as /atom
	return anchor

CAPABILITIES(/atom/movable/screen/radial/center)
	hover(PROC_REF(center_hovered))
	click_on(PROC_REF(center_clicked))

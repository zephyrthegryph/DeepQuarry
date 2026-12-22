/atom/movable/screen/popup
	name = "popup"
	desc = "NOTICE ME!"

	icon = 'icons/mob/screen1_popups.dmi'
	plane = PLANE_PLAYER_HUD_ABOVE
	layer = INFINITY

	var/close_button_x_start as num|null
	var/close_button_x_end as num|null
	var/close_button_y_start as num|null
	var/close_button_y_end as num|null

	var/client/holder

/// The close button closes the popup; anywhere else on it is its own action.
/atom/movable/screen/popup/proc/popup_clicked(datum/act/input/A) as num
	var/list/PL /*: list(text = text) */ = params2list(A.params)
	var/icon_x = text2num(PL["icon-x"])
	var/icon_y = text2num(PL["icon-y"])
	if(check_click_spot(icon_x, icon_y))
		close_popup()
	else
		popup_action()
	return TRUE

/atom/movable/screen/popup/proc/popup_action() as null
	return

/atom/movable/screen/popup/proc/close_popup() as null
	holder()?.screen -= src
	consume(src)

/atom/movable/screen/popup/proc/check_click_spot(click_x as num, click_y as num) as num
	if((click_x <= close_button_x_end) && (click_x >= close_button_x_start))
		if((click_y <= close_button_y_end) && (click_y >= close_button_y_start))
			return TRUE
	return FALSE

/atom/movable/screen/popup/proc/get_random_screen_location() as text
	var/loc_x = rand(1,11)
	var/loc_x_offset = rand(0,16)
	var/loc_y = rand(1,12)
	var/loc_y_offset = rand(0,16)
	return "[loc_x]:[loc_x_offset],[loc_y]:[loc_y_offset]"

/client/proc/create_fake_ad_popup(popup_type /*: path */) as null
	if(!src)
		return
	var/atom/movable/screen/popup/ad = new popup_type()
	ad.screen_loc = ad.get_random_screen_location()
	src.screen |= ad
	rel_set(ad, nameof(ad.holder), src)

/client/proc/create_fake_ad_popup_multiple(popup_type /*: path */, popup_amount as num) as null
	if(!src)
		return
	for(var/i = 0, i < popup_amount, i++)
		create_fake_ad_popup(popup_type)

/atom/movable/screen/popup/default
	name = "CLICK ME"

	icon_state = "popup1"

	close_button_x_start = 118
	close_button_x_end = 126
	close_button_y_start = 86
	close_button_y_end = 94

CAPABILITIES(/atom/movable/screen/popup/default)
	rolls(nameof(icon_state), PROC_REF(roll_icon_state))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/atom/movable/screen/popup/default/proc/roll_icon_state(datum/roller/R) as text
	return "popup[R.number(1, 10)]"

/// The client this popup is shown to (a relation view: null once that is deleted).
/atom/movable/screen/popup/proc/holder() as /client
	return holder

CAPABILITIES(/atom/movable/screen/popup)
	ref_one(nameof(holder))
	click_on(PROC_REF(popup_clicked))

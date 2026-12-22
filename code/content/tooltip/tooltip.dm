// Tooltip system rewritten to TGUI.
//
// The legacy version loaded tooltip.html + jQuery into the hidden
// `mainwindow.tooltip` BROWSER skin element, then drove it via
// `output("...", "mainwindow.tooltip:tooltip.update")` JS-interop
// calls. The HTML/JS measured the actual map pixel size via
// `winget(mapwindow.map, size,view-size)` and absolute-positioned
// itself via `winset` calls.
//
// We host the mapwindow.tooltip skin element as a /datum/tgui_window.
// Tooltip.tsx queries the map size with Byond.winget, runs the positioning math,
// measures the rendered tooltip box, then winsets the BROWSER element to the
// box's exact size + the cursor position and shows it. Sizing the element to the
// box (rather than leaving a map-covering overlay) is what keeps the rest of the
// map clickable: a BROWSER covering the map eats all mouse input regardless of
// CSS pointer-events. DM here only pushes the content/data and toggles hide;
// React owns is-visible (it shows the element after sizing it).

/// Is a show that began at `epoch` out of date, the tooltip having been closed since the mouse entered? (null: a show that did not wait.)
/proc/tooltip_show_stale(datum/tooltip/T, epoch as num) as num
	return !isnull(epoch) && epoch != T.epoch

/// `user`'s client's tooltip, made on first need (not at login: the window it opens is nothing the first frame needs, JOIN_TIMING_LOGIN). Null without a client.
/proc/tooltip_of(mob/user) as /datum/tooltip
	if(!istype(user) || !user.client)
		return null
	if(!user.client.tooltips)
		rel_set(user.client, nameof(user.client.tooltips), new /datum/tooltip(user.client))
	return user.client.tooltips

/datum/tooltip
	var/tmp/client/owner
	var/control = "mapwindow.tooltip" as text
	var/showing = 0 as num
	var/queueHide = 0 as num
	var/tmp/atom/last_target
	var/tmp/atom/pointer_target
	var/tmp/pointer_params = "" as text
	var/tmp/pointer_known = FALSE as num
	var/datum/tgui_window/tooltip_window
	// State that gets pushed to the React side. When `_visible` is
	// FALSE the React component renders nothing; otherwise it
	// reads these fields, runs the positioning math via Byond.winget,
	// and renders an absolute-positioned tooltip <div>.
	var/_visible = FALSE as num
	var/_title = "" as text
	var/_theme = "" as text
	var/_cursor_params = "" as text
	var/_screen_loc = "" as text
	var/_view_w = 0 as num
	var/_view_h = 0 as num
	// Monotonically identifies a hover. It prevents a queued MouseExited from an
	// older atom from hiding a newer tooltip that reused the same browser.
	var/_revision = 0 as num
	/// Counts every close. A show that waited (an item's delayed one) carries the count it saw when the mouse entered and is refused if a close has
	/// happened since: an exit that beats its show leaves it hidden.
	var/epoch = 0 as num

CAPABILITIES(/datum/tooltip)
	op("dismiss", ui_act("dismiss", arg("revision", int())), then(PROC_REF(ui_act_dismiss)))
	owns_one(nameof(tooltip_window), /datum/tgui_window)
	interface("Tooltip", state = nameof(GLOB.tgui_always_state), pinned = TRUE)
	ui_shape(visible = num(), control = schema_text(), title = schema_text(), theme = schema_text(), cursor_params = schema_text(), screen_loc = schema_text(), view_w = num(), view_h = num(), revision = num(), tile_size = any)
	ref_one(nameof(last_target))
	ref_one(nameof(pointer_target))

/datum/tooltip/New(client/C)
	if(!C)
		return
	owner = C // a client, not a datum: plain (the client owns us as its tooltips)
	rel_set(src, nameof(tooltip_window), new /datum/tgui_window(C, control))
	// The tgui ui is opened lazily in show(), bound to the CURRENT mob. Opening it
	// here (at login) binds it to the lobby new_player mob, which is deleted on
	// spawn — after which update_uis() pushes to a dead user and the frontend
	// never refreshes (it stays on its initial visible=FALSE/empty data).
	..()

// Our tooltip window (owned) is closed client-side whenever it leaves us: replaced, or disposed
// of with us in teardown.
/datum/tooltip/on_owned_release(var_name as text, datum/child)
	if(var_name == "tooltip_window")
		var/datum/tgui_window/window = child
		window.close()
	return ..()

/// /datum/tooltip's window data.
/datum/tooltip/ui_data(datum/act/eval/A)
	return list(
		"visible" = _visible,
		"control" = control,
		"title" = _title,
		"theme" = _theme,
		"cursor_params" = _cursor_params,
		"screen_loc" = _screen_loc,
		"view_w" = _view_w,
		"view_h" = _view_h,
		"revision" = _revision,
		// Native BYOND tile size; the legacy JS hard-coded 32 unless
		// world.icon_size was overridden, so we ship it directly.
		"tile_size" = isnum(world.icon_size) ? world.icon_size : 32,
	)

/// Renders in the client's persistent tooltip browser element.
/datum/tooltip/ui_window(mob/user)
	return tooltip_window

/client/input_cursor(atom/target, params as text, leaving = FALSE as num)
	if(!tooltips && !leaving && isitem(target))
		tooltip_of(mob)
	tooltips?.follow_pointer(target, params, leaving)

/// Keep the latest sample even during ITEM_TOOLTIP_DELAY. Discard a late exit
/// for an earlier target, and invalidate its delayed show before inbox processing.
/datum/tooltip/proc/follow_pointer(atom/target, params as text, leaving as num) as null
	if(leaving && pointer_known && target != pointer_target)
		return
	pointer_known = TRUE
	if(leaving)
		target = null
	if(pointer_target != target)
		rel_set(src, nameof(pointer_target), target)
		if(last_target() && last_target() != target)
			hide()
		else
			epoch++
	pointer_params = params || ""
	if(_visible && target && last_target() == target && params && params != _cursor_params)
		set__cursor_params(params)
		SStgui.update_uis(src)

/datum/tooltip/proc/show(atom/movable/thing, params = null as text, title = null as text, content = null as text, theme = "default" as text, special = "none" as text) as num
	if(pointer_known && pointer_target != thing)
		return FALSE
	if(pointer_params)
		params = pointer_params
	if(!thing || !params || (!title && !content) || !owner())
		return FALSE
	if(!isnum(world.icon_size))
		return FALSE

	if(!isnull(last_target()))
		unobserve(last_target(), /datum/notice/qdeleting, src)
		unobserve(last_target(), /datum/notice/moved, src)
	observe(thing, /datum/notice/qdeleting, src, then(PROC_REF(on_target_qdel)))
	observe(thing, /datum/notice/moved, src, then(PROC_REF(on_target_moved)))
	rel_set(src, nameof(last_target), thing)
	set__revision(_revision + 1)
	queueHide = FALSE

	showing = 1
	log_input("Tooltip: shown for [key_name(owner())] on [thing] ([thing.type]), revision [_revision].")

	if(title && content)
		title = "<h1>[title]</h1>"
		content = "<p>[content]</p>"
	else if(title && !content)
		title = "<p>[title]</p>"
	else if(!title && content)
		content = "<p>[content]</p>"
	title = strip_improper(title)

	var/view_size = getviewsize(owner().view)
	set__visible(TRUE)
	set__title("[title][content]")
	set__theme(theme)
	set__cursor_params("[params]")
	set__screen_loc("[thing.screen_loc]")
	set__view_w(num_or_null(view_size[1]))
	set__view_h(num_or_null(view_size[2]))

	// Ensure a ui bound to the CURRENT mob. try_update_ui() finds + refreshes an
	// existing one; if the mob changed (lobby -> spawned) there's none for the new
	// user, so we open a fresh ui on the persistent window. This pushes the new
	// data to React (and mounts it on first hover). Tooltip.tsx measures the box,
	// sizes the element to it at the cursor, and shows it — DM never winsets
	// is-visible here, so the element only ever appears already positioned.
	tgui_interact(owner().mob)

	showing = 0
	if(queueHide)
		hide()
	return TRUE

/datum/tooltip/proc/hide(atom/expected_target) as num
	// A previous target's exit can arrive after the next enter. General
	// dismissal (press, movement, disconnect) still hides unconditionally.
	if(expected_target && last_target() && last_target() != expected_target)
		return FALSE
	var/hide_revision = _revision
	epoch++
	if(owner())
		log_input("Tooltip: hidden for [key_name(owner())] (revision [_revision], was [_visible ? "shown" : "hidden"][expected_target ? ", closed by [expected_target]" : ""]).")
	// Hide the native control synchronously. Waiting for a TGUI update here can
	// leave the old tooltip painted indefinitely when MouseExited is the last
	// mouse event received.
	if(owner())
		winset(owner(), control, "is-visible=false")
	// A previously-started Byond.winget() can finish after the immediate winset
	// and briefly show the browser again. Reassert hidden after that async turn,
	// but only if no newer hover has superseded this revision.
	after(src, 0.1 SECONDS, PROC_REF(ensure_hidden), with = list(hide_revision))
	queueHide = showing ? TRUE : FALSE
	if(queueHide)
		after(src, 0.1 SECONDS, PROC_REF(do_hide), with = list(hide_revision))
	else
		do_hide(hide_revision)
	return TRUE

/datum/tooltip/proc/on_target_qdel(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	hide()
	rel_clear(src, nameof(last_target))

/// The hovered atom moved: the popup was placed at the cursor beside where it was, so it closes.
/datum/tooltip/proc/on_target_moved(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	hide()

/// The client's view changed (its eye, its mob): the cursor's tile is no longer the one the popup was placed for.
/client/proc/hide_tooltip() as null
	if(tooltips)
		tooltips.hide()

/datum/tooltip/proc/do_hide(hide_revision as num) as null
	if(hide_revision != _revision)
		queueHide = FALSE
		return
	queueHide = FALSE
	if(!owner())
		return
	if(last_target())
		unobserve(last_target(), /datum/notice/qdeleting, src)
		unobserve(last_target(), /datum/notice/moved, src)
	rel_clear(src, nameof(last_target))
	set__visible(FALSE)
	SStgui.update_uis(src)

/datum/tooltip/proc/ensure_hidden(hide_revision) as null
	if(hide_revision != _revision || _visible)
		return
	if(owner())
		winset(owner(), control, "is-visible=false")

/datum/tooltip/proc/ui_act_dismiss(datum/act/op/A, revision as num) as num
	if(revision == _revision)
		hide()
	return OP_OK

//Open a tooltip for user, at a location based on params
//Theme is a CSS class in Tooltip.tsx, by default this wrapper chooses a CSS class based on the user's UI_style (Midnight, Plasmafire, Retro, etc)
//Includes sanity checks
/// `epoch` is the client's tooltip_epoch when the mouse entered, for a show that waited: refused when the tooltip was closed since.
/proc/openToolTip(mob/user = null, atom/movable/tip_src = null, params = null as text, title = "" as text, content = "" as text, theme = "" as text, epoch = null as num) as null
	var/datum/tooltip/T = tooltip_of(user)
	if(!T)
		return
	if(tooltip_show_stale(T, epoch))
		log_input("Tooltip: a delayed show for [key_name(user)] on [tip_src] was dropped: the tooltip was closed since the mouse entered.")
		return
	var/ui_style = GLOB.all_tooltip_styles[1]
	if(!theme && ui_style)
		theme = lowertext(ui_style)
	if(!theme)
		theme = "midnight"
	T.show(tip_src, params, title, content, theme)

//Arbitrarily close a user's tooltip
//Includes sanity checks.
/proc/closeToolTip(mob/user, atom/tip_src) as null
	tooltip_of(user)?.hide(tip_src)


/// The last_target this refers to (a relation view: null once that is deleted).
/datum/tooltip/proc/last_target() as /atom
	return last_target

/// The client this tooltip belongs to.
/datum/tooltip/proc/owner() as /client
	return owner

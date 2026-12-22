/// Managed browser window numbers (a window's id is its base id and this number).
SERIAL_DEF(managed_browser, 0, FALSE)

// This holds information on managing a /datum/browser object.
// Managing can include things like persisting the state of specific information inside of this object, receiving Topic() calls, or deleting itself when the window is closed.
// This is useful for browser windows to be able to stand 'on their own' instead of being tied to something in the game world, like an object or mob.
/datum/managed_browser
	var/client/my_client
	var/browser_id = null as text|null
	var/base_browser_id = null as text|null

	var/title = null as text|null
	var/size_x = 200 as num
	var/size_y = 400 as num

	var/display_when_created = TRUE as num

/datum/managed_browser/New(client/new_client)
	if(!new_client)
		stack_trace("Managed browser object was not given a client.")
		return
	if(!base_browser_id)
		stack_trace("Managed browser object does not have a base browser id defined in its type.")
		return

	rel_set(src, nameof(my_client), new_client)
	browser_id = "[base_browser_id]-[next_serial(managed_browser)]"

	if(display_when_created)
		display()

// Override if you want to have the browser title change conditionally.
// Otherwise it's easier to just change the title variable directly.
/datum/managed_browser/proc/get_title() as text
	return title

// Override to display the html information.
// It is suggested to build it with a list, and use list.Join() at the end.
// This helps prevent excessive concatination, which helps preserves BYOND's string tree from becoming a laggy mess.
/datum/managed_browser/proc/get_html() as text
	return

/datum/managed_browser/proc/display() as null
	interact(get_html(), get_title(), my_client())

// base /datum/managed_browser renders via the structured
// AdminReport panel with host topic-forwarding. Subclasses (feedback_viewer
// etc.) keep working without their own overrides since the override chain
// only sets html/title and our interact does the wiring.
/datum/managed_browser/proc/interact(html as text, title as text, client/C) as null
	if(C?.mob)
		admin_report_html(C.mob, title, html, src)

/// The client this browser is shown to (a relation view).
/datum/managed_browser/proc/my_client() as /client
	return my_client

CAPABILITIES(/datum/managed_browser)
	ref_one(nameof(my_client))

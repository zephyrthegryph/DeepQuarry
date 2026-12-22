// Forwarded byond:// link dispatch — used by structured TGUI panels
// (AdminReport, PermissionsPanel, ViewVariables, etc.) to route the
// `forward_topic` act produced by HtmlRenderer to the appropriate
// Topic handler, mirroring what `world.Topic` / `client.Topic` would
// do for the same href in the legacy browser.
//
// Lifted out of the deleted admin_log_viewer.dm so the deprecated
// catchall could go away while every structured panel that still
// renders some HTML body keeps working.

/proc/dispatch_forwarded_topic(mob/user, datum/host, href_str as text) as null
	if(!length(href_str))
		return
	var/list/href_list /*: list(text = text) */ = params2list(href_str)
	// ALLOW(sys_topic_raw_dispatch): routes forwarded links by _src_ exactly as client/Topic does, then hands them to the dispatcher.
	switch(href_list["_src_"])
		if("holder")
			var/datum/admins/holder = admin_holder_of(user?.client)
			if(holder)
				holder.Topic(href_str, href_list)
			return
		if("usr")
			if(user)
				user.Topic(href_str, href_list)
			return
		if("vars")
			if(user?.client)
				user.client.vv_topic(href_list)
			return
	if(host)
		host.Topic(href_str, href_list)

/mob/new_player/Logout()
	set_ready(0)

	registry_leave(REGISTRY_NEW_PLAYERS, src)
	disable_lobby_browser()

	..()

	//if(created_for)
		//del_mannequin(created_for) No need to delete this, honestly. It saves up hardly any memory in the long run and fucks the GC in the short run.

	if(!spawning)//Here so that if they are spawning and log out, the other procs can play out and they will have a mob to come back to.
		bind_player(src, null)//We null their key before deleting the mob, so they are properly kicked out.
		spent(mind) // mind is a relation view: the framework clears it as the mind dies
		spent(src)
	return

/mob/new_player/proc/disable_lobby_browser()
	if(lobby_window)
		// Dispose the embedded subscriptions before the browser is reused
		// by another body. Iterate a copy because close can release the id.
		var/client/owner = lobby_window.client()
		for(var/wid in owner?.session?.tgui_windows?.Copy())
			var/datum/tgui_window/column_part/part = owner.session.tgui_windows[wid]
			if(istype(part) && part.kind == COLUMN_PART_LOBBY && part.host() == lobby_window)
				part.locked_by()?.close(FALSE)
		lobby_window.unsubscribe(src)
		lobby_window.close()
		rel_clear(src, nameof(lobby_window))
	var/client/exiting_client = persistent_client.client()
	if(exiting_client)
		winset(exiting_client, SKIN_LOBBY_BROWSER, "is-disabled=true;is-visible=false")

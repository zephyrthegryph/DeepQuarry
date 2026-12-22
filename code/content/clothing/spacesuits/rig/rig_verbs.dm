// Interface for humans: the hardsuit's window (rig_tgui.dm) holds its controls (each piece, the seals, every module's select, engage and
// toggle, Deploy all); its action button opens it.

// So the UI button clicks come here
/obj/item/rig/ui_action_click(mob/user, actiontype /*: path */)
	if(user == wearer() && (wearer().get_equipped_item(SLOT_ID_BACK) == src || wearer().get_equipped_item(SLOT_ID_BELT) == src))
		tgui_interact(user)

/// The Hardware section's "Deploy all" button: every piece the suit has goes onto the wearer.
/obj/item/rig/proc/ui_act_deploy_suit(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(!check_suit_access(user))
		return FALSE
	if(!check_power_cost(user))
		return FALSE
	log_input("Hardsuit: [key_name(user)] deployed [src] ([type]) from its window.")
	deploy(wearer())
	return TRUE

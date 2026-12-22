/// Asks for a confirmation, then deletes `D` once it is answered Yes.
/client/proc/admin_delete(datum/D, mob/actor, required_rights = R_FUN|R_ADMIN as num) as null
	if(IsAdminAdvancedProcCall() || !actor || actor != mob || !D || QDELETED(D) || !admin_require(src, required_rights, "admin_delete"))
		return
	var/atom/A = D
	var/coords = ""
	var/jmp_coords = ""
	if(istype(A))
		var/turf/T = get_turf(A)
		if(T)
			var/atom/a_loc = A.loc
			var/is_turf = isturf(a_loc)
			coords = "[is_turf ? "at" : "from [a_loc] at"] [AREACOORD(T)]"
			jmp_coords = "[is_turf ? "at" : "from [a_loc] at"] [ADMIN_VERBOSEJMP(T)]"
		else
			jmp_coords = coords = "in nullspace"

	ask_admin(/datum/ask_sequence/admin, D, list(
		question_step("confirm", /datum/prompt/choice, question = "Are you sure you want to delete:\n[D]\n[coords]?", title = "Confirmation", choices = list("Yes", "No"), buttons = TRUE)),
		PROC_REF(admin_delete_answered), null, list("rights" = required_rights, "coords" = coords, "jmp_coords" = jmp_coords))

/client/proc/admin_delete_answered(datum/ask_sequence/admin/asked) as null
	var/datum/D = asked.subject()
	var/mob/actor = asked.actor()
	// The original VV or verb permission and body must still be valid after the prompt.
	if(!D || QDELETED(D) || !actor || actor != mob || actor.client != src || IsAdminAdvancedProcCall())
		return
	if(!asked.kept["rights"] || !admin_require(src, asked.kept["rights"], "admin_delete.confirm"))
		return
	if(asked.get("confirm") == "Yes")
		log_admin("[key_name(actor)] deleted [D] [asked.kept["coords"]]")
		message_admins("[key_name_admin(actor)] deleted [D] [asked.kept["jmp_coords"]]")
		feedback_add_details("admin_verb","ADEL") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!
		if(isturf(D))
			var/turf/T = D
			T.ChangeTurf(world.turf)
		else
			vv_update_display(D, "deleted", VV_MSG_DELETED)
			spent(D, actor)
			if(!QDELETED(D))
				vv_update_display(D, "deleted", "")

/datum/admins/proc/CheckAdminHref(href as text, list/href_list /*: list(text = text) */, mob/user) as num
	var/auth = href_list["admin_token"]
	. = token_matches(auth, href_token)
	if(.)
		return
	var/msg = !auth ? "no" : "a bad"
	message_admins("[key_name_admin(user)] clicked an href with [msg] authorization key!")

	/* Debug code in case one needs to dig missing token HREFS
	var/debug_admin_hrefs = TRUE // Remove once everything is converted over
	if(debug_admin_hrefs)
		message_admins("Debug mode enabled, call not blocked. Please ask your coders to review this round's logs.")
		log_world("UAH: [href]")
		return TRUE
	*/

	log_admin("[key_name(user)] clicked an href with [msg] authorization key! [href]")

// The admin panel's href actions are topic ops of /datum/admins (its CAPABILITIES block, code/modules/admin/holder2.dm), their handlers split by area under
// code/modules/admin/topic/. extend(TAG_TOPIC, needs(...)) there puts this owner check and the href token before every one of them.
/datum/admins/op_topic_actor_ok(mob/actor)
	var/client/C = actor.client
	return C && C == owner() && check_rights_for(C, 0)

/datum/admins/op_topic_refused(mob/actor, key as text, reason /*: /datum/msg|path|text */, list/href_list /*: list(text = text) */)
	..()
	if(reason == /datum/msg/op/topic_gate)
		log_admin("[key_name(actor)] tried to use the admin panel without authorization.")
		message_admins("[actor?.key] has attempted to override the admin panel!")

/// A trusted in-game panel (tgui) running one of this holder's href actions for `user`:
/// the admin token is supplied, every row's rights and the owner check still apply.
/datum/admins/proc/topic_internal(mob/user, list/href_list /*: list(text = text) */) as num
	if(!user?.client || admin_holder_of(user.client) != src || owner() != user.client)
		return FALSE
	var/list/trusted /*: list(text = text) */ = href_list.Copy()
	trusted["admin_token"] = href_token
	return topic_dispatch(src, user, trusted)

/mob/living/proc/can_centcom_reply() as num
	return 0

/mob/living/carbon/human/can_centcom_reply()
	return istype(get_equipped_item(SLOT_ID_EAR_L), /obj/item/radio/headset) || istype(get_equipped_item(SLOT_ID_EAR_R), /obj/item/radio/headset)

/mob/living/silicon/ai/can_centcom_reply()
	return common_radio != null && !check_unable(2)

/proc/extra_admin_link(atom/target, source) as text
	if(isobserver(target))
		var/mob/observer/dead/ghost = target
		if(ghost.mind && ghost.mind.current)
			return "|<A href='byond://?[source];[HREF_TOKEN_PLACEHOLDER];adminplayerobservejump=[url_encode(handle_text(handle_of(ghost.mind.current)))]'>BDY</A>"
		return
	if(ismob(target))
		var/mob/M = target
		var/mob/observer/eye/eyeobj = M?.active_eye()
		if(M.client && eyeobj)
			return "|<A href='byond://?[source];[HREF_TOKEN_PLACEHOLDER];adminplayerobservejump=[url_encode(handle_text(handle_of(eyeobj)))]'>EYE</A>"

/proc/admin_jump_link(atom/target, source /*: /datum/admins|/mob|num */) as text
	if(!target) return
	// The way admin jump links handle their src is weirdly inconsistent...
	if(istype(source, /datum/admins))
		source = "src=[REF(source)]"
	else
		source = "_src_=holder"

	. = "<A href='byond://?[source];[HREF_TOKEN_PLACEHOLDER];adminplayerobservejump=[url_encode(handle_text(handle_of(target)))]'>JMP</A>"
	. += extra_admin_link(target, source)

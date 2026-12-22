/obj/structure/musician
	name = "Not A Piano"
	desc = "Something broke, contact coderbus."
	/// IF FALSE music stops when the piano is unanchored.
	var/can_play_unanchored = FALSE as num
	/// The instrument id it plays, or a list of the ids it may play. This is nulled on initialize.
	var/allowed_instrument_ids = null //: text|list(text)|null
	/// Our song datum.
	var/datum/song/stationary/song

CAPABILITIES(/obj/structure/musician)
	per_type(nameof(allowed_instrument_ids), PROC_REF(build_allowed_instrument_ids), copy_on_write = TRUE)
	setup(PROC_REF(clear_initial_instrument_ids))
	owns_one(nameof(song), /datum/song/stationary, starts = PROC_REF(make_song))
	op("hand", hand(), ungated(), label("Use"), then(PROC_REF(interaction_hand)))
	op("use_wrench", tool(TOOL_WRENCH), starts(PROC_REF(wrench_started)), begins(PROC_REF(wrench_begins)), wait(2 SECONDS), then(PROC_REF(wrench_act_tool_done)))

/obj/structure/musician/proc/clear_initial_instrument_ids() as null
	allowed_instrument_ids = null

/// The starting song (owns_one(starts =)).
/obj/structure/musician/proc/make_song(current /*: /datum|path|null */) as /datum/song/stationary
	return new /datum/song/stationary(src, allowed_instrument_ids)


/obj/structure/musician/proc/can_play(atom/music_player) as num
	if(!anchored && !can_play_unanchored)
		return FALSE
	if(!ismob(music_player))
		return FALSE
	var/mob/user = music_player
	if(!user.IsAdvancedToolUser())
		return FALSE
	if(user.incapacitated())
		return FALSE
	if(!Adjacent(user))
		return FALSE
	return TRUE

/// Old attack_hand.
/obj/structure/musician/proc/interaction_hand(datum/act/op/A) as num
	var/mob/M = A.actor
	if(!M.IsAdvancedToolUser())
		return TRUE

	tgui_interact(M)
	return TRUE

/obj/structure/musician/ui_redirect(mob/user)
	return song

/obj/structure/musician/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

/obj/structure/musician/piano
	name = "space piano"
	desc = "This is a space piano, like a regular piano, but always in tune! Even if the musician isn't."
	icon = 'icons/obj/musician.dmi'
	icon_state = "minimoog"
	anchored = TRUE
	density = TRUE

CAPABILITIES(/obj/structure/musician/piano)
	configure(atom_rules(integrity_failure = 0.25))
	configure(obj_rules(broken_icon = "pianobroken"))
	climb()

/obj/structure/musician/piano/unanchored
	anchored = FALSE

/obj/structure/musician/piano/minimoog
	name = "space minimoog"
	desc = "This is a minimoog, like a space piano, but more spacey!"
	icon_state = "minimoog"

CAPABILITIES(/obj/structure/musician/piano/minimoog)
	configure(obj_rules(broken_icon = "minimoogbroken"))

/obj/structure/musician/proc/wrench_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 100, TRUE)

/obj/structure/musician/proc/wrench_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start [anchored ? "un" : ""]securing \the [src] from the floor.", "[A.actor] begins [anchored ? "un" : ""]securing \the [src] from the floor.")

/obj/structure/musician/proc/wrench_act_tool_done(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You [anchored ? "un" : ""]secured \the [src]!"))
	set_anchored(!anchored)
	return OP_OK

/obj/structure/musician/proc/build_allowed_instrument_ids() as /list /*returns: list(text)*/
	return list("r3grand","r3harpsi","crharpsi","crgrand1","crbright1", "crichugan", "crihamgan","piano")

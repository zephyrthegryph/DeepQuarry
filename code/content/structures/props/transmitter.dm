// A fluff structure for certain PoIs involving communications.
// It makes audible sounds, generally in morse code.
/obj/structure/prop/transmitter
	name = "transmitter"
	desc = "A machine that appears to be transmitting a message somewhere else. It sounds like it's on a loop."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "sensors"
	var/datum/looping_sound/sequence/morse/soundloop
	var/message_to_play = "The quick brown fox jumps over the lazy dog." as text

CAPABILITIES(/obj/structure/prop/transmitter)
	setup(PROC_REF(start_initial_transmission))
	owns_one(nameof(soundloop), /datum/looping_sound/sequence/morse, starts = /datum/looping_sound/sequence/morse)

/obj/structure/prop/transmitter/proc/start_initial_transmission() as null
	set_new_message(message_to_play)
	soundloop.start()
	set_interaction_message("On the monitor it displays '[uppertext(message_to_play)]'.")

/obj/structure/prop/transmitter/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	if(var_name == "message_to_play")
		set_new_message(var_value)
	return ..()

/obj/structure/prop/transmitter/proc/set_new_message(new_message) as null
	soundloop.set_new_sequence(new_message)
	set_interaction_message("On the monitor it displays '[uppertext(new_message)]'.")

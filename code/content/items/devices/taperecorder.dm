MATERIAL_MIX(/obj/item/taperecorder, list(MAT_STEEL = 60,MAT_GLASS = 30))
/obj/item/taperecorder
	name = "universal recorder"
	desc = "A device that can record to cassette tapes, and play them. It automatically translates the content in playback."
	icon = 'icons/obj/device.dmi'
	icon_state = "taperecorder_empty"
	item_state = "analyzer"
	w_class = ITEMSIZE_SMALL


	var/emagged = 0.0 as num
	var/playing = 0.0 as num
	var/playsleepseconds = 0.0 as num
	var/obj/item/rectape/mytape
	/// The type mytape starts as (owns_one(starts = nameof(mytape_type))).
	var/mytape_type = /obj/item/rectape/random //: path /obj/item/rectape|null
	COOLDOWN_DECLARE(canprint)

CAPABILITIES(/obj/item/taperecorder)
	cell_grid(w = 1, h = 1, holds = nameof(mytape), access = needs(req(PROC_REF(tape_reachable))))
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 2))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	// A recorder hears what is said around it (the listening registry).
	membership(joins = REGISTRY_LISTENING_OBJECTS)
	// The tape fills one second at a time while recording.
	every(1 SECOND, then(PROC_REF(record_tick)), when = nameof(recording))
	owns_one(nameof(mytape), /obj/item/rectape, starts = nameof(mytape_type))
	emag(list(needs(req(PROC_REF(emag_refusal))), then(PROC_REF(on_emag))), repeatable = TRUE, powered = FALSE)
	// a tape goes in when there is none
	op("insert_tape", item(/obj/item/rectape), label("Insert tape"), needs(req(PROC_REF(has_no_tape))), then(PROC_REF(interaction_item)))
	// held in the other hand, an empty hand takes the tape out (otherwise the click declines to pick up)
	op("hand_eject", hand(), label("Eject tape"), needs(req(PROC_REF(hand_eject_refusal))), then(PROC_REF(interaction_hand)))
	// the old attack_self: stop playing or recording, or start recording
	op("use", in_hand(), label("Record or stop"), needs(req(PROC_REF(use_self_refusal))), then(PROC_REF(interaction_self)))
	// the old object verbs
	op("eject", inputs(hand(), menu(button = "Eject Tape")), answers(INTENT_EJECT), when(carried()), label("Eject Tape"), needs(req(PROC_REF(eject_refusal))), then(PROC_REF(verb_eject)))
	op("record", menu(button = "Start Recording"), label("Start Recording"), needs(carried(), req(PROC_REF(record_refusal))), then(PROC_REF(verb_record)))
	op("stop", menu(button = "Stop"), label("Stop"), needs(carried()), then(PROC_REF(verb_stop)))
	op("wipe", menu(button = "Wipe Tape"), label("Wipe Tape"), needs(carried(), req(PROC_REF(wipe_refusal))), then(PROC_REF(verb_wipe)))
	op("playback", menu(button = "Playback Tape"), label("Playback Tape"), needs(carried(), req(PROC_REF(playback_refusal))), then(PROC_REF(verb_playback)))
	op("print", menu(button = "Print Transcript"), label("Print Transcript"), needs(carried(), req(PROC_REF(print_refusal))), then(PROC_REF(verb_print)))

/obj/item/taperecorder/var/recording = 0 as num
// The requirements as op parts: each old check is TRUE or why not.

/obj/item/taperecorder/proc/has_no_tape(datum/act/op/A) /*returns: path*/
	return mytape ? /datum/msg/taperecorder/has_tape : null

MSG_DEF_SELF(taperecorder/has_tape, "There's already a tape inside.")


/// Requirement for the cell grid: the tape comes out as the eject does (can_eject(): a jammed recorder keeps it).
/obj/item/taperecorder/proc/tape_reachable(datum/act/op/A) as num|text
	if(!mytape)
		return null
	var/reason = can_eject(A.actor, src, null)
	return reason == TRUE ? null : reason

/obj/item/taperecorder/proc/hand_eject_refusal(datum/act/op/A) as num|text
	var/reason = can_hand_eject(A.actor, src, A.held)
	return reason == TRUE ? null : reason


/obj/item/taperecorder/proc/use_self_refusal(datum/act/op/A) as num|text
	var/reason = can_use_self(A.actor, src, A.held)
	return reason == TRUE ? null : reason


/obj/item/taperecorder/proc/eject_refusal(datum/act/op/A) as num|text
	var/reason = can_eject(A.actor, src, A.held)
	return reason == TRUE ? null : reason


/obj/item/taperecorder/proc/record_refusal(datum/act/op/A) as num|text
	var/reason = can_record(A.actor, src, A.held)
	return reason == TRUE ? null : reason


/obj/item/taperecorder/proc/wipe_refusal(datum/act/op/A) as num|text
	var/reason = can_wipe(A.actor, src, A.held)
	return reason == TRUE ? null : reason


/obj/item/taperecorder/proc/playback_refusal(datum/act/op/A) as num|text
	var/reason = can_playback(A.actor, src, A.held)
	return reason == TRUE ? null : reason


/obj/item/taperecorder/proc/print_refusal(datum/act/op/A) as num|text
	var/reason = can_print(A.actor, src, A.held)
	return reason == TRUE ? null : reason

/obj/item/taperecorder/proc/verb_eject(datum/act/op/A) as num
	taperecorder_eject_effect(A.actor)
	return OP_OK

/obj/item/taperecorder/proc/verb_record(datum/act/op/A) as num
	taperecorder_record_effect(A.actor)
	return OP_OK

/obj/item/taperecorder/proc/verb_stop(datum/act/op/A) as num
	taperecorder_stop_effect(A.actor)
	return OP_OK

/obj/item/taperecorder/proc/verb_wipe(datum/act/op/A) as num
	wipe_tape_effect(A.actor)
	return OP_OK

/obj/item/taperecorder/proc/verb_playback(datum/act/op/A) as num
	playback_memory_effect(A.actor)
	return OP_OK

/obj/item/taperecorder/proc/verb_print(datum/act/op/A) as num
	print_transcript_effect(A.actor)
	return OP_OK

// Requirements (side-effect free; TRUE, or why not). An incapacitated user passes: the effects decline silently.

/// Taking the tape out from the other hand.
/obj/item/taperecorder/proc/can_hand_eject(mob/user, atom/target, obj/item/held) as num|text
	if(user.get_inactive_hand() != src || !mytape)
		return TRUE // not an eject: falls through to the ordinary hand
	return can_eject(user, target, held)

/// Self-use stops playback/recording, or starts recording.
/obj/item/taperecorder/proc/can_use_self(mob/user, atom/target, obj/item/held) as num|text
	if(recording || playing)
		return TRUE
	return can_record(user, target, held)

/obj/item/taperecorder/proc/can_eject(mob/user, atom/target, obj/item/held) as num|text
	if(user.incapacitated())
		return TRUE
	if(!mytape)
		return "there's no tape in it"
	if(emagged)
		return "the tape seems to be stuck inside"
	return TRUE

/obj/item/taperecorder/proc/can_record(mob/user, atom/target, obj/item/held) as num|text
	if(user.incapacitated())
		return TRUE
	if(!mytape)
		return "there's no tape"
	if(mytape.ruined || emagged)
		return "the tape recorder makes a scratchy noise"
	if(recording)
		return "you're already recording"
	if(playing)
		return "you can't record when playing"
	return TRUE

/obj/item/taperecorder/proc/can_wipe(mob/user, atom/target, obj/item/held) as num|text
	if(user.incapacitated())
		return TRUE
	if(!mytape)
		return "there's no tape"
	if(emagged || mytape.ruined)
		return "the tape recorder makes a scratchy noise"
	if(recording || playing)
		return "you can't wipe the tape while playing or recording"
	return TRUE

/obj/item/taperecorder/proc/can_playback(mob/user, atom/target, obj/item/held) as num|text
	if(user.incapacitated())
		return TRUE
	if(!mytape)
		return "there's no tape"
	if(mytape.ruined)
		return "the tape recorder makes a scratchy noise"
	if(recording)
		return "you can't playback when recording"
	if(playing)
		return "you're already playing"
	return TRUE

/obj/item/taperecorder/proc/can_print(mob/user, atom/target, obj/item/held) as num|text
	if(user.incapacitated())
		return TRUE
	if(!mytape)
		return "there's no tape"
	if(mytape.ruined || emagged)
		return "the tape recorder makes a scratchy noise"
	if(recording || playing)
		return "you can't print the transcript while playing or recording"
	return TRUE

/obj/item/taperecorder/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(!move_into(src, nameof(src.mytape), I, user))
		return OP_OK
	to_chat(user, span_notice("You insert [I] into [src]."))
	return OP_OK

/// Heat behaviour rule: fire ruins the tape inside.
/obj/item/taperecorder/proc/rule_ruin_tape(datum/rule/rule) as null
	mytape?.ruin()


/obj/item/taperecorder/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.get_inactive_hand() == src && mytape)
		taperecorder_eject_effect(user)
		return OP_OK
	return OP_DECLINE

/// Callers check can_eject() first (the verb's requirement, or can_hand_eject() on the hand).
/obj/item/taperecorder/proc/taperecorder_eject_effect(mob/user) as null

	if(user.incapacitated() || !mytape)
		return

	if(playing || recording)
		taperecorder_stop_effect(user)
	to_chat(user, span_notice("You remove [mytape] from [src]."))
	user.put_in_hands(mytape)
	rel_take(src, nameof(mytape))

/obj/item/taperecorder/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	var/msg = multilingual_to_message(message_pieces, requires_machine_understands = TRUE, with_capitalization = TRUE)
	// START OF
	var/voice = "Unknown"
	if (M.type == /mob/living/carbon/human)
	{
		var/mob/living/carbon/human/H = M
		voice = H.GetVoice()
	}
	else
		voice = M.name
	// END OF
	if(mytape && recording)
		mytape.record_speech("[voice] [verb], \"[msg]\"")

/obj/item/taperecorder/see_emote(mob/M as mob, text as text, emote_type as num)
	if(emote_type != 2) //only hearable emotes
		return
	if(mytape && recording)
		mytape.record_speech("[strip_html_properly(text)]")

/obj/item/taperecorder/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)
	var/recordedtext
	if (msg && type == 2) //must be hearable
		recordedtext = msg
	else if (alt && alt_type == 2)
		recordedtext = alt
	else
		return
	if(mytape && recording)
		mytape.record_noise("[strip_html_properly(recordedtext)]")

/// Why the recorder can't be emagged, or null.
/obj/item/taperecorder/proc/emag_refusal(datum/act/op/A) as /datum/msg/instance
	return emagged ? msg_reason("It is already emagged!") : null

/obj/item/taperecorder/proc/on_emag(datum/act/op/A) as num
	set_emagged(1)
	set_recording(0)
	to_chat(A.actor, span_warning("PZZTTPFFFT"))
	return OP_OK

/obj/item/taperecorder/proc/explode() as null
	var/turf/T = get_turf(loc)
	if(ismob(loc))
		var/mob/M = loc
		to_chat(M, span_danger("\The [src] explodes!"), type = MESSAGE_TYPE_WARNING)
	if(T)
		T.hotspot_expose(700,125)
		explosion(T, -1, -1, 0, 4)
	consume(src)
	return

/// Callers check can_record() first (the verb's requirement, or can_use_self() on self-use).
/obj/item/taperecorder/proc/taperecorder_record_effect(mob/user) as null

	if(user.incapacitated() || !mytape || recording || playing)
		return
	if(mytape.used_capacity < mytape.max_capacity)
		to_chat(user, span_notice("Recording started."))
		set_recording(1)

		mytape.record_speech("Recording started.")
		return
	else
		to_chat(user, span_notice("The tape is full."))

/// One second of recording: the tape fills up.
/obj/item/taperecorder/proc/record_tick(datum/act/timer/A) as null
	if(!mytape || mytape.used_capacity >= mytape.max_capacity)
		set_recording(0) // the every() is gated on recording: this ends it
		return
	mytape.used_capacity++
	if(mytape.used_capacity >= mytape.max_capacity)
		if(ismob(loc))
			var/mob/M = loc
			to_chat(M, span_notice("The tape is full."))
		stop_recording()

/obj/item/taperecorder/proc/stop_recording() as null
	//Sanity checks skipped, should not be called unless actually recording
	set_recording(0)
	mytape.record_speech("Recording stopped.")
	if(ismob(loc))
		var/mob/M = loc
		to_chat(M, span_notice("Recording stopped."))
	else if(isturf(loc)) // If not hidden away in a bag
		play_sfx(src, SFX_MACHINES_CLICK)
		visible_message("\The [src] clicks as it stops recording.","click")

/obj/item/taperecorder/proc/taperecorder_stop_effect(mob/user) as null

	if(user.incapacitated())
		return
	if(recording)
		stop_recording()
		return
	else if(playing)
		set_playing(0)
		to_chat(user, span_notice("Playback stopped."))
		return
	else
		to_chat(user, span_notice("Stop what?"))

/obj/item/taperecorder/proc/wipe_tape_effect(mob/user) as null

	if(user.incapacitated())
		return
	if(mytape.storedinfo)	LAZYCLEARLIST(mytape.storedinfo)
	if(mytape.timestamp)	mytape.timestamp.Cut()
	mytape.used_capacity = 0
	to_chat(user, span_notice("You wipe the tape."))

/obj/item/taperecorder/proc/playback_memory_effect(mob/user) as null

	if(user.incapacitated())
		return
	set_playing(1)
	to_chat(user, span_notice("Playing started."))
	play_step(1)

/// Plays line `i`, then waits out the recorded gap before the next one.
/obj/item/taperecorder/proc/play_step(i as num) as null
	if(!mytape || !playing || i >= mytape.max_capacity || length(mytape.storedinfo) < i)
		play_end()
		return

	var/turf/T = get_turf(src)
	var/playedmessage = LAZYACCESS(mytape.storedinfo, i)
	if (findtextEx(playedmessage,"*",1,2)) //remove marker for action sounds
		playedmessage = copytext(playedmessage,2)
	T.audible_message(span_maroon(span_bold("Tape Recorder") + ": [playedmessage]"), runemessage = playedmessage)

	if(length(mytape.storedinfo) < i+1)
		playsleepseconds = 1
		after(src, 1 SECOND, PROC_REF(play_end_of_tape))
		return
	playsleepseconds = mytape.timestamp[i+1] - mytape.timestamp[i]

	if(playsleepseconds > 14)
		after(src, 1 SECOND, PROC_REF(play_skip_silence), with = list(i, playsleepseconds))
		return
	after(src, 10 * playsleepseconds, PROC_REF(play_step), with = list(i + 1))

/obj/item/taperecorder/proc/play_skip_silence(i, skipped) as null
	var/turf/T = get_turf(src)
	T.audible_message(span_maroon(span_bold("Tape Recorder") + ": Skipping [skipped] seconds of silence"), runemessage = "tape winding")
	playsleepseconds = 1
	after(src, 1 SECOND, PROC_REF(play_step), with = list(i + 1))

/obj/item/taperecorder/proc/play_end_of_tape() as null
	var/turf/T = get_turf(src)
	T.audible_message(span_maroon(span_bold("Tape Recorder") + ": End of recording."), runemessage = "click")
	play_end()

/obj/item/taperecorder/proc/play_end() as null
	set_playing(0)

	if(emagged)
		var/turf/T = get_turf(src)
		T.audible_message(span_maroon(span_bold("Tape Recorder") + ": This tape recorder will self-destruct in... Five."), runemessage = "beep beep")
		after(src, 1 SECOND, PROC_REF(self_destruct_count), with = list(4))

/obj/item/taperecorder/proc/self_destruct_count(n as num) as null
	if(n <= 0)
		explode()
		return
	var/turf/T = get_turf(src)
	var/static/list/words /*: list(text) */ = list("One", "Two", "Three", "Four")
	T.audible_message(span_maroon(span_bold("Tape Recorder") + ": [words[n]]."))
	after(src, 1 SECOND, PROC_REF(self_destruct_count), with = list(n - 1))

/obj/item/taperecorder/proc/print_transcript_effect(mob/user) as null

	if(user.incapacitated())
		return
	if(!COOLDOWN_FINISHED(src, canprint))
		to_chat(user, span_warning("The recorder can't print that fast."))
		return

	to_chat(user, span_notice("Transcript printed."))
	var/obj/item/paper/P = new /obj/item/paper(get_turf(src))
	var/t1 = span_bold("Transcript:") + "<BR><BR>"
	for(var/i=1,length(mytape.storedinfo) >= i,i++)
		var/printedmessage = LAZYACCESS(mytape.storedinfo, i)
		if (findtextEx(printedmessage,"*",1,2)) //replace action sounds
			printedmessage = "\[[time2text(mytape.timestamp[i]*10,"mm:ss")]\] (Unrecognized sound)"
		t1 += "[printedmessage]<BR>"
	P.set_info(t1)
	P.name = "Transcript"
	COOLDOWN_START(src, canprint, 30 SECONDS)


/obj/item/taperecorder/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(recording || playing)
		taperecorder_stop_effect(user)
	else
		taperecorder_record_effect(user)
	return OP_OK

/obj/item/taperecorder/proc/appearance_tape_state() as text
	if(!mytape)
		return "empty"
	if(recording)
		return "recording"
	if(playing)
		return "playing"
	return "idle"

/// The look (the draw sweep: from its template).
/obj/item/taperecorder/draw(datum/look/look)
	..()
	look.state("taperecorder_[appearance_tape_state()]")

MATERIAL_MIX(/obj/item/rectape, list(MAT_STEEL=20, MAT_GLASS=5))
/obj/item/rectape
	name = "tape"
	desc = "A magnetic tape that can hold up to ten minutes of content."
	icon = 'icons/obj/device.dmi'
	icon_state = "tape_white"
	item_state = "analyzer"
	w_class = ITEMSIZE_TINY
	var/max_capacity = 1800 as num
	var/used_capacity = 0 as num
	var/list/storedinfo //: list(text)
	// ALLOW(instance_list): d: index-parallel with storedinfo
	var/list/timestamp = new/list() //: list(num)
	var/ruined = 0 as num

/// The look (the draw sweep: from its layers).
/obj/item/rectape/draw(datum/look/look)
	..()
	if(ruined == 1)
		look.overlay("ribbonoverlay")


CAPABILITIES(/obj/item/rectape)
	configure(item_thrown(force = 0))
	configure(item_combat(force = 1))
	op("self", in_hand(), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item/pen), label("Label"),
		asks(/datum/prompt/text, fields = list("title" = "Tape labeling", "question" = "What would you like to label the tape?", "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "label", when_proc = PROC_REF(labelable)),
		then(PROC_REF(label_entered)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), needs(req(PROC_REF(screwdriver_refusal), silent = TRUE)), starts(PROC_REF(screwdriver_started)), begins(PROC_REF(screwdriver_begins)), wait(12 SECONDS), then(PROC_REF(screwdriver_act_tool_done)))

/obj/item/rectape/proc/interaction_self(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!ruined)
		to_chat(user, span_notice("You pull out all the tape!"))
		ruin()

/obj/item/rectape/proc/ruin() as null
	set_ruined(1)

/obj/item/rectape/proc/fix() as null
	set_ruined(0)

/obj/item/rectape/proc/record_speech(text as text) as null
	add_timestamp(used_capacity)
	var/speech_record = "\[[time2text(used_capacity*10,"mm:ss")]\] [text]"
	LAZYADD(storedinfo, speech_record)

//shows up on the printed transcript as (Unrecognized sound)
/obj/item/rectape/proc/record_noise(text as text) as null
	add_timestamp(used_capacity)
	var/noise_record = "*\[[time2text(used_capacity*10,"mm:ss")]\] [text]"
	LAZYADD(storedinfo, noise_record)


/// A pen labels the tape only while the tape is carried by someone able to write.
/obj/item/rectape/proc/labelable(datum/act/op/A) as num
	var/mob/user = A.actor
	return loc == user && !user.incapacitated()

/obj/item/rectape/proc/label_entered(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/request/ask = A.answer
	if(!ask)
		return TRUE
	var/new_name = sanitizeSafe(ask.value)
	if(new_name)
		name = "tape - '[new_name]'"
		to_chat(user, span_notice("You label the tape '[new_name]'."))
	else
		name = "tape"
		to_chat(user, span_notice("You scratch off the label."))
	return TRUE

/// When the screwdriver does nothing (the click is used up, nothing is said).
/obj/item/rectape/proc/screwdriver_refusal(datum/act/op/A) as text
	return read_once(!ruined) ? "no" : null

/obj/item/rectape/proc/screwdriver_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/obj/item/rectape/proc/screwdriver_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start winding the tape back in...", null)

/obj/item/rectape/proc/screwdriver_act_tool_done(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!(ruined))
		return
	to_chat(user, span_notice("You wound the tape back in."))
	fix()

CAPABILITIES(/obj/item/rectape/random)
	rolls(nameof(icon_state), PROC_REF(roll_icon_state))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/item/rectape/random/proc/roll_icon_state(datum/roller/R) as text
	return "tape_[R.choose(list("white", "blue", "red", "yellow", "purple"))]"

/obj/item/megaphone
	name = "megaphone"
	desc = "A device used to project your voice. Loudly."
	icon = 'icons/obj/device.dmi'
	icon_state = "megaphone"
	w_class = ITEMSIZE_SMALL

	var/spamcheck = 0 as num
	var/emagged = 0 as num
	var/insults = 0 as num

TYPE_TABLE_DECLARE(/obj/item/megaphone, megaphone_insults, list("FUCK EVERYONE!", "I'M A TERRORIST!", "ALL SECURITY TO SHOOT ME ON SIGHT!", "I HAVE A BOMB!", "CAPTAIN IS A COMDOM!", "GLORY TO ALMACH!"))

/// Why `user` cannot shout through the megaphone now, or null when they can. It never prints: shout_entered() shows the reason once.
/obj/item/megaphone/proc/broadcast_refusal(mob/living/user) as text
	if(user.client?.prefs.muted & MUTE_IC)
		return "You cannot speak in IC (muted)."
	if(!(ishuman(user) || HAS_SYNTHETIC_BIOLOGY(user)))
		return "You don't know how to use this!"
	if(user.has_status(STAT_MUTED))
		return "You can't speak!"
	if(!COOLDOWN_FINISHED(src, spamcheck))
		return "[src] needs to recharge!"
	if(loc != user)
		return "You need to hold [src] to use it."
	if(user.stat != CONSCIOUS)
		return "You can't use [src] right now."
	return null

/obj/item/megaphone/proc/do_broadcast(mob/living/user, message as text) as null
	if(emagged)
		if(insults)
			var/insult = pick(TYPE_TABLE_GET(src, megaphone_insults))
			user.audible_message(span_infoplain(span_bold("[user.GetVoice()]") + "[user.GetAltName()] broadcasts, " + span_large("\"[insult]\"")), runemessage = insult)
			insults--
		else
			to_chat(user, span_warning("*BZZZZzzzzzt*"))
	else
		user.audible_message(span_infoplain(span_bold("[user.GetVoice()]") + "[user.GetAltName()] broadcasts, " + span_large("\"[message]\"")), runemessage = message)

/// The self-use op asked what to shout (the prompt checks the broadcast again when it is answered).
/obj/item/megaphone/proc/shout_entered(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!A.answer?.value)
		return OP_OK
	var/message = capitalize(A.answer.value)

	var/refusal = broadcast_refusal(user)
	if(refusal)
		to_chat(user, span_warning(refusal))
		return OP_OK

	COOLDOWN_START(src, spamcheck, 2 SECONDS)
	do_broadcast(user, message)
	return OP_OK

CAPABILITIES(/obj/item/megaphone)
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("shout", in_hand(), label("Shout"), asks(/datum/prompt/text, fields = list("title" = "Megaphone", "question" = "Shout a message?", "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "message"), then(PROC_REF(shout_entered)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)


/obj/item/megaphone/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_warning("You overload [src]'s voice synthesizer."))
	emagged = TRUE
	insults = rand(1, 3)//to prevent caps spam.
	return OP_OK

/obj/item/megaphone/super
	name = "gigaphone"
	desc = "A device used to project your voice. Loudly-er."
	icon_state = "gigaphone"

	var/broadcast_font = "verdana" as text
	var/broadcast_size = 3 as num
	var/broadcast_color = "#000000" as text //Black by default.
	var/list/volume_options //: list(num)
	var/list/font_options //: list(text)
	var/list/color_options //: list(text)

TYPE_TABLE(/obj/item/megaphone/super, megaphone_insults, list("HONK?!", "HONK!", "HOOOOOOOONK!", "...!", "HUNK.", "Honk?"))


/obj/item/megaphone/super/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	..()
	if(emagged)
		if(!(11 in volume_options))
			set_volume_options(list(11))
			broadcast_size = 11
		if(!("comic sans ms" in font_options))
			set_font_options(list("comic sans ms"))
			broadcast_font = "comic sans ms"
			to_chat(user, span_notice("\The [src] emits a <font face='comic sans ms' color='#ff69b4'>silly</font> sound."))
		if(!("#ff69b4" in color_options))
			set_color_options(list("#ff69b4"))
			broadcast_color = "#ff69b4"
		if(insults <= 0)
			insults = rand(1,3)
			to_chat(user, span_warning("You re-scramble \the [src]'s voice synthesizer."))
		return 1

/obj/item/megaphone/super/proc/volume_chosen(datum/act/op/A) as num
	if(A.answer?.value)
		broadcast_size = num_or_null(A.answer.value)
	return OP_OK

/obj/item/megaphone/super/proc/font_chosen(datum/act/op/A) as num
	if(A.answer?.value)
		broadcast_font = text_or_null(A.answer.value)
	return OP_OK

/obj/item/megaphone/super/proc/color_chosen(datum/act/op/A) as num
	if(A.answer?.value)
		broadcast_color = text_or_null(A.answer.value)
	return OP_OK

/obj/item/megaphone/super/do_broadcast(mob/living/user, message as text)
	if(emagged)
		if(insults)
			var/insult = pick(TYPE_TABLE_GET(src, megaphone_insults))
			user.audible_message(span_bold("[user.GetVoice()]") + "[user.GetAltName()] broadcasts, <FONT size=[broadcast_size] face='[broadcast_font]' color='[broadcast_color]'>\"[insult]\"</FONT>", runemessage = insult)
			if(broadcast_size >= 11)
				var/turf/T = get_turf(user)
				play_sfx(src, SFX_ITEMS_AIRHORN)
				for(var/mob/living/carbon/M in oviewers(4, T))
					if(M.get_ear_protection() >= 2)
						continue
					M.status_set(STAT_SLEEPING, 0)
					M.status_adjust(STAT_STUTTERING, 20)
					M.status_adjust(STAT_DEAFENED, 30)
					M.deaf_loop.start() // Ear Ringing/Deafness
					M.status_at_least(STAT_WEAKENED, 3)
					if(prob(30))
						M.status_at_least(STAT_STUNNED, 10)
						M.status_at_least(STAT_PARALYZED, 4)
					else
						M.status_adjust(STAT_JITTERY, 50)
			insults--
		else
			user.audible_message(span_critical("*BZZZZzzzzzt*"))
			if(prob(40) && insults <= 0)
				fx_sparks(get_turf(user), 2)
				user.visible_message(span_warning("\The [src] sparks violently!"))
				after(src, 3 SECONDS, PROC_REF(overload_boom))
	else
		user.audible_message(span_bold("[user.GetVoice()]") + "[user.GetAltName()] broadcasts, <FONT size=[broadcast_size] face='[broadcast_font]' color='[broadcast_color]'>\"[message]\"</FONT>", runemessage = message)

/obj/item/megaphone/super/proc/overload_boom() as null
	explosion(get_turf(src), -1, -1, 1, 3, adminlog = 1)
	destroyed(src)
	return

/// Were INTERACT_VERB (object verbs): menu ops, no gesture reaches them: the Menu, the radial and the command bar name them. Only while carried.
CAPABILITIES(/obj/item/megaphone/super)
	per_type(nameof(volume_options), PROC_REF(build_volume_options), copy_on_write = TRUE)
	per_type(nameof(font_options), PROC_REF(build_font_options), copy_on_write = TRUE)
	per_type(nameof(color_options), PROC_REF(build_color_options), copy_on_write = TRUE)
	op("change_volume", menu(button = "Change Volume"), label("Change Volume"), needs(carried()), asks(/datum/prompt/choice, fields = list("choices" = nameof(volume_options), "title" = "Set Volume", "question" = "Set Volume", "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "volume"), then(PROC_REF(volume_chosen)))
	op("change_font", menu(button = "Change... Pronunciation?"), label("Change... Pronunciation?"), needs(carried()), asks(/datum/prompt/choice, fields = list("choices" = nameof(font_options), "title" = "Set Volume", "question" = "Set Volume", "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "font"), then(PROC_REF(font_chosen)))
	op("change_color", menu(button = "Change... Tune?"), label("Change... Tune?"), needs(carried()), asks(/datum/prompt/choice, fields = list("choices" = nameof(color_options), "title" = "Set Volume", "question" = "Set Volume", "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "color"), then(PROC_REF(color_chosen)))

/obj/item/megaphone/super/proc/build_volume_options() as /list /*returns: list(num)*/
	return list(2, 3, 4)

/obj/item/megaphone/super/proc/build_font_options() as /list /*returns: list(text)*/
	return list("times new roman", "times", "verdana", "sans-serif", "serif", "georgia")

/obj/item/megaphone/super/proc/build_color_options() as /list /*returns: list(text)*/
	return list("#000000", "#ff0000", "#00ff00", "#0000ff")

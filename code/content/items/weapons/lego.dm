/obj/item/lego
	name = "Lego of Doom"
	gender = PLURAL
	icon = 'icons/obj/items_ch.dmi'
	icon_state = "lego"
	desc = "An absolutely horrifying mechanical trap, banned in most sectors across the universe. Placing one is considered a major war crime."
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/lego)
	configure(movable_motion(throw_range = 4, throw_speed = 5))
	configure(item_handling(randpixel = 0, center_x = 0, center_y = 0))
	configure(item_thrown(force = 0))

/obj/item/lego/Crossed(atom/movable/AM as mob|obj)
	if(AM.is_incorporeal())
		return
	if(isliving(AM))
		var/mob/living/L = AM
		if(L.m_intent == I_RUN)
			act_message(L, src, MSG_SELF(span_danger("You step on %T%, you poor bastard!")), \
				MSG_OTHERS(span_danger("%U% steps on %T%.")), \
				MSG_BLIND(span_hear(span_bold("You hear the sound of immeasurable suffering!"))), chat_type = MESSAGE_TYPE_WARNING)
			L.injure(INJURY_PAIN, 100, source = src)
			play_sfx(src, SFX_MISC_LEGODEATH)
			consume(src, L)
	..()

/obj/item/lego/gib
	name = "Lego of Doom"
	gender = PLURAL
	icon = 'icons/obj/items_ch.dmi'
	icon_state = "lego"
	desc = "An absolutely horrifying mechanical trap, banned in most sectors across the universe. Placing one is considered a major war crime."
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/lego/gib)
	configure(movable_motion(throw_range = 4, throw_speed = 5))
	configure(item_handling(randpixel = 0, center_x = 0, center_y = 0))
	configure(item_thrown(force = 0))

/obj/item/lego/gib/Crossed(atom/movable/AM as mob|obj)
	if(AM.is_incorporeal())
		return
	if(isliving(AM))
		var/mob/living/L = AM
		if(L.m_intent == I_RUN)
			act_message(L, src, MSG_SELF(span_danger("You step on %T%, you poor bastard!")), \
				MSG_OTHERS(span_danger("%U% steps on %T%.")), \
				MSG_BLIND(span_hear(span_bold("You hear the sound of immeasurable suffering!"))), chat_type = MESSAGE_TYPE_WARNING)
			L.gib()
			play_sfx(src, SFX_MISC_LEGODEATH)
			spent(src)
	..()

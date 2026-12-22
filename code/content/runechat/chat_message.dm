#define CHAT_MESSAGE_SPAWN_TIME		0.2 SECONDS
#define CHAT_MESSAGE_LIFESPAN		5 SECONDS
#define CHAT_MESSAGE_EOL_FADE		0.7 SECONDS
#define CHAT_MESSAGE_GRACE_PERIOD	0.2 SECONDS
#define CHAT_MESSAGE_EXP_DECAY		0.8 // Messages decay at pow(factor, idx in stack)
#define CHAT_MESSAGE_HEIGHT_DECAY	0.7 // Increase message decay based on the height of the message
#define CHAT_MESSAGE_APPROX_LHEIGHT	11 // Approximate height in pixels of an 'average' line, used for height decay

#define CHAT_MESSAGE_WIDTH			96 // pixels
#define CHAT_MESSAGE_EXT_WIDTH		128
#define CHAT_MESSAGE_LENGTH			68 // characters
#define CHAT_MESSAGE_EXT_LENGTH		150

#define CHAT_MESSAGE_MOB			1
#define CHAT_MESSAGE_OBJ			2

#define CHAT_RUNE_EMOTE				0x1
#define CHAT_RUNE_RADIO				0x2

/**
 * # Chat Message Overlay
 *
 * Datum for generating a message overlay on the map
 * Ported from TGStation; https://github.com/tgstation/tgstation/pull/50608/, author:  bobbahbrown
 */

// Cached runechat icon
GLOBAL_LIST_EMPTY(runechat_image_cache) /* ALLOW(cache): fixed startup-filled registry of two icon images, not a keyed build cache */ //: list(text = /image)

/hook/startup/proc/runechat_images() as num
	var/image/radio_image = image('icons/UI_Icons/chat/chat_icons.dmi', icon_state = "radio")
	GLOB.runechat_image_cache["radio"] = radio_image

	var/image/emote_image = image('icons/UI_Icons/chat/chat_icons.dmi', icon_state = "emote")
	GLOB.runechat_image_cache["emote"] = emote_image

	return TRUE

/datum/chatmessage
	/// The visual element of the chat messsage
	var/image/message
	/// The location in which the message is appearing
	var/atom/message_loc
	/// The client who heard this message
	var/client/owned_by
	/// Contains the approximate amount of lines for height decay
	var/approx_lines as num|null
	/// If we are currently processing animation and cleanup at EOL
	var/ending_life //: num|null
	/// When we started animating the message
	var/animate_start = 0 as num
	/// Our animation lifespan, how long this message will last
	var/animate_lifespan = 0 as num
	/// The row finish_image_generation() has on the runechat queue (SSrunechat.enqueue()), or null.
	var/list/finish_queued //: list(/client|/mob)

CAPABILITIES(/datum/chatmessage)
	ref_one(nameof(message_loc))
	ref_one(nameof(owned_by))

/**
 * Constructs a chat message overlay
 *
 * Arguments:
 * * text - The text content of the overlay
 * * target - The target atom to display the overlay at
 * * owner - The mob that owns this overlay, only this mob will be able to view it
 * * extra_classes - Extra classes to apply to the span that holds the text
 * * lifespan - The lifespan of the message in deciseconds
 */
/datum/chatmessage/New(text as text, atom/target, mob/owner, list/extra_classes /*: list(text) */ = null, lifespan = CHAT_MESSAGE_LIFESPAN as num)
	. = ..()
	if(!istype(target))
		CRASH("Invalid target given for chatmessage")
	if(!istype(owner) || QDELETED(owner) || !owner.client)
		stack_trace("/datum/chatmessage created with [isnull(owner) ? "null" : "invalid"] mob owner")
		spent(src)
		return
	generate_image(text, target, owner, extra_classes, lifespan)

/// Phase 1: a message leaves its client's images and seen list (keyed by the loc), and
/// SSrunechat's queue, while its image and callback (owned, dropped in phase 4) still exist.
/datum/chatmessage/lifecycle_unbind()
	var/client/owner = owned_by()
	if(owner)
		if(owner.seen_messages)
			LAZYREMOVEASSOC(owner.seen_messages, message_loc, SLOT_KNOWN(src))
		owner.images.Remove(message)
	if (finish_queued)
		SSrunechat.dequeue(finish_queued)


/**
 * Generates a chat message image representation
 *
 * Arguments:
 * * text - The text content of the overlay
 * * target - The target atom to display the overlay at
 * * owner - The mob that owns this overlay, only this mob will be able to view it
 * * extra_classes - Extra classes to apply to the span that holds the text
 * * lifespan - The lifespan of the message in deciseconds
 */
/datum/chatmessage/proc/generate_image(text as text, atom/target, mob/owner, list/extra_classes /*: list(text) */, lifespan /*: num */) as null

	if(!target || !owner)
		spent(src)
		return

	// Register client who owns this message
	rel_set(src, nameof(owned_by), owner.client)
	// Clients cannot be hooked: a vanished client leaves owned_by() null and the
	// message is dropped by its expire() lifespan timer.

	var/extra_length = FALSE
	var/maxlen = extra_length ? CHAT_MESSAGE_EXT_LENGTH : CHAT_MESSAGE_LENGTH

	// Clip message
	if(length_char(text) > maxlen)
		text = copytext_char(text, 1, maxlen + 1) + "..." // BYOND index moment

	// chat_color cache: /atom tmp vars read through get_chat_color() and friends.
	if(!get_chat_color(target) || get_chat_color_name(target) != target.name)
		var/c = colorize_string(target.name)
		var/cd = colorize_string(target.name, 0.85, 0.85)
		assign_chat_color_cache(target, c, target.name, cd)

	// Get rid of any URL schemes that might cause BYOND to automatically wrap something in an anchor tag
	var/static/regex/url_scheme = new(@"[A-Za-z][A-Za-z0-9+-\.]*:\/\/", "g")
	text = replacetext(text, url_scheme, "")

	// Reject whitespace
	var/static/regex/whitespace = new(@"^\s*$")
	if(whitespace.Find(text))
		spent(src)
		return

	// Non mobs speakers can be small
	if(!ismob(target))
		extra_classes |= "small"

	// If we heard our name, it's important
	// Differnt from our own system of name emphasis, maybe unify
	var/list/names /*: list(text) */ = splittext(owner.name, " ")
	var/list/parts /*: list(text) */ = list(owner.name)

	for(var/word in names)
		if(length(word) > 3)
			parts += REGEX_QUOTE(word)

	var/regex/message_regex = new("\\b(" + parts.Join("|") + ")\\b(?!\[^<]*>)", "gi")

	text = message_regex.Replace_char(text, span_bold("$1"))

	var/list/prefixes /*: list(text) */

	// Append prefixes
	if(extra_classes.Find("virtual-speaker"))
		LAZYADD(prefixes, "[icon2html(GLOB.runechat_image_cache["radio"],owner.client)]")
	if(extra_classes.Find("emote"))
		// Icon on both ends?
		//var/image/I = GLOB.runechat_image_cache["emote"]
		//text = "icon2html(I)[text]icon2html(I)"

		// Icon on one end?
		//LAZYADD(prefixes, "icon2html(GLOB.runechat_image_cache["emote")]")

		// Asterisks instead?
		text = "*&nbsp;[text]&nbsp;*"

	text = "[prefixes?.Join("&nbsp;")][text]"

	text = encode_html_emphasis(text)

	// We dim italicized text to make it more distinguishable from regular text
	var/tgt_color = extra_classes.Find("italics") ? get_chat_color_darkened(target) : get_chat_color(target) // route through FluffStation chat-color cache

	// Approximate text height
	var/complete_text = "<span class='center maptext [extra_classes != null ? extra_classes.Join(" ") : ""]' style='color: [tgt_color];'>[text]</span>"

	var/msgwidth = extra_length ? CHAT_MESSAGE_EXT_WIDTH : CHAT_MESSAGE_WIDTH
	// The height is measured on the owner's client (a round trip): DX-exec answers text_measured().
	dx_measure_text(src, owned_by(), complete_text, null, msgwidth, PROC_REF(text_measured), msgwidth, target, owner, complete_text, lifespan)

/// dx_measure_text() callback: the text's size ("WxH") is known; build the image.
/datum/chatmessage/proc/text_measured(measured, msgwidth as num, atom/target, mob/owner, complete_text, lifespan as num) as null
	var/mheight
	WXH_TO_HEIGHT(measured, mheight)

	if(!VERB_SHOULD_YIELD)
		return finish_image_generation(msgwidth, mheight, target, owner, complete_text, lifespan)

	finish_queued = SSrunechat.enqueue(src, list(msgwidth, mheight, target, owner, complete_text, lifespan))

/datum/chatmessage/proc/finish_image_generation(msgwidth as num, mheight as num, atom/target, mob/owner, complete_text, lifespan as num) as null
	finish_queued = null
	// Text measurement and delivery can straddle a turf replacement or deletion.
	if(QDELETED(target) || QDELETED(owner) || !owner.client)
		spent(src)
		return
	var/rough_time = REALTIMEOFDAY

	approx_lines = max(1, mheight / CHAT_MESSAGE_APPROX_LHEIGHT)
	var/starting_height = target.runechat_y_offset()

	// Translate any existing messages upwards, apply exponential decay factors to timers
	rel_set(src, nameof(message_loc), target.runechat_holder(src))
	var/atom/anchor = message_loc()
	if(QDELETED(anchor) || owned_by() != owner.client)
		spent(src)
		return
	observe(anchor, /datum/notice/qdeleting, src, then(TYPE_PROC_REF(/datum, qdel_self)))
	if(owned_by().seen_messages)
		var/idx = 1
		var/combined_height = approx_lines
		for(var/datum/chatmessage/m as anything in slot_datums(owned_by().seen_messages[message_loc]))
			combined_height += m.approx_lines

			var/time_spent = rough_time - m.animate_start
			var/time_before_fade = m.animate_lifespan - CHAT_MESSAGE_EOL_FADE

			// When choosing to update the remaining time we have to be careful not to update the
			// scheduled time once the EOL has been executed.
			var/continuing = NONE
			if (time_spent >= time_before_fade)
				if(m.message.pixel_y < starting_height)
					var/max_height = m.message.pixel_y + m.approx_lines * CHAT_MESSAGE_APPROX_LHEIGHT - starting_height
					if(max_height > 0)
						animate(m.message, pixel_y = m.message.pixel_y + max_height, time = CHAT_MESSAGE_SPAWN_TIME, flags = continuing | ANIMATION_PARALLEL)
						continuing |= ANIMATION_CONTINUE
				else if(mheight + starting_height >= m.message.pixel_y)
					animate(m.message, pixel_y = m.message.pixel_y + mheight, time = CHAT_MESSAGE_SPAWN_TIME, flags = continuing | ANIMATION_PARALLEL)
					continuing |= ANIMATION_CONTINUE
				continue

			var/remaining_time = time_before_fade * (CHAT_MESSAGE_EXP_DECAY ** idx++) * (CHAT_MESSAGE_HEIGHT_DECAY ** combined_height)
			// Ensure we don't accidentially spike alpha up or something silly like that
			m.message.alpha = m.get_current_alpha(time_spent)
			if(remaining_time > 0)
				if(time_spent < CHAT_MESSAGE_SPAWN_TIME)
					// We haven't even had the time to fade in yet!
					animate(m.message, alpha = 255, CHAT_MESSAGE_SPAWN_TIME - time_spent, flags=continuing)
					continuing |= ANIMATION_CONTINUE
				// Stay faded in for a while, then
				animate(m.message, alpha = 255, time = remaining_time, flags=continuing)
				continuing |= ANIMATION_CONTINUE
				// Fade out
				animate(m.message, alpha = 0, time = CHAT_MESSAGE_EOL_FADE, flags=continuing)
				continuing |= ANIMATION_CONTINUE
				m.animate_lifespan = remaining_time + CHAT_MESSAGE_EOL_FADE
			else
				// Your time has come my son
				animate(m.message, alpha = 0, time = CHAT_MESSAGE_EOL_FADE, flags=continuing)
				continuing |= ANIMATION_CONTINUE
			// We run this after the alpha animate, because we don't want to interrup it, but also don't want to block it by running first
			// Sooo instead we do this. bit messy but it fuckin works
			if(m.message.pixel_y < starting_height)
				var/max_height = m.message.pixel_y + m.approx_lines * CHAT_MESSAGE_APPROX_LHEIGHT - starting_height
				if(max_height > 0)
					animate(m.message, pixel_y = m.message.pixel_y + max_height, time = CHAT_MESSAGE_SPAWN_TIME, flags = continuing | ANIMATION_PARALLEL)
					continuing |= ANIMATION_CONTINUE
			else if(mheight + starting_height >= m.message.pixel_y)
				animate(m.message, pixel_y = m.message.pixel_y + mheight, time = CHAT_MESSAGE_SPAWN_TIME, flags = continuing | ANIMATION_PARALLEL)
				continuing |= ANIMATION_CONTINUE

	// Build message image
	message = image(loc = anchor, layer = ABOVE_MOB_LAYER)
	message.plane = PLANE_RUNECHAT
	message.appearance_flags = APPEARANCE_UI_IGNORE_ALPHA | KEEP_APART
	message.alpha = 0
	message.maptext_width = msgwidth
	message.maptext_height = mheight
	message.pixel_x = anchor.runechat_x_offset(msgwidth, mheight)
	message.pixel_y = starting_height
	message.maptext = complete_text

	animate_start = rough_time
	animate_lifespan = lifespan

	if(!owner)
		spent(src)
		return
	if(owner != target && owner.contains(target)) // Special case, holding an atom speaking (pAI, recorder...)
		message.plane = PLANE_PLAYER_HUD_ABOVE

	// View the message
	var/client/viewer = owned_by
	LAZYADDASSOCLIST(viewer.seen_messages, message_loc, SLOT(src))
	viewer.images |= message

	// Fade in
	animate(message, alpha = 255, time = CHAT_MESSAGE_SPAWN_TIME)
	var/time_before_fade = lifespan - CHAT_MESSAGE_SPAWN_TIME - CHAT_MESSAGE_EOL_FADE
	// Stay faded in
	animate(alpha = 255, time = time_before_fade)
	// Fade out
	animate(alpha = 0, time = CHAT_MESSAGE_EOL_FADE)

	// Register with the runechat SS to handle destruction
	expire(lifespan + CHAT_MESSAGE_GRACE_PERIOD)

/datum/chatmessage/proc/get_current_alpha(time_spent as num) as num
	if(time_spent < CHAT_MESSAGE_SPAWN_TIME)
		return (time_spent / CHAT_MESSAGE_SPAWN_TIME) * 255

	var/time_before_fade = animate_lifespan - CHAT_MESSAGE_EOL_FADE
	if(time_spent <= time_before_fade)
		return 255

	return (1 - ((time_spent - time_before_fade) / CHAT_MESSAGE_EOL_FADE)) * 255

/**
 * Creates a message overlay at a defined location for a given speaker
 *
 * Arguments:
 * * speaker - The atom who is saying this message
 * * message - The text content of the message
 * * italics - Decides if this should be small or not, as generally italics text are for whisper/radio overhear
 * * existing_extra_classes - Additional classes to add to the message
 */
/mob/proc/create_chat_message(atom/movable/speaker, message as text, italics as num, list/existing_extra_classes /*: list(text) */, audible = TRUE as num) as null
	if(!client)
		return

	// Source Deleting
	if(QDELETED(speaker))
		return
	// I know the pref is 'obj' but people dunno what turfs are
	// Incapable of receiving
	if((audible && is_deaf()) || (!audible && is_blind()))
		return

	// Check for virtual speakers (aka hearing a message through a radio)
	if(existing_extra_classes.Find("radio"))
		return

	var/list/extra_classes /*: list(text) */ = list()
	extra_classes += existing_extra_classes

	if(italics)
		extra_classes |= "italics"

	extra_classes |= "black_outline"

	var/dist = exterior_dist(src, speaker)
	switch (dist)
		if(4 to 5)
			extra_classes |= "small"
		if(6 to 16)
			extra_classes |= "very_small"

	// Display visual above source
	new /datum/chatmessage(message, speaker, src, extra_classes)

// Tweak these defines to change the available color ranges
#define CM_COLOR_SAT_MIN	0.6
#define CM_COLOR_SAT_MAX	0.95
#define CM_COLOR_LUM_MIN	0.70
#define CM_COLOR_LUM_MAX	0.90

/**
 * Gets a color for a name, will return the same color for a given string consistently within a round.atom
 *
 * Note that this proc aims to produce pastel-ish colors using the HSL colorspace. These seem to be favorable for displaying on the map.
 *
 * Arguments:
 * * name - The name to generate a color for
 * * sat_shift - A value between 0 and 1 that will be multiplied against the saturation
 * * lum_shift - A value between 0 and 1 that will be multiplied against the luminescence
 */
/datum/chatmessage/proc/colorize_string(name as text, sat_shift = 1 as num, lum_shift = 1 as num) as text
	// seed to help randomness
	var/static/rseed = rand(1,26)

	// get hsl using the selected 6 characters of the md5 hash
	var/hash = copytext(md5(name + "[GLOB.world_startup_time]"), rseed, rseed + 6)
	var/h = hex2num(copytext(hash, 1, 3)) * (360 / 255)
	var/s = (hex2num(copytext(hash, 3, 5)) >> 2) * ((CM_COLOR_SAT_MAX - CM_COLOR_SAT_MIN) / 63) + CM_COLOR_SAT_MIN
	var/l = (hex2num(copytext(hash, 5, 7)) >> 2) * ((CM_COLOR_LUM_MAX - CM_COLOR_LUM_MIN) / 63) + CM_COLOR_LUM_MIN

	// adjust for shifts
	s *= clamp(sat_shift, 0, 1)
	l *= clamp(lum_shift, 0, 1)

	// convert to rgba
	var/h_int = round(h/60) // mapping each section of H to 60 degree sections
	var/c = (1 - abs(2 * l - 1)) * s
	var/x = c * (1 - abs((h / 60) % 2 - 1))
	var/m = l - c * 0.5
	x = (x + m) * 255
	c = (c + m) * 255
	m *= 255
	switch(h_int)
		if(0)
			return rgb(c,x,m)
		if(1)
			return rgb(x,c,m)
		if(2)
			return rgb(m,c,x)
		if(3)
			return rgb(m,x,c)
		if(4)
			return rgb(x,m,c)
		if(5)
			return rgb(c,m,x)

#undef CM_COLOR_SAT_MIN
#undef CM_COLOR_SAT_MAX
#undef CM_COLOR_LUM_MIN
#undef CM_COLOR_LUM_MAX

/atom/proc/runechat_message(message as text, range = world.view as num, italics as num, list/classes = list(), audible = TRUE as num, list/specific_viewers /*: list(/mob/living|null) */) as null
	var/hearing_mobs
	if(islist(specific_viewers))
		hearing_mobs = specific_viewers.Copy()
	else
		var/list/hear = get_mobs_and_objs_in_view_fast(get_turf(src), range, remote_ghosts = FALSE)
		hearing_mobs = hear["mobs"]

	for(var/mob/M as anything in hearing_mobs)
		if(!M?.client)
			continue
		M.create_chat_message(src, message, italics, classes, audible)

// Allows you to specify your desired offset for messages from yourself
/atom/proc/runechat_x_offset(width as num, height as num) as num
	return (width - world.icon_size) * -0.5

/atom/proc/runechat_y_offset() as num
	return initial(maptext_height)

/atom/movable/runechat_x_offset(width as num, height as num)
	return (width - bound_width) * -0.5 + get_oversized_icon_offsets()["x"]

/atom/movable/runechat_y_offset()
	return ..() + get_oversized_icon_offsets()["y"] * 1.5 // Fix to use 2 if we ever can measure sprites

/* Nothing special
/mob/runechat_x_offset(width, height)
	return (width - bound_width) * -0.5
*/

/mob/runechat_y_offset()
	return ..()*size_multiplier

// Allows you to specify a different attachment point for messages from yourself
/atom/proc/runechat_holder(datum/chatmessage/CM) as /atom
	return src

/mob/runechat_holder(datum/chatmessage/CM)
	if(istype(loc, /obj/item/holder))
		return loc
	return ..()

#undef CHAT_MESSAGE_SPAWN_TIME
#undef CHAT_MESSAGE_LIFESPAN
#undef CHAT_MESSAGE_EOL_FADE
#undef CHAT_MESSAGE_GRACE_PERIOD
#undef CHAT_MESSAGE_EXP_DECAY
#undef CHAT_MESSAGE_HEIGHT_DECAY
#undef CHAT_MESSAGE_APPROX_LHEIGHT

#undef CHAT_MESSAGE_WIDTH
#undef CHAT_MESSAGE_EXT_WIDTH
#undef CHAT_MESSAGE_LENGTH
#undef CHAT_MESSAGE_EXT_LENGTH

#undef CHAT_MESSAGE_MOB
#undef CHAT_MESSAGE_OBJ

#undef CHAT_RUNE_EMOTE
#undef CHAT_RUNE_RADIO

/// The atom the message floats over (a relation view: null once it is deleted).
/datum/chatmessage/proc/message_loc() as /atom
	return message_loc

/// The client who heard the message (a relation view).
/datum/chatmessage/proc/owned_by() as /client
	return owned_by

// Note about emote messages:
// - USER / TARGET will be replaced with the relevant name, in bold.
// - USER_THEM / TARGET_THEM / USER_THEIR / TARGET_THEIR will be replaced with a
//   gender-appropriate version of the same.
// - Impaired messages do not do any substitutions.

/proc/get_emote_by_key(key as text) as /datum/decl/emote
	if(!LAZYLEN(GLOB.emotes_by_key))
		var/list/emotes = GLOB.decls_repository.get_decls_of_type(/datum/decl/emote)
		for(var/emote_type in emotes)
			var/datum/decl/emote/E = emotes[emote_type]
			if(E.key)
				LAZYSET(GLOB.emotes_by_key, E.key, E)
	return GLOB.emotes_by_key[key]

/datum/decl/emote
	var/key as text|null                                             // Command to use emote ie. '*[key]'
	var/emote_message_1p as text|null                                // First person message ('You do a flip!')
	var/emote_message_3p as text|null                                // Third person message ('Urist McBackflip does a flip!')
	var/emote_message_synthetic_1p as text|null                      // First person message for robits.
	var/emote_message_synthetic_3p as text|null                      // Third person message for robits.

	var/emote_message_impaired as text|null                          // Deaf/blind message ('You hear someone flipping out.', 'You see someone opening and closing their mouth')

	var/emote_message_1p_target as text|null                         // 'You do a flip at Urist McTarget!'
	var/emote_message_3p_target as text|null                         // 'Urist McShitter does a flip at Urist McTarget!'
	var/emote_message_synthetic_1p_target as text|null               // First person targeted message for robits.
	var/emote_message_synthetic_3p_target as text|null               // Third person targeted message for robits.

	var/emote_message_radio as text|null                             // A message to send over the radio if one picks up this emote.
	var/emote_message_radio_synthetic as text|null                   // As above, but for synthetics.
	var/emote_message_muffled as text|null                           // A message to show if the emote is audible and the user is muzzled.

	/// The sound set (an SFX_* id) the emote plays.
	var/emote_sound = null as text
	/// As above, but used when check_synthetic() is true.
	var/emote_sound_synthetic = null as text
	var/emote_volume = 50 as num                               // Volume of sound to play.
	var/emote_volume_synthetic = 50 as num                     // As above, but used when check_synthetic() is true.
	var/emote_delay = 1.2 SECONDS as num // Time in ds that this emote will block further emote use (spam prevention). //

	var/message_type = VISIBLE_MESSAGE as num                  // Audible/visual flag
	var/check_restraints as num|null                                // Can this emote be used while restrained?
	var/check_range as num|null                                     // falsy, or a range outside which the emote will not work
	var/conscious = TRUE as num                                // Do we need to be awake to emote this?
	var/emote_range = 0 as num                                 // If >0, restricts emote visibility to viewers within range.

	var/sound_vary = FALSE as num

/datum/decl/emote/proc/get_emote_message_1p(atom/user, atom/target, extra_params as text) as text
	if(target)
		if(emote_message_synthetic_1p_target && check_synthetic(user))
			return emote_message_synthetic_1p_target
		return emote_message_1p_target
	if(emote_message_synthetic_1p && check_synthetic(user))
		return emote_message_synthetic_1p
	return emote_message_1p

/datum/decl/emote/proc/get_emote_message_3p(atom/user, atom/target, extra_params as text) as text
	if(target)
		if(emote_message_synthetic_3p_target && check_synthetic(user))
			return emote_message_synthetic_3p_target
		return emote_message_3p_target
	if(emote_message_synthetic_3p && check_synthetic(user))
		return emote_message_synthetic_3p
	return emote_message_3p

/datum/decl/emote/proc/get_emote_sound(atom/user) as /list /*returns: list(text = text|num|/file|list(/file))*/
	if(check_synthetic(user) && emote_sound_synthetic)
		return list(
			"sound" = emote_sound_synthetic,
			"vol" =   emote_volume_synthetic
		)
	if(emote_sound)
		return list(
			"sound" = emote_sound,
			"vol" =   emote_volume
		)

/datum/decl/emote/proc/do_emote(atom/user, extra_params as text) as num
	var/name_to_use = user
	if(ismob(user))
		var/mob/M = user
		if(M.transforming) //Transforming acts as a stasis.
			return
		if(check_restraints)
			if(M.restrained())
				to_chat(user, span_warning("You are restrained and cannot do that."))
				return
		if(M.absorbed && isbelly(M.loc))
			var/obj/belly/B = M.loc
			if(B.absorbedrename_enabled)
				name_to_use = B.absorbedrename_name
				name_to_use = replacetext(name_to_use, "%pred", B.owner)
				name_to_use = replacetext(name_to_use, "%belly", B.get_belly_name())
				name_to_use = replacetext(name_to_use, "%prey", M.name)

	var/atom/target
	if(can_target() && extra_params)
		var/target_dist
		extra_params = trim(lowertext(extra_params))
		for(var/atom/thing in exterior_seen((isnull(check_range) ? world.view : check_range), user))

			if(!isturf(thing.loc))
				continue

			var/new_target_dist = exterior_dist(thing, user)
			if(!isnull(target_dist) && target_dist > new_target_dist)
				continue

			if(findtext(lowertext(thing.name), extra_params))
				target_dist = new_target_dist
				target = thing

		if(!target)
			to_chat(user, span_warning("You cannot see a '[extra_params]' within range."))
			return

	var/use_1p = get_emote_message_1p(user, target, extra_params)
	if(use_1p)
		if(target)
			use_1p = replace_target_tokens(use_1p, target)
		use_1p = span_emote("[capitalize(replace_user_tokens(use_1p, user))]")
	var/prefinal_3p
	var/use_3p
	var/raw_3p = get_emote_message_3p(user, target, extra_params)
	if(raw_3p)
		if(target)
			raw_3p = replace_target_tokens(raw_3p, target)
		prefinal_3p = replace_user_tokens(raw_3p, user)
		use_3p = span_emote(span_bold("\The [name_to_use]") + " [prefinal_3p]")
	var/use_radio = get_radio_message(user)
	if(use_radio)
		if(target)
			use_radio = replace_target_tokens(use_radio, target)
		use_radio = replace_user_tokens(use_radio, user)

	var/use_range = emote_range
	if (!use_range)
		use_range = world.view

	if(ismob(user) && (use_3p || use_1p)) //Adds functionality for emotes that don't give use feedback, such as bellyrubs.
		var/mob/M = user
		if(message_type == AUDIBLE_MESSAGE)
			if(isliving(user))
				var/mob/living/L = user
				if(L.has_status(STAT_MUTED))
					act_message(M, null, MSG_SELF("You cannot say anything!"), MSG_OTHERS("[MSG_LITERAL("[name_to_use]")] opens their mouth silently!"), MSG_BLIND(emote_message_impaired), runemessage = "opens their mouth silently!")
					return
				else
					M.audible_message(message = use_3p, self_message = use_1p, deaf_message = emote_message_impaired, hearing_distance = use_range, radio_message = use_radio, runemessage = prefinal_3p)
		else
			act_message(M, null, MSG_SELF(MSG_LITERAL(use_1p)), MSG_OTHERS(MSG_LITERAL(use_3p)), MSG_BLIND(MSG_LITERAL(emote_message_impaired)), range = use_range, runemessage = MSG_LITERAL(prefinal_3p))

	do_extra(user, target)
	do_sound(user)

// Exact replacement keeps the all-caps tokens from uppercasing names and pronouns.
/datum/decl/emote/proc/replace_target_tokens(msg as text, atom/target) as text
	. = msg
	if(istype(target))
		. = replacetextEx(., "TARGET_THEM",  target.p_them())
		. = replacetextEx(., "TARGET_THEIR", target.p_their())
		. = replacetextEx(., "TARGET_SELF",  target.p_themselves())
		. = replacetextEx(., "TARGET",       span_bold("\the [target]"))

/datum/decl/emote/proc/replace_user_tokens(msg as text, atom/user) as text
	. = msg
	if(istype(user))
		. = replacetextEx(., "USER_THEM",  user.p_them())
		. = replacetextEx(., "USER_THEIR", user.p_their())
		. = replacetextEx(., "USER_SELF",  user.p_themselves())
		. = replacetextEx(., "USER",       span_bold("\the [user]"))

/datum/decl/emote/proc/get_radio_message(atom/user) as text
	if(emote_message_radio_synthetic && check_synthetic(user))
		return emote_message_radio_synthetic
	return emote_message_radio

/datum/decl/emote/proc/do_extra(atom/user, atom/target) as null
	return

/datum/decl/emote/proc/do_sound(atom/user) as null
	var/list/use_sound = get_emote_sound(user)
	if(!islist(use_sound) || length(use_sound) < 2)
		return
	var/sound_to_play = use_sound["sound"]
	if(!sound_to_play)
		return
	if(islist(sound_to_play))
		if(sound_to_play[user.gender])
			sound_to_play = sound_to_play[user.gender]
		if(islist(sound_to_play) && length(sound_to_play))
			sound_to_play = pick(sound_to_play)
	if(sound_to_play)
		if(istype(user, /mob))
			var/mob/u = user
			var/freq_to_use = STATE_GET(u, mob_misc, voice_freq)
			if(STATE_GET(u, mob_misc, emote_sound_mode) == EMOTE_SOUND_NO_FREQ)
				freq_to_use = 0
			playsound(user.loc, sound_to_play, use_sound["vol"], sound_vary, extrarange = use_sound["exr"], frequency = freq_to_use, volume_channel = use_sound["volchannel"] || VOLUME_CHANNEL_VOICE)
		else
			playsound(user.loc, sound_to_play, use_sound["vol"], sound_vary, extrarange = use_sound["exr"], frequency = null, volume_channel = use_sound["volchannel"] || VOLUME_CHANNEL_VOICE)

/datum/decl/emote/proc/mob_can_use(mob/user) as num
	return istype(user) && user.stat != DEAD && (type in user.get_available_emotes())

/datum/decl/emote/proc/can_target() as text
	return (emote_message_1p_target || emote_message_3p_target)

/datum/decl/emote/dd_SortValue()
	return key

/datum/decl/emote/proc/check_synthetic(mob/living/user) as num
	. = istype(user) && HAS_SYNTHETIC_BIOLOGY(user)
	if(!. && ishuman(user) && message_type == AUDIBLE_MESSAGE)
		var/mob/living/carbon/human/H = user
		if(H.breath_profile()?.uses_lungs)
			var/obj/item/organ/internal/lungs/L = H.organ_in(O_LUNGS)
			if(L && L.robotic == 2)	//Hard-coded to 2, incase we add lifelike robotic lungs
				. = TRUE

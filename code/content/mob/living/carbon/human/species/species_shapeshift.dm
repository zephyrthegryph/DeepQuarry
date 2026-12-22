// This is something of an intermediary species used for species that
// need to emulate the appearance of another race. Currently it is only
// used for slimes but it may be useful for changelings later.
GLOBAL_ALIST_EMPTY(wrapped_species_by_ref) //: alist(num|text = text)

CAPABILITY_TYPE(wrapped_species_form, CAP_WRAPPED_SPECIES_FORM, /datum/capability/lib/wrapped_species_form, key = NONE)
/datum/capability/lib/wrapped_species_form
	holder_hooks = HOLDER_HOOK_INIT
/datum/capability/lib/wrapped_species_form/cap_data_type()
	return /datum/cap_data/wrapped_species_form
/datum/capability/lib/wrapped_species_form/on_holder_init(datum/act/eval/A)
	var/mob/living/carbon/human/H = A.holder
	var/datum/activation/activation = cap_activation_make(H, CAP_WRAPPED_SPECIES_FORM, null)
	var/datum/cap_data/wrapped_species_form/S = cap_data(activation)
	rel_set(S, nameof(S.holder), H)
/datum/cap_data/wrapped_species_form
	var/bodytype //: text|null
	var/mob/living/carbon/human/holder
CAPABILITIES(/datum/cap_data/wrapped_species_form)
	ref_one(nameof(holder))
SETTER(/datum/cap_data/wrapped_species_form, bodytype)
/datum/cap_data/wrapped_species_form/proc/set_bodytype(value as text) as num
	if(TRACKED_UNCHANGED(bodytype, value))
		return FALSE
	bodytype = value
	if(holder)
		GLOB.wrapped_species_by_ref[handle_of(holder)] = value
	tracked_changed(src, nameof(bodytype))
	return TRUE
/// The wrapped form's record, or null while it has none. A read (the body's draw reads the bodytype through it): it never makes the record.
/mob/living/carbon/human/proc/wrapped_species_state() as /datum/cap_data/wrapped_species_form
	var/datum/activation/A = cap_activation(src, CAP_WRAPPED_SPECIES_FORM, null)
	var/datum/cap_data/wrapped_species_form/S = A?.data
	return S
/mob/living/carbon/human/proc/wrapped_bodytype() as text
	var/datum/cap_data/wrapped_species_form/S = wrapped_species_state()
	return S?.bodytype
/mob/living/carbon/human/proc/set_wrapped_bodytype(value as text) as num
	var/datum/activation/A = cap_activation_make(src, CAP_WRAPPED_SPECIES_FORM, null)
	var/datum/cap_data/wrapped_species_form/S = A ? cap_data(A) : null
	return S ? S.set_bodytype(value) : FALSE

/datum/species/shapeshifter

	inherent_verbs = list(
		/mob/living/carbon/human/proc/shapeshifter_select_shape,
		/mob/living/carbon/human/proc/shapeshifter_select_hair,
		/mob/living/carbon/human/proc/shapeshifter_select_gender
		)

	var/list/valid_transform_species //: list(text)

	base_species = SPECIES_HUMAN
	selects_bodytype = SELECTS_BODYTYPE_SHAPESHIFTER

TYPE_TABLE(/datum/species/shapeshifter, shared_table_vars, list("assisted_langs", "unarmed_types", "cold_discomfort_strings", "heat_discomfort_strings", "has_organ", "genders", "secondary_langs", "inherent_verbs", "default_emotes", "speech_sounds", "species_component", "valid_transform_species"))

/datum/species/shapeshifter/get_valid_shapeshifter_forms(mob/living/carbon/human/H)
	return list(vanity_base_fit)|valid_transform_species

/datum/species/shapeshifter/get_icobase(mob/living/carbon/human/H, get_deform as num)
	if(!H) return ..(null, get_deform)
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_icobase(H, get_deform)

/datum/species/shapeshifter/get_race_key(mob/living/carbon/human/H)
	return "[..()]-[H?.wrapped_bodytype()]"

/datum/species/shapeshifter/get_bodytype(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_bodytype(H)

/datum/species/shapeshifter/get_blood_mask(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_blood_mask(H)

/datum/species/shapeshifter/get_damage_mask(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_damage_mask(H)

/datum/species/shapeshifter/get_damage_overlays(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_damage_overlays(H)

/datum/species/shapeshifter/get_tail(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_tail(H)

/datum/species/shapeshifter/get_tail_animation(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_tail_animation(H)

/datum/species/shapeshifter/get_tail_hair(mob/living/carbon/human/H)
	if(!H) return ..()
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	return S.get_tail_hair(H)

/datum/species/shapeshifter/handle_post_spawn(mob/living/carbon/human/H)
	..()
	H.set_wrapped_bodytype(base_species)

	for(var/obj/item/organ/external/E in H.organs)
		E.sync_colour_to_human(H)

// Verbs follow.
/mob/living/carbon/human/proc/shapeshifter_select_hair() as null

	set name = "Select Hair"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (1 SECONDS))

	var/list/valid_hairstyles /*: list(text) */ = list()
	var/list/valid_facialhairstyles /*: list(text) */ = list()
	var/list/valid_gradstyles /*: list(text = text) */ = GLOB.hair_gradients
	for(var/hairstyle in GLOB.hair_styles_list)
		var/datum/sprite_accessory/S = GLOB.hair_styles_list[hairstyle]
		if(S.name == DEVELOPER_WARNING_NAME)
			continue
		if(gender == MALE && S.gender == FEMALE)
			continue
		if(gender == FEMALE && S.gender == MALE)
			continue
		if(!(species.get_bodytype(src) in S.species_allowed))
			continue
		if(!S.can_be_selected && (!client || !check_rights_for(client, R_HOLDER)))
			continue
		valid_hairstyles += hairstyle
	for(var/facialhairstyle in GLOB.facial_hair_styles_list)
		var/datum/sprite_accessory/S = GLOB.facial_hair_styles_list[facialhairstyle]
		if(S.name == DEVELOPER_WARNING_NAME)
			continue
		if(gender == MALE && S.gender == FEMALE)
			continue
		if(gender == FEMALE && S.gender == MALE)
			continue
		if(!(species.get_bodytype(src) in S.species_allowed))
			continue
		if(!S.can_be_selected && (!client || !check_rights_for(client, R_HOLDER)))
			continue
		valid_facialhairstyles += facialhairstyle


	act_message(src, null, others = span_notice("%U%'s form contorts subtly."))
	// A cancel picks none (bald, no gradient, shaved).
	shapeshifter_ask_hair(valid_hairstyles, valid_gradstyles, valid_facialhairstyles)

/// Hair, gradient and facial hair styles in turn (each only if there are any to pick).
/datum/prompt/choice/shapeshift_hair
	title = "Shapeshifter Hair"
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	var/list/grads //: list(text)
	var/list/facials //: list(text)
	var/hair //: text|null
	var/gradient //: text|null
	recheck_on_open = TRUE

/mob/living/carbon/human/proc/shapeshifter_ask_hair(list/hairs /*: list(text) */, list/grads /*: list(text = text) */, list/facials /*: list(text) */) as null
	if(!length(hairs))
		shapeshifter_ask_gradient(grads, facials)
		return
	open_request(src, /datum/prompt/choice/shapeshift_hair, PROC_REF(shapeshifter_hair_style_picked), answerer = src, question = "Select a hairstyle.", choices = hairs, grads = grads, facials = facials)

/mob/living/carbon/human/proc/shapeshifter_hair_style_picked(datum/act/request/A) as null
	var/datum/prompt/choice/shapeshift_hair/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	var/hair = A.answer ? ask.value || "Bald" : "Bald"
	shapeshifter_ask_gradient(ask.grads, ask.facials, hair)

/mob/living/carbon/human/proc/shapeshifter_ask_gradient(list/grads, list/facials, hair) as null
	if(!length(grads))
		shapeshifter_ask_facial(facials, hair)
		return
	open_request(src, /datum/prompt/choice/shapeshift_hair, PROC_REF(shapeshifter_gradient_style_picked), answerer = src, question = "Select a hair gradient style.", choices = grads, facials = facials, hair = hair)

/mob/living/carbon/human/proc/shapeshifter_gradient_style_picked(datum/act/request/A) as null
	var/datum/prompt/choice/shapeshift_hair/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	var/gradient = A.answer ? ask.value || "None" : "None"
	shapeshifter_ask_facial(ask.facials, ask.hair, gradient)

/mob/living/carbon/human/proc/shapeshifter_ask_facial(list/facials, hair as text, gradient) as null
	if(!length(facials))
		shapeshifter_hair_chosen(hair, gradient, null)
		return
	open_request(src, /datum/prompt/choice/shapeshift_hair, PROC_REF(shapeshifter_facial_style_picked), answerer = src, question = "Select a facial hair style.", choices = facials, hair = hair, gradient = gradient)

/mob/living/carbon/human/proc/shapeshifter_facial_style_picked(datum/act/request/A) as null
	var/datum/prompt/choice/shapeshift_hair/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	var/facial = A.answer ? ask.value || "Shaved" : "Shaved"
	shapeshifter_hair_chosen(ask.hair, ask.gradient, facial)

/// Applies the picked styles (null: that one wasn't asked).
/mob/living/carbon/human/proc/shapeshifter_hair_chosen(new_hair as text, new_gradient as text, new_facial as text) as null
	if(new_hair)
		change_hair(new_hair)
	if(new_gradient)
		change_hair_gradient(new_gradient)
	if(new_facial)
		change_facial_hair(new_facial)

/mob/living/carbon/human/proc/shapeshifter_select_gender() as null

	set name = "Select Gender"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	open_request(src, /datum/prompt/choice, PROC_REF(shapeshifter_gender_picked), answerer = src, title = "Shapeshifter Gender", question = "Please select a gender.", choices = list(FEMALE, MALE, NEUTER, PLURAL), ask_flags = ASK_CONSCIOUS, timeout = 0)

/// The gender identity; carries the gender picked first.
/datum/prompt/choice/shapeshift_identity
	timeout = 0
	question = "Please select a gender Identity."
	title = "Shapeshifter Gender Identity"
	choices = list(FEMALE, MALE, NEUTER, PLURAL, HERM)
	ask_flags = ASK_CONSCIOUS
	var/new_gender //: text|null

/mob/living/carbon/human/proc/shapeshifter_gender_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	open_request(src, /datum/prompt/choice/shapeshift_identity, PROC_REF(shapeshifter_gender_chosen), answerer = src, new_gender = A.answer.value)

/mob/living/carbon/human/proc/shapeshifter_gender_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/shapeshift_identity/ask = A.request
	act_message(src, null, others = span_notice("%U%'s form contorts subtly."))
	change_gender(ask.new_gender)
	change_gender_identity(A.answer.value)

/mob/living/carbon/human/proc/shapeshifter_select_shape() as null

	set name = "Select Body Shape"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	open_request(src, /datum/prompt/choice/shapeshifter_form, PROC_REF(shapeshifter_shape_chosen), answerer = src, choices = species.get_valid_shapeshifter_forms(src))

/// Picking a form. Re-checked on the answer: still conscious, and the form is still one to take.
/datum/prompt/choice/shapeshifter_form
	timeout = 0
	title = "Shapeshifter Body"
	question = "Please select a species to emulate."
	ask_flags = ASK_CONSCIOUS

/datum/prompt/choice/shapeshifter_form/recheck_extra()
	. = ..()
	if(.)
		return
	var/mob/living/carbon/human/shifter = asker || answerer
	var/choice = value
	if(!GLOB.all_species[choice] || shifter.wrapped_bodytype() == choice || !(choice in shifter.species.get_valid_shapeshifter_forms(shifter)))
		return "not a form to take"
	return null

/mob/living/carbon/human/proc/shapeshifter_shape_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	shapeshifter_change_shape(A.answer.value)

/*
/mob/living/carbon/human/proc/shapeshifter_change_shape(new_species = null)
	if(!new_species)
		return

	GLOB.wrapped_species_by_ref[handle_of(src)] = new_species
	act_message(src, null, others = span_infoplain(span_bold("%U%") + " shifts and contorts, taking the form of \a [new_species]!"))
*/

/mob/living/carbon/human/proc/shapeshifter_select_colour() as null

	set name = "Select Body Colour"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	open_request(src, /datum/prompt/color, PROC_REF(shapeshifter_colour_chosen), answerer = src, title = "Shapeshifter Colour", question = "Please select a new body color.", default = looks.skin_color, ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/carbon/human/proc/shapeshifter_colour_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	shapeshifter_set_colour(A.answer.value)

/mob/living/carbon/human/proc/shapeshifter_set_colour(new_skin as text) as null

	looks.set_skin_color(new_skin)


	for(var/obj/item/organ/external/E in organs)
		E.sync_colour_to_human(src)


/mob/living/carbon/human/proc/shapeshifter_select_hair_colors() as null

	set name = "Select Hair Colors"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	// Each colour applies as soon as it is picked; a cancel stops there.
	open_request(src, /datum/prompt/color, PROC_REF(shapeshifter_hair_color_step), answerer = src, title = "Hair Colour", question = "Please select a new hair color.", ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/carbon/human/proc/shapeshifter_hair_color_step(datum/act/request/A) as null
	if(!A.answer)
		return
	shapeshifter_set_hair_color(A.answer.value)
	open_request(src, /datum/prompt/color, PROC_REF(shapeshifter_grad_color_step), answerer = src, title = "Hair Gradient Colour", question = "Please select a new hair gradient color.", ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/carbon/human/proc/shapeshifter_grad_color_step(datum/act/request/A) as null
	if(!A.answer)
		return
	shapeshifter_set_grad_color(A.answer.value)
	open_request(src, /datum/prompt/color, PROC_REF(shapeshifter_hair_colors_done), answerer = src, title = "Facial Hair Color", question = "Please select a new facial hair color.", ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/carbon/human/proc/shapeshifter_hair_colors_done(datum/act/request/A) as null
	if(!A.answer)
		return
	shapeshifter_set_facial_color(A.answer.value)

/mob/living/carbon/human/proc/shapeshifter_set_hair_color(new_hair as text) as null

	change_hair_color(new_hair)

/mob/living/carbon/human/proc/shapeshifter_set_grad_color(new_grad as text) as null

	change_grad_color(new_grad)

/mob/living/carbon/human/proc/shapeshifter_set_facial_color(new_fhair as text) as null

	change_facial_hair_color(new_fhair)

// Replaces limbs and copies wounds
/mob/living/carbon/human/proc/shapeshifter_change_species(new_species as text) as null
	if(!species)
		return

	dna.species = new_species

	var/list/limb_exists /*: list(text = num) */ = list(
		BP_TORSO =  0,
		BP_GROIN =  0,
		BP_HEAD =   0,
		BP_L_ARM =  0,
		BP_R_ARM =  0,
		BP_L_LEG =  0,
		BP_R_LEG =  0,
		BP_L_HAND = 0,
		BP_R_HAND = 0,
		BP_L_FOOT = 0,
		BP_R_FOOT = 0
		)
	// Remember which limbs exist (wound afflictions travel with the limb itself).
	for(var/limb in organs_by_name)
		var/obj/item/organ/external/O = organs_by_name[limb]
		limb_exists[O.organ_tag] = 1

	proto_set(src, nameof(species), GLOB.all_species[new_species])
	species.create_organs(src)

	// A copy: deleting a limb that was missing before takes it out of the cache.
	for(var/limb in organs_by_name.Copy())
		var/obj/item/organ/external/O = organs_by_name[limb]
		if(QDELETED(O))
			continue // went with a deleted parent
		if(limb_exists[O.organ_tag])
			O.data.setup_from_species(GLOB.all_species[new_species])
			// sync the organ's damage with its wounds
			O.update_damages()
		else
			spent(O)

/* Our own trait system, sorry.
	if(species && mind)
		apply_traits()
*/
	return

/mob/living/carbon/human/proc/shapeshifter_select_eye_colour() as null

	set name = "Select Eye Color"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	var/current_color = looks.eyes_color
	open_request(src, /datum/prompt/color, PROC_REF(shapeshifter_eye_colour_chosen), answerer = src, title = "Eye Color", question = "Pick a new color for your eyes.", default = current_color, ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/carbon/human/proc/shapeshifter_eye_colour_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	shapeshifter_set_eye_color(A.answer.value)

/mob/living/carbon/human/proc/shapeshifter_set_eye_color(new_eyes as text) as null

	var/list/new_color_rgb_list /*: list(num) */ = hex2rgb(new_eyes)
	// First, update mob vars.
	looks.set_eyes_color(rgb(new_color_rgb_list[1], new_color_rgb_list[2], new_color_rgb_list[3]))
	// Now sync the organ's eye_colour list, if possible
	var/obj/item/organ/selected_organ = organ_in(O_EYES)
	if(istype(selected_organ, /obj/item/organ/internal/eyes))
		var/obj/item/organ/internal/eyes/eyes = selected_organ
		eyes.update_colour()


/mob/living/carbon/human/proc/shapeshifter_select_ears() as null
	set name = "Select Ears"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (1 SECONDS))
	shapeshifter_select_accessory("ears")

// Ears, tail and wings share one flow: a style, up to three colours (the second and third only
// when the first was picked) and an alpha. Each kind's vars are r_<p>, r_<p>2, r_<p>3 and a_<p>.
/mob/living/carbon/human/proc/shapeshifter_accessory_info(kind as text) as /list /*returns: list(text = text)*/
	var/static/list/info /*: list(text = list(text = text)) */ = list(
		"ears" = list("prefix" = "ears", "none" = "Normal", "pick" = "Pick some ears!", "noun" = "ear", "title" = "Ear"),
		"tail" = list("prefix" = "tail", "none" = "Normal", "pick" = "Pick a tail!", "noun" = "tail", "title" = "Tail"),
		"wings" = list("prefix" = "wing", "none" = "None", "pick" = "Pick some wings!", "noun" = "wing", "title" = "Wing"),
	)
	return info[kind]

/mob/living/carbon/human/proc/shapeshifter_accessory_styles(kind as text) as /list /*returns: list(path = /datum/sprite_accessory/ears)*/
	var/list/source /*: list(path = /datum/sprite_accessory/ears) */
	switch(kind)
		if("ears")
			source = GLOB.ear_styles_list
		if("tail")
			source = GLOB.tail_styles_list
		if("wings")
			source = GLOB.wing_styles_list
	return source

/mob/living/carbon/human/proc/shapeshifter_select_accessory(kind as text) as null
	var/list/I /*: list(text = text) */ = shapeshifter_accessory_info(kind)
	var/list/source /*: list(path = /datum/sprite_accessory/ears) */ = shapeshifter_accessory_styles(kind)
	// Construct the list of names allowed for this user.
	var/list/pretty_styles /*: list(text = null|path) */ = list()
	pretty_styles[I["none"]] = null
	for(var/path in source)
		var/datum/sprite_accessory/instance = source[path]
		if((!instance.ckeys_allowed) || (ckey in instance.ckeys_allowed))
			pretty_styles[instance.name] = path
	open_request(src, /datum/prompt/choice/shapeshift_accessory, PROC_REF(shapeshifter_accessory_style_picked), answerer = src, question = I["pick"], title = "Character Preference", choices = pretty_styles, kind = kind)

/// An accessory style, then its colours and alpha; each colour and the alpha can be skipped.
/datum/prompt/choice/shapeshift_accessory
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	var/kind //: num|text|null
	recheck_on_open = TRUE

/datum/prompt/color/shapeshift_accessory
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	var/kind //: num|text|null
	var/style_path //: path|null
	var/channel //: text|null
	var/c1 //: text|null
	var/c2 //: text|null

/datum/prompt/number/shapeshift_accessory
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	min_value = 0
	max_value = 255
	step = 1
	var/kind //: num|text|null
	var/style_path //: path|null
	var/c1 //: text|null
	var/c2 //: text|null
	var/c3 //: text|null

/mob/living/carbon/human/proc/shapeshifter_accessory_style_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/shapeshift_accessory/ask = A.request
	shapeshifter_ask_accessory_color(ask.kind, ask.choices[ask.value], 1)

/// The live colour at the opening of each channel's prompt.
/mob/living/carbon/human/proc/shapeshifter_accessory_current_color(kind as num|text, suffix as text) as text
	switch("[kind][suffix]")
		if("ears")
			return looks.ears_color
		if("ears2")
			return looks.ears_color2
		if("ears3")
			return looks.ears_color3
		if("tail")
			return looks.tail_color
		if("tail2")
			return looks.tail_color2
		if("tail3")
			return looks.tail_color3
		if("wings")
			return looks.wing_color
		if("wings2")
			return looks.wing_color2
		if("wings3")
			return looks.wing_color3

/mob/living/carbon/human/proc/shapeshifter_ask_accessory_color(kind as num|text, style_path /*: path */, channel as num, c1 as text, c2) as null
	var/list/info /*: list(text = text) */ = shapeshifter_accessory_info(kind)
	var/question
	var/title
	var/suffix
	switch(channel)
		if(1)
			question = "Pick primary [info["noun"]] color:"
			title = "[info["title"]] Color (Pri)"
			suffix = ""
		if(2)
			question = "Pick secondary [info["noun"]] color (only applies to some [info["noun"]]s):"
			title = "[info["title"]] Color (sec)"
			suffix = "2"
		if(3)
			question = "Pick tertiary [info["noun"]] color (only applies to some [info["noun"]]s):"
			title = "[info["title"]] Color (ter)"
			suffix = "3"
	open_request(src, /datum/prompt/color/shapeshift_accessory, PROC_REF(shapeshifter_accessory_color_picked), answerer = src, title = title, question = question, default = shapeshifter_accessory_current_color(kind, suffix), kind = kind, style_path = style_path, channel = channel, c1 = c1, c2 = c2)

/mob/living/carbon/human/proc/shapeshifter_accessory_color_picked(datum/act/request/A) as null
	var/datum/prompt/color/shapeshift_accessory/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	var/color = A.answer ? ask.value : ""
	switch(ask.channel)
		if(1)
			if(!color)
				shapeshifter_ask_accessory_alpha(ask.kind, ask.style_path, color)
				return
			shapeshifter_ask_accessory_color(ask.kind, ask.style_path, 2, color)
		if(2)
			shapeshifter_ask_accessory_color(ask.kind, ask.style_path, 3, ask.c1, color)
		if(3)
			shapeshifter_ask_accessory_alpha(ask.kind, ask.style_path, ask.c1, ask.c2, color)

/mob/living/carbon/human/proc/shapeshifter_ask_accessory_alpha(kind as num|text, style_path /*: path */, c1 as text, c2 as text, c3) as null
	var/list/info /*: list(text = text) */ = shapeshifter_accessory_info(kind)
	var/current_alpha
	switch(kind)
		if("ears")
			current_alpha = looks.ears_alpha
		if("tail")
			current_alpha = looks.tail_alpha
		if("wings")
			current_alpha = looks.wing_alpha
	open_request(src, /datum/prompt/number/shapeshift_accessory, PROC_REF(shapeshifter_accessory_alpha_picked), answerer = src, title = "[info["title"]] Alpha", question = "Set [info["noun"]] alpha (0-255):", default = current_alpha, kind = kind, style_path = style_path, c1 = c1, c2 = c2, c3 = c3)

/mob/living/carbon/human/proc/shapeshifter_accessory_alpha_picked(datum/act/request/A) as null
	var/datum/prompt/number/shapeshift_accessory/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	shapeshifter_accessory_chosen(ask.kind, ask.style_path, list("c1" = ask.c1, "c2" = ask.c2, "c3" = ask.c3), A.answer ? ask.value : "")

/// Applies an accessory pick: `style_path` (null: none), `colors` ("c1"/"c2"/"c3" -> "#rrggbb" or
/// empty to keep) and `alpha` (empty to keep).
/mob/living/carbon/human/proc/shapeshifter_accessory_chosen(kind as num|text, style_path /*: path */, list/colors /*: list(text = text) */, alpha as text) as null
	var/list/source /*: list(path = /datum/sprite_accessory/ears) */ = shapeshifter_accessory_styles(kind)
	var/datum/sprite_accessory/style = source[style_path]
	switch(kind)
		if("ears")
			rel_set(src, nameof(ear_style), style)
		if("tail")
			rel_set(src, nameof(tail_style), style)
		if("wings")
			rel_set(src, nameof(wing_style), style)
	var/static/list/suffixes /*: list(text = text) */ = list("c1" = "", "c2" = "2", "c3" = "3")
	for(var/key in suffixes)
		var/new_color = colors[key]
		if(!new_color)
			continue
		set_accessory_color(kind, suffixes[key], hex2rgb(new_color))
	if(alpha)
		set_accessory_alpha(kind, clamp(alpha, 0, 255))

/mob/living/carbon/human/proc/shapeshifter_select_secondary_ears() as null
	set name = "Select Secondary Ears"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return
	STATE_SET(src, cooldowns, last_special, world.time + (1 SECONDS))

	// Construct the list of names allowed for this user.
	var/list/pretty_ear_styles /*: list(text = null|path) */ = list("Normal" = null)
	for(var/path in GLOB.ear_styles_list)
		var/datum/sprite_accessory/ears/instance = GLOB.ear_styles_list[path]
		if((!instance.ckeys_allowed) || (ckey in instance.ckeys_allowed))
			pretty_ear_styles[instance.name] = path

	// Handle style pick
	open_request(src, /datum/prompt/choice, PROC_REF(shapeshifter_secondary_ears_chosen), answerer = src, title = "Character Preference", question = "Pick some ears!", choices = pretty_ear_styles, ask_flags = ASK_CONSCIOUS, timeout = 0)

/// Sets the style, then asks one colour per channel of it (a cancel keeps that channel) and the alpha.
/mob/living/carbon/human/proc/shapeshifter_secondary_ears_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/ask = A.request
	rel_set(src, nameof(ear_secondary_style), GLOB.ear_styles_list[ask.choices[ask.value]])
	var/list/defaults /*: list(text) */ = list()
	if(ear_secondary_style)
		for(var/channel in 1 to ear_secondary_style.get_color_channel_count())
			defaults += LAZYACCESS(ear_secondary_colors, channel) || "#ffffff"
	shapeshifter_next_secondary_ear_channel(defaults, list(), 0)

/datum/prompt/color/shapeshift_secondary_ears
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	var/list/defaults //: list(text)
	var/list/new_colors //: list(text)
	var/channel //: text|null
	recheck_on_open = TRUE

/datum/prompt/number/shapeshift_secondary_ears
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	min_value = 0
	max_value = 255
	step = 1
	var/list/new_colors //: list(text)
	recheck_on_open = TRUE

/mob/living/carbon/human/proc/shapeshifter_next_secondary_ear_channel(list/defaults, list/new_colors, channel as num) as null
	channel++
	if(channel > length(defaults))
		open_request(src, /datum/prompt/number/shapeshift_secondary_ears, PROC_REF(shapeshifter_secondary_ear_alpha_picked), answerer = src, question = "Set ear alpha (0-255):", title = "Ear Alpha", default = looks.ears_alpha2, new_colors = new_colors)
		return
	var/channel_name = GLOB.fancy_sprite_accessory_color_channel_names[channel]
	open_request(src, /datum/prompt/color/shapeshift_secondary_ears, PROC_REF(shapeshifter_secondary_ear_channel_picked), answerer = src, question = "Pick [channel_name]", title = "Ear Color ([channel_name])", default = defaults[channel], defaults = defaults, new_colors = new_colors, channel = channel)

/mob/living/carbon/human/proc/shapeshifter_secondary_ear_channel_picked(datum/act/request/A) as null
	var/datum/prompt/color/shapeshift_secondary_ears/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	var/color = A.answer ? ask.value : ""
	var/list/new_colors = ask.new_colors
	new_colors += color || ask.defaults[ask.channel]
	shapeshifter_next_secondary_ear_channel(ask.defaults, new_colors, ask.channel)

/mob/living/carbon/human/proc/shapeshifter_secondary_ear_alpha_picked(datum/act/request/A) as null
	var/datum/prompt/number/shapeshift_secondary_ears/ask = A.request
	if(!A.answer)
		if(ask.outcome != REQ_CANCELLED || !isnull(ask.value) || request_recheck(ask))
			return
	shapeshifter_secondary_ear_colors_chosen(ask.new_colors, A.answer ? ask.value : "")

/mob/living/carbon/human/proc/shapeshifter_secondary_ear_colors_chosen(list/new_colors /*: list(text) */, alpha as text) as null
	if(length(new_colors))
		set_ear_secondary_colors(new_colors)
	if(alpha)
		looks.set_ears_alpha2(clamp(alpha, 0, 255))

/mob/living/carbon/human/proc/shapeshifter_select_tail() as null
	set name = "Select Tail"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (1 SECONDS))
	shapeshifter_select_accessory("tail")

/mob/living/carbon/human/proc/shapeshifter_select_wings() as null
	set name = "Select Wings"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (1 SECONDS))
	shapeshifter_select_accessory("wings")

/mob/living/carbon/human/proc/promethean_select_opaqueness() as null

	set name = "Toggle Transparency"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	for(var/obj/item/organ/external/L as anything in src.organs)
		L.set_transparent(!L.transparent)
	act_message(src, null, others = span_notice("%U%'s internal composition seems to change."))

/mob/living/carbon/human/proc/shapeshifter_change_shape(new_species = null as text, visible = TRUE as num) as null //not sure if this needs to be moved to a separate file but
	if(!new_species)
		return

	dna.base_species = new_species
	var/datum/species/own_species = rel_private(src, nameof(species)) // never write through to a registered species
	own_species.set_base_species(new_species)
	set_wrapped_bodytype(new_species)
	if (visible)
		act_message(src, null, others = span_filter_notice(span_bold("%U%") + " shifts and contorts, taking the form of \a [new_species]!"))


//////////////////// Shapeshifter copy-body powers
/// Copied from the protean version, but with some tweaks to match non-protean shapeshifters such as lleill, hanner and replicants

/mob/living/carbon/human/proc/shapeshifter_regenerate() as null
	set name = "Fully Reform"
	set desc = "Reload your appearance from whatever character slot you have loaded."
	open_request(src, /datum/prompt/choice/shapeshift_reform, PROC_REF(shapeshifter_reform_confirmed), answerer = src, title = "Reformation", question = "Do you want to copy the appearance data of your currently loaded save slot?", choices = list("Reform", "Cancel"), reassemble = FALSE)

/// "Are you sure?", then whether to include flavour text and OOC notes.
/datum/prompt/choice/shapeshift_reform
	timeout = 0
	buttons = TRUE
	ask_flags = ASK_CONSCIOUS
	/// TRUE: the answers finish shapeshifter_reassemble_answered(); FALSE: shapeshifter_regenerate_answered().
	var/reassemble = FALSE as num
	var/flavour //: text|null
	recheck_on_open = TRUE

/mob/living/carbon/human/proc/shapeshifter_reform_confirmed(datum/act/request/A) as null
	if(!A.answer || A.request.value == "Cancel")
		return
	var/datum/prompt/choice/shapeshift_reform/ask = A.request
	open_request(src, /datum/prompt/choice/shapeshift_reform, PROC_REF(shapeshifter_reform_flavour_picked), answerer = src, question = "Include Flavourtext?", title = "Reformation", choices = list("Yes", "No", "Cancel"), reassemble = ask.reassemble)

/mob/living/carbon/human/proc/shapeshifter_reform_flavour_picked(datum/act/request/A) as null
	if(!A.answer || A.request.value == "Cancel")
		return
	var/datum/prompt/choice/shapeshift_reform/ask = A.request
	open_request(src, /datum/prompt/choice/shapeshift_reform, PROC_REF(shapeshifter_reform_ooc_picked), answerer = src, question = "Include OOC notes?", title = "Reformation", choices = list("Yes", "No", "Cancel"), reassemble = ask.reassemble, flavour = ask.value == "Yes")

/mob/living/carbon/human/proc/shapeshifter_reform_ooc_picked(datum/act/request/A) as null
	if(!A.answer || A.request.value == "Cancel")
		return
	var/datum/prompt/choice/shapeshift_reform/ask = A.request
	if(ask.reassemble)
		shapeshifter_reassemble_answered(ask.flavour, ask.value == "Yes")
	else
		shapeshifter_regenerate_answered(ask.flavour, ask.value == "Yes")

/mob/living/carbon/human/proc/shapeshifter_regenerate_answered(flavour as text, oocnotes as num) as null
	to_chat(src, span_notify("You begin to reform. You will need to remain still."))
	act_message(src, null, MSG_SELF(span_danger("You begin to reform.")), MSG_OTHERS(span_notify("%U% rapidly contorts and shifts!")), chat_type = MESSAGE_TYPE_INFO)
	perform_op(src, src, "shapeshifter_regenerate", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("flavour" = flavour, "oocnotes" = oocnotes))

/mob/living/carbon/human/proc/shapeshifter_regenerate_human_done(datum/act/op/A) as null
	if(client?.prefs)	//Make sure we didn't d/c
		client.prefs.vanity_copy_to(src, FALSE, A.arg("flavour"), A.arg("oocnotes"), FALSE, FALSE)
		act_message(src, null, MSG_SELF(span_danger("You have reformed.")), MSG_OTHERS(span_notify("%U% adopts a new form!")), chat_type = MESSAGE_TYPE_INFO)

/mob/living/carbon/human/proc/shapeshifter_copy_body() as null
	set name = "Copy Form"
	set desc = "If you are aggressively grabbing someone, with their consent, you can turn into a copy of them. (Without their name)."
	var/mob/living/character = src

	var/grabbing_but_not_enough
	var/mob/living/carbon/human/victim = null
	for(var/obj/item/grab/G in character)
		if(G.state < GRAB_AGGRESSIVE)
			grabbing_but_not_enough = TRUE
			return
		else
			victim = G?.grab_target()
	if (!victim)
		if (grabbing_but_not_enough)
			to_chat(character, span_warning("You need a better grip to do that!"))
		else
			to_chat(character, span_notice("You need to be aggressively grabbing someone before you can copy their form."))
		return
	if (!ishuman(victim))
		to_chat(character, span_warning("You can only perform this on human mobs!"))
		return
	if (!victim.client)
		to_chat(character, span_notice("The person you try this on must have a client!"))
		return


	to_chat(character, span_notice("Waiting for other person's consent."))
	// The victim is asked; the answer runs on us with the victim as its user.
	open_request(src, /datum/prompt/yes_no/copy_body_consent, PROC_REF(shapeshifter_copy_consent_given), answerer = victim, question = "Allow [src] to copy what you look like?", victim = victim)

/// The victim consents, then we choose whether to copy their flavour text.
/datum/prompt/yes_no/copy_body_consent
	title = "Consent"
	timeout = 0
	var/mob/living/carbon/human/victim
	var/initial_refusal //: msg

CAPABILITIES(/datum/prompt/yes_no/copy_body_consent)
	ref_one(nameof(victim), /mob/living/carbon/human)

/datum/prompt/yes_no/copy_body_consent/begin()
	initial_refusal = request_recheck(src)
	if(!initial_refusal)
		var/mob/living/carbon/human/H = owner
		initial_refusal = H.copy_body_gripping(victim) ? null : "lost grip"
	if(initial_refusal)
		request_end(src, REQ_CANCELLED, null)
		return
	return ..()

/datum/prompt/yes_no/copy_body_consent/prepare(datum/act/context)
	. = ..()
	var/mob/living/carbon/human/captured = victim
	rel_clear(src, nameof(victim))
	rel_set(src, nameof(victim), captured)

/datum/prompt/yes_no/copy_body_consent/recheck_extra()
	. = ..()
	if(.)
		return
	if(QDELETED(victim))
		return "gone"
	if(value)
		var/mob/living/carbon/human/H = owner
		return H.copy_body_gripping(victim) ? null : "lost grip"
	return null

/datum/prompt/choice/copy_body_flavour
	title = "Copy Form"
	timeout = 0
	buttons = TRUE
	ask_flags = ASK_CONSCIOUS
	var/mob/living/carbon/human/victim

CAPABILITIES(/datum/prompt/choice/copy_body_flavour)
	ref_one(nameof(victim), /mob/living/carbon/human)

/datum/prompt/choice/copy_body_flavour/prepare(datum/act/context)
	. = ..()
	var/mob/living/carbon/human/captured = victim
	rel_clear(src, nameof(victim))
	rel_set(src, nameof(victim), captured)

/datum/prompt/choice/copy_body_flavour/recheck_extra()
	. = ..()
	if(.)
		return
	if(QDELETED(victim))
		return "gone"
	if(!isnull(value))
		var/mob/living/carbon/human/H = owner
		return H.copy_body_gripping(victim) ? null : "lost grip"
	return null

/mob/living/carbon/human/proc/shapeshifter_copy_consent_given(datum/act/request/A) as null
	shapeshifter_copy_consent_step(A)

/mob/living/carbon/human/proc/shapeshifter_copy_consent_step(datum/act/request/A) as null
	var/datum/prompt/yes_no/copy_body_consent/ask = A.request
	if(ask.initial_refusal || QDELETED(ask.victim))
		return
	if(!A.answer)
		if(!isnull(ask.value) && ask.last_error == "lost grip")
			to_chat(src, span_warning("You lost your grip on [ask.victim]!"))
		else if(ask.outcome == REQ_CANCELLED && isnull(ask.value))
			to_chat(src, span_notice("They declined your request."))
		return
	if(!ask.value)
		to_chat(src, span_notice("They declined your request."))
		return
	open_request(src, /datum/prompt/choice/copy_body_flavour, PROC_REF(shapeshifter_copy_flavour_picked), answerer = src, question = "Copy [ask.victim]'s flavourtext?", choices = list("Yes", "No", "Cancel"), victim = ask.victim)

/mob/living/carbon/human/proc/shapeshifter_copy_flavour_picked(datum/act/request/A) as null
	shapeshifter_copy_flavour_step(A)

/mob/living/carbon/human/proc/shapeshifter_copy_flavour_step(datum/act/request/A) as null
	var/datum/prompt/choice/copy_body_flavour/ask = A.request
	if(QDELETED(ask.victim))
		return
	if(!A.answer)
		if(!isnull(ask.value) && ask.last_error == "lost grip")
			to_chat(src, span_warning("You lost your grip on [ask.victim]!"))
		return
	copy_body_flavour_chosen(ask.victim, ask.value)

/// TRUE while we still hold `victim` in at least an aggressive grab.
/mob/living/carbon/human/proc/copy_body_gripping(mob/living/carbon/human/victim) as num
	for(var/obj/item/grab/G in contents_of(src))
		if(G?.grab_target() == victim && G.state >= GRAB_AGGRESSIVE)
			return TRUE
	return FALSE

/mob/living/carbon/human/proc/copy_body_flavour_chosen(mob/living/carbon/human/victim, input) as null
	if(input == "Cancel")
		return
	var/flavour = input == "Yes"

	to_chat(src, span_notify("You begin to reassemble into [victim]. You will need to remain still."))
	act_message(src, victim, MSG_SELF(span_danger("You begin to reassemble into %T%.")), MSG_OTHERS(span_notify("%U% rapidly contorts and shifts!")), chat_type = MESSAGE_TYPE_INFO)
	perform_op(src, src, "shapeshifter_copy_body", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("victim" = victim, "flavour" = flavour, "from" = victim.loc))

/mob/living/carbon/human/proc/copy_body_done(datum/act/op/A) as null
	var/mob/living/carbon/human/victim = A.arg("victim")
	var/flavour = A.arg("flavour")
	if(QDELETED(victim) || victim.loc != A.arg("from"))
		return
	if (!copy_body_gripping(victim))
		to_chat(src, span_warning("You lost your grip on [victim]!"))
		return
	if(client)	//Make sure we didn't d/c
		transform_into_other_human(victim, new /datum/human_transform_options(copy_flavour = flavour, apply_bloodtype = FALSE))
		act_message(src, victim, MSG_SELF(span_danger("You have reassembled into %T%.")), MSG_OTHERS(span_notify("%U% adopts the form of %T%!")), chat_type = MESSAGE_TYPE_INFO)


/mob/living/carbon/human/proc/shapeshifter_reassemble() as null

	set name = "Complete Reform"

	if(stat || !COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))

	open_request(src, /datum/prompt/choice/shapeshift_reform, PROC_REF(shapeshifter_reform_confirmed), answerer = src, title = "Reform", question = "Are you sure you want to reform yourself? This will reset you to what you look like in your current preferences slot.", choices = list("Yes", "Cancel"), reassemble = TRUE)

/mob/living/carbon/human/proc/shapeshifter_reassemble_answered(flavour as text, oocnotes as num) as null
	to_chat(src, span_notify("You begin to reform. You will need to remain still."))
	act_message(src, null, MSG_SELF(span_danger("You begin to reform.")), MSG_OTHERS(span_notify("%U% rapidly contorts and shifts!")), chat_type = MESSAGE_TYPE_INFO)
	perform_op(src, src, "shapeshifter_reassemble", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("flavour" = flavour, "oocnotes" = oocnotes))

/mob/living/carbon/human/proc/shapeshifter_reassemble_human_done(datum/act/op/A) as null
	if (client?.prefs)
		client.prefs.vanity_copy_to(src, FALSE, A.arg("flavour"), A.arg("oocnotes"), FALSE)
		act_message(src, null, MSG_SELF(span_danger("You have reformed.")), MSG_OTHERS(span_notify("%U% adopts a new form!")), chat_type = MESSAGE_TYPE_INFO)

/// Sets one colour channel set of an ears/tail/wings accessory. `slot` is "" / "2" / "3"; `rgb` is a hex2rgb() list.
/mob/living/carbon/human/proc/set_accessory_color(kind as num|text, slot as text, list/rgb /*: list(num) */) as null
	var/colour = rgb(rgb[1], rgb[2], rgb[3])
	switch("[kind][slot]")
		if("ears")
			looks.set_ears_color(colour)
		if("ears2")
			looks.set_ears_color2(colour)
		if("ears3")
			looks.set_ears_color3(colour)
		if("tail")
			looks.set_tail_color(colour)
		if("tail2")
			looks.set_tail_color2(colour)
		if("tail3")
			looks.set_tail_color3(colour)
		if("wings")
			looks.set_wing_color(colour)
		if("wings2")
			looks.set_wing_color2(colour)
		if("wings3")
			looks.set_wing_color3(colour)

/// Sets an ears/tail/wings accessory's alpha.
/mob/living/carbon/human/proc/set_accessory_alpha(kind as num|text, alpha as num) as null
	switch(kind)
		if("ears")
			looks.set_ears_alpha(alpha)
		if("tail")
			looks.set_tail_alpha(alpha)
		if("wings")
			looks.set_wing_alpha(alpha)

/datum/species/shapeshifter/acceptance_bodytype_reads(mob/living/carbon/human/H, list/seen /*: list(text|path) */ = null)
	. = ..()
	if(!H)
		return
	var/datum/cap_data/wrapped_species_form/form = H.wrapped_species_state()
	. += list(list(form, nameof(form.bodytype)))
	var/list/visited /*: list(/datum/species/shapeshifter|path|text) */ = seen ? seen.Copy() : list()
	if(src in visited)
		return
	visited += src
	var/datum/species/S = GLOB.all_species[H.wrapped_bodytype()]
	if(S && !(S in visited))
		. += S.acceptance_bodytype_reads(H, visited)

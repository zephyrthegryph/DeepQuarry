/mob/living/simple_mob/vore/zorgoia
	drag_buckle = FALSE
	name = "zorgoia"
	desc = "It's a a reptilian mammal hybrid, known for its voracious nature and love for fruits. By more popular terms its referred to as the furry slinky!"
	tt_desc = "Zorgoyuh slinkus"
	icon = 'icons/mob/zorgoia64x32.dmi'
	icon_state = null //Overlay system will make the goias
	icon_living = null
	icon_rest = null
	icon_dead = "zorgoia-death"
	endurance = 150 //chonk
	melee_damage_lower = 5
	melee_damage_upper = 15 //Don't break my bones bro
	see_in_dark = 5
	response_help = "pets"
	response_disarm = "bops"
	response_harm = "hits"
	attacktext = list("mauled")
	friendly = list("nuzzles", "noses softly at", "noseboops", "headbumps against", "nibbles affectionately on")
	has_eye_glow = TRUE //(evil)

	default_pixel_x = 0
	pixel_x = 0
	pixel_y = 0

	can_buckle = TRUE
	mount_offset_y = 10

	var/mob/living/carbon/human/friend
	var/tamed = 0 as num
	var/tame_chance = 50 as num //It's a fiddy-fiddy default you may get a buddy pal or you may get mauled and ate. Win-win!

	color = null //color is selected when spawned

	vore_active = 1
	vore_icons = 0 //The icon system down there handles the vore belly
	vore_pounce_chance = 35
	vore_bump_chance = 25
	vore_icons = SA_ICON_LIVING | SA_ICON_REST
	vore_stomach_name = "stomach" //Might make a better vore text but have this one for now.
	vore_stomach_flavor = "You find yourself greedily gulped down into the zorgoia's stomach; the walls are surprisingly roomy in comparison to other critters of this size as their stomach makes up a majority of their long noodle shaped body. Your body contorting with the zorgoias long shape as every inch of you is tightly bound by their glowy walls."
	vore_default_contamination_flavor = "Acrid"
	vore_default_item_mode = IM_DIGEST



	//This is copypastad from protean code, hope it isnt too painful lol
	// ALLOW(instance_list): d: per-instance colours, rolled at spawn and repainted by the player
	var/list/goia_overlays = list( /* all 10 overlays, in order */ //: list(text = text)
		"zorgoia_belly" = "#FFFFFF",
		"zorgoia_main" = "#FFFFFF",
		"zorgoia_ears" = "#FFFFFF",
		"zorgoia_spots" = "#FFFFFF",
		"zorgoia_claws" = "#FFFFFF",
		"zorgoia_spines" = "#FFFFFF",
		"zorgoia_fluff" = "#FFFFFF",
		"zorgoia_underbelly" = "#FFFFFF",
		"zorgoia_eyes" = "#FFFFFF",
		"zorgoia_spike" = "#FFFFFF"
	)

	var/static/list/ear_styles = list( //: list(text)
		"null",
		"zorgoia_ears",
		"zorgoia_ears2"
	)
	var/static/list/spots_styles = list( //: list(text)
		"null",
		"zorgoia_spots",
		"zorgoia_stripes",
		"zorgoia_backline",
		"zorgoia_stars"
	)
	var/static/list/claws_styles = list( //: list(text)
		"null",
		"zorgoia_claws",
		"zorgoia_justfangs",
		"zorgoia_feetpaws"
	)
	var/static/list/spines_styles = list( //: list(text)
		"null",
		"zorgoia_spines",
		"zorgoia_tailfade"
	)
	var/static/list/fluff_styles = list( //: list(text)
		"null",
		"zorgoia_fluff",
		"zorgoia_fullhead"
	)
	var/static/list/underbelly_styles = list( //: list(text)
		"zorgoia_underbelly",
		"zorgoia_underbellystripe",
		"null"
	)
	var/static/list/eyes_styles = list( //: list(text)
		"zorgoia_eyes",
		"zorgoia_eyes2"
	)
	var/static/list/spiky_styles = list( //: list(text)
		"zorgoia_spike",
		"zorgoia_spike2"
	)
	var/static/list/belly_styles = list( //: list(text)
		"zorgoia_belly"
	)

/mob/living/simple_mob/vore/zorgoia/proc/recolor() as null //Base sprite wont need a radical menu selection
	set name = "Change Color"
	set desc = "Change your main color."
	open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick new colors:", title = "Color", default = goia_overlays["zorgoia_main"], overlay = "zorgoia_main")

/// One of the zorgoia's overlay colours, picked after its style (if it has one). The style lands with the colour.
/datum/prompt/color/goia_overlay
	ask_flags = ASK_CAPABLE
	timeout = 0
	/// The goia_overlays key holding the colour ("zorgoia_ears", ...).
	var/overlay //: text|null
	/// The goia_overlays key holding the style ("ears", ...); null: colour only.
	var/style_key //: text|null
	/// The style picked.
	var/style //: text|null

/mob/living/simple_mob/vore/zorgoia/proc/overlay_color_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/color/goia_overlay/ask = A.answer
	if(!ask.value)
		return
	if(ask.style_key)
		goia_set(ask.style_key, ask.style)
	goia_set(ask.overlay, ask.value)

/mob/living/simple_mob/vore/zorgoia/proc/appearance_switch() as null //This is just copypastas of the radial menu code, each block of code is the options for each bit of customisation... all 9 of them
	set name = "Adjust Mob Markings"
	set desc = "Change your markings and mob colors."

	var/list/options = list("Belly","Spike","Ears","Spots","Claws","Spines","Fluff","Underbelly","Eyes")
	for(var/option in options)
		LAZYSET(options, option, image('icons/effects/goia_labels.dmi', option))
	open_request(src, /datum/prompt/choice, PROC_REF(appearance_part_chosen), answerer = src, choices = options, anchor = src, radius = 60, radial = TRUE, autopick_single_option = TRUE, timeout = 0)

/// First radial answer: offer the styles of the picked part.
/mob/living/simple_mob/vore/zorgoia/proc/appearance_part_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/part = A.answer.value
	if(!part || QDELETED(src) || src.incapacitated())
		return
	var/list/options
	var/offset = -16
	switch(part)
		if("Ears")
			options = ear_styles
		if("Spots")
			options = spots_styles
		if("Claws")
			options = claws_styles
		if("Spines")
			options = spines_styles
		if("Fluff")
			options = fluff_styles
		if("Underbelly")
			options = underbelly_styles
		if("Eyes")
			options = eyes_styles
		if("Spike")
			options = spiky_styles
			offset = 0
		if("Belly")
			options = belly_styles
			offset = 0
		else
			return
	for(var/option in options)
		var/image/I = image('icons/mob/zorgoia64x32.dmi', option, dir = 4, pixel_x = offset)
		LAZYSET(options, option, I)
	open_request(src, /datum/prompt/choice/goia_style, PROC_REF(appearance_style_chosen), answerer = src, choices = options, anchor = src, radius = 90, part = part)

/// Second radial answer: pick the colour for the chosen style.
/datum/prompt/choice/goia_style
	radial = TRUE
	autopick_single_option = TRUE
	timeout = 0
	var/part //: num|text|null

/mob/living/simple_mob/vore/zorgoia/proc/appearance_style_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/goia_style/ask = A.answer
	var/choice = ask.value
	if(!choice || QDELETED(src) || src.incapacitated())
		return
	switch(ask.part)
		if("Ears")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick ears spike color:", title = "Ears Color", default = goia_overlays["zorgoia_ears"], overlay = "zorgoia_ears", style_key = "ears", style = choice)
		if("Spots")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick spot colors:", title = "Spots Color", default = goia_overlays["zorgoia_spots"], overlay = "zorgoia_spots", style_key = "spots", style = choice)
		if("Claws")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick claw colors:", title = "Claws Color", default = goia_overlays["zorgoia_claws"], overlay = "zorgoia_claws", style_key = "claws", style = choice)
		if("Spines")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick spines colors:", title = "Spines Color", default = goia_overlays["zorgoia_spines"], overlay = "zorgoia_spines", style_key = "spines", style = choice)
		if("Fluff")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick fluff colors:", title = "Fluff Color", default = goia_overlays["zorgoia_fluff"], overlay = "zorgoia_fluff", style_key = "fluff", style = choice)
		if("Underbelly")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick underbelly colors:", title = "Underbelly Color", default = goia_overlays["zorgoia_underbelly"], overlay = "zorgoia_underbelly", style_key = "underbelly", style = choice)
		if("Eyes")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick eye color:", title = "Eye Color", default = goia_overlays["zorgoia_eyes"], overlay = "zorgoia_eyes", style_key = "eyes", style = choice)
		if("Spike")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick tail spike color:", title = "Tail Color", default = goia_overlays["zorgoia_spike"], overlay = "zorgoia_spike", style_key = "spike", style = choice) //This is overlay 10, not 2, swapped with main body, im not rewriting this array
		if("Belly")
			open_request(src, /datum/prompt/color/goia_overlay, PROC_REF(overlay_color_picked), answerer = src, question = "Pick belly color:", title = "Belly Color", default = goia_overlays["zorgoia_belly"], overlay = "zorgoia_belly", style_key = "belly", style = choice)


CAPABILITIES(/mob/living/simple_mob/vore/zorgoia)
	configure(mob_rules(faction = FACTION_ZORGOIA))
	configure(living_rules(species_sounds = "None"))
	configure(living_rules(vore_capacity = 3))
	configure(butchery_rules(meat_amount = 5))
	configure(buckle_rules(max_mobs = 1, movable = TRUE, lying = FALSE))
	configure(mob_nature(pain_1p = list("yelp", "whine", "bark", "growl"), pain_3p = list("yelps", "whines", "barks", "growls")))
	ref_one(nameof(friend), /mob/living/carbon/human)
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE, "allow_mind_transfer" = TRUE))
	verb_entry(/mob/living/simple_mob/vore/zorgoia/proc/appearance_switch)
	verb_entry(/mob/living/simple_mob/vore/zorgoia/proc/recolor)
	verb_entry(/mob/living/proc/injection) //Poison sting c:
	verb_entry(/mob/living/simple_mob/vore/zorgoia/proc/export_style)
	verb_entry(/mob/living/simple_mob/vore/zorgoia/proc/import_style)
	verb_entry(/mob/living/simple_mob/proc/animal_mount, login = TRUE)
	verb_entry(/mob/living/proc/toggle_rider_reins, login = TRUE)
	op("zorgoia_hand_help", hand(), ungated(), stance(I_HELP), label("Pet"), then(PROC_REF(zorgoia_interaction_hand_help)))
	op("zorgoia_hand_grab", hand(), ungated(), stance(I_GRAB), label("Grab"), then(PROC_REF(zorgoia_interaction_hand_grab)))
	rolls(nameof(goia_overlays), PROC_REF(roll_look))

/// What its venom bite can inject (/mob/living/proc/injection).
TYPE_TABLE(/mob/living/simple_mob/vore/zorgoia, injection_reagent_table, list(REAGENT_ID_MICROCILLIN, REAGENT_ID_MACROCILLIN, REAGENT_ID_NORMALCILLIN, REAGENT_ID_NUMBENZYME, REAGENT_ID_ANDROROVIR, REAGENT_ID_GYNOROVIR, REAGENT_ID_ANDROGYNOROVIR, REAGENT_ID_STOXIN, REAGENT_ID_RAINBOWTOXIN, REAGENT_ID_PARALYSISTOXIN, REAGENT_ID_PAINENZYME))

/// The help-stance input of zorgoia_interaction_hand: the shared handler with its stance.
/mob/living/simple_mob/vore/zorgoia/proc/zorgoia_interaction_hand_help(datum/act/op/A) as num
	return zorgoia_interaction_hand(A, I_HELP)

/// The grab-stance input of zorgoia_interaction_hand: the shared handler with its stance.
/mob/living/simple_mob/vore/zorgoia/proc/zorgoia_interaction_hand_grab(datum/act/op/A) as num
	return zorgoia_interaction_hand(A, I_GRAB)

/// The zorgoia is all overlays: one tinted layer per body part, stacked in this order (the belly last, on top).
/mob/living/simple_mob/vore/zorgoia/draw(datum/look/look)
	..()
	if(stat == DEAD)
		look.set_plane(MOB_LAYER)
		return
	look.set_plane(ABOVE_MOB_PLANE)
	look.overlay(look_overlay_image(icon, "[goia_overlays["main"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_main"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["ears"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_ears"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["spots"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_spots"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["claws"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_claws"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["spines"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_spines"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["fluff"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_fluff"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["eyes"]][resting ? "-rest" : null]", FLOAT_LAYER, PLANE_LIGHTING_ABOVE, pixel_x = -16, color = goia_overlays["zorgoia_eyes"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["spike"]][resting ? "-rest" : null]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_spike"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["belly"]][resting ? "-rest" : (vore_fullness ? "-[vore_fullness]" : null)]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_belly"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "[goia_overlays["underbelly"]][resting ? "-rest" : (vore_fullness ? "-[vore_fullness]" : null)]", MOB_LAYER, MOB_PLANE, pixel_x = -16, color = goia_overlays["zorgoia_underbelly"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))

/// Sets one entry of the overlay table; the table is replaced whole so the tracked write is seen.
/// Each spawned zorgoia looks its own (rolls()): a style for each part, its body colour on most layers, its spine colour on two.
/mob/living/simple_mob/vore/zorgoia/proc/roll_look(datum/roller/R) as /list /*returns: list(text = null|text)*/
	var/static/list/goia_colors /*: list(text) */ = list("#1a00ff", "#6c5bff", "#ff00fe", "#ff0000", "#00d3ff", "#00ff7c", "#00ff35", "#e1ff00", "#ff9f00", "#393939")
	var/bodycolor = R.choose(goia_colors)
	var/spines = R.choose(goia_colors)
	var/list/table /*: list(text = null|text) */ = goia_overlays.Copy()
	table["main"] = "zorgoia_main"
	table["zorgoia_main"] = bodycolor
	table["ears"] = R.choose(ear_styles)
	table["zorgoia_ears"] = bodycolor
	table["spots"] = R.choose(spots_styles)
	table["zorgoia_spots"] = R.choose(goia_colors)
	table["claws"] = R.choose(claws_styles)
	table["zorgoia_claws"] = spines
	table["spines"] = R.choose(spines_styles)
	table["zorgoia_spines"] = spines
	table["fluff"] = R.choose(fluff_styles)
	table["zorgoia_fluff"] = bodycolor
	table["underbelly"] = R.choose(underbelly_styles)
	table["zorgoia_underbelly"] = bodycolor
	table["eyes"] = R.choose(eyes_styles)
	table["zorgoia_eyes"] = "#[R.choose(list("FF0000", "FF7F00", "FFFF00", "00FF00", "0000FF", "4B0082", "8F00FF"))]"
	table["spike"] = R.choose(spiky_styles)
	table["zorgoia_spike"] = R.hex_colour(0, 255)
	table["belly"] = R.choose(belly_styles)
	table["zorgoia_belly"] = bodycolor
	return table

/mob/living/simple_mob/vore/zorgoia/proc/goia_set(key as text, value as text) as null
	var/list/table /*: list(text = text) */ = goia_overlays.Copy()
	table[key] = value
	set_goia_overlays(table)

/// Old attack_hand (ran before the gate): help pets/tames, grab is refused while alive and AI-run. FALSE = default touch.
/mob/living/simple_mob/vore/zorgoia/proc/zorgoia_interaction_hand(datum/act/op/A, stance as text) as num
	var/mob/living/carbon/human/M = A.actor
	switch(stance)
		if(I_HELP)
			if(stat != DEAD)
				if(hud_of(M)?.zone_sel?.selecting == BP_GROIN)
					if(M.vore_bellyrub(src))
						return OP_OK
				act_message(M, src, null, MSG_OTHERS(span_notice("%U% [response_help] %T%.")))
				if(ai_brain)
					var/datum/ai_brain/AI = ai_brain
					AI.lose_target()  // sleep-style state — drop current target
					if(prob(tame_chance))
						AI.set_attack_on_sight(FALSE)
						rel_set(src, nameof(friend), M)
						AI.set_follow(friend)
						if(tamed != 1)
							tamed = 1
							set_faction(mob_rules_of(M).faction)
			return OP_OK

		if(I_GRAB)
			if(stat != DEAD)
				if((ai_brain != null))
					var/datum/ai_brain/AI = ai_brain
					audible_emote("growls disapprovingly at [M].")
					if(M == friend)
						AI.lose_follow()
						rel_clear(src, nameof(friend))
					return OP_OK
			return OP_DECLINE

	return OP_DECLINE

/mob/living/simple_mob/vore/zorgoia/Login()
	. = ..()
	if(!riding_datum)
		rel_set(src, nameof(riding_datum), new /datum/riding/simple_mob(src))
	movement_cooldown = 0

/mob/living/simple_mob/vore/zorgoia/on_death(gibbed as num) //are they going to be ok?
	. = ..()

/mob/living/simple_mob/vore/zorgoia/tamed
	tamed = TRUE

/mob/living/simple_mob/vore/zorgoia/proc/export_style() as null
	set name = "Export style string"
	set desc = "Export a string of text that can be used to instantly get the current style back using the import style verb"
	var/output_style = jointext(list(
		goia_overlays["zorgoia_main"],
		goia_overlays["main"], // No alt styles for it currently
		goia_overlays["zorgoia_ears"],
		goia_overlays["ears"],
		goia_overlays["zorgoia_spots"],
		goia_overlays["spots"],
		goia_overlays["zorgoia_claws"],
		goia_overlays["claws"],
		goia_overlays["zorgoia_spines"],
		goia_overlays["spines"],
		goia_overlays["zorgoia_fluff"],
		goia_overlays["fluff"],
		goia_overlays["zorgoia_underbelly"],
		goia_overlays["underbelly"],
		goia_overlays["zorgoia_eyes"],
		goia_overlays["eyes"],
		goia_overlays["zorgoia_spike"],
		goia_overlays["spike"],
		goia_overlays["zorgoia_belly"],
		goia_overlays["belly"]), ";")
	to_chat(src, span_notice("Exported style string is \" [output_style] \". Use this to get the same style in the future with import style"))

/mob/living/simple_mob/vore/zorgoia/proc/import_style() as null
	set name = "Import style string"
	set desc = "Import a string of text that was made using the import style verb to get back that style"
	open_request(src, /datum/prompt/text, PROC_REF(import_style_entered), answerer = src, title = "Style loading", question = "Paste the style string you exported with Export Style.", max_len = 250, timeout = 0)

/mob/living/simple_mob/vore/zorgoia/proc/import_style_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/input_style = A.answer.value
	input_style = sanitizeSafe(input_style)
	if(input_style)
		var/list/input_style_list = splittext(input_style, ";")
		if((LAZYLEN(input_style_list) == 20) /* && (input_style_list[2] in main_styles) */ \
					&& (input_style_list[4] in ear_styles) && (input_style_list[6] in spots_styles) && (input_style_list[8] in claws_styles) \
					&& (input_style_list[10] in spines_styles) && (input_style_list[12] in fluff_styles) && (input_style_list[14] in underbelly_styles) \
					&& (input_style_list[16] in eyes_styles) && (input_style_list[18] in spiky_styles) &&  (input_style_list[20] in belly_styles))
			try
				if(rgb2num(input_style_list[1]))
					goia_set("zorgoia_main", input_style_list[1])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			// goia_overlays["main"] = input_style_list[2] // We only have one yet
			try
				if(rgb2num(input_style_list[3]))
					goia_set("zorgoia_ears", input_style_list[3])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("ears", input_style_list[4])
			try
				if(rgb2num(input_style_list[5]))
					goia_set("zorgoia_spots", input_style_list[5])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("spots", input_style_list[6])
			try
				if(rgb2num(input_style_list[7]))
					goia_set("zorgoia_claws", input_style_list[7])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("claws", input_style_list[8])
			try
				if(rgb2num(input_style_list[9]))
					goia_set("zorgoia_spines", input_style_list[9])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("spines", input_style_list[10])
			try
				if(rgb2num(input_style_list[11]))
					goia_set("zorgoia_fluff", input_style_list[11])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("fluff", input_style_list[12])
			try
				if(rgb2num(input_style_list[13]))
					goia_set("zorgoia_underbelly", input_style_list[13])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("underbelly", input_style_list[14])
			try
				if(rgb2num(input_style_list[15]))
					goia_set("zorgoia_eyes", input_style_list[15])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("eyes", input_style_list[16])
			try
				if(rgb2num(input_style_list[17]))
					goia_set("zorgoia_spike", input_style_list[17])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			input_style_list["spike"] = input_style_list[18]
			try
				if(rgb2num(input_style_list[19]))
					goia_set("zorgoia_belly", input_style_list[19])
			catch // ALLOW(silent_catch): invalid player-entered colour is ignored
			goia_set("belly", input_style_list[20])
		

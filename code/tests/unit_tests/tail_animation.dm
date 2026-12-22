// Animated tails (code/modules/mob/living/carbon/human/human_look.dm): a sprite whose icon state has several
// frames is drawn with them (the picture moves in game), a still one is not. The draw once rendered every tail as the still frame.

/// The frames `state` of `file` has, from the icon's source (the .dmi.toml beside its png): 1 for a still state. A DMI does not tell
/// DM how many frames a state holds, so the source is the oracle.
/datum/unit_test/proc/ta_source_frames(file /*: /icon|text */, state as text) as num
	var/path = "[file]"
	var/at = findtext(path, "icons/")
	if(!at)
		return 0
	path = copytext(path, at)
	if(copytext(path, 1, 11) == "icons/gen/")
		path = "icons/[copytext(path, 11)]"
	var/list/lines = splittext(file2text("[path].toml") || "", "\n")
	var/seeking = "name = \"[state]\""
	var/found = FALSE
	for(var/line in lines)
		line = trim(line)
		if(!found)
			found = (line == seeking)
			continue
		if(copytext(line, 1, 10) == "frames = ")
			return text2num(copytext(line, 10))
		if(copytext(line, 1, 8) == "\[\[state")
			break
	return found ? 1 : 0

/// How many different pictures the first `count` frames of `state` of `file` hold.
/datum/unit_test/proc/ta_distinct(file /*: /icon|text */, state as text, count as num) as num
	var/list/seen = list()
	for(var/frame in 1 to count)
		var/icon/I = icon(file, state, SOUTH, frame)
		var/list/pixels = list("[I.Width()]x[I.Height()]")
		for(var/x in 1 to I.Width())
			for(var/y in 1 to I.Height())
				pixels += "[I.GetPixel(x, y)]"
		seen[md5(jointext(pixels, ","))] = TRUE
	return length(seen)

/// The sprite of a tail layer: the first picture the layer is made of (its parts after it are the extra overlays and the emissive blockers).
/datum/unit_test/proc/ta_sprite(image/layer_image) as /mutable_appearance
	if(!layer_image)
		return null
	for(var/part in layer_image.overlays)
		var/mutable_appearance/MA = new(part)
		if(MA.plane == FLOAT_PLANE)
			return MA

/// The tail the human shows facing south (its lower layer). A species tail keeps only the facings of its layer, and that picture is baked off the main
/// thread (human_bake.dm): the tail is left out until the bake lands, so wait for it (a baked picture is one state, HUMAN_BAKE_STATE).
/datum/unit_test/proc/ta_south_tail(mob/living/carbon/human/H) as /mutable_appearance
	refresh_flush()
	hb_settle()
	return ta_sprite(H.look_layers()[TAIL_LOWER_LAYER])

/// Asserts the drawn `layer` plays `state` of `file` (a multi-frame state) with every frame the source has. `drawn_state` is the state
/// the image names: a species tail names its state in the whole sheet, a coloured custom tail is a composed icon of that one state ("").
/datum/unit_test/proc/ta_assert_animated(mutable_appearance/drawn, file /*: /icon|text */, state as text, label as text, drawn_state = state as text) as null
	if(!drawn)
		return Fail("[label]: nothing was drawn", __FILE__, __LINE__)
	if((drawn.icon_state || "") != drawn_state)
		return Fail("[label]: drew state '[drawn.icon_state]', expected '[drawn_state]'", __FILE__, __LINE__)
	var/frames = ta_source_frames(file, state)
	if(frames <= 1)
		return Fail("[label]: '[state]' has [frames] frames in its source, not an animated state", __FILE__, __LINE__)
	var/source = ta_distinct(file, state, frames)
	var/got = ta_distinct(drawn.icon, drawn_state, frames)
	if(got != source)
		return Fail("[label]: the drawn '[state]' keeps [got] of the source's [source] distinct frames", __FILE__, __LINE__)

/// Asserts the drawn `layer` is the still `state` (one frame in its source).
/datum/unit_test/proc/ta_assert_still(mutable_appearance/drawn, file /*: /icon|text */, state as text, label as text, drawn_state = state as text) as null
	if(!drawn)
		return Fail("[label]: nothing was drawn", __FILE__, __LINE__)
	if((drawn.icon_state || "") != drawn_state)
		return Fail("[label]: drew state '[drawn.icon_state]', expected '[drawn_state]'", __FILE__, __LINE__)
	var/frames = ta_source_frames(file, state)
	if(frames != 1)
		return Fail("[label]: '[state]' has [frames] frames in its source, not a still state", __FILE__, __LINE__)

/datum/unit_test/tail_animation_style

/datum/unit_test/tail_animation_style/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	H.set_species(SPECIES_HUMAN)
	H.set_dir(SOUTH)
	var/datum/sprite_accessory/tail/style = GLOB.tail_styles_list[/datum/sprite_accessory/tail/rabbit]
	hd_set(H, "tail_style", style)
	refresh_flush()
	var/image/resting_layer = H.look_layers()[TAIL_LOWER_LAYER]
	var/resting = ta_sprite(resting_layer)
	ta_assert_still(resting, style.icon, style.icon_state, "rabbit tail at rest", "")
	H.toggle_tail(TRUE)
	refresh_flush()
	var/image/wagging_layer = H.look_layers()[TAIL_LOWER_LAYER]
	TEST_ASSERT(wagging_layer != resting_layer, "wagging draws another tail")
	ta_assert_animated(ta_sprite(wagging_layer), style.icon, style.ani_state, "rabbit tail wagging", "")
	H.toggle_tail(FALSE)
	refresh_flush()
	TEST_ASSERT(H.look_layers()[TAIL_LOWER_LAYER] == resting_layer, "a tail that stopped wagging is the resting tail again")

/datum/unit_test/tail_animation_species

/datum/unit_test/tail_animation_species/Run()
	test_driver_begin()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	H.set_species(SPECIES_UNATHI)
	H.set_dir(SOUTH)
	refresh_flush()
	var/file = H.species.get_tail_animation(H)
	var/tail = H.species.get_tail(H)
	var/idle = "[tail]_idle[H.tail_idle_variant()]"
	ta_assert_animated(ta_south_tail(H), file, idle, "unathi tail on its own", HUMAN_BAKE_STATE)
	H.animate_tail_stop()
	refresh_flush()
	ta_assert_still(ta_south_tail(H), file, "[tail]_static", "unathi tail stopped", HUMAN_BAKE_STATE)
	H.animate_tail_start()
	refresh_flush()
	TEST_ASSERT(findtext(H.tail_anim_state, "[tail]_slow"), "a wagging species tail plays its slow loop, got [H.tail_anim_state]")
	ta_assert_animated(ta_south_tail(H), file, H.tail_anim_state, "unathi tail wagging", HUMAN_BAKE_STATE)
	H.death()
	refresh_flush()
	ta_assert_still(ta_south_tail(H), file, "[tail]_static", "dead unathi tail", HUMAN_BAKE_STATE)
	test_driver_end()

#define LOADOUT_BAN_STRING "Custom loadout"

/datum/gear_tweak/proc/get_contents(metadata /*: json|path|/datum|null */) as text
	return

/// The metadata an older save holds for this tweak, in today's form. Called when a saved loadout is read; must give the same answer when
/// called again on its own result.
/datum/gear_tweak/proc/migrate_metadata(metadata as text) /*returns: param(metadata)|text*/
	return metadata

/// Migrates every tweak's saved metadata of `G` in `meta` (keyed by the tweak's 1-based index).
/proc/gear_tweaks_migrate_meta(datum/gear/G, list/meta) as null
	if(!islist(meta))
		return
	for(var/i in 1 to length(G.gear_tweaks))
		var/datum/gear_tweak/gt = LAZYACCESS(G.gear_tweaks, i)
		if(!isnull(meta["[i]"]))
			meta["[i]"] = gt.migrate_metadata(meta["[i]"])

/// A gear tweak's questions as a sequence. The step keyed "value" lands in `value` (and a second answer keyed "detail" in `detail`);
/// keyed "[i]" answers are read with get("[i]"). Callers that need their own state on the answer subtype this with typed vars and hand
/// ask_metadata() an instance (see /datum/ask_sequence/gear_tweak/loadout).
/datum/ask_sequence/gear_tweak
	var/value //: json|path|null
	var/detail //: text|null
	/// The metadata before the change.
	var/metadata //: json|path|/datum|/client|null
	/// Called as on_changed(user, new_value, sequence) when the answers give a new value.
	var/datum/requester
	var/on_changed as text|null

CAPABILITIES(/datum/ask_sequence/gear_tweak)
	ref_one(nameof(requester))

/// The questions a change of this tweak asks: a list of ask_sequence() steps (question_step() specs, see gear_ask_*()), or null when there is
/// nothing to ask. `gear` is the gear datum, when known. ask_metadata() runs them and hands the answers to metadata_answered().
/datum/gear_tweak/proc/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text) as /list /*returns: list(list(text = json|/datum|path))*/
	return null

/// The new metadata from the answers to metadata_steps() (seq.value, seq.detail, seq.get("[i]")), or null to keep it. The old metadata is
/// seq.metadata.
/datum/gear_tweak/proc/metadata_answered(datum/ask_sequence/gear_tweak/seq) /*returns: json|path*/
	return seq.value

/// Asks `user` for a new value of this tweak. When they finish, `on_changed` is called on `requester` as (user, new_value, sequence); a
/// cancel changes nothing. `sequence` is an optional /datum/ask_sequence/gear_tweak subtype instance carrying the caller's own typed
/// state. `common_fields` are request fields every question gets (the re-checks: usable_state, ask_flags). Returns FALSE when there is
/// nothing to ask.
/datum/gear_tweak/proc/ask_metadata(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title as text, datum/requester, on_changed as text, datum/ask_sequence/gear_tweak/sequence, list/common_fields /*: list(text = text) */) as num
	PROC_SLOT(on_changed)
	var/list/steps = metadata_steps(user, metadata, gear, title || "Character Preference")
	if(!length(steps))
		return FALSE
	var/datum/ask_sequence/gear_tweak/seq = sequence || new /datum/ask_sequence/gear_tweak
	seq.metadata = metadata
	rel_set(seq, nameof(seq.requester), requester)
	seq.on_changed = on_changed
	var/result = ask_sequence_begin(src, seq, user, isatom(requester) ? requester : null, steps, PROC_REF(metadata_sequence_done), null, common_fields, null)
	return !istext(result)

/datum/gear_tweak/proc/metadata_sequence_done(datum/ask_sequence/gear_tweak/seq) as null
	var/new_value = metadata_answered(seq)
	if(isnull(new_value))
		return
	var/datum/requester = seq.requester
	if(!requester || QDELETED(requester))
		return
	PLANNED_CALL(requester, seq.on_changed)(seq.actor(), new_value, seq) // on_changed is ask_metadata()'s proc-ref slot field

// Step builders for metadata_steps().

/proc/gear_ask_choice(key as text, title as text, message as text, list/choices, default) as /list /*returns: list(text = json|/datum|path)*/
	return question_step(key, /datum/prompt/choice, title = title, question = message, choices = choices, default = default)

/proc/gear_ask_color(key as text, title as text, message as text, default /*: text */) as /list /*returns: list(text = json|/datum|path)*/
	return question_step(key, /datum/prompt/color, title = title, question = message, default = default)

/proc/gear_ask_text(key as text, title as text, message as text, default /*: text */, max_length = MAX_MESSAGE_LEN as num, multiline = FALSE as num) as /list /*returns: list(text = json|/datum|path)*/
	return question_step(key, /datum/prompt/text, title = title, question = message, default = default, max_len = max_length, multiline = multiline, name_text = (max_length <= MAX_NAME_LEN))

/datum/gear_tweak/proc/get_default() /*returns: json|path*/
	return

/datum/gear_tweak/proc/tweak_gear_data(metadata /*: json|path|/datum|null */, datum/gear_data) as null
	return

/datum/gear_tweak/proc/tweak_item(obj/item/I, metadata /*: json|path|/datum|null */) as num|text
	return

// --- Inline-editing virtual dispatch (loadout TGUI) ----------------------
//
// Tweaks that want to expose a React inline widget (dropdown, text, boolean,
// color) override these two procs. The loadout editor calls them
// polymorphically — no istype chain.
//
// get_inline_choices() returns a flat list of valid options for a dropdown,
// or null when the tweak doesn't support inline editing (must use the modal
// tgui_input_X flow via get_metadata).
//
// validate_inline_value(value, user) sanity-checks (and may normalise) a
// value coming back from the React widget. Returns either:
//   - PREF_UPDATE_REJECTED if the value is invalid
//   - the (possibly normalised) value to persist
// Default rejects everything so a subtype must explicitly opt in.

/datum/gear_tweak/proc/get_inline_choices() as /list /*returns: list(text|num|path)*/
	return null

/datum/gear_tweak/proc/validate_inline_value(value /*: json */, mob/user) /*returns: param(value)|num|text|list(json|path)*/
	return PREF_UPDATE_REJECTED

/*
* Colour of a non-clothing item (a towel, nail polish, a wheelchair). Clothing is recoloured only through its colour channels
* (/datum/gear_tweak/channels); clothing_gear_has_no_colour_tweak keeps this off anything with channels.
*/

/datum/gear_tweak/color
	var/list/valid_colors //: list(text)

/datum/gear_tweak/color/New(list/valid_colors /*: list(text) */)
	src.valid_colors = valid_colors
	..()

/datum/gear_tweak/color/get_contents(metadata /*: json|path|/datum|null */)
	return "Color: <font color='[metadata]'>&#11044;</font>"

/datum/gear_tweak/color/get_default()
	return valid_colors ? valid_colors[1] : COLOR_GRAY

/datum/gear_tweak/color/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	if(valid_colors)
		return list(gear_ask_choice("value", title, "Choose a color.", valid_colors, metadata))
	return list(gear_ask_color("value", title, "Choose a color.", metadata))

/datum/gear_tweak/color/tweak_item(obj/item/I, metadata /*: json|path|/datum|null */)
	if(valid_colors && !(metadata in valid_colors))
		return
	if(!metadata || (metadata == "#ffffff"))
		return
	if(istype(I))
		I.add_atom_colour(metadata, FIXED_COLOUR_PRIORITY)
	else
		I.set_color(metadata)

/*
* Clothing colour channels (clothing_channels.dm). Metadata: a list of up to 3 entries, one per channel, each "#rrggbb", a palette
* slot name (the channel follows that slot) or "" (the channel stays as drawn). spawn_item() resolves slot names before tweak_item().
*/

/datum/gear_tweak/channels

/datum/gear_tweak/channels/get_default()
	return null

/datum/gear_tweak/channels/get_contents(metadata /*: json|path|/datum|null */)
	if(!islist(metadata) || !length(metadata))
		return "Colours: as drawn"
	return "Colours: [jointext(metadata, ", ")]"

/datum/gear_tweak/channels/tweak_item(obj/item/I, metadata /*: json|path|/datum|null */)
	if(islist(metadata) && istype(I))
		I.apply_clothing_channels(metadata)

/// A choice from the loadout window cleaned for saving: at most 3 entries, each a colour, a palette slot name or "". Null when nothing is chosen.
/proc/clothing_channel_clean_choice(list/picked) as /list /*returns: list(text)*/
	if(!islist(picked))
		return null
	var/list/cleaned = list()
	var/any = FALSE
	for(var/i in 1 to min(length(picked), CLOTHING_CHANNELS_MAX))
		var/entry = color_slot_type(picked[i]) ? picked[i] : (clothing_channel_normal_hex(picked[i]) || "")
		cleaned += entry
		any = any || length(entry)
	return any ? cleaned : null

/*
* Path adjustment
*/

/datum/gear_tweak/path
	var/list/valid_paths //: list(path)

/datum/gear_tweak/path/New(list/valid_paths /*: list(path) */)
	src.valid_paths = valid_paths
	..()

/datum/gear_tweak/path/get_contents(metadata /*: json|path|/datum|null */)
	return "Type: [metadata]"

/datum/gear_tweak/path/get_default()
	return valid_paths[1]

/datum/gear_tweak/path/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return list(gear_ask_choice("value", title, "Choose a type.", valid_paths, metadata))

/datum/gear_tweak/path/tweak_gear_data(metadata /*: json|path|/datum|null */, datum/gear_data/gear_data)
	if(!(metadata in valid_paths))
		return
	gear_data.path = valid_paths[metadata]
	gear_data.variant = null

/*
* Content adjustment
*/

/datum/gear_tweak/contents
	var/list/valid_contents //: list(list(text = path /obj/item))

/datum/gear_tweak/contents/New()
	valid_contents = args.Copy()
	..()

/datum/gear_tweak/contents/get_contents(metadata /*: json|path|/datum|null */)
	return "Contents: [english_list(metadata, and_text = ", ")]"

/datum/gear_tweak/contents/get_default()
	. = list()
	for(var/i = 1 to valid_contents.len)
		. += "Random"

/datum/gear_tweak/contents/metadata_steps(mob/user, list/metadata /*: list(text|num|path) */, datum/gear/gear, title = "Character Preference" as text)
	. = list()
	for(var/i = 1 to valid_contents.len)
		. += list(gear_ask_choice("[i]", title, "Choose an entry.", valid_contents[i] + list("Random", "None"), LAZYACCESS(metadata, i)))

/datum/gear_tweak/contents/metadata_answered(datum/ask_sequence/gear_tweak/seq)
	. = list()
	for(var/i = 1 to valid_contents.len)
		var/entry = seq.get("[i]")
		if(!entry)
			return null
		. += entry

/datum/gear_tweak/contents/tweak_item(obj/item/I, list/metadata /*: list(text|num|path) */)
	if(metadata.len != valid_contents.len)
		return
	for(var/i = 1 to valid_contents.len)
		var/path
		var/list/contents /*: list(text = path /obj/item) */ = valid_contents[i]
		if(metadata[i] == "Random")
			path = pick(contents)
			path = contents[path]
		else if(metadata[i] == "None")
			continue
		else
			path = 	contents[metadata[i]]
		if(!path)
			var/mob/user = ismob(I.loc) ? I.loc : I.loc?.loc
			if(istype(user))
				to_chat(user, span_warning("The content \"[metadata[i]]\" from \"[I]\" does no longer exist and has not been loaded. Please replace it in the character setup."))
			continue
		new path(I)

/*
* Ragent adjustment
*/

/datum/gear_tweak/reagents
	var/list/valid_reagents //: list(text = text)

/datum/gear_tweak/reagents/New(list/reagents /*: list(text = text) */)
	valid_reagents = reagents.Copy()
	..()

/datum/gear_tweak/reagents/get_contents(metadata /*: json|path|/datum|null */)
	return "Reagents: [metadata]"

/datum/gear_tweak/reagents/get_default()
	return "Random"

/datum/gear_tweak/reagents/metadata_steps(mob/user, metadata as text, datum/gear/gear, title = "Character Preference" as text)
	return list(gear_ask_choice("value", title, "Choose an entry.", valid_reagents + list("Random", "None"), metadata))

/datum/gear_tweak/reagents/tweak_item(obj/item/I, metadata as text)
	if(metadata == "None")
		return
	if(metadata == "Random")
		. = valid_reagents[pick(valid_reagents)]
	else
		. = valid_reagents[metadata]
	I.reagents.add_reagent(., I.reagents.get_free_space())

//Custom name and description code
/*
Custom Name
*/


/datum/gear_tweak/custom_name
	var/list/valid_custom_names //: list(text)

/datum/gear_tweak/custom_name/New(list/valid_custom_names /*: list(text) */)
	src.valid_custom_names = valid_custom_names
	..()

/datum/gear_tweak/custom_name/get_contents(metadata /*: json|path|/datum|null */)
	return "Name: [metadata]"

/datum/gear_tweak/custom_name/get_default()
	return ""

/datum/gear_tweak/custom_name/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	if(jobban_isbanned(user, LOADOUT_BAN_STRING))
		to_chat(user, span_warning("You are banned from using custom loadout names/descriptions."))
		return null
	if(valid_custom_names)
		return list(gear_ask_choice("value", title, "Choose an item name.", valid_custom_names, metadata))
	return list(gear_ask_text("value", "Item Name", "Choose the item's name. Leave it blank to use the default name.", metadata, MAX_LNAME_LEN, FALSE))

/datum/gear_tweak/custom_name/metadata_answered(datum/ask_sequence/gear_tweak/seq)
	var/answer = seq.value
	if(isnull(answer))
		return null
	return answer ? answer : get_default()

/datum/gear_tweak/custom_name/tweak_item(obj/item/I, metadata /*: json|path|/datum|null */)
	if(!metadata)
		return I.name
	I.name = metadata

/*
Custom Description
*/

/datum/gear_tweak/custom_desc
	var/list/valid_custom_desc //: list(text)

/datum/gear_tweak/custom_desc/New(list/valid_custom_desc /*: list(text) */)
	src.valid_custom_desc = valid_custom_desc
	..()

/datum/gear_tweak/custom_desc/get_contents(metadata /*: json|path|/datum|null */)
	return "Description: [metadata]"

/datum/gear_tweak/custom_desc/get_default()
	return ""

/datum/gear_tweak/custom_desc/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	if(jobban_isbanned(user, LOADOUT_BAN_STRING))
		to_chat(user, span_warning("You are banned from using custom loadout names/descriptions."))
		return null
	if(valid_custom_desc)
		return list(gear_ask_choice("value", title, "Choose an item description.", valid_custom_desc, metadata))
	return list(gear_ask_text("value", "Item Description", "Choose the item's description. Leave it blank to use the default description.", metadata, MAX_MESSAGE_LEN, TRUE))

/datum/gear_tweak/custom_desc/metadata_answered(datum/ask_sequence/gear_tweak/seq)
	var/answer = seq.value
	if(isnull(answer))
		return null
	return answer ? answer : get_default()

/datum/gear_tweak/custom_desc/tweak_item(obj/item/I, metadata /*: json|path|/datum|null */)
	if(!metadata)
		return I.desc
	I.desc = metadata

/*
Toggle Digestable
*/


/datum/gear_tweak/toggle_digestable

/datum/gear_tweak/toggle_digestable/get_contents(metadata /*: json|path|/datum|null */)
	return "Digestable: [metadata ? "Yes" : "No"]"

/datum/gear_tweak/toggle_digestable/get_default()
	return TRUE

/datum/gear_tweak/toggle_digestable/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return list(question_step("value", /datum/prompt/choice, title = "Toggle Digestable", question = "Turn digestable on or off", choices = list("Enable", "Disable", "Cancel"), buttons = TRUE))

/datum/gear_tweak/toggle_digestable/metadata_answered(datum/ask_sequence/gear_tweak/seq)
	switch(seq.value)
		if("Enable")
			return TRUE
		if("Disable")
			return FALSE
	return null

/datum/gear_tweak/toggle_digestable/tweak_item(obj/item/I, metadata /*: json|path|/datum|null */)
	if(isnull(metadata))
		return item_rules_of(I).digestable
	I.set_digestable(metadata)

//end of custom description

/datum/gear_tweak/tablet
	var/static/list/ValidProcessors = list(/obj/item/computer_hardware/processor_unit/small) //: list(path /obj/item/computer_hardware/processor_unit)
	var/static/list/ValidBatteries = list(/obj/item/computer_hardware/battery_module/nano, /obj/item/computer_hardware/battery_module/micro, /obj/item/computer_hardware/battery_module) //: list(path /obj/item/computer_hardware/battery_module)
	var/static/list/ValidHardDrives = list(/obj/item/computer_hardware/hard_drive/micro, /obj/item/computer_hardware/hard_drive/small, /obj/item/computer_hardware/hard_drive) //: list(path /obj/item/computer_hardware/hard_drive)
	var/static/list/ValidNetworkCards = list(/obj/item/computer_hardware/network_card, /obj/item/computer_hardware/network_card/advanced) //: list(path /obj/item/computer_hardware/network_card)
	var/static/list/ValidNanoPrinters = list(null, /obj/item/computer_hardware/nano_printer) //: list(null|path /obj/item/computer_hardware/nano_printer)
	var/static/list/ValidCardSlots = list(null, /obj/item/computer_hardware/card_slot) //: list(null|path /obj/item/computer_hardware/card_slot)
	var/static/list/ValidTeslaLinks = list(null, /obj/item/computer_hardware/tesla_link) //: list(null|path /obj/item/computer_hardware/tesla_link)

/datum/gear_tweak/tablet/get_contents(list/metadata /*: list(text|num|path) */)
	var/list/names /*: list(text) */ = list()
	var/obj/O /*: path /obj|null */ = ValidProcessors[metadata[1]]
	if(O)
		names += initial(O.name)
	O = ValidBatteries[metadata[2]]
	if(O)
		names += initial(O.name)
	O = ValidHardDrives[metadata[3]]
	if(O)
		names += initial(O.name)
	O = ValidNetworkCards[metadata[4]]
	if(O)
		names += initial(O.name)
	O = ValidNanoPrinters[metadata[5]]
	if(O)
		names += initial(O.name)
	O = ValidCardSlots[metadata[6]]
	if(O)
		names += initial(O.name)
	O = ValidTeslaLinks[metadata[7]]
	if(O)
		names += initial(O.name)
	return "[english_list(names, and_text = ", ")]"

/datum/gear_tweak/tablet/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return computer_hardware_steps("Tablet Gear", list(ValidProcessors, ValidBatteries, ValidHardDrives, ValidNetworkCards, ValidNanoPrinters, ValidCardSlots, ValidTeslaLinks))

/datum/gear_tweak/tablet/metadata_answered(datum/ask_sequence/gear_tweak/seq)
	return computer_hardware_answered(seq, list(ValidProcessors, ValidBatteries, ValidHardDrives, ValidNetworkCards, ValidNanoPrinters, ValidCardSlots, ValidTeslaLinks))

/datum/gear_tweak/tablet/get_default()
	// ALLOW(sys_const_list_alloc): default metadata stored into a player\'s loadout preferences, where it is saved and edited per character; each caller needs its own list
	return list(1, 1, 1, 1, 1, 1, 1)

/datum/gear_tweak/tablet/tweak_item(obj/item/modular_computer/tablet/I, list/metadata /*: list(text|num|path) */)
	if(ValidProcessors[metadata[1]])
		var/processor_unit_type /*: path /obj/item/computer_hardware/processor_unit */ = ValidProcessors[metadata[1]]
		rel_set(I, nameof(I.processor_unit), new processor_unit_type(I))
	if(ValidBatteries[metadata[2]])
		var/battery_module_type /*: path /obj/item/computer_hardware/battery_module */ = ValidBatteries[metadata[2]]
		rel_set(I, nameof(I.battery_module), new battery_module_type(I))
		I.battery_module.charge_to_full()
	if(ValidHardDrives[metadata[3]])
		var/hard_drive_type /*: path /obj/item/computer_hardware/hard_drive */ = ValidHardDrives[metadata[3]]
		rel_set(I, nameof(I.hard_drive), new hard_drive_type(I))
	if(ValidNetworkCards[metadata[4]])
		var/network_card_type /*: path /obj/item/computer_hardware/network_card */ = ValidNetworkCards[metadata[4]]
		rel_set(I, nameof(I.network_card), new network_card_type(I))
	if(ValidNanoPrinters[metadata[5]])
		var/nano_printer_type /*: path /obj/item/computer_hardware/nano_printer */ = ValidNanoPrinters[metadata[5]]
		rel_set(I, nameof(I.nano_printer), new nano_printer_type(I))
	if(ValidCardSlots[metadata[6]])
		var/card_slot_type /*: path /obj/item/computer_hardware/card_slot */ = ValidCardSlots[metadata[6]]
		rel_set(I, nameof(I.card_slot), new card_slot_type(I))
	if(ValidTeslaLinks[metadata[7]])
		var/tesla_link_type /*: path /obj/item/computer_hardware/tesla_link */ = ValidTeslaLinks[metadata[7]]
		rel_set(I, nameof(I.tesla_link), new tesla_link_type(I))

/datum/gear_tweak/laptop
	var/static/list/ValidProcessors = list(/obj/item/computer_hardware/processor_unit/small, /obj/item/computer_hardware/processor_unit) //: list(path /obj/item/computer_hardware/processor_unit)
	var/static/list/ValidBatteries = list(/obj/item/computer_hardware/battery_module, /obj/item/computer_hardware/battery_module/advanced, /obj/item/computer_hardware/battery_module/super) //: list(path /obj/item/computer_hardware/battery_module)
	var/static/list/ValidHardDrives = list(/obj/item/computer_hardware/hard_drive, /obj/item/computer_hardware/hard_drive/advanced, /obj/item/computer_hardware/hard_drive/super) //: list(path /obj/item/computer_hardware/hard_drive)
	var/static/list/ValidNetworkCards = list(/obj/item/computer_hardware/network_card, /obj/item/computer_hardware/network_card/advanced) //: list(path /obj/item/computer_hardware/network_card)
	var/static/list/ValidNanoPrinters = list(null, /obj/item/computer_hardware/nano_printer) //: list(null|path /obj/item/computer_hardware/nano_printer)
	var/static/list/ValidCardSlots = list(null, /obj/item/computer_hardware/card_slot) //: list(null|path /obj/item/computer_hardware/card_slot)
	var/static/list/ValidTeslaLinks = list(null, /obj/item/computer_hardware/tesla_link) //: list(null|path /obj/item/computer_hardware/tesla_link)

/datum/gear_tweak/laptop/get_contents(list/metadata /*: list(text|num|path) */)
	var/list/names /*: list(text) */ = list()
	var/obj/O /*: path /obj|null */ = ValidProcessors[metadata[1]]
	if(O)
		names += initial(O.name)
	O = ValidBatteries[metadata[2]]
	if(O)
		names += initial(O.name)
	O = ValidHardDrives[metadata[3]]
	if(O)
		names += initial(O.name)
	O = ValidNetworkCards[metadata[4]]
	if(O)
		names += initial(O.name)
	O = ValidNanoPrinters[metadata[5]]
	if(O)
		names += initial(O.name)
	O = ValidCardSlots[metadata[6]]
	if(O)
		names += initial(O.name)
	O = ValidTeslaLinks[metadata[7]]
	if(O)
		names += initial(O.name)
	return "[english_list(names, and_text = ", ")]"

/datum/gear_tweak/laptop/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return computer_hardware_steps("Laptop Gear", list(ValidProcessors, ValidBatteries, ValidHardDrives, ValidNetworkCards, ValidNanoPrinters, ValidCardSlots, ValidTeslaLinks))

/datum/gear_tweak/laptop/metadata_answered(datum/ask_sequence/gear_tweak/seq)
	return computer_hardware_answered(seq, list(ValidProcessors, ValidBatteries, ValidHardDrives, ValidNetworkCards, ValidNanoPrinters, ValidCardSlots, ValidTeslaLinks))

/// A modular computer's parts are picked one slot at a time; the metadata is each pick's index.
/proc/computer_hardware_part_names(list/parts) as /list /*returns: list(text = num)*/
	. = list()
	var/counter = 1
	for(var/i in parts)
		if(i)
			var/obj/O = i
			.[initial(O.name)] = counter++
		else
			.["None"] = counter++

/proc/computer_hardware_steps(title as text, list/slots /*: list(list(null|path)|list(path)) */) as /list /*returns: list(list(text = json|/datum|path))*/
	var/static/list/questions /*: list(text) */ = list("Choose a processor:", "Choose a battery:", "Choose a hard drive:", "Choose a network card:", "Choose a nanoprinter:", "Choose a card slot:", "Choose a tesla link:")
	. = list()
	for(var/i in 1 to length(slots))
		. += list(gear_ask_choice("[i]", title, questions[i], computer_hardware_part_names(slots[i]), null))

/proc/computer_hardware_answered(datum/ask_sequence/seq, list/slots /*: list(list(null|path)|list(path)) */) as /list /*returns: list(num)*/
	. = list()
	for(var/i in 1 to length(slots))
		var/list/names = computer_hardware_part_names(slots[i])
		. += names[seq.get("[i]")]

/datum/gear_tweak/laptop/get_default()
	// ALLOW(sys_const_list_alloc): default metadata stored into a player\'s loadout preferences, where it is saved and edited per character; each caller needs its own list
	return list(1, 1, 1, 1, 1, 1, 1)

/datum/gear_tweak/laptop/tweak_item(obj/item/modular_computer/laptop/preset/I, list/metadata /*: list(text|num|path) */)
	if(ValidProcessors[metadata[1]])
		var/processor_unit_type /*: path /obj/item/computer_hardware/processor_unit */ = ValidProcessors[metadata[1]]
		rel_set(I, nameof(I.processor_unit), new processor_unit_type(I))
	if(ValidBatteries[metadata[2]])
		var/battery_module_type /*: path /obj/item/computer_hardware/battery_module */ = ValidBatteries[metadata[2]]
		rel_set(I, nameof(I.battery_module), new battery_module_type(I))
		I.battery_module.charge_to_full()
	if(ValidHardDrives[metadata[3]])
		var/hard_drive_type /*: path /obj/item/computer_hardware/hard_drive */ = ValidHardDrives[metadata[3]]
		rel_set(I, nameof(I.hard_drive), new hard_drive_type(I))
	if(ValidNetworkCards[metadata[4]])
		var/network_card_type /*: path /obj/item/computer_hardware/network_card */ = ValidNetworkCards[metadata[4]]
		rel_set(I, nameof(I.network_card), new network_card_type(I))
	if(ValidNanoPrinters[metadata[5]])
		var/nano_printer_type /*: path /obj/item/computer_hardware/nano_printer */ = ValidNanoPrinters[metadata[5]]
		rel_set(I, nameof(I.nano_printer), new nano_printer_type(I))
	if(ValidCardSlots[metadata[6]])
		var/card_slot_type /*: path /obj/item/computer_hardware/card_slot */ = ValidCardSlots[metadata[6]]
		rel_set(I, nameof(I.card_slot), new card_slot_type(I))
	if(ValidTeslaLinks[metadata[7]])
		var/tesla_link_type /*: path /obj/item/computer_hardware/tesla_link */ = ValidTeslaLinks[metadata[7]]
		rel_set(I, nameof(I.tesla_link), new tesla_link_type(I))

/datum/gear_tweak/implant_location
	var/static/list/bodypart_names_to_tokens = list( //: list(text=text)
		"head" =       BP_HEAD,
		"upper body" = BP_TORSO,
		"lower body" = BP_GROIN,
		"left hand" =  BP_L_HAND,
		"left arm" =   BP_L_ARM,
		"right hand" = BP_R_HAND,
		"right arm" =  BP_R_ARM,
		"left foot" =  BP_L_FOOT,
		"left leg" =   BP_L_LEG,
		"right foot" = BP_R_FOOT,
		"right leg" =  BP_R_LEG
	)
	var/static/list/bodypart_tokens_to_names = list( //: list(text = text)
		BP_HEAD =       "head",
		BP_TORSO =      "upper body",
		BP_GROIN =      "lower body",
		BP_LEFT_HAND =  "left hand",
		BP_LEFT_ARM =   "left arm",
		BP_RIGHT_HAND = "right hand",
		BP_RIGHT_ARM =  "right arm",
		BP_LEFT_FOOT =  "left foot",
		BP_LEFT_LEG =   "left leg",
		BP_RIGHT_FOOT = "right foot",
		BP_RIGHT_LEG =  "right leg"
	)

// getter so the loadout editor can access this without tripping
// DreamChecker's spurious unused_var on the cast var (static-var reads
// don't count as "uses" of the instance).
/datum/gear_tweak/implant_location/proc/get_bodypart_names_to_tokens() as /list /*returns: list(text = text)*/
	return bodypart_names_to_tokens

/datum/gear_tweak/implant_location/get_default()
	return bodypart_names_to_tokens[1]

/datum/gear_tweak/implant_location/tweak_item(obj/item/implant/I, metadata as text)
	if(istype(I))
		I.initialize_loc = bodypart_names_to_tokens[metadata] || BP_TORSO

/datum/gear_tweak/implant_location/get_contents(metadata /*: json|path|/datum|null */)
	return "Location: [metadata]"

/datum/gear_tweak/implant_location/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return list(gear_ask_choice("value", "Implant Location", "Select a bodypart for the implant to be implanted inside.", bodypart_names_to_tokens, null))

/datum/gear_tweak/collar_tag/get_contents(metadata /*: json|path|/datum|null */)
	return "Tag: [metadata]"

/datum/gear_tweak/collar_tag/get_default()
	return ""

/datum/gear_tweak/collar_tag/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return list(gear_ask_text("value", title, "Choose the tag text.", metadata, MAX_NAME_LEN, FALSE))

/datum/gear_tweak/collar_tag/tweak_item(obj/item/clothing/accessory/collar/C, metadata /*: json|path|/datum|null */)
	if(metadata == "")
		return ..()
	else
		C.initialize_tag(metadata)

// --- Inline-editing overrides ---------------------------------------------
//
// Each tweak that supports inline editing in the loadout TGUI panel
// overrides get_inline_choices (for dropdowns) and/or validate_inline_value
// (for any value coming back from a React widget). See base proc comments
// on /datum/gear_tweak.

/datum/gear_tweak/path/get_inline_choices()
	return valid_paths ? assoc_to_keys(valid_paths) : list()

/datum/gear_tweak/path/validate_inline_value(value /*: json */, mob/user)
	if(!(value in valid_paths))
		return PREF_UPDATE_REJECTED
	return value

/datum/gear_tweak/reagents/get_inline_choices()
	return (valid_reagents ? assoc_to_keys(valid_reagents) : list()) + list("Random", "None")

/datum/gear_tweak/reagents/validate_inline_value(value /*: json */, mob/user)
	if(value != "Random" && value != "None" && !(value in valid_reagents))
		return PREF_UPDATE_REJECTED
	return value

/datum/gear_tweak/implant_location/get_inline_choices()
	return assoc_to_keys(bodypart_names_to_tokens)

/datum/gear_tweak/implant_location/validate_inline_value(value /*: json */, mob/user)
	if(!(value in bodypart_names_to_tokens))
		return PREF_UPDATE_REJECTED
	return value

/datum/gear_tweak/toggle_digestable/validate_inline_value(value /*: json */, mob/user)
	return value ? TRUE : FALSE

/datum/gear_tweak/color/validate_inline_value(value /*: json */, mob/user)
	// Hex sanity check — "#rrggbb" (7), "#rgb" (4), "#rrggbbaa" (9).
	if(!istext(value) || length(value) < 4 || length(value) > 9 || copytext(value, 1, 2) != "#")
		return PREF_UPDATE_REJECTED
	return value

/datum/gear_tweak/custom_name/validate_inline_value(value /*: json */, mob/user)
	return validate_loadout_text(value, user)

/datum/gear_tweak/custom_desc/validate_inline_value(value /*: json */, mob/user)
	return validate_loadout_text(value, user)

/datum/gear_tweak/collar_tag/validate_inline_value(value /*: json */, mob/user)
	return validate_loadout_text(value, user)

/// Shared text validator for custom_name / custom_desc / collar_tag.
/// Empty submissions reset to default; jobban-restricted; HTML-stripped;
/// multibyte-safe length-capped at MAX_MESSAGE_LEN.
/proc/validate_loadout_text(value /*: json */, mob/user) /*returns: param(value)|num|text*/
	if(!istext(value))
		value = ""
	if(jobban_isbanned(user, LOADOUT_BAN_STRING))
		return PREF_UPDATE_REJECTED
	value = strip_html_simple(value)
	if(length_char(value) > MAX_MESSAGE_LEN)
		value = copytext_char(value, 1, MAX_MESSAGE_LEN + 1)
	return value

#undef LOADOUT_BAN_STRING

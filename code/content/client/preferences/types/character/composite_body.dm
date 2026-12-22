// migrated: composite body data — body_markings, flavor_texts,
// flavour_texts_robot, ear_secondary_colors.

/datum/preference/body_markings
	savefile_key = "body_markings"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE

/datum/preference/body_markings/create_default_value()
	return list()

/// A save from before a marking was renamed or merged comes back under the marking's current id (body_marking_renames()).
/datum/preference/body_markings/pref_deserialize(input /*: json */, datum/preferences/preferences)
	if(!islist(input))
		return list()
	return migrate_saved_body_markings(input)

/// Saved body marking ids (a marking's name) that the catalog renamed or merged away: old id -> current id. A merged
/// id was the same sprite as the marking it maps to on fewer body parts, so it comes back as that marking with only
/// its old parts shown (the merged ids come first, then the plain renames, which only fix names). Never remove an entry:
/// a character saved before the change still carries the old id.
GLOBAL_LIST_INIT(body_marking_renames, list( //: list(text = text)
	"Bandage, Groin 2 (Teshari)" = "Bandage, Groin 2",
	"Bandage, Groin 3 (Teshari)" = "Bandage, Groin 3",
	"Bandage, Torso 3 (Teshari)" = "Bandage, Torso 3",
	"Bishop - Rook lights (body)" = "Bishop - Rook Lights",
	"Bishop - Rook lights (head)" = "Bishop - Rook Lights",
	"Bridge" = "Monoeye",
	"Digitigrade leg and foot gloss (Only works with digitigrade legs)" = "Digitigrade Gloss",
	"Hephaestus - Athena FBP Panels (body)" = "Hephaestus - Athena FBP Panels",
	"Hephaestus - Athena FBP Panels (head)" = "Hephaestus - Athena FBP Panels",
	"Modular Longsock (left arm)" = "Modular Longsocks",
	"Modular Longsock (left leg)" = "Modular Longsocks",
	"Modular Longsock (right arm)" = "Modular Longsocks",
	"Modular Longsock (right leg)" = "Modular Longsocks",
	"RACS Spectre FBP Panels (body)" = "RACS Spectre FBP Panels",
	"RACS Spectre FBP Panels (head)" = "RACS Spectre FBP Panels",
	"Tattoo (Campbell, L.Arm)" = "Tattoo (Campbell, Arms/Legs)",
	"Tattoo (Campbell, L.Leg)" = "Tattoo (Campbell, Arms/Legs)",
	"Tattoo (Campbell, R.Arm)" = "Tattoo (Campbell, Arms/Legs)",
	"Tattoo (Campbell, R.Leg)" = "Tattoo (Campbell, Arms/Legs)",
	"Tyranid Head (Armor)" = "Tyranid Body (Armor)",
	"Tyranid Head (Use with Armor)" = "Tyranid Body (Use with Armor)",
	"Tyranid Legs (Armor)" = "Tyranid Body (Armor)",
	"Tyranid Legs (Use with Armor)" = "Tyranid Body (Use with Armor)",
	"Vox Beak (Normal)" = "Vox Beak",
	"Vox scales" = "Vox Talons",
	"Ward - Spirit FBP Lights (body)" = "Ward - Spirit FBP Lights",
	"Ward - Spirit FBP Lights (head)" = "Ward - Spirit FBP Lights",
	"Ward - Spirit FBP Panels (body)" = "Ward - Spirit FBP Panels",
	"Ward - Spirit FBP Panels (head)" = "Ward - Spirit FBP Panels",
	"Abs definition" = "Abs Definition",
	"Akula snout" = "Akula Snout",
	"all head highlights (Vulp)" = "All Head Highlights (Vulp)",
	"Alternate Vox Eyes" = "Vox Eyes (Alternate)",
	"Alternate Vox scales" = "Vox Scales (Alternate)",
	"Augment (Abdomen Ports)(Teshari)" = "Augment (Abdomen Ports, Teshari)",
	"Augment (Chest Ports)(Teshari)" = "Augment (Chest Ports, Teshari)",
	"Back stripes" = "Back Stripes",
	"backsail" = "Back Sail",
	"bee stripes" = "Bee Stripes",
	"Belly and butt" = "Belly and Butt",
	"belly crest (Vulp)" = "Belly Crest (Vulp)",
	"belly fur (Vulp)" = "Belly Fur (Vulp)",
	"bird face cheeks (nev)" = "Bird Face Cheeks (Nevrean)",
	"bird of prey beak, large (nev)" = "Bird of Prey Beak, Large (Nevrean)",
	"bird of prey beak, small (nev)" = "Bird of Prey Beak, Small (Nevrean)",
	"Bishop - Rook lights" = "Bishop - Rook Lights",
	"Blank round face (use with monster mouth)" = "Blank Round Face (Use with Monster Mouth)",
	"Body gloss (digitigrade legs)" = "Digitigrade Gloss",
	"Body gloss (digitigrade legs, additive)" = "Digitigrade Gloss (Additive)",
	"Body tonage" = "Body Tonage",
	"Body toning (for emergency contrast loss)" = "Body Toning (High Contrast)",
	"Bust definition" = "Bust Definition",
	"Bust definition outline only" = "Bust Definition Outline Only",
	"Bust definition translucent" = "Bust Definition Translucent",
	"Bustier definition" = "Bustier Definition",
	"Bustier definition outline only" = "Bustier Definition Outline Only",
	"Bustier definition translucent" = "Bustier Definition Translucent",
	"Catwoman chest stripes" = "Catwoman Chest Stripes",
	"Catwoman groin stripes" = "Catwoman Groin Stripes",
	"Catwoman left leg stripes" = "Catwoman Left Leg Stripes",
	"Catwoman right leg stripes" = "Catwoman Right Leg Stripes",
	"Cloven hooves" = "Cloven Hooves",
	"Cobra hood (small)" = "Cobra Hood (Small)",
	"Color Bands (Face) (Human)" = "Color Bands (Face, Human)",
	"Corvid beak" = "Corvid Beak",
	"Corvid belly" = "Corvid Belly",
	"Cow markings" = "Cow Markings",
	"Cow nose" = "Cow Nose",
	"Cyber Band (Use w/ Cybertech head)" = "Cyber Band (Use w/ Cybertech Head)",
	"Deer face" = "Deer Face",
	"Digitigrade Big Spots Left(Only works with digitigrade legs)" = "Digitigrade Big Spots (Left)",
	"Digitigrade Big Spots Right(Only works with digitigrade legs)" = "Digitigrade Big Spots (Right)",
	"Digitigrade Bony Plates(Only works with digitigrade legs)" = "Digitigrade Bony Plates",
	"Digitigrade fox legs (Only works with digitigrade legs)" = "Digitigrade Fox Legs",
	"Digitigrade Full Left Leg(Only works with digitigrade legs)" = "Digitigrade Full Leg (Left)",
	"Digitigrade Full Right Leg(Only works with digitigrade legs)" = "Digitigrade Full Leg (Right)",
	"Digitigrade Gradient, Legs (Only works with digitigrade legs)" = "Digitigrade Gradient",
	"Digitigrade Hooves (Only works with digitigrade legs)" = "Digitigrade Hooves",
	"Digitigrade Long Socks Left(Only works with digitigrade legs)" = "Digitigrade Long Socks (Left)",
	"Digitigrade Long Socks Right(Only works with digitigrade legs)" = "Digitigrade Long Socks (Right)",
	"Digitigrade Medium Socks Left(Only works with digitigrade legs)" = "Digitigrade Medium Socks (Left)",
	"Digitigrade Medium Socks Right(Only works with digitigrade legs)" = "Digitigrade Medium Socks (Right)",
	"Digitigrade Short Socks Left(Only works with digitigrade legs)" = "Digitigrade Short Socks (Left)",
	"Digitigrade Short Socks Right(Only works with digitigrade legs)" = "Digitigrade Short Socks (Right)",
	"Digitigrade Small Spots Left(Only works with digitigrade legs)" = "Digitigrade Small Spots (Left)",
	"Digitigrade Small Spots Right(Only works with digitigrade legs)" = "Digitigrade Small Spots (Right)",
	"Digitigrade Stripes Left(Only works with digitigrade legs)" = "Digitigrade Stripes (Left)",
	"Digitigrade Stripes Right(Only works with digitigrade legs)" = "Digitigrade Stripes (Right)",
	"Digitigrade tiger legs (Only works with digitigrade legs)" = "Digitigrade Tiger Legs",
	"Digitigrade Toes Left(Only works with digitigrade legs)" = "Digitigrade Toes (Left)",
	"Digitigrade Toes Right(Only works with digitigrade legs)" = "Digitigrade Toes (Right)",
	"dino horn" = "Dino Horn",
	"ears and face (Vulp)" = "Ears and Face (Vulp)",
	"Eggnerd FBP panels" = "Eggnerd FBP Panels",
	"Erebus - Hellscout FBP Panels (head)" = "Erebus - Hellscout FBP Panels (Head)",
	"Erebus - Hellscout FBP Panels (legs)" = "Erebus - Hellscout FBP Panels (Legs)",
	"Erebus - Hellscout FBP Panels (upper body)" = "Erebus - Hellscout FBP Panels (Upper Body)",
	"Eye mask" = "Eye Mask",
	"eye mask (anime eyes)" = "Eye Mask (Anime Eyes)",
	"face (Vulp)" = "Face (Vulp)",
	"face, alt. (Vulp)" = "Face, Alt. (Vulp)",
	"face, vulp (Lips)" = "Lips (Vulp)",
	"Female Nevrean beak" = "Nevrean Beak (Female)",
	"finch beak (nev)" = "Finch Beak (Nevrean)",
	"Fingerless socks" = "Fingerless Socks",
	"Fingers and toes" = "Fingers and Toes",
	"full belly fur (Vulp)" = "Full Belly Fur (Vulp)",
	"Full body gloss" = "Full Body Gloss",
	"Full body gloss (additive)" = "Full Body Gloss (Additive)",
	"full head recolor (nev)" = "Full Head Recolor (Nevrean)",
	"full wide chest fur (Vulp)" = "Full Wide Chest Fur (Vulp)",
	"Groin to mouth marking" = "Groin to Mouth",
	"Hands,Feet,Belly Color (Major)" = "Hands, Feet, Belly Color (Major)",
	"Hands,Feet,Belly Color (Major, Female)" = "Hands, Feet, Belly Color (Major, Female)",
	"Hands,Feet,Belly Color (Minor)" = "Hands, Feet, Belly Color (Minor)",
	"Hazard Sign (Left side of Belly)" = "Hazard Sign (Left Side of Belly)",
	"Hazard Sign (Right side of Belly)" = "Hazard Sign (Right Side of Belly)",
	"heart face (nev)" = "Heart Face (Nevrean)",
	"Hephaestus - Athena lights" = "Hephaestus - Athena Lights",
	"Heterochromia (left eye)" = "Heterochromia (Left Eye)",
	"Heterochromia (right eye)" = "Heterochromia (Right Eye)",
	"Heterochromia (Teshari) (left eye)" = "Heterochromia (Left Eye, Teshari)",
	"Heterochromia (Teshari) (right eye)" = "Heterochromia (Right Eye, Teshari)",
	"inner arms" = "Inner Arms",
	"inner thighs" = "Inner Thighs",
	"inner thighs (digitigrade)" = "Digitigrade Inner Thighs",
	"Internal Organs - Heart,Lungs" = "Internal Organs - Heart, Lungs",
	"Jagged snout" = "Jagged Snout",
	"Jagged teeth" = "Jagged Teeth",
	"knees to chest" = "Knees to Chest",
	"leg coverings (nev/rap)" = "Leg Coverings (Nevrean/Rapala)",
	"Lizard snout (sharp)" = "Lizard Snout (Sharp)",
	"Male Nevrean beak" = "Nevrean Beak (Male)",
	"Modified Tattoo (Circle, Legs)" = "Tattoo (Circle, Legs)",
	"mole whiskers" = "Mole Whiskers",
	"Monster mouth" = "Monster Mouth",
	"nevrean beak" = "Nevrean Beak",
	"Nipples (closer)" = "Nipples (Closer)",
	"Nipples (lower)" = "Nipples (Lower)",
	"nose (Vulp)" = "Nose (Vulp)",
	"Nose Color, alt. (Taj)" = "Nose Color, Alt. (Taj)",
	"nose, short (Vulp)" = "Nose, Short (Vulp)",
	"Orca Body (female)" = "Orca Body (Female)",
	"Otie face" = "Otie Face",
	"Otie nose" = "Otie Nose",
	"Otter face" = "Otter Face",
	"Otter nose" = "Otter Nose",
	"parrot beak (nev)" = "Parrot Beak (Nevrean)",
	"pelican beak (nev)" = "Pelican Beak (Nevrean)",
	"pelican beak pouch (nev)" = "Pelican Beak Pouch (Nevrean)",
	"Rapala leg coloring" = "Rapala Leg Coloring",
	"Rapala leg Feather" = "Rapala Leg Feather",
	"Replikant Paneling - SynthFlesh (body)" = "Replikant Paneling - SynthFlesh (Body)",
	"Replikant Paneling - SynthFlesh (groin)" = "Replikant Paneling - SynthFlesh (Groin)",
	"Saber teeth" = "Saber Teeth",
	"Scar, Back Small (Center)(Teshari)" = "Scar, Back Small (Center, Teshari)",
	"Scar, Chest Large (Left)(Teshari)" = "Scar, Chest Large (Left, Teshari)",
	"Scar, Chest Large (Right)(Teshari)" = "Scar, Chest Large (Right, Teshari)",
	"Scar, Chest Small (Left)(Teshari)" = "Scar, Chest Small (Left, Teshari)",
	"Scar, Chest Small (Right)(Teshari)" = "Scar, Chest Small (Right, Teshari)",
	"Scar, Forehead (Left)(Teshari)" = "Scar, Forehead (Left, Teshari)",
	"Scar, Forehead (Right)(Teshari)" = "Scar, Forehead (Right, Teshari)",
	"Scar, Left Arm (Lower)(Teshari)" = "Scar, Left Arm (Lower, Teshari)",
	"Scar, Left Arm (Rear)(Teshari)" = "Scar, Left Arm (Rear, Teshari)",
	"Scar, Left Arm (Upper)(Teshari)" = "Scar, Left Arm (Upper, Teshari)",
	"Scar, Left Leg (Lower)(Teshari)" = "Scar, Left Leg (Lower, Teshari)",
	"Scar, Left Leg (Rear)(Teshari)" = "Scar, Left Leg (Rear, Teshari)",
	"Scar, Left Leg (Upper)(Teshari)" = "Scar, Left Leg (Upper, Teshari)",
	"Scar, Muzzle" = "Scar, Muzzle (Teshari)",
	"Scar, Over Eye (Left)(Teshari)" = "Scar, Over Eye (Left, Teshari)",
	"Scar, Over Eye (Right)(Teshari)" = "Scar, Over Eye (Right, Teshari)",
	"Scar, Right Arm (Lower)(Teshari)" = "Scar, Right Arm (Lower, Teshari)",
	"Scar, Right Arm (Rear)(Teshari)" = "Scar, Right Arm (Rear, Teshari)",
	"Scar, Right Arm (Upper)(Teshari)" = "Scar, Right Arm (Upper, Teshari)",
	"Scar, Right Leg (Lower)(Teshari)" = "Scar, Right Leg (Lower, Teshari)",
	"Scar, Right Leg (Rear)(Teshari)" = "Scar, Right Leg (Rear, Teshari)",
	"Scar, Right Leg (Upper)(Teshari)" = "Scar, Right Leg (Upper, Teshari)",
	"Shaggy mane/feathers" = "Shaggy Mane/Feathers",
	"Shepherd back" = "Shepherd Back",
	"Shepherd snout" = "Shepherd Snout",
	"Short otie nose" = "Short Otie Nose",
	"sloog head" = "Sloog Head",
	"snout stripe (Vulp)" = "Snout Stripe (Vulp)",
	"Socks,Belly Coloration (Generic)" = "Socks, Belly Coloration (Generic)",
	"stegosaurus plates" = "Stegosaurus Plates",
	"Tattoo (Heart, L. Arm)" = "Tattoo (Heart, Left Arm)",
	"Tattoo (Heart, R. Arm)" = "Tattoo (Heart, Right Arm)",
	"Tattoo (Silverburgh, L.Leg)" = "Tattoo (Silverburgh, Left Leg)",
	"Tattoo (Silverburgh, R.Leg)" = "Tattoo (Silverburgh, Right Leg)",
	"Teshari beak, pointed" = "Teshari Beak, Pointed",
	"Teshari beak, rounded" = "Teshari Beak, Rounded",
	"Teshari coat" = "Teshari Coat",
	"Teshari female pattern" = "Teshari Female Pattern",
	"Teshari large eyes" = "Teshari Large Eyes",
	"Teshari large eyes (Heterochromia)" = "Teshari Large Eyes (Heterochromia)",
	"Teshari male pattern" = "Teshari Male Pattern",
	"Teshari small wingfeathers" = "Teshari Small Wingfeathers",
	"Thick jagged stripes" = "Thick Jagged Stripes",
	"thin beak (nev)" = "Thin Beak (Nevrean)",
	"Third Eye (high)" = "Third Eye (High)",
	"Third Eye (high) (Teshari)" = "Third Eye (High, Teshari)",
	"Third Eye (low)" = "Third Eye (Low)",
	"Third Eye (low) (Teshari)" = "Third Eye (Low, Teshari)",
	"top of the head recolor (nev)" = "Top of the Head Recolor (Nevrean)",
	"Top surgery scars" = "Top Surgery Scars",
	"toucan beak (nev)" = "Toucan Beak (Nevrean)",
	"toucan beak tip (nev)" = "Toucan Beak Tip (Nevrean)",
	"triceratops beak" = "Triceratops Beak",
	"triceratops horn" = "Triceratops Horn",
	"Tyranid Bodytype (Armor)" = "Tyranid Body (Armor)",
	"Tyranid Bodytype (Use with Armor)" = "Tyranid Body (Use with Armor)",
	"Unathi alt head (Blocky)" = "Unathi Blocky Head",
	"Unathi alt head eyes (Blocky)" = "Unathi Blocky Head Eyes",
	"Vox Alternate" = "Vox Body (Alternate)",
	"Vulp Skullface" = "Vulpkanin Skull Face (Alt)",
	"Werewolf belly" = "Werewolf Belly",
	"Werewolf face" = "Werewolf Face",
	"Werewolf nose" = "Werewolf Nose",
	"Werewolf socks" = "Werewolf Socks",
	"Xenomorph chest (female)" = "Xenomorph Chest (Female)",
	"Xenomorph chest (male)" = "Xenomorph Chest (Male)",
	"Xenomorph headcrest (drone)" = "Xenomorph Headcrest (Drone)",
	"Xenomorph headcrest (hollywood)" = "Xenomorph Headcrest (Hollywood)",
	"Xenomorph headcrest (queen)" = "Xenomorph Headcrest (Queen)",
	"Xenomorph headcrest (queen, striped)" = "Xenomorph Headcrest (Queen, Striped)",
	"Xenomorph headcrest (royal)" = "Xenomorph Headcrest (Royal)",
	"Xenomorph headcrest (warrior)" = "Xenomorph Headcrest (Warrior)",
	"Xenomorph left arm" = "Xenomorph Left Arm",
	"Xenomorph left hand" = "Xenomorph Left Hand",
	"Xenomorph left leg" = "Xenomorph Left Leg",
	"Xenomorph legs (digitigrade)" = "Xenomorph Legs (Digitigrade)",
	"Xenomorph right arm" = "Xenomorph Right Arm",
	"Xenomorph right hand" = "Xenomorph Right Hand",
	"Xenomorph right leg" = "Xenomorph Right Leg",
	"Xenomorph teeth (queen)" = "Xenomorph Teeth (Queen)",
	"Xenomorph teeth (standard)" = "Xenomorph Teeth (Standard)"
))

/// `saved` (a body_markings table: marking id -> zone -> list("on", "color"), plus "color") with every renamed or merged
/// id moved to its current marking and each marking's zones trimmed to the body parts it draws on. The draw order stays.
/// A merged id joins the marking it maps to: the zones it covered keep their state and colour, the rest come in hidden;
/// where that marking is already in the table (both halves of a split set were saved), only the shown zones are laid over.
/proc/migrate_saved_body_markings(list/saved /*: list(text = list(text = list(text = num|text)|text)) */) as /list /*returns: list(text = json)*/
	if(!islist(saved))
		return saved
	var/list/renames /*: list(text = text) */ = GLOB.body_marking_renames
	var/list/out = list()
	for(var/old_id in saved)
		var/list/entry /*: list(text = list(text = num|text)|text) */ = saved[old_id]
		var/id = renames[old_id] || old_id
		var/datum/sprite_accessory/marking/style = GLOB.body_marking_styles_list[id]
		if(!style || !islist(entry))
			if(isnull(out[id]))
				out[id] = entry // unknown ids and bare colours are the sanitiser's to drop or rebuild
			continue
		if(id != old_id)
			log_world("MARKINGS migrated saved marking id \"[old_id]\" -> \"[id]\"")
		var/list/target = out[id]
		if(!islist(target))
			target = list()
			for(var/zone in style.body_parts)
				var/list/old_zone = entry[zone]
				target[zone] = islist(old_zone) ? old_zone.Copy() : list("on" = FALSE, "color" = entry["color"] || "#000000")
			if(!isnull(entry["color"]))
				target["color"] = entry["color"]
			out[id] = target
			continue
		for(var/zone in style.body_parts)
			var/list/old_zone = entry[zone]
			if(islist(old_zone) && old_zone["on"])
				target[zone] = old_zone.Copy()
	return out

/datum/preference/body_markings/pref_serialize(input /*: json */)
	if(!islist(input))
		return list()
	var/list/out = check_list_copy(input)
	for(var/i in out)
		out[i] = check_list_copy(out[i])
		for(var/j in out[i])
			if(islist(out[i][j]))
				out[i][j] = check_list_copy(out[i][j])
	return out

/datum/preference/body_markings/is_valid(value /*: json */)
	return islist(value)

/// Linked zones read as hex. `value` is a shallow copy of the cache, so what changes here is copied first.
/datum/preference/body_markings/resolve_read(list/value /*: list(json|path) */, datum/preferences/preferences)
	if(!islist(value))
		return value
	for(var/marking in value)
		var/list/zones = value[marking]
		if(!islist(zones))
			continue
		var/list/resolved
		for(var/zone in zones)
			var/list/entry = zones[zone]
			if(zone == "color")
				if(color_slot_type(entry))
					resolved = resolved || zones.Copy()
					resolved[zone] = preferences.resolve_color_link(entry)
			else if(islist(entry) && color_slot_type(entry["color"]))
				resolved = resolved || zones.Copy()
				var/list/entry_copy = entry.Copy()
				entry_copy["color"] = preferences.resolve_color_link(entry["color"])
				resolved[zone] = entry_copy
		if(resolved)
			value[marking] = resolved
	return value

/datum/preference/body_markings/apply_to_human(mob/living/carbon/human/target, value /*: json|path|list(path) */)
	return
/datum/preference/body_markings/apply_to_living(mob/living/target, value /*: json|path|list(path) */)
	return
/datum/preference/body_markings/apply_to_silicon(mob/living/silicon/target, value /*: json|path|list(path) */)
	return
/datum/preference/body_markings/apply_to_animal(mob/living/simple_mob/target, value /*: json|path|list(path) */)
	return


/datum/preference/flavor_texts
	savefile_key = "flavor_texts"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE

/datum/preference/flavor_texts/create_default_value()
	return list()

/datum/preference/flavor_texts/pref_deserialize(input /*: list(text = text) */, datum/preferences/preferences)
	if(!islist(input))
		return list()
	return migrate_flavor_zones(input)

/datum/preference/flavor_texts/pref_serialize(input /*: list(text = text) */)
	if(!islist(input))
		return list()
	return check_list_copy(input)

/datum/preference/flavor_texts/is_valid(value /*: list(text = text) */)
	return islist(value)

/datum/preference/flavor_texts/apply_to_human(mob/living/carbon/human/target, value /*: list(text = text) */)
	if(!islist(value))
		return
	// Re-strip on apply. The editor strips on write but a savefile loaded from a state
	// predating that strip (or hand-edited JSON) can carry tags through to the mob —
	// where it lands in examine, character_directory, etc. Cheap insurance.
	for(var/zone in GLOB.flavor_zones)
		var/t = value[zone]
		LAZYSET(target.bio.flavor_texts, zone, istext(t) ? strip_html_simple(t) : null)
/datum/preference/flavor_texts/apply_to_living(mob/living/target, value /*: list(text = text) */)
	return
/datum/preference/flavor_texts/apply_to_silicon(mob/living/silicon/target, value /*: list(text = text) */)
	return
/datum/preference/flavor_texts/apply_to_animal(mob/living/simple_mob/target, value /*: list(text = text) */)
	return


/datum/preference/flavour_texts_robot
	savefile_key = "flavour_texts_robot"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE

/datum/preference/flavour_texts_robot/create_default_value()
	return list()

/datum/preference/flavour_texts_robot/pref_deserialize(input /*: list(text = text) */, datum/preferences/preferences)
	if(!islist(input))
		return list()
	return input

/datum/preference/flavour_texts_robot/pref_serialize(input /*: list(text = text) */)
	if(!islist(input))
		return list()
	return check_list_copy(input)

/datum/preference/flavour_texts_robot/is_valid(value /*: list(text = text) */)
	return islist(value)

/datum/preference/flavour_texts_robot/apply_to_human(mob/living/carbon/human/target, value /*: list(text = text) */)
	return
/datum/preference/flavour_texts_robot/apply_to_living(mob/living/target, value /*: list(text = text) */)
	return
/datum/preference/flavour_texts_robot/apply_to_silicon(mob/living/silicon/target, value /*: list(text = text) */)
	return
/datum/preference/flavour_texts_robot/apply_to_animal(mob/living/simple_mob/target, value /*: list(text = text) */)
	return


/datum/preference/ear_secondary_colors
	savefile_key = "ear_secondary_colors"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE

/datum/preference/ear_secondary_colors/create_default_value()
	return list()

/datum/preference/ear_secondary_colors/pref_deserialize(input /*: list(text) */, datum/preferences/preferences)
	if(!islist(input))
		return list()
	return input

/datum/preference/ear_secondary_colors/pref_serialize(input /*: list(text) */)
	if(!islist(input))
		return list()
	return check_list_copy(input)

/datum/preference/ear_secondary_colors/is_valid(value /*: list(text) */)
	return islist(value)

/datum/preference/ear_secondary_colors/apply_to_human(mob/living/carbon/human/target, list/value /*: list(text) */)
	target.set_ear_secondary_colors(SANITIZE_LIST(value))
/datum/preference/ear_secondary_colors/apply_to_living(mob/living/target, value /*: list(text) */)
	return
/datum/preference/ear_secondary_colors/apply_to_silicon(mob/living/silicon/target, value /*: list(text) */)
	return
/datum/preference/ear_secondary_colors/apply_to_animal(mob/living/simple_mob/target, value /*: list(text) */)
	return

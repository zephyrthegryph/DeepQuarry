// A mob's identity profile record (code/engine/declare/profiles.dm): who the character says they are. Declared in the mob's
// CAPABILITIES block (mob_defines.dm) with profile(nameof(bio), /datum/record/identity). It sits on /mob, not only on humans,
// because robots, simple mobs and pAIs have flavour text, nicknames and custom say verbs too.

/// The character's background, records, flavour text, nickname, starting kit choices and say verbs.
/datum/record/identity
	/// Age in years (pure fluff).
	var/age = 30 as num
	var/home_system = "" as text
	var/birthplace = "" as text
	var/citizenship = "" as text
	/// Employer recorded in the station's personnel database. This is not a social reputation faction.
	var/personal_faction = "NanoTrasen" as text
	var/religion = "" as text
	var/antag_faction = "" as text
	var/antag_vis = "" as text
	var/med_record = "" as text
	var/sec_record = "" as text
	var/gen_record = "" as text
	var/exploit_record = "" as text
	/// The one examine text of a mob without zones (robots, simple mobs); a human's is built from flavor_texts.
	var/flavor_text = "" as text|null
	/// A human's examine text by zone ("general", "head", ...). Lazy.
	var/list/flavor_texts //: list(text = text)
	var/nickname = null //: text|null
	/// A custom species name the character gives itself (shown in place of the species name); null for none.
	var/custom_species = null //: text|null
	/// The headset, backpack and PDA kinds the player chose.
	var/headset = 1 as num
	var/backbag = 2 as num
	var/pdachoice = 1 as num
	/// The suit sensor setting a worn jumpsuit starts on (1 off ... 5 random).
	var/sensorpref = 5 as num
	var/custom_speech_bubble = "default" as text
	var/custom_say = null //: text|null
	var/custom_ask = null //: text|null
	var/custom_whisper = null //: text|null
	var/custom_exclaim = null //: text|null

/mob
	/// Who the character says they are (a profile record, built before init).
	var/datum/record/identity/bio

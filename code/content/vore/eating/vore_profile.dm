// A mob's vore preferences profile record (code/engine/declare/profiles.dm): the toggles and messages a player sets in the
// vore panel and saves with the character. It is the one store and the one set of defaults: the vore save (/datum/vore_preferences)
// holds one of these too, never a second list of the same vars (code/content/vore/prefs/pref_store.dm reads and writes the saved JSON).
// The consent fields are read only through pref_allows() (pref_allows.dm) and written through pref_set(). Declared on /mob with profile(nameof(vore_prefs), /datum/record/vore_prefs) in mob_defines.dm.
// The spontaneous-vore belly names (spont_belly_*) are sparse text slots of the mob (code/datums/sparse_vars/mob_state.dm).

/datum/record/vore_prefs
	var/digestable = TRUE as num				// Can the mob be digested inside a belly?
	var/devourable = TRUE as num				// Can the mob be devoured at all?
	var/feeding = TRUE as num					// Can the mob be vorishly force fed or fed to others?
	var/absorbable = TRUE as num				// Are you allowed to absorb this person?
	var/allowmobvore = TRUE as num				// Will simplemobs attempt to eat the mob?
	var/permit_healbelly = TRUE as num
	var/allowtemp = TRUE as num				// Can they be affected by belly temperature?
	var/vore_taste = VORE_FLAVOR_DEFAULT as text	// What the character tastes like
	var/vore_smell = VORE_FLAVOR_DEFAULT as text	// What the character smells like
	var/noisy = FALSE as num					// Toggle audible hunger.
	var/show_vore_fx = TRUE as num				// Show belly fullscreens
	var/selective_preference = DM_DEFAULT as text	// Preference for selective bellymode
	var/size_strip_preference = SIZESTRIP_NONE as num	// Preference for size change stripping
	var/digest_leave_remains = FALSE as num	// Will this mob leave bones/skull/etc after the melty demise?
	var/digest_pain = TRUE as num
	var/noisy_full = FALSE as num					//Enables belching when a mob has overeaten
	var/eating_privacy_global = FALSE as num 	// Makes eating attempt/success messages only reach for subtle range if true, overwritten by belly-specific var
	var/vore_death_privacy = FALSE as num		// Chooses whether to announce prey death when digested to ghosts.
	var/can_be_drop_prey = FALSE as num
	var/can_be_drop_pred = FALSE as num
	var/can_be_afk_prey = FALSE as num
	var/can_be_afk_pred = FALSE as num
	var/throw_vore = TRUE as num
	var/food_vore = TRUE as num
	var/drop_vore = TRUE as num
	var/slip_vore = TRUE as num
	var/stumble_vore = TRUE as num
	var/phase_vore = TRUE as num					//Enabled by default since you have to enable drop pred/prey to do this anyway
	var/resizable = TRUE as num				// Can other people resize you? (Usually ignored for self-resizes)
	var/step_mechanics_pref = FALSE as num		// Allow participation in macro-micro step mechanics
	var/pickup_pref = TRUE as num				// Allow participation in macro-micro pickup mechanics
	var/allow_spontaneous_tf = FALSE as num	// Obviously.
	var/allow_mind_transfer = FALSE as num			//Allows ones mind to be taken over or swapped
	var/allow_mimicry = TRUE as num 	// Allows mimicking their character
	var/consume_liquid_belly = FALSE as num	//starting off because if someone is into that, they'll toggle it first time they get the error. Otherway around would be more pref breaky.
	var/receive_reagents = FALSE as num			//Pref for people to avoid others transfering reagents into them.
	var/apply_reagents = TRUE as num				//Pref for people to avoid having stomach reagents applied to them
	/// Rules by mechanic id (code/content/vore/prefs/pref_rule_store.dm): mechanic -> ordered list of rule rows. Null while there are none.
	var/list/pref_rules //: list(text = list(record(v = num, c = list(record(k = text, n = num, a = text|null, p = num)))))
	/// The rules checked before every mechanic's own.
	var/list/pref_global_rules //: list(record(v = num, c = list(record(k = text, n = num, a = text|null, p = num))))
	/// The characters on the allow and block lists (the "on my list" condition): list("ckey" = player, "name" = character name) each (pref_names.dm).
	var/list/pref_allow_names //: list(list(text = text))
	var/list/pref_block_names //: list(list(text = text))
	/// Not saved: the Ask answers still good (player key and mechanic -> when they lapse).
	COOLDOWN_KEYED_DECLARE(pref_grants) //: list(text = num)
	var/give_reagents = FALSE as num				//Pref for people to avoid others taking reagents from them.
	var/list/nutrition_messages = list( /* ALLOW(instance_list): d: a record's nutrition_messages with starting entries, edited at runtime; one per mob */ //: list(text)
							"They are starving! You can hear their stomach snarling from across the room!",
							"They are extremely hungry. A deep growl occasionally rumbles from their empty stomach.",
							"",
							"They have a stuffed belly, bloated fat and round from eating too much.",
							"They have a rotund, thick gut. It bulges from their body obscenely, close to sagging under its own weight.",
							"They are sporting a large, round, sagging stomach. It contains at least their body weight worth of glorping slush.",
							"They are engorged with a huge stomach that sags and wobbles as they move. They must have consumed at least twice their body weight. It looks incredibly soft.",
							"Their stomach is firmly packed with digesting slop. They must have eaten at least a few times worth their body weight! It looks hard for them to stand, and their gut jiggles when they move.",
							"They are so absolutely stuffed that you aren't sure how it's possible for them to move. They can't seem to swell any bigger. The surface of their belly looks sorely strained!",
							"They are utterly filled to the point where it's hard to even imagine them moving, much less comprehend it when they do. Their gut is swollen to monumental sizes and amount of food they consumed must be insane.")
	var/nutrition_message_visible = TRUE as num
	var/weight_message_visible = TRUE as num
	var/list/weight_messages = list( /* ALLOW(instance_list): d: a record's weight_messages with starting entries, edited at runtime; one per mob */ //: list(text)
							"They are terribly lithe and frail!",
							"They have a very slender frame.",
							"They have a lightweight, athletic build.",
							"They have a healthy, average body.",
							"They have a thick, curvy physique.",
							"They have a plush, chubby figure.",
							"They have an especially plump body with a round potbelly and large hips.",
							"They have a very fat frame with a bulging potbelly, squishy rolls of pudge, very wide hips, and plump set of jiggling thighs.",
							"They are incredibly obese. Their massive potbelly sags over their waistline while their fat ass would probably require two chairs to sit down comfortably!",
							"They are so morbidly obese, you wonder how they can even stand, let alone waddle around the station. They can't get any fatter without being immobilized.")
	var/latejoin_vore = FALSE as num				//If enabled, latejoiners can spawn into this, assuming they have a client
	var/latejoin_prey = FALSE as num				//If enabled, latejoiners can spawn ontop of and instantly eat the victim
	var/no_latejoin_vore_warning = FALSE as num	//Auto accepts pred spwan notifications (roundbased / saveable)
	var/no_latejoin_prey_warning = FALSE as num	//Auto accepts prey spawn notifications (roundbased / saveable)
	var/no_latejoin_vore_warning_time = 15 as num	//Time until accepting prey
	var/no_latejoin_prey_warning_time = 15 as num	//Time until accepting pred
	var/no_latejoin_vore_warning_persists = FALSE as num	//Do we save it?
	var/no_latejoin_prey_warning_persists = FALSE as num	//Do we save it?
	var/max_voreoverlay_alpha = 255 as num
	var/strip_pref = FALSE as num					//Enables the ability for worn items to be stripped
	var/contaminate_pref = TRUE as num				//Enables the ability for worn items to be digested/contaminated.
	var/vore_sprite_multiply = list("stomach" = FALSE, "taur belly" = FALSE) //: list(text = num)
	var/vore_sprite_color = list("stomach" = "#000", "taur belly" = "#000") //: list(text = null|text)
	var/belly_rub_target = null as text|null
	var/soulcatcher_pref_flags = NONE as num			//Default disabled
	var/persistend_edit_mode = FALSE as num
	var/allow_capture_crystal = TRUE as num			// Can capture crystals catch this character?
	var/allow_borg_petting = TRUE as num			// Can cyborgs be petted (a cyborg player's choice)?

// The belly sprites' colours and multiply flags: a human's look reads them.
TRACKED_DATA(/datum/record/vore_prefs, vore_sprite_color)
TRACKED_DATA(/datum/record/vore_prefs, vore_sprite_multiply)

/mob
	/// The player's vore preferences (a profile record, built before init).
	var/datum/record/vore_prefs/vore_prefs

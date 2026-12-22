/**
 * The mob, usually meant to be a creature of some type
 *
 * Has a client attached that is a living person (most of the time), although I have to admit
 * sometimes it's hard to tell they're sentient
 *
 * Has a lot of the creature game world logic, such as health etc
 */
/mob
	density = TRUE
	layer = MOB_LAYER
	plane = MOB_PLANE
	animate_movement = 2
	///when this be added to vis_contents of something it inherit something.plane, important for visualisation of mob in openspace.
	vis_flags = VIS_INHERIT_PLANE

	/// It's like a client, but persists! Persistent clients will stick to a mob until the client in question is logged into a different mob.
	var/tmp/datum/persistent_client/persistent_client

	var/datum/mind/mind

	var/stat = CONSCIOUS as num //Whether a mob is alive or dead.



	/*A bunch of this stuff really needs to go under their own defines instead of being globally attached to mob.
	A variable should only be globally attached to turfs/objects/whatever, when it is in fact needed as such.
	The current method unnecessarily clusters up the variable list, especially for humans (although rearranging won't really clean it up a lot but the difference will be noticable for other mobs).
	I'll make some notes on where certain variable defines should probably go.
	Changing this around would probably require a good look-over the pre-existing code.
	*/



	var/memory = "" as text
	var/transforming = null as num|null	//Carbon
	var/real_name = null //: text|null
	var/blinded = null as num|null
	var/resting = 0 as num			//Carbon
	var/lying = 0 as num
	var/is_shifted = FALSE as num // Edit; pixel shifting
	var/canmove = 1 as num
	//Allows mobs to move through dense areas without restriction. For instance, in space or out of holder objects.
	var/incorporeal_move = 0 as num //0 is off, 1 is normal, 2 is for ninjas.
	var/list/pinned /* Lazylist of things pinning this creature to walls (see living_defense.dm). Usually empty. */ //: list(/obj/item)
	var/list/embedded /* Lazylist of embedded items, since simple mobs don't have organs. Usually empty. */ //: list(/obj/item)
	// ALLOW(instance_list): d: per-mob languages, filled at runtime; mobs are few
	var/list/languages = list() /* For speaking/listening. */ //: list(/datum/language)
	// ALLOW(instance_list): d: per-mob language_keys, filled at runtime; mobs are few
	var/list/language_keys = list() /* List of language keys indexing languages */ //: list(text = /datum/language)
	var/species_language = null as text|null			// For species who want reset to use a specified default.
	var/only_species_language  = 0 as num		// For species who can only speak their default and no other languages. Does not affect understanding.
	// ALLOW(instance_list): c: shared per type by per_type(..., per_type_own) in the type's CAPABILITIES block, so instances share one list
	var/list/speak_emote = list("says") /* Verbs used when speaking. Defaults to 'say' if speak_emote is null. */ //: list(text)


	COOLDOWN_DECLARE(timeofdeath) //Living
	/// What onlookers see when this mob dies ("\The [src] <death_message>"). See /mob/proc/get_death_message().


	var/m_intent = I_RUN as text//Living
	/// Set around a holder-driven forced step (a chair/wheelchair moving its
	/// own buckled occupant directly, handle_buckled_mob_movement()) so
	/// /mob/living/Move() doesn't redirect that step back into the buckled
	/// object's own Move() -- BUCKLED()/BUCKLED_MOBS() (om.dm) are pure graph
	/// reads now, with no field left to transiently null for the same effect.


	var/tmp/datum/hud/hud_used = null



	// inertia_dir (the direction a drifting mob keeps going) is a lazy state field (code/datums/sparse_vars/mob_state.dm).


	var/job = null as text|null//Living

	var/const/blindness = 1//Carbon
	var/const/deafness = 2//Carbon


	var/datum/dna/dna = null//Carbon
	var/radiation = 0.0 as num//Carbon

	/// Lazy list of active mutation defines (HULK, HUSK, XRAY, ...). Null when empty.
	/// Do not read/write this directly outside mutations.dm -- use has_mutation(),
	/// add_mutation(), remove_mutation() and mutation_count() instead.
	var/list/mutations /* Carbon -- Doohl */ //: list(num)
	//see: setup.dm for list of mutations





// LAssailant (the last mob/living/carbon to push/drag/grab this mob) is a weak lazy state field (code/datums/sparse_vars/mob_state.dm).

//Wizard mode, but can be used in other modes thanks to the brand new "Give Spell" badmin button
	// Spells migrate between mobs on mind/ghost swaps (spellbook.dm, mind_transfer.dm): a relation list.
	var/list/datum/spell/spell_list = list() // ALLOW(instance_list): d: per-mob spell_list, filled at runtime; mobs are few

//Changlings, but can be used in other modes
//	var/obj/effect/proc_holder/changpower/list/power_list = list()

	mouse_drag_pointer = MOUSE_ACTIVE_POINTER


	var/status_flags = CANPUSH as num|null	//bitflags: CANPUSH, LEAPING, HIDING, PASSEMOTES, FAKEDEATH. Status immunities and godmode are effects (EFFECT_IMMUNE_*, EFFECT_GODMODE).

	var/tmp/area/lastarea = null





	//Whether or not mobs can understand other mobtypes. These stay in /mob so that ghosts can hear everything.
	var/universal_speak = 0 as num // Set to 1 to enable the mob to speak to everyone -- TLE

	var/stance_damage = 0 as num //Whether this mob's ability to stand has been affected

	// teleop (the mob this clientless mob's player is controlling, so it is not treated as SSD) is a weak lazy state field (code/datums/sparse_vars/mob_state.dm).

	// ALLOW(instance_list): c: shared per type by per_type(..., per_type_own) in the type's CAPABILITIES block, so instances share one list
	var/list/shouldnt_see = list(/mob/observer/eye) /* list of objects that this mob shouldn't see in the stat panel. this silliness is needed because of AI alt+click and cult blood runes. Shared per type by per_type() below. */ //: list(path)

	var/mob_size = MOB_MEDIUM as num

	var/seedarkness = 1 as num	//Determines mob's ability to see shadows. 1 = Normal vision, 0 = darkvision


	var/low_priority = FALSE as num //Skip processing life() if there's just no players on this Z-level

	var/default_pixel_x = 0 as num //For offsetting mobs
	var/default_pixel_y = 0 as num


	// registered_z (the z-level the mob is listed under in players_by_zlevel) is a lazy state field (code/datums/sparse_vars/mob_state.dm).


	///List of progress bars this mob is currently seeing for actions
	// progressbars (the do_after bars this mob is seeing, for stacking) is a lazy state field (code/datums/sparse_vars/mob_state.dm).


	var/tmp/datum/focus //What receives our keyboard inputs. src by default

	// misc_tabs (custom stat tabs with data) is a lazy state field (code/datums/sparse_vars/mob_state.dm).

	// Membership list maintained by /datum/action Grant()/Remove(): a relation list.
	var/tmp/list/datum/action/actions




CAPABILITIES(/mob)
	section(lazy_state, "Rare state, one lazy datum per feature (storage contract): attacker, connection, mob_misc, motion_track, resting_flags, spont_belly, vr_state")
	owns_one(nameof(attacker), /datum/attacker_state, lazy = TRUE)
	owns_one(nameof(connection), /datum/connection_state, lazy = TRUE)
	owns_one(nameof(mob_misc), /datum/mob_misc_state, lazy = TRUE)
	owns_one(nameof(motion_track), /datum/motion_track_state, lazy = TRUE)
	owns_one(nameof(resting_flags), /datum/resting_flags_state, lazy = TRUE)
	owns_one(nameof(spont_belly), /datum/spont_belly_state, lazy = TRUE)
	owns_one(nameof(vr_state), /datum/vr_state_state, lazy = TRUE)
	per_type(nameof(vore_fullness_ex), PROC_REF(build_vore_fullness_ex), copy_on_write = TRUE)
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_GENERIC, unacidable = FALSE))
	preset(nameof(lastarea), PROC_REF(start_lastarea))
	setup(PROC_REF(finish_mob_setup))
	op("yank_out_object", menu(inspect_only = TRUE, desc = "Remove an embedded item at the cost of bleeding and pain."), label("Yank out object"), needs(req_adjacent(), req_capable(), req(PROC_REF(yank_out_ready), fails = FAILS_HIDDEN)), then(PROC_REF(yank_out_chosen)))
	mob_rules(universal_understand = 0, forced_psay = FALSE, vent_crawl_time = 4.5 SECONDS)
	mob_nature(can_pain_emote = TRUE, name_the_meat = TRUE, gib_on_butchery = FALSE, drops_organs = TRUE, no_vore = FALSE, restrict_vore_ventcrawl = FALSE, faction_bump_vore = FALSE, belly_size = 1, vore_eyes = FALSE) // what it is like: a type trait (code/modules/mob/mob_nature.dm)
	ref_one(nameof(hovered_atom_view), /atom)
	ref_one(nameof(focus), /datum, starts = PROC_REF(start_focus)) // what receives the mob's keyboard input (itself by default)
	ref_one(nameof(mind), /datum/mind)
	// Who the character says they are (profile_records.dm).
	profile(nameof(bio), /datum/record/identity)
	// The player's vore preferences (code/modules/vore/eating/vore_profile.dm).
	profile(nameof(vore_prefs), /datum/record/vore_prefs)
	mob_movement() // how it moves and is moved: a type trait (code/modules/mob/mob_movement_trait.dm)
	mob_kind() // what kind of mob it is: a type trait (code/modules/mob/mob_kind.dm)
	// Base-type cooldowns live in the cooldowns lazy state (STATE_SET / COOLDOWN_FINISHED on cooldowns_view()), not in vars.
	// per-subtype constant tables: every instance of a type shares one list
	per_type(nameof(speak_emote), TYPE_PROC_REF(/datum, per_type_own))
	per_type(nameof(shouldnt_see), TYPE_PROC_REF(/datum, per_type_own))
	links(LINK_END(/mob, LK_POSSESSING), LINK_END(/obj, LK_POSSESSED_BY), sparse = TRUE, b_many = TRUE) // the object an admin possesses (possessed_obj_of())
	// HUD screens the mob points at but its /datum/hud owns (hotkeybuttons/adding/other/extra_screens):
	// owning them here too made the hud's rel_add and the mob's rel_set a double ownership.
	ref_many(nameof(spell_list))
	ref_many(nameof(actions))
	ref_many(nameof(pinned), /obj/item) // Borrowed objects pinning the mob to a wall.
	links(LINK_END(/mob, LK_MAPOBJS), LINK_END(/atom/movable/screen, LK_MAPOBJ_OF), sparse = TRUE, a_many = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the camera-overview map screens this mob is shown, gone with it (mapobjs())
	ref_many(nameof(embedded), /obj/item) // Items embedded in a mob with no organs to hold them: a deleted item leaves the list.
	on_notice(/datum/notice/belly_changed, then(PROC_REF(belly_changed)))
	// The Abilities tab lists the item actions the player can do now: a stat or status change (unconscious, stunned: AB_CHECK_*) lists or hides them (content/abilities/ability_panel.dm).
	on_change(cond_published(MOB_KEY_STATUS, nameof(stat)), ANY, when_proc(PROC_REF(abilities_state_wanted)), then(PROC_REF(abilities_state_changed)))
	// Pulling an embedded object out (mob.dm): the one pulling stays next to the body for three seconds.
	op("yank_out", ai(), needs(req_capable()), takes("selection", "self"), wait(3 SECONDS), then(PROC_REF(yank_out_done)))
	// A timed move between levels: diving, swimming, climbing a lattice or flying up (multiz/movement.dm).
	op("zmove", ai(), needs(req_capable()), takes("time", "direction", "start", "destination", "done", "failed", "flight"), wait(PROC_REF(zmove_time)), on_interrupt(PROC_REF(zmove_timed_failed)), then(PROC_REF(zmove_timed_done)))
	// A spin (animations.dm): a quarter turn every lap, whatever the mob does meanwhile; not an action, so it keeps nothing and holds nothing.
	op("spin", ai(), claims(0), takes("left", "speed", "facing"), wait(PROC_REF(spin_lap_time), keeps = 0, repeats = proc_value(PROC_REF(spin_more)), after_step = PROC_REF(spin_step)))
	mob_state()
	telekinetic_reach()
	godmode_immunities()
	every(1 DECISECONDS, then(PROC_REF(dizzy_shake_tick)), when = STAT_DIZZY)
	every(1 DECISECONDS, then(PROC_REF(jittery_shake_tick)), when = STAT_JITTERY)
	links(LINK_END(/mob, LK_BELLY_OVERLAY), LINK_END(/datum/belly_overlay_tgui, LK_BELLY_OVERLAY_OF), sparse = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the belly overlay window datum, gone with the mob (belly_overlay_window())
	owns_one(nameof(dna), /datum/dna)
	owns_one(nameof(hud_used), /datum/hud)
	links(LINK_END(/mob, LK_MACHINE_SHIM), LINK_END(/datum/using_machine_shim, LK_MACHINE_SHIM_OF), sparse = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the helper that releases a used machine when the mob leaves it, gone with the mob (machine_shim())
	owns_one(nameof(remote_view), /datum/remote_view)
	links(LINK_END(/mob, LK_VORE_PANEL), LINK_END(/datum/vore_look, LK_VORE_PANEL_OF), sparse = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the vore panel window datum, gone with the mob (vore_panel())
	owns_many(nameof(vore_organs))
	owns_many(nameof(alerts))
	owns_many(nameof(screens))
	// Selected, spontaneous and previewed bellies are borrowed views, separate from owned vore_organs.
	hover(PROC_REF(hover_input))
	op("flavor_more", topic("flavor_more"), then(PROC_REF(topic_flavor_more)))
	op("flavor_change", topic("flavor_change", arg("flavor_change", schema_text(32), optional = TRUE)), needs(req_self()), then(PROC_REF(topic_flavor_change)))
	// The links of living mobs, humans and cyborgs, guarded by their holder type: they move into those types' own blocks (code/library/mob/hands.dm,
	// code/modules/combat_ai/integration/mob_living.dm) when that work is free.
	op("vore_prefs", topic("vore_prefs"), needs(req(/mob/living, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living, topic_vore_prefs)))
	op("ooc_notes", topic("ooc_notes"), needs(req(/mob/living, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living, topic_ooc_notes)))
	op("print_ooc_notes_chat", topic("print_ooc_notes_chat"), needs(req(/mob/living, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living, topic_print_ooc_notes_chat)))
	op("lookitem", topic("lookitem", arg("lookitem", schema_ref(/obj/item), optional = TRUE)), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_lookitem)))
	op("lookitem_desc_only", topic("lookitem_desc_only", arg("lookitem_desc_only", schema_ref(/obj/item), optional = TRUE, among = TYPE_PROC_REF(/mob/living/carbon/human, topic_worn_items))), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_lookitem_desc_only)))
	op("criminal", topic("criminal"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_criminal)))
	op("medical", topic("medical"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_medical)))
	op("secrecord", topic("secrecord"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_secrecord)))
	op("medrecord", topic("medrecord"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_medrecord)))
	op("emprecord", topic("emprecord"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_emprecord)))
	op("secrecordComment", topic("secrecordComment"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_seccomments)))
	op("medrecordComment", topic("medrecordComment"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_medcomments)))
	op("emprecordComment", topic("emprecordComment"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_empcomments)))
	op("secrecordadd", topic("secrecordadd"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_secadd)))
	op("medrecordadd", topic("medrecordadd"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_medadd)))
	op("emprecordadd", topic("emprecordadd"), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE)), then(TYPE_PROC_REF(/mob/living/carbon/human, topic_hud_empadd)))
	op("showalerts", topic("showalerts"), needs(req(/mob/living/silicon, of = ON_HOLDER, silent = TRUE), req_self()), then(TYPE_PROC_REF(/mob/living/silicon, topic_showalerts)))
	op("vv_setspecies", topic_in(VV_TOPIC, VV_HK_SET_SPECIES), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE), req_rights(R_SPAWN)), asks(/datum/prompt/choice, fields = list("title" = "Species", "question" = "Please choose a new species", "choices" = computed(TYPE_PROC_REF(/mob/living/carbon/human, vv_species_choices)), "rights" = R_SPAWN, "timeout" = 0), step = "species"), then(TYPE_PROC_REF(/mob/living/carbon/human, vv_topic_set_species)))
	op("vv_turn_skeleton", topic_in(VV_TOPIC, VK_HK_TURN_SKELETON), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE), req_rights(R_FUN)), then(TYPE_PROC_REF(/mob/living/carbon/human, vv_topic_turn_skeleton)))
	op("vv_turn_monkey", topic_in(VV_TOPIC, VV_HK_TURN_MONKEY), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE), req_rights(R_SPAWN)), then(TYPE_PROC_REF(/mob/living/carbon/human, vv_topic_turn_monkey)))
	op("vv_turn_alien", topic_in(VV_TOPIC, VV_HK_TURN_ALIEN), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE), req_rights(R_SPAWN)), then(TYPE_PROC_REF(/mob/living/carbon/human, vv_topic_turn_alien)))
	op("vv_turn_ai", topic_in(VV_TOPIC, VK_HK_TURN_AI), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE), req_rights(R_SPAWN)), then(TYPE_PROC_REF(/mob/living/carbon/human, vv_topic_turn_ai)))
	op("vv_turn_robot", topic_in(VV_TOPIC, VK_HK_TURN_ROBOT), needs(req(/mob/living/carbon/human, of = ON_HOLDER, silent = TRUE), req_rights(R_SPAWN)), then(TYPE_PROC_REF(/mob/living/carbon/human, vv_topic_turn_robot)))
	op("vv_regen_icons", topic_in(VV_TOPIC, VV_HK_REGEN_ICONS), then(PROC_REF(vv_topic_regen_icons)))
	op("vv_regen_icons_full", topic_in(VV_TOPIC, VV_HK_REGEN_ICONS_FULL), then(PROC_REF(vv_topic_regen_icons_full)))
	op("vv_player_panel", topic_in(VV_TOPIC, VV_HK_PLAYER_PANEL), then(PROC_REF(vv_topic_player_panel)))
	op("vv_toggle_godmode", topic_in(VV_TOPIC, VV_HK_GODMODE), needs(req_rights(R_ADMIN)), then(PROC_REF(vv_topic_godmode)))
	op("vv_addlanguage", topic_in(VV_TOPIC, VV_HK_ADDLANGUAGE), needs(req_rights(R_SPAWN)), asks(/datum/prompt/choice/vv_spawn, fields = list("title" = "Language", "question" = "Please choose a language to add.", "choices" = computed(PROC_REF(vv_language_choices))), step = "language"), then(PROC_REF(vv_language_added_apply)))
	op("vv_remlanguage", topic_in(VV_TOPIC, VV_HK_REMOVELANGUAGE), needs(req_rights(R_SPAWN), req_is(MOB_STATE_KNOWS_LANGUAGE, because = MSG(vv/no_languages))), asks(/datum/prompt/choice/vv_spawn, fields = list("title" = "Language", "question" = "Please choose a language to remove.", "choices" = computed(PROC_REF(vv_known_language_choices))), step = "language"), then(PROC_REF(vv_language_removed_apply)))
	op("vv_addverb", topic_in(VV_TOPIC, VV_HK_ADDVERB), needs(req_rights(R_DEBUG)), asks(/datum/prompt/choice/vv_debug, fields = list("title" = "Verbs", "question" = "Select a verb!", "choices" = computed(PROC_REF(vv_verb_choices))), step = "verb"), then(PROC_REF(vv_verb_added_apply)))
	op("vv_remverb", topic_in(VV_TOPIC, VV_HK_REMOVEVERB), needs(req_rights(R_DEBUG)), asks(/datum/prompt/choice/vv_debug, fields = list("title" = "Verbs", "question" = "Please choose a verb to remove.", "choices" = computed(PROC_REF(vv_current_verb_choices))), step = "verb"), then(PROC_REF(vv_verb_removed_apply)))
	op("vv_give_spell", topic_in(VV_TOPIC, VV_HK_GIVE_SPELL), then(PROC_REF(vv_topic_give_spell)))
	op("vv_remove_spell", topic_in(VV_TOPIC, VV_HK_REMOVE_SPELL), then(PROC_REF(vv_topic_remove_spell)))
	op("vv_give_modifier", topic_in(VV_TOPIC, VV_HK_GIVE_MODIFIER), then(PROC_REF(vv_topic_give_modifier)))
	op("vv_gib", topic_in(VV_TOPIC, VV_HK_GIB), then(PROC_REF(vv_topic_gib)))
	op("vv_buildmode", topic_in(VV_TOPIC, VV_HK_BUILDMODE), needs(req_rights(R_BUILDMODE)), then(PROC_REF(vv_topic_buildmode)))
	op("vv_dropall", topic_in(VV_TOPIC, VV_HK_DROP_ALL), then(PROC_REF(vv_topic_drop_all)))
	op("vv_direct_control", topic_in(VV_TOPIC, VV_HK_DIRECT_CONTROL), then(PROC_REF(vv_topic_direct_control)))
	op("vv_give_ai", topic_in(VV_TOPIC, VV_HK_GIVE_AI), needs(req(/mob/living, of = ON_HOLDER, silent = TRUE), req_rights(R_HOLDER), req_is(MOB_STATE_PLAYED, FALSE, because = MSG(vv/player_mob)), req(PROC_REF(vv_not_remote_driven), because = MSG(vv/player_mob))), asks(/datum/prompt/text/vv_ai_faction, step = "faction"), asks(/datum/prompt/choice/vv_ai_stance, step = "stance"), asks(/datum/prompt/choice/vv_ai_wake, step = "wake"), then(TYPE_PROC_REF(/mob/living, vv_topic_give_ai)))
	owns_one(nameof(soulgem), on_destroy = ON_DESTROY_CONTAINED)


/mob



	var/size_multiplier = 1 as num //multiplier for the mob's icon size


// Tracked inputs of the Life presentation reactions (HUD, sight, canmove; living_systems.dm): their setters publish.
/// A mob's stat: set_stat() is its setter (always use it, never write the var) and publishes the stat key on a real change.
/mob/proc/set_stat(value as num) as num
	if(TRACKED_UNCHANGED(stat, value))
		return FALSE
	stat = value
	tracked_changed(src, nameof(stat))
	return TRUE
SETTER(/mob, stat)


/mob/proc/set_mob_size(value as num) as num
	if(mob_size == value)
		return FALSE
	mob_size = value
	tracked_changed(src, nameof(mob_size))
	return TRUE
SETTER(/mob, mob_size)
/mob/proc/set_pinned(list/value) as num
	if(pinned == value)
		return FALSE
	var/list/new_pins = value ? value.Copy() : null
	rel_clear(src, nameof(pinned))
	for(var/obj/item/pin as anything in new_pins)
		rel_add(src, nameof(pinned), pin)
	return TRUE
SETTER(/mob, pinned)

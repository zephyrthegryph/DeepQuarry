/mob/living/carbon/human
	// Every human has a body plan with limbs and organs; species setup refills these.
	organs = list()
	organs_by_name = list()

	// Hair, eye, skin and synth colours, styles, skin tone, digitigrade and lips: the looks profile record
	// (/datum/record/appearance, profile_records.dm).



	var/datum/robolimb/synthetic		//If they are a synthetic (aka synthetic torso). Also holds the datum for the type of robolimb.

	var/list/all_underwear /* Lazy. */ //: list(text = /datum/category_item/underwear)
	var/list/all_underwear_metadata = list() /* ALLOW(instance_list): d: per-mob all_underwear_metadata, filled at runtime; mobs are few */ //: list(text = list(text = json))
	var/list/hide_underwear = list() /* ALLOW(instance_list): d: per-mob hide_underwear, filled at runtime; mobs are few */ //: list(text = num)

	// Age, background, records, flavour text and kit choices: the bio profile record on /mob
	// (/datum/record/identity, code/modules/mob/profile_records.dm).





	var/hand_blood_color //: text|null



	var/identifying_gender /* In case the human identifies as another gender than it's biological */ //: text|null



	// vr_holder (the "real" mob a VR avatar's client belongs to) and vr_link (the avatar a real mob entered or left) are one sparse link
	// pair (LK_VR_HOLDER / LK_VR_LINK, code/library/mob/hands.dm).



	// Horray Furries!
	var/datum/sprite_accessory/ears/ear_style = null

	/// secondary ears sprite accessory reference
	var/datum/sprite_accessory/ears/ear_secondary_style
	/// secondary ears color channels; can be null, or a list of #aabbcc hexcolors
	var/list/ear_secondary_colors //: list(text|null)

	var/datum/sprite_accessory/tail/tail_style = null

	var/wagging = 0 as num //UGH.

	var/datum/sprite_accessory/wing/wing_style = null


	var/flapping = 0 as num

	// Custom Species Name

	var/block_hud as num|null

	var/phobias		/* For holding a list of phobias */ //: list(text)|null

	var/redgate_restricted = FALSE as num
	var/hide_headset = FALSE as num
	var/hide_glasses = FALSE as num


/mob/living/carbon/human
	var/vantag_pref = VANTAG_NONE as text //What's my status?
	var/wings_hidden = FALSE as num
	var/tail_hidden = FALSE as num

	// body_writing (what is written on each body part, by BP_ key) is a lazy state field (code/datums/sparse_vars/mob_state.dm).



/mob/living/carbon/human/ai_controlled
	low_priority = TRUE

// Tracked inputs of the Life presentation reactions (HUD, sight, canmove; living_systems.dm): their setters publish.
/// Limbs and organs attach and detach through the body (body/parts/attach.dm invalidates it): MOB_KEY_HEALTH.
PUBLISHED_BY(/mob/living/carbon/human, organs, MOB_KEY_HEALTH)

/// The phobias step reads them.

CAPABILITIES(/mob/living/carbon/human)
	op("toggle_gender_identity_vr", menu(button = "Set Gender Identity", desc = "Sets the pronouns when examined and performing an emote.", category = ABILITY_CATEGORY_GENERAL), label("Set Gender Identity"), needs(req_self()), then(PROC_REF(toggle_gender_identity_vr_op)))
	owns_one(nameof(contract_trial), /datum/contract_trial_state, lazy = TRUE)
	section(lazy_state, "Rare state, one lazy datum per feature (storage contract): vitals_slot, human_misc, regen")
	owns_one(nameof(vitals_slot), /datum/vitals_slot_state, lazy = TRUE)
	owns_one(nameof(human_misc), /datum/human_misc_state, lazy = TRUE)
	owns_one(nameof(regen), /datum/regen_state, lazy = TRUE)
	op("hand_games", menu(button = "Play Hand Games", desc = "Choose from a variety of hand games to play with someone next to you or across a small table.", category = ABILITY_CATEGORY_GENERAL), label("Play Hand Games"), needs(req_self(), req(PROC_REF(hand_games_ready))), asks(/datum/prompt/choice, fields = list("title" = "Hand games", "question" = "Choose a game partner:", "choices" = computed(PROC_REF(hand_games_partner_choices)), "ask_flags" = ASK_CONSCIOUS, "timeout" = 0), step = "partner"), asks(/datum/prompt/choice, fields = list("title" = "Hand games", "question" = "Choose a game to play?", "choices" = list("Rock, Paper, Scissors", "Arm Wrestling", "Slap Hands", "Thumb Wars", "Cancel"), "buttons" = TRUE, "ask_flags" = ASK_CONSCIOUS, "timeout" = 0), step = "game"), then(PROC_REF(hand_games_op)))
	op("toggle_underwear", menu(button = "Toggle Underwear", desc = "Shows/hides selected parts of your underwear.", category = ABILITY_CATEGORY_GENERAL), label("Toggle Underwear"), needs(req_self(), req_conscious()), asks(/datum/prompt/choice, fields = list("title" = "Show/hide underwear", "question" = "Choose underwear:", "choices" = computed(PROC_REF(toggle_underwear_choices)), "ask_flags" = ASK_CONSCIOUS, "timeout" = 0), step = "category"), needs(req_answer(PROC_REF(toggle_underwear_refusal), step = "category")), then(PROC_REF(toggle_underwear_op)))
	op("pull_punches", menu(button = "Pull Punches", bind = "ability_pull_punches", desc = "Try not to hurt them.", category = ABILITY_CATEGORY_GENERAL), label("Pull Punches"), needs(req_self(), req_conscious()), then(PROC_REF(pull_punches_op)))
	op("flip_lying", menu(button = "Flip Resting Direction", desc = "Switch your horizontal direction while prone.", category = ABILITY_CATEGORY_GENERAL), label("Flip Resting Direction"), needs(req_self(), req(PROC_REF(flip_lying_ready))), then(PROC_REF(flip_lying_op)))
	op("hide_headset", menu(button = "Show/Hide Headset", desc = "Toggle headset worn icon visibility.", category = ABILITY_CATEGORY_GENERAL), label("Show/Hide Headset"), needs(req_self()), then(PROC_REF(hide_headset_op)))
	op("hide_glasses", menu(button = "Show/Hide Glasses", desc = "Toggle glasses worn icon visibility.", category = ABILITY_CATEGORY_GENERAL), label("Show/Hide Glasses"), needs(req_self()), then(PROC_REF(hide_glasses_op)))
	op("create_area", menu(button = "Create Area", desc = "Create an area in a enclosed space, making it able to be powered by an APC.", category = ABILITY_CATEGORY_GENERAL), label("Create Area"), needs(req_self(), req(PROC_REF(create_area_ready))), then(PROC_REF(create_area_op)))
	op("check_attacks", menu(button = "Check Attacks", desc = "List the unarmed attacks you can make.", category = ABILITY_CATEGORY_GENERAL), label("Check Attacks"), needs(req_self()), then(PROC_REF(check_attacks_op)))
	// The reagent implants (implantreagent.dm): the one who carries one uses it on a human beside them, or on themself.
	op("reagent_implant_transfer", menu(inspect_only = TRUE, desc = "Remove reagents from an internal reagent implant into a container."), label("Transfer From Reagent Implant"), needs(req_adjacent(), req_capable(), req(PROC_REF(reagent_implant_ready), fails = FAILS_HIDDEN)), then(PROC_REF(reagent_implant_chosen)))
	op("reagent_implant_egg", menu(inspect_only = TRUE, desc = "Force someone adjacent to lay an egg by squeezing into their lower body! Whilst their reaction may vary, this is certainly going to overwhelm them for a moment!"), label("Force Someone To Lay An Egg"), needs(req_adjacent(), req_capable(), req(PROC_REF(egg_implant_ready), fails = FAILS_HIDDEN)), then(PROC_REF(egg_implant_chosen)))
	op("morph", menu(button = "Morph", desc = "Change your hair, facial hair and their colors, and your eye color."), label("Morph"), needs(req_self(), req_conscious(), req(PROC_REF(morph_ready), fails = FAILS_HIDDEN)), then(PROC_REF(morph_chosen)))
	op("augment_menu", menu(button = "Open Augment Menu", desc = "Toggle your augment menu.", category = ABILITY_CATEGORY_IMPLANTS), label("Open Augment Menu"), needs(req_self(), req(PROC_REF(augment_menu_ready), fails = FAILS_HIDDEN)), then(PROC_REF(augment_menu_chosen)))
	op("toggle_shades", menu(button = "Toggle Integrated Thermoshades", desc = "Toggle your flash-proof, thermal-integrated sunglasses.", category = ABILITY_CATEGORY_IMPLANTS), label("Toggle Integrated Thermoshades"), needs(req_self(), req(PROC_REF(toggle_shades_ready), fails = FAILS_HIDDEN)), then(PROC_REF(toggle_shades_chosen)))
	op("pick_fruit", menu(inspect_only = TRUE, desc = "Pick fruit off of the fruit gland."), label("Pick Fruit"), needs(req_adjacent(), req_capable(), req(PROC_REF(fruit_pick_ready), fails = FAILS_HIDDEN)), then(PROC_REF(fruit_pick_chosen)))
	op("toggle_cascade", menu(button = "Toggle Cascading", desc = "Toggle whether or not being forced to lay an egg will cause you to lay all others as well, in rapid succession."), label("Toggle cascading"), needs(req_self(), req(PROC_REF(cascade_toggle_ready), fails = FAILS_HIDDEN)), then(PROC_REF(toggle_cascade_chosen)))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(human_blast))))
	configure(living_rules(vore_icon_bellies = list("stomach", "taur belly"), vore_capacity_ex = list("stomach" = 3, "taur belly" = 3), vore_capacity = 3, has_huds = TRUE, vore_shred_time = 10 SECONDS))
	configure(buckle_rules(max_mobs = 1, movable = TRUE, lying = FALSE))
	setup(PROC_REF(finish_human_init))
	links(LINK_END(/mob/living/carbon/human, LK_WEARING_RIG), LINK_END(/obj/item/rig, LK_RIG_WEARER), sparse = TRUE) // the rig a human wears and the human in it (wearing_rig() / wearer())
	links(LINK_END(/mob/living/carbon/human, LK_DEFAULT_ATTACK), LINK_END(/datum/unarmed_attack, LK_DEFAULT_ATTACK_OF), sparse = TRUE, b_many = TRUE) // the unarmed attack it uses by default (default_attack())
	links(LINK_END(/mob/living/carbon/human, LK_VR_HOLDER), LINK_END(/mob/living/carbon/human, LK_VR_LINK), sparse = TRUE) // a VR avatar and the body its client came from (vr_holder() / vr_link())
	// The character's chosen look (code/modules/mob/living/carbon/human/profile_records.dm).
	profile(nameof(looks), /datum/record/appearance)
	// The chosen sprite accessories and the prosthetic model: shared definitions the look reads through (written with rel_set(), so a change
	// redraws the human).
	ref_one(nameof(tail_style), /datum/sprite_accessory/tail)
	ref_one(nameof(wing_style), /datum/sprite_accessory/wing)
	ref_one(nameof(ear_style), /datum/sprite_accessory/ears)
	ref_one(nameof(ear_secondary_style), /datum/sprite_accessory/ears)
	ref_one(nameof(synthetic), /datum/robolimb)
	wrapped_species_form()
	configure(mob_kind(can_be_antagged = TRUE, inventory_panel = /datum/inventory_panel/human, voice_name = "unknown"))
	configure(mob_movement(bump = HUMAN, push = ~HEAVY, swap = ~HEAVY))
	emag(list(needs(req(PROC_REF(emag_refusal))), then(PROC_REF(on_emag))), repeatable = TRUE, powered = FALSE)
	op("vr_transform", ai(), when_proc(PROC_REF(vr_transform_granted)), label("Transform Into Creature"), needs(req_self(), req_capable()), asks(/datum/prompt/choice, fields = list("title" = "Mob list", "question" = "Please select a creature:", "choices" = computed(PROC_REF(vr_creature_options)), "ask_flags" = ASK_CONSCIOUS, "timeout" = 0), step = "creature"), then(PROC_REF(vr_creature_chosen)))
	op("vr_logout", ai(), when_proc(PROC_REF(vr_logout_granted)), label("Log Out Of Virtual Reality"), needs(req_self()), asks(/datum/prompt/yes_no, fields = list("title" = "Log out?", "question" = "Would you like to log out of virtual reality?", "timeout" = 0), step = "logout"), then(PROC_REF(fake_exit_vr_answered)))
	// Species and trait abilities (the verbs stay the player's entry; the work is the op).
	op("regenerate", ai(), needs(req(PROC_REF(regenerate_fed), because = MSG(human/regen_hungry)), req(PROC_REF(regenerate_idle), because = MSG(human/regen_active))), starts(PROC_REF(regenerate_started)), begins(MSG(human/regen_begins)), wait(PROC_REF(regenerate_time)), on_interrupt(PROC_REF(regenerate_human_failed)), then(PROC_REF(regenerate_human_done)))
	op("enter_cocoon", ai(), needs(req(PROC_REF(cocoon_has_space), because = MSG(human/cocoon_no_space)), req(PROC_REF(cocoon_fit), because = MSG(human/cocoon_state))), wait(2.5 SECONDS), then(PROC_REF(enter_cocoon_human_done)))
	op("examine_part", menu(inspect_only = TRUE), label("Examine part"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("palpate_part", menu(inspect_only = TRUE), label("Palpate part"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("check_reflex", menu(inspect_only = TRUE), label("Check reflex"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("listen_part", menu(inspect_only = TRUE), label("Listen to part"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("test_response", menu(inspect_only = TRUE), label("Test response"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("check_forehead", menu(inspect_only = TRUE), label("Feel forehead"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("check_pupils", menu(inspect_only = TRUE), label("Check pupils"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("listen_chest", menu(inspect_only = TRUE), label("Listen to breathing"), when(req_actor_kind(/mob/living)), needs(req_adjacent(fails = FAILS_HIDDEN), req_capable(), req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN)), then(PROC_REF(choose_part_exam)))
	op("physical_exam", ai(), takes("zone", "method"), needs(req_adjacent(), req_capable(), req(PROC_REF(part_exam_ready))), begins(PROC_REF(physical_exam_text)), wait(2 SECONDS), then(PROC_REF(physical_exam_done)))
	op("check_pulse", menu(inspect_only = TRUE), label("Check pulse"), needs(req(PROC_REF(part_exam_ready), fails = FAILS_HIDDEN), req_adjacent(fails = FAILS_HIDDEN), req_capable()), starts(PROC_REF(check_pulse_started)), begins(PROC_REF(check_pulse_begins)), wait(6 SECONDS), on_interrupt(PROC_REF(check_pulse_human_failed)), then(PROC_REF(check_pulse_human_done)))
	// Pressure on a bleeding limb is held until the user lets go (the hand changes or they move): wait_until() with no end of its own.
	op("apply_pressure", ai(), reach(REACH_ADJACENT), takes("zone", "hand"), starts(PROC_REF(pressure_started)), wait_until(until = proc_value(PROC_REF(pressure_hand_changed))), on_interrupt(PROC_REF(pressure_released)), then(PROC_REF(pressure_released)))
	// Licking wounds clean: a lap per wound, as long as the wound is bad (lick_wounds.dm); standing still is the only thing it keeps.
	op("lick_wounds", ai(), takes("patient", "limb"), wait(PROC_REF(lick_time), repeats = proc_value(PROC_REF(lick_more)), after_step = PROC_REF(lick_done)), on_interrupt(PROC_REF(lick_interrupted)))
	// Loosening a cinched tourniquet (tourniquet.dm): the actor stays next to the wearer for the two seconds it takes.
	op("loosen_tourniquet_pick", menu(inspect_only = TRUE), label("Loosen Tourniquet"), when(req_actor_kind(/mob/living)), needs(req_capable(), req_adjacent(), req(PROC_REF(loosen_tourniquet_pick_ready), fails = FAILS_HIDDEN)), asks(/datum/prompt/choice, fields = list("question" = "Loosen which tourniquet?", "title" = "Tourniquet", "choices" = computed(PROC_REF(loosen_tourniquet_choices)), "timeout" = 0), step = "limb"), then(PROC_REF(loosen_tourniquet_picked)))
	op("loosen_tourniquet", ai(), reach(REACH_ADJACENT), takes("limb"), begins(PROC_REF(loosen_tourniquet_begins)), wait(TOURNIQUET_REMOVE_TIME), then(PROC_REF(loosen_tourniquet_done)))
	// Devouring from the water: the victim is picked, then kept for the five seconds it takes to drag them under; if they get away it fails.
	op("underwater_devour", ai(), asks(/datum/prompt/choice/victim/underwater, fields = list("choices" = computed(PROC_REF(underwater_devour_choices))), step = "victim", keeps_answer = TRUE),
		starts(PROC_REF(underwater_devour_started)), wait(5 SECONDS, keeps = STAY | TARGET_PRESENT | ALIVE), on_interrupt(PROC_REF(underwater_devour_escaped)), then(PROC_REF(underwater_devour_human_done)))
	op("lleill_ring_spawn", ai(), wait(10 SECONDS), on_interrupt(PROC_REF(lleill_ring_interrupted)), then(PROC_REF(lleill_ring_spawn_done)))
	// The lleill powers (lleill_abilities.dm): what the prompts chose comes with the call, and the ten seconds are the glamour working.
	op("lleill_transmute", ai(), needs(req_capable()), takes("item", "product", "cost"), wait(10 SECONDS), on_interrupt(PROC_REF(lleill_transmute_human_failed)), then(PROC_REF(lleill_transmute_human_done)))
	op("lleill_alchemy", ai(), needs(req_capable()), takes("item", "product", "cost"), wait(10 SECONDS), on_interrupt(PROC_REF(lleill_alchemy_stopped)), then(PROC_REF(lleill_alchemy_done)))
	op("lleill_contact", ai(), needs(req_capable()), takes("partner", "from"), wait(10 SECONDS), on_interrupt(PROC_REF(lleill_contact_broken)), then(PROC_REF(lleill_contact_done)))
	op("lleill_beast_form", ai(), needs(req_capable()), takes("beast", "options", "cost"), wait(10 SECONDS), on_interrupt(PROC_REF(lleill_beast_form_human_failed)), then(PROC_REF(lleill_beast_form_human_done)))
	// The shapeshifter reforms (species_shapeshift.dm): the answers about flavour text and OOC notes come with the call, and the body stays still for four seconds.
	op("shapeshifter_regenerate", ai(), needs(req_capable()), takes("flavour", "oocnotes"), wait(4 SECONDS), then(PROC_REF(shapeshifter_regenerate_human_done)))
	op("shapeshifter_reassemble", ai(), needs(req_capable()), takes("flavour", "oocnotes"), wait(4 SECONDS), then(PROC_REF(shapeshifter_reassemble_human_done)))
	op("shapeshifter_copy_body", ai(), needs(req_capable()), takes("victim", "flavour", "from"), wait(4 SECONDS), then(PROC_REF(copy_body_done)))
	// A bite for blood (station_special_abilities.dm), and a drain through a grab: one lap of five seconds per stage until a stage says it is done.
	op("bloodsuck", ai(), needs(req_capable()), takes("victim", "noise", "bleed", "from"), wait(30 SECONDS), then(PROC_REF(bloodsuck_human_done)))
	op("grab_drain", ai(), needs(req_capable()), takes("victim", "grab", "stage", "stage_proc", "needed_grab", "what"), wait(5 SECONDS, repeats = proc_value(PROC_REF(grab_drain_more)), after_step = PROC_REF(grab_drain_lap)), on_interrupt(PROC_REF(grab_drain_interrupted)))
	// Modular limbs (human_modular_limbs.dm): the menu entries of your own body, then the limb is the one they checked.
	op("attach_limb_menu", menu(button = "Attach Limb", desc = "Attach a replacement limb.", category = ABILITY_CATEGORY_GENERAL), label("Attach Limb"), needs(req_self(), req_capable(), req(PROC_REF(attach_limb_ready), fails = FAILS_HIDDEN)), then(PROC_REF(attach_limb_chosen)))
	op("detach_limb_menu", menu(button = "Remove Limb", desc = "Detach one of your limbs.", category = ABILITY_CATEGORY_GENERAL), label("Remove Limb"), needs(req_self(), req_capable(), req(PROC_REF(detach_limb_ready), fails = FAILS_HIDDEN)), asks(/datum/prompt/choice/detach_limb, fields = list("choices" = computed(PROC_REF(detach_limb_choices))), step = "limb"), then(PROC_REF(detach_limb_menu_chosen)))
	op("attach_limb", ai(), needs(req_capable()), takes("limb"), wait(2 SECONDS), then(PROC_REF(attach_limb_verb_human_done)))
	op("detach_limb", ai(), needs(req_capable()), takes("limb"), wait(2 SECONDS), then(PROC_REF(detach_limb_verb_human_done)))
	// The hand games (human_powers.dm): the partner agreed, and the winner of a rolled game comes with the call.
	op("game_thumbwars", ai(), needs(req_capable()), takes("partner", "from"), wait(5 SECONDS), on_interrupt(PROC_REF(game_thumbwars_human_failed)), then(PROC_REF(game_thumbwars_human_done)))
	op("game_armwrestle", ai(), needs(req_capable()), takes("partner", "from", "competition"), wait(5 SECONDS), on_interrupt(PROC_REF(game_armwrestle_human_failed)), then(PROC_REF(game_armwrestle_human_done)))
	op("game_slaphands", ai(), needs(req_capable()), takes("partner", "from", "competition"), wait(1 SECOND), on_interrupt(PROC_REF(game_slaphands_human_failed)), then(PROC_REF(game_slaphands_human_done)))
	// Popping a dislocated joint back (human.dm): performed by the one relocating (the actor) on the one whose joint it is (the holder), next to them.
	op("relocate_joint_menu", menu(inspect_only = TRUE, desc = "Pop a joint back into place. Extremely painful."), label("Relocate Joint"), needs(req_adjacent(), req_capable(), req(PROC_REF(relocate_ready), fails = FAILS_HIDDEN)), then(PROC_REF(relocate_chosen)))
	op("relocate_joint", ai(), needs(req_capable()), takes("limb"), wait(3 SECONDS), then(PROC_REF(relocate_human_done)))
	body_clock(STAT_BODY_CLOCK_ACTIVE)
	limb_clock(STAT_LIMB_TROUBLE)
	organ_clock(STAT_ORGANS_ACTIVE)
	pain_clock(STAT_PAIN_FELT)
	surgery_ops()
	owns_one(nameof(character_forms), /datum/forms)
	owns_one(nameof(vessel), /datum/reagents)
	owns_one(nameof(xenochimera), /datum/xenochimera)
	links(LINK_END(/mob/living/carbon/human, LK_GENETIC_EFFECTS), LINK_END(/datum/genetics/side_effect, LK_GENETIC_HOST), sparse = TRUE, a_many = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // a human's genetic side effects, gone with it (genetic_side_effects())
	links(LINK_END(/mob/living/carbon/human, LK_SIDE_EFFECTS), LINK_END(/datum/medical_effect, LK_SIDE_EFFECT_OF), sparse = TRUE, a_many = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // a human's medication side effects, gone with it (side_effects())
	links(LINK_END(/mob/living/carbon/human, LK_GLAMOUR_RINGS), LINK_END(/obj/structure/glamour_ring, LK_GLAMOUR_OWNER), sparse = TRUE, a_many = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the rings a lleill placed, gone with it (glamour_rings())
	owns_one(nameof(crafting), starts = /datum/personal_crafting)
	owns_one(nameof(dna), /datum/dna, starts = /datum/dna, starts_args = NO_LOC, early = TRUE) // set_species() writes it in phase 0
	param(nameof(species_at_make), pos = 1, apply = PROC_REF(set_species), early = TRUE) // the species builds the body every init line of the human reads: phase 0, after the DNA
	rolls(nameof(real_name), PROC_REF(roll_species_name))
	rolls(nameof(name), PROC_REF(roll_species_name), from = list(nameof(real_name)))
	derives(nameof(hide_underwear), PROC_REF(underwear_all_shown))
	hose_sockets(list(/datum/hose_connector/inflation)) // drop to disable all human mob inflation mechanics
	// Stripping (stripping.dm): the inventory panel's handle_strip() starts these by key; the stripper has to stay next to them and keep what is in hand.
	op("strip_pockets", ai(), begins(MSG(strip/pockets)), wait(HUMAN_STRIP_DELAY), then(PROC_REF(strip_pockets_done)))
	op("strip_splints", ai(), begins(MSG(strip/splints)), wait(HUMAN_STRIP_DELAY), then(PROC_REF(strip_splints_done)))
	op("strip_sensors", ai(), begins(MSG(strip/sensors)), wait(HUMAN_STRIP_DELAY), then(PROC_REF(strip_sensors_done)))
	op("strip_internals", ai(), begins(MSG(strip/internals)), wait(HUMAN_STRIP_DELAY), then(PROC_REF(strip_internals_done)))
	op("strip_tie", ai(), begins(PROC_REF(strip_tie_text)), wait(HUMAN_STRIP_DELAY), then(PROC_REF(strip_tie_done)))
	// one op per slot the strip menu works on (strip_slot_ops() in stripping.dm: the key is "strip_" and the slot id)
	strip_slot_ops()
	// Resisting a straight jacket or shibari (human_resist.dm), and a shank twisted from an aggressive grab (human_defense.dm).
	op("jacket_escape", ai(), begins(PROC_REF(jacket_escape_text)), wait(PROC_REF(jacket_breakout_time)), then(PROC_REF(jacket_escape_done)))
	op("jacket_rip", ai(), begins(PROC_REF(jacket_rip_text)), wait(20 SECONDS), then(PROC_REF(jacket_rip_done)))
	op("shank_twist", ai(), begins(PROC_REF(shank_twist_text)), wait(2 SECONDS), then(PROC_REF(shank_attack_human_done)))
	// CPR, abdominal thrusts and a joint lock from a neck grab (human_attackhand.dm): attack_hand_help_intent() / grab_joint() start them by key.
	op("cpr", ai(), begins(MSG(cpr/begin)), wait(3 SECONDS), then(PROC_REF(cpr_done)))
	op("heimlich", ai(), begins(MSG(heimlich/begin)), wait(2 SECONDS), then(PROC_REF(perform_heimlich_human_done)))
	op("joint_dislocate", ai(), begins(PROC_REF(joint_dislocate_text)), wait(10 SECONDS), then(PROC_REF(grab_joint_human_done)))

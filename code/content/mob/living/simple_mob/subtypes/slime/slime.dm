GLOBAL_LIST_INIT(slime_default_emotes, list( //: list(path)
	/datum/decl/emote/audible/moan,
	/datum/decl/emote/visible/twitch,
	/datum/decl/emote/visible/sway,
	/datum/decl/emote/visible/shiver,
	/datum/decl/emote/visible/bounce,
	/datum/decl/emote/visible/jiggle,
	/datum/decl/emote/visible/lightup,
	/datum/decl/emote/visible/vibrate,
	/datum/decl/emote/slime,
	/datum/decl/emote/slime/pout,
	/datum/decl/emote/slime/sad,
	/datum/decl/emote/slime/angry,
	/datum/decl/emote/slime/frown,
	/datum/decl/emote/slime/smile
))

// The top-level slime defines. Xenobio slimes and feral slimes will inherit from this.
/mob/living/simple_mob/slime
	name = "slime"
	desc = "It's a slime."
	tt_desc = "A Macrolimbus vulgaris"
	icon = 'icons/mob/slime2.dmi'
	icon_state = "slime baby"
	icon_living = "slime baby"
	icon_dead = "slime baby dead"
	var/shiny = FALSE as num // If true, will add a 'shiny' overlay.
	var/icon_state_override = null as text|null // Used for special slime appearances like the rainbow slime.
	color = "#CACACA"
	glow_range = 3
	glow_intensity = 2
	gender = NEUTER

	endurance = 150
	movement_cooldown = -1
	pass_flags = PASSTABLE

	response_help = "pets"

	organ_names = /datum/decl/mob_organ_names/slime

	// Atmos stuff.
	minbodytemp = T0C-30
	heat_damage_per_tick = 0
	cold_damage_per_tick = 40

	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	unsuitable_atoms_damage = 0
	shock_resist = 0.5 // Slimes are resistant to electricity, and it actually charges them.
	taser_kill = FALSE
	water_resist = 0 // Slimes are very weak to water.

	melee_damage_lower = 10
	melee_damage_upper = 15
	attack_sound = SFX_WEAPONS_BITE
	attacktext = list("glomped")
	speak_emote = list("chirps")
	friendly = list("pokes")


	var/cores = 1 as num // How many cores you get when placed in a Processor.
	var/obj/item/clothing/head/hat = null // The hat the slime may be wearing.
	var/slime_color = "grey" as text // Used for updating the name and for slime color-ism.
	var/unity = FALSE as num // If true, slimes will consider other colors as their own.  Other slimes will see this slime as the same color as well.
	var/coretype = /obj/item/slime_extract/grey /* What core is inside the slime, and what you get from the processor. */ //: path|null
	var/reagent_injected = null as text|null // Some slimes inject reagents on attack.  This tells the game what reagent to use.
	var/injection_amount = 5 as num // This determines how much.
	var/mood = ":3" as text // Icon to use to display 'mood', as an overlay.



/mob/living/simple_mob/slime/get_available_emotes()
	return GLOB.slime_default_emotes.Copy()

/datum/say_list/slime
	speak = list("Blorp...", "Blop...")
	emote_see = list("bounces", "jiggles", "sways")
	emote_hear = list("squishes")

CAPABILITIES(/mob/living/simple_mob/slime)
	configure(mob_rules(faction = FACTION_SLIME))
	configure(living_rules(species_sounds = "Slime"))
	configure(living_rules(say_list_type = /datum/say_list/slime, use_modern_ai = TRUE, composition_reagent = REAGENT_ID_SLIMEJELLY))
	setup(PROC_REF(start_glowing))
	configure(mob_nature(pain_1p = list("squish", "squelch"), pain_3p = list("squishes", "squelches")))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("allow_mind_transfer" = TRUE, "can_be_drop_prey" = FALSE))
	configure(mob_kind(mob_class = MOB_CLASS_SLIME, attack_cooldown = 2 SECONDS))
	configure(mob_movement(makes_dirt = FALSE))
	verb_entry(/mob/living/proc/ventcrawl)
	owns_one(nameof(hat), on_destroy = ON_DESTROY_SPILL)
	hat_bearer(nameof(hat))
	op("slime_item", item(/obj/item), then(PROC_REF(slime_interaction_item)))

/// It starts in its mood, glowing its own colour.
/mob/living/simple_mob/slime/proc/start_glowing() as null
	update_mood()
	if(istext(color))
		set_glow_color(color)
	refresh_glow()

// Slime unique items
TYPE_TABLE(/mob/living/simple_mob/slime, ventcrawl_get_item_whitelist, list( \
		VENTCRAWL_BASE_WHITELIST, \
		VENTCRAWL_VORE_WHITELIST, \
		/obj/item/clothing/head, \
		))

/mob/living/simple_mob/slime/on_death(gibbed as num)
	// Make dead slimes stop glowing.
	set_glow_toggle(FALSE)
	refresh_glow()
	..()

/mob/living/simple_mob/slime/on_revived(reason as text, datum/source)
	. = ..()
	// Make revived slimes resume glowing.
	set_glow_toggle(initial(glow_toggle))
	refresh_glow()


/mob/living/simple_mob/slime/draw(datum/look/look)
	..()
	if(stat != DEAD)
		// General slime shine.
		look.overlay(look_overlay_image(icon, "slime light", appearance_flags = RESET_COLOR))

		// 'Shiny' overlay, for gemstone-slimes.
		if(shiny)
			look.overlay(look_overlay_image(icon, "slime shiny", appearance_flags = RESET_COLOR))

		// Mood overlay.
		look.overlay(look_overlay_image(icon, "aslime-[mood]", appearance_flags = RESET_COLOR))

	// Hat simulator.
	if(hat)
		look.watch(hat)
		var/hat_state = hat.item_state ? hat.item_state : hat.icon_state
		look.overlay(look_overlay_image('icons/inventory/head/mob.dmi', hat_state, pixel_y = -7, color = hat.color, appearance_flags = (RESET_COLOR|KEEP_APART))) // Slimes are small.

// Controls the 'mood' overlay. Overrided in subtypes for specific behaviour.
/mob/living/simple_mob/slime/proc/update_mood() as null
	set_mood("feral") // This is to avoid another override in the /feral subtype.

/mob/living/simple_mob/slime/proc/unify() as null
	unity = TRUE

// Interface override, because slimes are supposed to attack other slimes of different color regardless of faction.
// (unless Unified, of course).
/mob/living/simple_mob/slime/IIsAlly(mob/living/L)
	. = ..()
	if(istype(L, /mob/living/simple_mob/slime)) // Slimes should care about their color subfaction compared to another's.
		var/mob/living/simple_mob/slime/S = L
		if(S.unity || src.unity)
			return TRUE
		if(S.slime_color == src.slime_color)
			return TRUE
		else
			return FALSE
	if(ishuman(L))
		var/mob/living/carbon/human/H = L
		if(istype(H.species, /datum/species/monkey))	// Monke always food
			return FALSE
	// The other stuff was already checked in parent proc, and the . variable will implicitly return the correct value.

// Slimes regenerate passively.
/mob/living/simple_mob/slime/life_special(datum/seq_frame/life/F)
	src.mend(TREAT_OXYGENATION, 1)
	src.mend(TREAT_ANTITOXIN, 1)
	src.mend(TREAT_BURN_CARE, 1)
	src.mend(TREAT_GENETIC_REPAIR, 1)
	src.mend(TREAT_TISSUE_REPAIR, 1)

// Clicked on while holding an object.
/// Old attackby: weapons may pass through (a hat goes on through the hat_bearer capability).
/mob/living/simple_mob/slime/proc/slime_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	. = OP_OK
	var/can_miss = TRUE
	for(var/item_type in allowed_attack_types)
		if(istype(I, item_type))
			can_miss = FALSE
			break

	// Otherwise they're probably fighting the slime.
	if(prob(25) && can_miss)
		act_message(user, src, null, MSG_OTHERS(span_warning("%U%'s %I% passes right through %T%!")), item = I)
		user.setClickCooldown(user.get_attack_speed(I))
		return
	return OP_DECLINE

// Called when hit with an active slimebaton (or xeno taser).
// Subtypes react differently.
/mob/living/simple_mob/slime/proc/slimebatoned(atom/movable/user, amount as num) as null
	return

/mob/living/simple_mob/slime/speech_bubble_appearance()
	return "slime"

/mob/living/simple_mob/slime/proc/squish() as null
	play_sfx(src, SFX_EFFECTS_SLIME_SQUISH, vary = FALSE)
	act_message(src, null, null, MSG_OTHERS(span_infoplain(span_bold("%U%") + " squishes!")))

/datum/decl/mob_organ_names/slime
TYPE_TABLE(/datum/decl/mob_organ_names/slime, mob_organ_hit_zones, list("cytoplasmic membrane"))

// === merged from slime_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/mob/living/simple_mob/slime
	var/static/list/allowed_attack_types = list( //: list(path)
							/obj/item/melee/baton/slime,
							/obj/item/slimepotion)

/// A slime-calming or slime-enraging wave (XFORM_FX_MOOD, code/library/transformations/transformation_effects.dm) reaches this slime: a living
/// slime has its berserk effect lifted or set for 30 seconds, and a player slime is told and keeps its free will.
/mob/living/simple_mob/slime/feel_slime_mood_wave(calm as num) as null
	if(stat)
		return
	if(calm)
		remove_body_effect(/datum/body_effect/berserk)
	else
		apply_body_effect(/datum/body_effect/berserk, 30 SECONDS)
	if(client)
		to_chat(src, span_warning(calm ? "An intense wave of relaxing calm is felt from inside, but you remain in control of yourself." : "An intense wave of rage is felt from inside, but you remain in control of yourself."))

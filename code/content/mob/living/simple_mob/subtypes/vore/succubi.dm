GLOBAL_LIST_INIT(succubus_safewords, list( //: list(text)
	"pineapple",
	"red",
	"snuggletime",
	"bad touch",
	"hyperdodecahedron",
	"sriracha",
	"alright bingle",
	"abracadabra",
	"bicycle",
	"submarine",
	"avacado",
	"safe word",
))

/mob/living/simple_mob/vore/succubus
	name = "succubus"
	desc = "She's giving you the 'come hither' look."
	tt_desc = "Homo paramour"

	icon_state = "succubus"
	icon = 'icons/mob/vore.dmi'

	harm_intent_damage = 5
	melee_damage_lower = 2
	melee_damage_upper = 5

	response_help = "strokes"
	response_disarm = "pushes"
	response_harm = "bites"

	attacktext = list("swatted","bapped")


	var/random_skin = 1 as num
	var/list/skins //: list(text)
	var/safeword //: text|null


CAPABILITIES(/mob/living/simple_mob/vore/succubus)
	per_type(nameof(skins), PROC_REF(build_skins), copy_on_write = TRUE)
	configure(mob_rules(faction = FACTION_SUCCUBUS))
	configure(living_rules(say_list_type = /datum/say_list/succubus))
	rolls(nameof(safeword), PROC_REF(roll_safeword))
	rolls(nameof(icon_living), nameof(skins), when = nameof(random_skin))
	look_from(nameof(icon_living), rest = "*asleep", dead = "*-dead", only_if = nameof(random_skin))

/// Its safeword (rolls()).
/mob/living/simple_mob/vore/succubus/proc/roll_safeword(datum/roller/R) as text
	return R.choose(GLOB.succubus_safewords)

// Activate Noms!
/mob/living/simple_mob/vore/succubus
	vore_active = 1
	vore_bump_chance = 100
	vore_pounce_chance = 50
	vore_standing_too = 1
	vore_ignores_undigestable = 0
	vore_default_mode = DM_DRAIN // They just want to drain you!
	vore_digest_chance = 0 // But don't you dare try to escape...
	vore_icons = SA_ICON_LIVING | SA_ICON_REST

/datum/say_list/succubus
	speak = list("Come here cutie!","Let me get a good look at you!","Want to spend a little quality time together?","I don't bite. Much.","Like what you see?","Feel free to sample the goods.")
	emote_hear = list("makes a kissing sound","giggles","lets out a needy whine")
	emote_see = list("gestures for you to come over","winks","smiles","stretches")

/mob/living/simple_mob/vore/succubus/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "stomach"
	B.desc = "You find yourself tightly compressed into the stomach of the succubus, with immense pressure squeezing down on you from every direction. The wrinkled walls of the gut knead over you, like a swelteringly hot, wet massage. You can feel movement from the outside, as though the demoness is running her hands over your form with delight. The world around you groans and gurgles, but the fluids that ooze into this place don't seem harmful, yet. Instead, you feel your very energy being steadily depleted, much to the joy of the woman who's claiming it all for herself."
	B.set_mode_flags(DM_FLAG_THICKBELLY)
	B.set_belly_fullscreen("VBO_fleshs")
	B.set_digest_brute(2)
	B.set_digest_burn(2)
	B.set_digest_oxy(1)
	B.selectchance = 25
	B.set_digestchance(0)
	B.set_absorbchance(0)
	B.set_escapechance(15)
	B.set_selective_preference(DM_DIGEST)
	B.escape_stun = 5
	B.transferlocation_absorb = "curves"

	var/obj/belly/curves = new /obj/belly(src)
	curves.immutable = TRUE
	curves.name = "curves"
	curves.desc = "Your entire being is cast adrift, no longer tight as it was in the succubus's gut but still inexorably bound, a sensation of warmth surrounding your entire being - it's pleasantly comfortable, relaxing even, as though lulling you, tempting you into simply allowing yourself to drift off. It's difficult to focus on yourself at all, any sense of your own position having abandoned you - instead, you can simply feel an odd, gentle sensation of being occasionally rubbed, stroked, squeezed, your captor eager to enjoy her prize. Even trying to move seems to elicit a satisfied chuckle, almost as though she knows that, at least on some level, some part of you wanted to give yourself to her - and she seemingly has little intention of giving you back."
	curves.set_digest_mode(DM_HOLD) // like, shes got you already, doesn't need to get you more
	curves.set_mode_flags(DM_FLAG_FORCEPSAY)
	curves.set_escapable(B_ESCAPABLE_DEFAULT) // good luck
	curves.set_escapechance(40) // high chance of STARTING a successful escape attempt
	curves.set_escapechance_absorbed(5) // m i n e
	curves.set_vore_verb("soak")
	curves.set_count_absorbed_prey_for_sprite(FALSE)
	curves.set_absorbed_struggle_messages_inside(list(
		"You try and push free from %pred's %belly, but can't seem to will yourself to move.",
		"Your fruitless mental struggles only cause %pred to chuckle lightly.",
		"You can't make any progress freeing yourself from %pred's %belly."))
	curves.set_escape_attempt_absorbed_messages_owner(list(
		"%prey is attempting to free themselves from your %belly!"))

	curves.set_escape_attempt_absorbed_messages_prey(list(
		"You try to force yourself out of %pred's %belly.",
		"You strain and push, attempting to reach out of %pred's %belly.",
		"You work up the will to try and force yourself free of %pred's clutches."))

	curves.set_escape_absorbed_messages_owner(list(
		"%prey forces themselves free of your %belly!"))

	curves.set_escape_absorbed_messages_prey(list(
		"You finally manage to wrest yourself free from %pred's %belly, re-asserting your more usual form.",
		"You heave and push, eventually spilling out from %pred's %belly, eliciting an amused smile from your former captor."))

	curves.set_escape_absorbed_messages_outside(list(
		"%prey suddenly forces themselves free of %pred's %belly!"))

	curves.set_escape_fail_absorbed_messages_owner(list(
		"%prey's attempt to escape form your %belly has failed!"))

	curves.set_escape_fail_absorbed_messages_prey(list(
		"Before you manage to reach freedom, you feel yourself getting dragged back into %pred's %belly!",
		"%pred laughs lightly, simply pressing your wrigging form back into her %belly before you get anywhere.",
		"%pred gently rubs a finger over her %belly, the gentle pressure breaking your concentration and sending you sinking back into her form.",
		"Try as you might, you barely make an impression before %pred simply clenches with the most minimal effort, binding you back into her %belly.",
		"Unfortunately, %pred seems to have absolutely no intention of letting you go, and your futile effort goes nowhere.",
		"Strain as you might, you can't keep up the effort long enough before you sink back into %pred's %belly."))

/mob/living/simple_mob/vore/succubus/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text, italics as num, mob/speaker, sound/speech_sound, sound_vol as num)
	. = ..()

	// Don't do this if we have a player
	if(!(ai_brain != null))
		return

	// Ignore ourselves
	if(speaker == src)
		return

	// Only allow people inside us~ish to safeword
	if(get_turf(speaker) != get_turf(src))
		return

	var/string = multilingual_to_message(message_pieces)

	if(findtext(lowertext(string), safeword))
		vore_selected_of(src)?.digest_mode = DM_DRAIN
		release_vore_contents()
		status_set(STAT_STUNNED, 10)
		say("I'm sorry sweetie, are you okay?")

/mob/living/simple_mob/vore/succubus/animal_nom()
	. = ..()
	if((ai_brain != null))
		whisper("Remember cutie, the safeword is \"[safeword]\"~")

/mob/living/simple_mob/vore/succubus/proc/build_skins() as /list /*returns: list(text)*/
	return list(
			"succubus",
			"succubusbob",
			"succubusginger",
			"succubusclothed",
			"succubusbobclothed",
			"succubusgingerclothed"
		)

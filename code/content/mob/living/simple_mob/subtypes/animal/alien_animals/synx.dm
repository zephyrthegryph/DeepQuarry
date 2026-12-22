#define SYNX_LOWER_DAMAGE 2 //Using defines to make damage easier to tweak for hacky burn attack code.
#define SYNX_UPPER_DAMAGE 6


/mob/living/simple_mob/animal/synx //Player controlled variant
	//on inteligence https://synx.fandom.com/wiki/Behavior/Intelligence //keeping this here for player controlled synxes.
	name = "Synx"
	desc = "A cold blooded, genderless, parasitic eel from the more distant and stranger areas of the cosmos. Plain, white, perpetually grinning and possessing a hunger as enthusiastic and endless as humanity's sense of exploration."
	tt_desc = "synxus pergulus"

	//Synx species belongs to ChimeraSynx , Base sprites made by: SpitefulCrow
	icon = 'icons/mob/synx_modular.dmi'//giving synxes their own DMI file!
	icon_state = "synx_living"
	icon_living = "synx_living"
	icon_dead = "synx_dead"

	var/list/speak //: list(text)
	var/speak_chance = 0 as num //MAy have forgotten to readd that.
	//Synx speech code overrides normal speech code but is still a x in 200 chance of triggereing, as all mobs do.
	//VAR$ SETUP
	//annoying for player controlled synxes.
	var/realname = null //: text|null
	var/poison_per_bite = 1 as num //Even with 2 this was OP with a 99% injection chance
	var/poison_chance = 99.666 as num
	var/poison_type = "synxchem" as text//inaprovalin, but evil
	var/transformed_state = "synx_t" as text
	var/stomach_distended_state = "synx_s" as text
	var/transformed = FALSE as num
	var/memorysize = 50 as num //Var for how many messages synxes remember if they know speechcode
	var/list/voices //: list(/client|/datum|null|num|path|text)
	var/acid_damage_lower = SYNX_LOWER_DAMAGE - 1 as num //Variables for a hacky way to change to burn damage when they vomit up their stomachs. Set to 1 less than melee damage because it takes a minimum of 1 brute damage for this to activate.
	var/acid_damage_upper = SYNX_UPPER_DAMAGE - 1 as num
	var/stomach_distended = 0 as num //Check for whether or not the synx has vomitted up its stomach.
	var/forcefeedchance = 20 as num //This needs to be defined in the parent because code.
	// Recycling bigdragon code for modular system. Hope this works! -Azel
		//Sprites are layered ontop of one-another in order of this list
	var/list/overlay_colors //: list(text = text)
	//If you add any more, it's as easy as adding the icons to these lists
	var/static/list/body_styles = list( //: list(text)
		"Normal"
	)
	var/body_style //: text|null
	var/static/list/horn_styles = list( //: list(text)
		"None",
		"Curved",
		"Straight",
		"Nub",
		"Capra",
	)
	var/horns //: text|null
	var/markings //: text|null
	var/static/list/eye_styles = list( //: list(text)
		"Normal"
	)
	var/eyes //: text|null
//TODO: Add more customization options, these are pretty scarce


	endurance = 75 //Lowered from 150. 150 is wayyy too high for a noodly stealth predator. - Lo
	movement_cooldown = 6
	see_in_dark = 6
	grab_resist = 2 //slippery. %  grabwill not work. Should be 10-20%. -Lo
	has_hands = 1
	pass_flags = PASSTABLE

	/*
	response_help  = "pokes the synx, shifting the fur-like bristles on its body."
	response_disarm = "gently pushes aside the synx, dislodging a clump of bristly hair in your hand. The substance quickly melts upon contact with your sweat."
	response_harm   = "tries to hit the synx. This tears out an area of fur which firmly melts upon contact, covering you in something sticky."
	*/
	// I dont think the person who wrote the above descriptions realized what they were used for, because they dont work at all. Leaving these commented incase someone wants to reimplement this properly someday.
	response_help = "pokes"
	response_disarm = "awkwardly shoves"
	//Leaving response_harm the same as default; "hits".

	melee_damage_lower = SYNX_LOWER_DAMAGE //Massive damage reduction, will be balanced with toxin injection/ //LO-  Made up for in skills. Toxin injection does not technically cause damage with these guys. Stomach acid does when they disegage their stomach from their mouths does, but that could be done differently.
	melee_damage_upper = SYNX_UPPER_DAMAGE
	attacktext = list("clawed") // "You are [attacktext] by the mob!"
	var/distend_attacktext = list("smacked") //: list(text)
	var/initial_attacktext = list("clawed") /* I hate needing to do it this way. */ //: list(text)
	friendly = list("prods") // "The mob [friendly] the person."
	attack_armor_pen = 0			// How much armor pen this attack has. //Changed from 40. -Lo
	attack_injury_kind = INJURY_CUT

//Vore stuff//leaving most of this here even though its no going to be an AI controlled variant.
	vore_active = 1
	vore_pounce_chance = 50
	vore_bump_chance = 10
	vore_bump_emote = "Slowly wraps its tongue around, and slides its drooling maw over the head of"
	vore_standing_too = 1 //I believe this lets it vore standing people, rather than only resting.
	vore_ignores_undigestable = 0 //Synx don't care if you digest or not, you squirm fine either way.
	vore_default_mode = DM_HOLD
	vore_digest_chance = 45		// Chance to switch to digest mode if resisted
	vore_absorb_chance = 0
	vore_escape_chance = 10
	vore_icons = SA_ICON_LIVING //no vore icons //TODO: Implement these, I have the sprites done but they're unnecessary for core function rn and I'd rather get this into a working state first -Azel
	swallowTime = 6 SECONDS //Enter the eel you nerd

//Shouldn't be affected by lack of atmos, it's a space eel. //nah lets give him some temperature

	minbodytemp = 223		//Below -50 Degrees Celcius
	maxbodytemp = 323		//Above 50 Degrees Celcius
	min_oxy = 0
	max_oxy = 0 //Maybe add a max
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0 //Maybe add a max
	min_n2 = 0
	max_n2 = 0 //Maybe add a max
	// TODO: Set a max temperature of about 20-30 above room temperatures. Synx don't like the heat.


/// The marking styles a synx can roll or pick.
TYPE_TABLE_DECLARE(/mob/living/simple_mob/animal/synx, synx_marking_styles, list("None", "Basic", "Star", "Short", "Long"))

/mob/living/simple_mob/animal/synx/get_available_emotes()
	. = ..()
	. |= GLOB.human_default_emotes //Synx are great at mimicking

/mob/living/simple_mob/animal/synx/ai //AI controlled variant


/mob/living/simple_mob/animal/synx/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	//B.human_prey_swallow_time = 6 SECONDS //doesnt work
	//B.nonhuman_prey_swallow_time = 3 SECONDS //doesnt work
	B.set_vore_verb("swallow")
	B.name = "stomach"
	B.desc	= "You're pulled into the snug stomach of the synx. The walls knead weakly around you, coating you in thick, viscous fluids that cling to your body, that soon starts to tingle and burn..."
	B.set_digest_burn(1)
	B.set_digest_brute(0)
	B.own_emote_lists()
	B.set_emote_lists_at(DM_HOLD, list(
	"The walls churn around you, soaking you in thick, smelling fluid as you're kneaded and rolled about in the surprisingly roomy, but still snug, space.",
	"The unusually cool stomach rolls around you slowly and lazily, trying to almost knead you to sleep gently as the synx pulses around you.",
	"The thick, viscous fluids cling to your body soaking in deep, giving you a full bath with the kneading of the walls helping to make sure you'll be smelling like synx stomach for days."
	))
	B.own_emote_lists()
	B.set_emote_lists_at(DM_DIGEST, list(
	"The stomach kneads roughly around you, squishing and molding to your shape, with the thick fluids clinging to your body and tingling, making it hard to breathe.",
	"Firm churns of the stomach roll and knead you around, your body tingling as fur sizzles all around you, your body getting nice and tenderized for the stomach.",
	"Your body tingles and the air smells strongly of acid, as the stomach churns around you firmly and slowly, eager to break you down.",
	"You're jostled in the stomach as the synx lets out what can only described as an alien belch, the space around you getting even more snug as the thick acids rise further up your body."
	))
	B.set_digest_messages_prey(list(
	"Your eyes grow heavy as the air grows thin in the stomach, the burning of the acids slowly putting you into a final slumber, adding you to the synx's hips and tail.",
	"Slowly, the stinging and burning of the acids, and the constant churning is just too much, and with a few final clenches, your body is broken down into fuel for the synx.",
	"The acids and fluids rise up above your head, quickly putting an end to your squirming and conciousness.. the stomach eager to break you down completely.",
	"The synx lets out an audible belch, the last of your air going with it, and with a few audible crunches from the outside, the stomach claims you as food for the parasite."
	))
	B.set_mode_flags(DM_FLAG_NUMBING)	//Prey are more docile when it doesn't hurt.

/* //OC-insert mob removals. Commenting out instead of full removal as there's some good detail here.
/mob/living/simple_mob/animal/synx/ai/pet/asteri/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected
	B.desc    = "The synx eagerly swallows you, taking you from its gullet into its long, serpentine stomach. The internals around you greedily press into your from all sides, keeping you coated in a slick coat of numbing fluids..."
	B.digest_burn = 2
	B.digest_brute = 0 //no brute should be done. ramping up burn as a result. this is acid. -Lo
	B.own_emote_lists()
	B.emote_lists[DM_HOLD] = list(
	"Your taut prison presses and pads into your body, the synx squeezing around you almost constrictingly tight while the rolling pulses of muscle around you keep your squirms well-contained.",
	"You can feel parts of you sink and press into the squishy stomach walls as the synx's gut seems to relax, the wet ambience of its stomach muffling the parasite's various heartbeats.",
	"You can hear the synx teasingly mimic the sounds you've made while it's eaten you, the stomach walls practically massaging more of numbing fluid into you as its innards do their best to tire you out.",
	)
	B.own_emote_lists()
	B.emote_lists[DM_DIGEST] = list(
	"The stomach gives a crushing squeeze around your frame, its body restraining your movements and pressing digestive fluids deeper into you with overwhelming pressure from all sides..",
	"The synx's insides greedily press into you all over, kneading around your body and softening you up for the slurry of numbing acid that's pooled around your melting frame.",
	"You can hear a cacophony of wet churns and gurgles from the synx's body as it works on breaking you down, the parasite eagerly awaiting your final moments.",
	"The tight, fleshy tunnel constricts around you, making it even harder to breathe the already thin air as the digestive cocktail around you wears you out.",
	)
	B.digest_messages_prey = list(
	"You finally give in to the constricting pressure, softened up enough for the acids around you to turn your entire being into a gooey slop to be pumped through its body.",
	"Slipping past the point of saving, your body gives out on you as the stomach walls grind your goopy remains into a chunky sludge, leaving behind only a few acid-soaked bones for it to stash in the vents.",
	"The constant fatal massage pulls you under, your conciousness fading away as you're drawn into a numb, permanent sleep. The body you leave behind is put to good use as a few extra pounds on the synx's frame, its now-wider hips making it just a little harder to squeeze through the vents it's so fond of.",
	"The synx's body gleefully takes what's left of your life, Asteri's usually-repressed sadism overwhelmed with a sinister satisfaction in snuffing you out as your liquefied remains gush into a bit more heft on the parasite's emaciated frame.",
	)
*/

//////////////////////////////////////////////////////////////////////////////////////
///////////////////////////// SPECIAL ITEMS/REAGENTS !!!! ////////////////////////////
////////////////////////////////////////////////////////////////////////////////////// //keeping most of these the same except the stuff that apply to the standard synx. -lo
/*
/datum/seed/hardlightseed/
	name = PLANT_NULLHARDLIGHT
	seed_name = "Biomechanical Hardlight generator seed"
	display_name = "Biomechanical Hardlight stem"
	mutants = null
	can_self_harvest = 1
	has_mob_product = null

/datum/seed/hardlightseed/default_traits()
	. = ..()
	set_trait(TRAIT_IMMUTABLE,1) //Normal genetics wont be able to do much with the mechanical parts, its more a machine than a real plant
	set_trait(TRAIT_MATURATION,1)
	set_trait(TRAIT_PRODUCTION,1)
	set_trait(TRAIT_YIELD,1)
	set_trait(TRAIT_POTENCY,1)
	set_trait(TRAIT_PRODUCT_ICON,"alien4")
	set_trait(TRAIT_PRODUCT_COLOUR,"#00FFFF")
	set_trait(TRAIT_PLANT_COLOUR,"#00FFFF")
	set_trait(TRAIT_PLANT_ICON,"alien4") //spooky pods
	set_trait(TRAIT_IDEAL_HEAT, 283)
	set_trait(TRAIT_NUTRIENT_CONSUMPTION, 0)
	set_trait(TRAIT_WATER_CONSUMPTION, 0)

/datum/seed/hardlightseed/typesx //Respawn mechanism for the synx
	name = "hardlightseedsx"
	seed_name = "hardlightseedsx"
	display_name = "Biomechanical Hardlight Generator SX"//PLant that is part mechanical part biological
	has_mob_product = /mob/living/simple_mob/animal/synx/ai/pet/holo
*/ //This is defined in seed_datums_ch

/obj/item/seeds/hardlightseed/typesx
	seed_type = "hardlightseedsx"

/datum/reagent/inaprovaline/synxchem
	name = "Alien nerveinhibitor"
	description = "A toxin that slowly metabolizes damaging the person, but makes them unable to feel pain."
	id = "synxchem"
	metabolism = REM * 0.1 //Slow metabolization to try and mimic permanent nerve damage without actually being too cruel to people
	color = "#FFFFFF"
	overdose = REAGENTS_OVERDOSE * 4 //But takes a lot to OD
	immune_species_blood = SPECIES_TAG_BIT(IS_DIONA)

/datum/reagent/inaprovaline/synxchem/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	if(prob(8))
		M.custom_pain("You [pick("feel numb!","feel dizzy and heavy.","feel strange!")]",60)
	if(prob(2))
		M.custom_pain("You [pick("suddenly lose control over your body!", "can't move!", "are frozen in place.", "can't struggle!")]",60)
		M.status_adjust(STAT_PARALYZED, 1)
	M.apply_body_effect(/datum/body_effect/numbness, 3 SECONDS)

/datum/reagent/inaprovaline/synxchem/holo
	name = "SX type simulation nanomachines" //Educational!
	description = "Type SX nanomachines to simulate what it feels like to come in contact with a synx, minus the damage"
	id = "fakesynxchem"
	metabolism = REM * 1 //ten times faster for convenience of testers.
	color = "#00FFFF"
	overdose = REAGENTS_OVERDOSE * 20 //it's all fake. But having nanomachines move through you is not good at a certain amount.
	// Made to simulate combat, also useful as very odd healer. The body applies these each tick.
	treatment_tags = list(TREAT_TISSUE_REPAIR = 0.1, TREAT_ANTITOXIN = 0.1, TREAT_BURN_CARE = 0.1)

/datum/reagent/inaprovaline/synxchem/holo/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	if(prob(5))
		M.custom_pain("You feel no pain!",60)
	if(prob(2))
		M.custom_pain("You suddenly lose control over your body!",60)
		M.status_adjust(STAT_PARALYZED, 1)
	M.apply_body_effect(/datum/body_effect/numbness/synx, 3 SECONDS)

/datum/reagent/inaprovaline/synxchem/clown
	name = "HONK"
	description = "HONK"
	id = "clownsynxchem"
	metabolism = REM * 0.5
	color = "#FFFFFF"
	overdose = REAGENTS_OVERDOSE * 200
	treatment_tags = list(TREAT_TISSUE_REPAIR = 0.5)
	immune_species_blood = 0 // the honk reaches everyone

/datum/reagent/inaprovaline/synxchem/clown/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	M.injure(INJURY_TOXIN, 0.01, flags = INJURE_SILENT)
	play_sfx(M.loc, SFX_ITEMS_BIKEHORN)
	if(prob(1))
		M.custom_pain("I have no horn but i must honk!",60)
	if(prob(2))
		var/location = get_turf(M)
		new /obj/item/bikehorn(location)
		M.custom_pain("You suddenly cough up a bikehorn!",60)

/*why is this in here twice? -Lo
	/datum/reagent/inaprovaline/synxchem/affect_blood(var/mob/living/carbon/M, var/alien, var/removed)
		if(alien != IS_DIONA)
		if(prob(5))
			M.custom_pain("You feel no pain despite the clear signs of damage to your body!",0)
		if(prob(2))
			M.custom_pain("You suddenly lose control over your body!",0)
			M.status_adjust(STAT_PARALYZED, 1)
		M.apply_body_effect(/datum/body_effect/numbness/synx, 3 SECONDS)
		(legacy duplicate removed)
		// ^ I have no idea what this might cause, my ideal plan is that once the pain killer wears off you suddenly collapse;
		//Since Halloss is not "real" damage this should not cause death
*/

/datum/reagent/inaprovaline/synxchem/overdose(mob/living/carbon/M, alien as num, removed as num)
	..()
	if(!inert_for(M))
		M.status_adjust(STAT_DIZZY, 10)
		if(prob(5))
			M.status_adjust(STAT_STUNNED, 1)
		if(prob(2))
			M.status_adjust(STAT_PARALYZED, 1)


/datum/reagent/inaprovaline/synxchem/holo/overdose(mob/living/carbon/M, alien as num, removed as num)
	return

/datum/reagent/inaprovaline/synxchem/clown/overdose(mob/living/carbon/M, alien as num, removed as num)
	return



//////////////////////////////////////////////////////////////////////////////////////
///////////////////////////// PASSIVE POWERS!!!! /////////////////////////////////////
//////////////////////////////////////////////////////////////////////////////////////
// nevermind. I added any roleplay flavor weird fur mechanics to happen when you touch or attack the synx.

/mob/living/simple_mob/animal/synx/apply_melee_effects(atom/A) //Re-adding this for AI synx
	if(stomach_distended) //Hacky burn damage code
		if(isliving(A)) //Only affect living mobs, should include silicons. This could be expanded to deal special effects to acid-vulnerable objects.
			var/mob/living/L = A
			var/armor_modifier = abs((L.injury_armor(INJURY_TOXIN, null) / 100) - 1) //Factor in victim bio armor
			var/amount = rand(acid_damage_lower, acid_damage_upper) //Select a damage value
			var/damage_done = amount * armor_modifier
			if(damage_done > 0) //sanity check, no healing the victim if somehow this is a negative value.
				L.injure(INJURY_CORROSIVE, damage_done, null, src)
				return
			else
				to_chat(src,span_notice("Your stomach bounces off of the victim's armor!"))
				return
		return //If stomach is distended, return here to perform no forcefeeding or poison injecton.

	if(isliving(A))
		var/mob/living/L = A

/*		if(prob(forcefeedchance) && !ckey)//Forcefeeding code //Only triggers if not player-controlled //This does not currently work
			L.status_at_least(STAT_WEAKENED, 2)
			ai_busy_begin()
			src.feed_self_to_grabbed(src,L)
			ai_busy_end()
*/
		if(L.reagents) //Seemingly broken. Would probably be really annoying anyways, so probably for the best that it doesn't work. -Azel
			var/target_zone = pick(BP_TORSO,BP_TORSO,BP_TORSO,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_HEAD)
			if(!L.inject_refusal(src, target_zone))
				if(prob(poison_chance))
					to_chat(L, span_warning("You feel a strange substance on you."))
					L.reagents.add_reagent(poison_type, poison_per_bite)



/mob/living/simple_mob/animal/synx/hear_say(message as text,verb as text,language,fakename,isItalics,mob/living/speaker)
	. = ..()
	if(!message || !speaker)    return
	if (speaker == src) return
	var/voice_name = speaker.GetVoice()
	add_speak(message)
	add_voices(voice_name)
	if(voices.len>=memorysize)
		remove_voices((pick(voices)))//making the list more dynamic
	if(speak.len>=memorysize)
		remove_speak((pick(speak)))//making the list more dynamic
	if(resting)
		set_resting(!resting)
	if(message=="Honk!")
		bikehorn()

/mob/living/simple_mob/animal/synx/ai/pet/clown/life_type_post_due()
	return TRUE

/mob/living/simple_mob/animal/synx/ai/pet/clown/life_type_post(datum/seq_frame/life/F)
	..()
	var/wanted_size = src.vore_fullness ? 1+(0.5*src.vore_fullness) : 1
	if(src.size_multiplier != wanted_size)
		src.resize(wanted_size, animate = FALSE, uncapped = TRUE)

/mob/living/simple_mob/animal/synx/life_type_post_due()
	return TRUE

/mob/living/simple_mob/animal/synx/life_type_post(datum/seq_frame/life/F)
	..()
//mob/living/simple_mob/animal/synx/ai/handle_idle_speaking() //Only ai-controlled synx will randomly speak
	if(src.voices && prob(src.speak_chance/2))
		src.randomspeech()

/mob/living/simple_mob/animal/synx/perform_the_nom(mob/living/user, mob/living/prey, mob/living/pred, obj/belly/belly, delay as num) //Synx can only eat people if their organs are on the inside.
	if(stomach_distended)
		to_chat(src,span_notice("You can't eat people without your stomach inside of you!"))
		return
	else
		..()

//////////////////////////////////////////////////////////////////////////////////////
///////////////////////////////////// POWERS!!!! /////////////////////////////////////
//////////////////////////////////////////////////////////////////////////////////////

/mob/living/simple_mob/proc/contort() as null
	set name = "contort"
	set desc = "Allows to hide beneath tables or certain items. Toggled on or off."

	if(stat == DEAD || has_status(STAT_PARALYZED) || has_status(STAT_WEAKENED) || has_status(STAT_STUNNED) || restrained())
		return

	if(status_flags & HIDING)
		set_status_flags(status_flags & ~HIDING)
		reset_plane_and_layer()
		to_chat(src,span_notice("You have stopped hiding."))
	else
		set_status_flags(status_flags | HIDING)
		set_layer(HIDING_LAYER) //Just above cables with their 2.44
		set_plane(OBJ_PLANE)
		to_chat(src,span_notice("You are now hiding."))

/mob/living/simple_mob/animal/synx/proc/disguise() as null
	set name = "Toggle Form"
	set desc = "Switch between amorphous and humanoid forms."

	if(stat == DEAD || has_status(STAT_PARALYZED) || has_status(STAT_WEAKENED) || has_status(STAT_STUNNED) || restrained())
		return

	// If transform isn't true
	if(stomach_distended)
		to_chat(src,span_warning("You can't disguise with your stomach outside of your body!"))
		return
	if(!transformed)
		to_chat(src,span_warning("Now they see your true form."))
		set_icon_living(transformed_state) //Switch state to transformed state
		movement_cooldown = 3
	else // If transformed is true.
		to_chat(src,span_warning("You changed back into your disguise."))
		set_icon_living(initial(icon_living)) //Switch state to what it was originally defined.
		movement_cooldown = 6


	set_transformed(!transformed)

/mob/living/simple_mob/animal/synx/proc/randomspeech() as null
	set name = "speak"
	set desc = "Take a sentence you heard and speak it."
	if(speak && voices)
		handle_mimic()
	else
		usr << span_warning("YOU NEED TO HEAR THINGS FIRST, try using Ventcrawl to eevesdrop on nerds.")

/mob/living/simple_mob/animal/synx/proc/handle_mimic() as null
	name = pick(voices)
	after(src, 0.2 SECONDS, TYPE_PROC_REF(/mob, say), with = list(pick(speak)))
	after(src, 0.5 SECONDS, PROC_REF(end_mimic))

//lo- procs adjusted to mobs.

/mob/living/simple_mob/animal/synx

/mob/living/simple_mob/animal/synx/proc/sonar_ping() as null
	set name = "Listen In"
	set desc = "Allows you to listen in to movement and noises around you."

	if(incapacitated())
		to_chat(src, span_warning("You need to recover before you can use this ability."))
		return
	if(!COOLDOWN_FINISHED(cooldowns_view(src), next_sonar_ping))
		to_chat(src, span_warning("You need another moment to focus."))
		return
	if(is_deaf() || is_below_sound_pressure(get_turf(src)))
		to_chat(src, span_warning("You are for all intents and purposes currently deaf!"))
		return
	STATE_SET(src, cooldowns, next_sonar_ping, world.time + (10 SECONDS))
	var/heard_something = FALSE
	to_chat(src, span_notice("You take a moment to listen in to your environment..."))
	for(var/mob/living/L in exterior_range(client.view, src))
		var/turf/T = get_turf(L)
		if(!T || L == src || L.stat == DEAD || is_below_sound_pressure(T))
			continue
		heard_something = TRUE
		var/list/feedback = list()
		feedback += "There are noises of movement "
		var/direction = exterior_get_dir(src, L)
		if(direction)
			feedback += "towards the [dir2text(direction)], "
			switch(exterior_dist(src, L) / client.view)
				if(0 to 0.2)
					feedback += "very close by."
				if(0.2 to 0.4)
					feedback += "close by."
				if(0.4 to 0.6)
					feedback += "some distance away."
				if(0.6 to 0.8)
					feedback += "further away."
				else
					feedback += "far away."
		else // No need to check distance if they're standing right on-top of us
			feedback += "right on top of you."
		to_chat(src,span_notice(jointext(feedback,null)))
	if(!heard_something)
		to_chat(src, span_notice("You hear no movement but your own."))





/mob/living/simple_mob/animal/synx/proc/distend_stomach() as null
	set name = "Distend Stomach"
	set desc = "Allows you to throw up your stomach, giving your attacks burn damage at the cost of your stomach contents going everywhere. Yuck."

	if(transformed)
		to_chat(src,span_warning("Your limbs are in the way!")) //Kind of a weak excuse but since you already can't transform when your stomach is out, this avoids situations calling a sprite that doesn't exist and lightens my workload on making and implementing them
		return

	if(!stomach_distended && !transformed) //true if stomach distended is null, 0, or ""
		set_stomach_distended(!stomach_distended) //switch statement
		to_chat (src, span_notice("You disgorge your stomach, spilling its contents!"))
		set_melee_damage_lower(1) //Hopefully this will make all brute damage not apply while stomach is distended. I don't see a better way to do this.
		set_melee_damage_upper(1)
		set_icon_living(stomach_distended_state)
		set_attacktext((attacktext + distend_attacktext) - initial_attacktext) // a new list: the type's table is shared (per_type())

		for(var/belly in src.vore_organs) //Spit out all contents because our insides are now outsides
			var/obj/belly/B = belly
			for(var/atom/movable/A in B)
				play_sfx(src, SFX_EFFECTS_SPLAT)
				B.release_specific_contents(A)
		return

	if(stomach_distended) //If our stomach has been vomitted
		set_stomach_distended(!stomach_distended)
		to_chat (src, span_notice("You swallow your insides!"))
		set_melee_damage_lower(SYNX_LOWER_DAMAGE) //This is why I'm using a define
		set_melee_damage_upper(SYNX_UPPER_DAMAGE)
		set_icon_living(initial(icon_living))
		set_attacktext((attacktext + initial_attacktext) - distend_attacktext) // a new list: the type's table is shared (per_type())
		return

///
///		Icon generation stuff
///


/// The modular look: tinted body, horns, markings and eyes layers over the base state, and the belly sprites unless transformed (they do not exist yet).
/mob/living/simple_mob/animal/synx/draw(datum/look/look)
	..()
	if(stat == DEAD)
		look.state("synx_dead")
		look.set_plane(MOB_LAYER)
		return
	if(transformed)
		//transformed bellysprites dont exist yet. Drop the base's belly layers when they do. -Reo
		for(var/belly_state in vore_fullness_states(look.state_so_far(src)))
			look.hide(belly_state)
	var/suffix = transformed ? "-t" : null
	var/hiding = (status_flags & HIDING)
	var/layer_plane = hiding ? OBJ_PLANE : MOB_PLANE
	var/layer_layer = hiding ? HIDING_LAYER : MOB_LAYER
	look.overlay(look_overlay_image(icon, "synx_body[body_style][suffix][stomach_distended ? "-s" : null]", layer_layer, layer_plane, color = overlay_colors["Body"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "synx_horns[horns][suffix]", layer_layer, layer_plane, color = overlay_colors["Horns"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "synx_markings[markings][suffix]", layer_layer, layer_plane, color = overlay_colors["Marks"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))
	look.overlay(look_overlay_image(icon, "synx_eyes[eyes][suffix]", layer_layer, layer_plane, color = overlay_colors["Eyes"], appearance_flags = (RESET_COLOR|PIXEL_SCALE)))

/// Rolls the modular style and colours of a new synx.
/// Each synx looks its own (rolls()): a style of each part and the colours of its layers.
/mob/living/simple_mob/animal/synx/proc/roll_look(datum/roller/R, target) /*returns: text|list(text)*/
	switch(target)
		if("body_style")
			return R.choose(body_styles)
		if("horns")
			return R.choose(horn_styles)
		if("markings")
			return R.choose(TYPE_TABLE_GET(src, synx_marking_styles))
		if("eyes")
			return R.choose(eye_styles)
		if("overlay_colors")
			var/list/colors /*: list(text = null|text) */ = overlay_colors.Copy()
			colors["Body"] = "#FFFFFF"
			colors["Horns"] = R.choose(list("#FFE100","#A75A35","#1C4DFF","#FF0000","#404C6D","#2F2F2F","#55CE21","#711BFF","#DEDEE0"))
			colors["Marks"] = "#2F2F2F"
			colors["Eyes"] = R.choose(list("#FFE100","#FF6A00","#1C4DFF","#FF0000","#3D5EBE","#FF006E","#55CE21","#711BFF","#939EFF"))
			return colors

/// A wild synx remembers its own name to fall back to after mimicking a voice (rolls(), after its name's).
/mob/living/simple_mob/animal/synx/proc/roll_realname(datum/roller/R) as text
	return name

/// Starting vore organs: a synx has its bellies from the start (setup()).
/mob/living/simple_mob/animal/synx/proc/load_vore_at_spawn() as null
	if(!voremob_loaded)
		voremob_loaded = TRUE
		init_vore()

/mob/living/simple_mob/animal/synx/proc/set_style() as null
	set name = "Set Style"
	set desc = "Customise your icons."

	var/list/options = list("Body","Horns","Marks","Eyes")
	for(var/option in options)
		LAZYSET(options, option, new /image('icons/effects/synx_labels.dmi', option))
	open_request(src, /datum/prompt/choice, PROC_REF(style_part_chosen), answerer = src, choices = options, anchor = src, radius = 60, radial = TRUE, autopick_single_option = TRUE, timeout = 0)

/// First radial answer: offer the styles of the picked part.
/mob/living/simple_mob/animal/synx/proc/style_part_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/part = A.answer.value
	if(!part || QDELETED(src) || src.incapacitated())
		return
	var/list/options
	var/state_prefix
	switch(part)
		if("Body")
			options = body_styles
			state_prefix = "synx_body"
		if("Horns")
			options = horn_styles
			state_prefix = "synx_horns"
		if("Marks")
			options = TYPE_TABLE_GET(src, synx_marking_styles)
			state_prefix = "synx_markings"
		if("Eyes")
			options = eye_styles
			state_prefix = "synx_eyes"
		else
			return
	for(var/option in options)
		var/image/I = new /image('icons/mob/synx_modular.dmi', "[state_prefix][option]", dir = 2)
		LAZYSET(options, option, I)
	open_request(src, /datum/prompt/choice/synx_style, PROC_REF(style_chosen), answerer = src, choices = options, anchor = src, radius = 90, part = part)

/// Second radial answer: pick the colour for the chosen style.
/datum/prompt/choice/synx_style
	radial = TRUE
	autopick_single_option = TRUE
	timeout = 0
	var/part //: num|text|null

/mob/living/simple_mob/animal/synx/proc/style_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/synx_style/ask = A.answer
	var/choice = ask.value
	if(!choice || QDELETED(src) || src.incapacitated())
		return
	switch(ask.part)
		if("Body")
			open_request(src, /datum/prompt/color/synx_part, PROC_REF(synx_part_color_chosen), answerer = src, title = "Body Color", question = "Pick body color:", default = overlay_colors["Body"], part = "Body", style_var = "body_style", style = choice)
		if("Horns")
			open_request(src, /datum/prompt/color/synx_part, PROC_REF(synx_part_color_chosen), answerer = src, title = "Horn Color", question = "Pick horn color:", default = overlay_colors["Horns"], part = "Horns", style_var = "horns", style = choice)
		if("Marks")
			open_request(src, /datum/prompt/color/synx_part, PROC_REF(synx_part_color_chosen), answerer = src, title = "Marking Color", question = "Pick marking color:", default = overlay_colors["Marks"], part = "Marks", style_var = "markings", style = choice)
		if("Eyes")
			open_request(src, /datum/prompt/color/synx_part, PROC_REF(synx_part_color_chosen), answerer = src, title = "Eye Color", question = "Pick eye color:", default = overlay_colors["Eyes"], part = "Eyes", style_var = "eyes", style = choice)

/// The colour for a part picked in the customisation menu; the part's style is set with it.
/datum/prompt/color/synx_part
	ask_flags = ASK_CONSCIOUS
	timeout = 0
	/// The overlay_colors key.
	var/part //: num|text|null
	/// The mob var holding the part's style, and the style picked.
	var/style_var //: text|null
	var/style //: text|null

/mob/living/simple_mob/animal/synx/proc/synx_part_color_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/color/synx_part/ask = A.answer
	switch(ask.style_var)
		if("body_style")
			set_body_style(ask.style)
		if("horns")
			set_horns(ask.style)
		if("markings")
			set_markings(ask.style)
		if("eyes")
			set_eyes(ask.style)
	var/list/colors = overlay_colors.Copy()
	colors[ask.part] = ask.value
	set_overlay_colors(colors)

////////////////////////////////////////
////////////////PET VERSION/////////////
////////////////////////////////////////
/mob/living/simple_mob/animal/synx/ai/pet
	name = "Bob"
	desc = "A very regular pet."
	tt_desc = "synxus pergulus"
	glow_range = 4
	glow_toggle = 1
	player_msg = "You aren't supposed to be in this. Wrong mob."

CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet)
	configure(mob_rules(faction = "Cargonia"))

/mob/living/simple_mob/animal/synx/ai/pet/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.set_vore_verb("swallow")
	B.set_digest_burn(1)
	B.set_digest_brute(0)

/mob/living/simple_mob/animal/synx/ai/pet/holo/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.set_vore_verb("swallow")
	B.set_digest_burn(5)
	B.set_digest_brute(5)

/mob/living/simple_mob/animal/synx/ai/pet
	speak_chance = 2.0666

/mob/living/simple_mob/animal/synx/proc/bikehorn() as null
	play_sfx(src.loc, SFX_ITEMS_BIKEHORN)

//HOLOSEEDSPAWNCODE
/mob/living/simple_mob/animal/synx/ai/pet/holo

CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet/holo)
	configure(mob_rules(faction = "neutral"))
	configure(living_rules(vore_capacity = 2, delete_on_death = TRUE))
	configure(butchery_rules(meat_type = TRAIT_NONE, meat_amount = 0))

/mob/living/simple_mob/animal/synx/ai/pet/holo/on_death(gibbed as num)
	..()
	act_message(src, null, null, MSG_OTHERS(span_notice("%U% fades away!")))
	var/location = get_turf(src)
	new /obj/item/seeds/hardlightseed/typesx(location)

/mob/living/simple_mob/animal/synx/ai/pet/holo/gib()
	if(loc?.release_refusal(src))
		return
	act_message(src, null, null, MSG_OTHERS(span_notice("%U% fades away!")))
	var/location = get_turf(src)
	new /obj/item/seeds/hardlightseed/typesx(location)
	consume(src)

////////////////////////////////////////
////////////////SYNX VARIATIONS/////////
////////////////////////////////////////
//TODO: Figure out a way to properly implement these into the customization system. Not important rn as far as getting the system out goes, since none of them are actually in use, but these should probably be either commented out/removed or otherwise implemented into the system- their sprites don't play nice with it as things stand!
/mob/living/simple_mob/animal/synx/ai/pet/holo
	poison_chance = 100
	poison_type = "fakesynxchem" //unlike synxchem this one heals!
	name = "Hardlight synx"
	desc = "A cold blooded, genderless, space eel.. or a hologram of one. Guess the current synx are undergoing re-training? Either way this one is probably infinitely more friendly.. and less deadly."
	icon_state = "synx_hardlight_living"
	icon_living = "synx_hardlight_living"
	icon_dead = "synx_hardlight_dead"
	icon_gib = null
	alpha = 127
	speak = list("SX System Online", "Who is there?", "What is that thing?!")
	melee_damage_lower = 0 //Holos do no damage
	melee_damage_upper = 0
	//Vore Section
	vore_default_mode = DM_HEAL
	vore_digest_chance = 0    //Holos cannot digest
	vore_pounce_chance = 40 //Shouldn't fight
	vore_bump_chance = 0 //lowered bump chance
	vore_escape_chance = 30 //Much higher escape chance.. it's a hologram.
	swallowTime = 10 SECONDS //Much more time to run

//Commenting out OC content as to fit with content policy while I'm at it-- it won't work with the modular system anyways currently. Sorry, Shark!! I might try to add in a back marking category at some point so Greed can be recreated here at least, though. -Azel
/*/mob/living/simple_mob/animal/synx/ai/pet/greed
	name = "Greed"
	desc = "A cold blooded, genderless, parasitic eel from the more distant and stranger areas of the cosmos. black, perpetually grinning and possessing a hunger as enthusiastic and endless as humanity's sense of exploration.. This one has the name Greed burnt into its back, the burnt in name seems to be luminescent making it harder for it to blend into the dark."
	//icon= //icon= would just set what DMI we are using, we already have our special one set.
	icon_state = "synx_greed_living"
	icon_living = "synx_greed_living"
	icon_dead = "synx_greed_dead"
	speak = list("Who is there?")//preset unique words Greed remembers, to be defined more
	player_msg = "You Hunger."
	speak_chance = 5
	//Vore Section
	vore_capacity = 4 //What a fat noodle.
	vore_digest_chance = 1	//Multivore but lower digest chance
	vore_pounce_chance = 90 //Fighting is effort, engulf them whole.
	vore_bump_chance = 2 //lowered bump chance
	vore_escape_chance = 5 //Multivore allows for people to shove eachother out so lower normal escape chance.

/mob/living/simple_mob/animal/synx/ai/pet/greed/synth

/*
 * ▓███▓     ▓▓▓     ▓▓▓     ▓▓▓     ▓▓▓     ▓███▓
 *  ▓▓   ▓▓▓█ ▓▓  ▓▓█ ▓▓  ▓▓█ ▓▓  ▓▓█ ▓▓  ▓▓█ ▓▓   ▓▓▓█
 * ▓      ▓▓▓▓     ▓▓▓     ▓▓▓     ▓▓▓     ▓▓▓      ▓▓▓▓
 * ▓      █▓▓▓     █▓▓     █▓▓     █▓▓     █▓▓      █▓▓▓
 * ▓      █▓▓▓▓█  █▓▓ ▓█  █▓▓ ▓█  █▓▓█▓█  █▓▓▓      █▓▓▓
 * ▓      █▓▓▓  ▓█▓    █▓█▓█   █▓█▓█   ▓▓█   ▓█     █▓▓▓
 * ▓█     █▓▓▓          ▓▓▓     ▓▓▓          ▓▓     █▓▓▓
 * ▓▓     █▓▓            ▓       ▓            ▓     █▓▓▓
 *  ▓     █▓▓                                 ▓█    █▓▓
 *   ▓    ▓▓▓                                 ▓▓   █▓▓
 *    █\   ▓▓      ▓▓                   ▓█      ▓  █▓▓
 *    ▓█\   ▓█    ▓█▓                   ▓▓▓    █▓ █▓▓
 *     ▓▓▓█  ▓   ▓▓▓▓                   ▓ ▓▓   ▓ █▓▓
 *         ▓█▓  ▓▓█▓▓                   ▓  ▓▓  ▓▓▓
 *             ▓▓ █▓▓█                 █▓  █▓▓
 *            ▓▓   ▓▓▓                 ▓▓   █▓▓
 *            ▓    ▓▓▓                 ▓    █▓▓
 *          ▓▓    █▓▓█               █▓    █▓▓▓
 *          ▓     █▓▓▓  ▓▓█     █▓█  ▓▓    █▓▓▓
 *          ▓     █▓▓▓▓▓  ▓▓█ ▓▓  ▓▓█▓     █▓▓▓
 *          ▓     █▓▓▓     ▓▓▓     ▓▓▓     █▓▓▓
 *          ▓     █▓▓▓     ▓▓▓     ▓▓▓     █▓▓▓
 *            ▓█▓██▓▓▓█▓█▓█▓▓▓█▓█▓█▓▓▓█▓█▓██▓▓▓
 */
	icon_state = "synx_C_living"
	icon_living = "synx_C_living"
	icon_dead = "synx_C_dead"
	name = "SYN-KinC"
	desc = "A robotic recreation of a an Alien parasite. The metal plates seem quite thick."
	humanoid_hands = 1
	biology = BIOLOGY_SYNTHETIC // Metally
	player_msg = "All systems nominal."
	/////////////////////ARMOR
	////////////////////////////MED INJECTOR
	poison_type = REAGENT_ID_OXYCODONE //OD effects, eye_blurry | Confuse + for slimes | stuttering
	poison_chance = 77 //high but not guranteed.
	poison_per_bite = 9 //OD for oxyc is 20
	//////////////////////////////////////////////FACTION
	faction = "SYN"


CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet/greed/synth)
	configure(atom_rules(armor_spec = "melee=50;bullet=50;laser=-50;energy=-50;bomb=50;bio=100;rad=100"))
	rolls(nameof(name), PROC_REF(roll_name))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/mob/living/simple_mob/animal/synx/ai/pet/greed/synth/proc/roll_name(datum/roller/R)
	return "SYN-KinC-([R.number(100, 999)])"

/mob/living/simple_mob/animal/synx/ai/pet/greed/synth/goodboy

CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet/greed/synth/goodboy)
	configure(mob_rules(faction = "neutral"))

/mob/living/simple_mob/animal/synx/ai/pet/diablo
	name = "diablo"
	desc = "A cold blooded, genderless, parasitic eel from the more distant and stranger areas of the cosmos. grey, perpetually grinning and possessing a hunger as enthusiastic and endless as humanity's sense of exploration.. This one has a small shock collar on it that reads 'diablo'."
	icon_state = "synx_diablo_living"
	icon_living = "synx_diablo_living"
	icon_dead = "synx_diablo_dead"
	speak = list( )
	//Vore Section

CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet/diablo)
	configure(living_rules(vore_capacity = 2))
*/
/mob/living/simple_mob/animal/synx/ai/pet/clown
	poison_chance = 100
	poison_type = "clownsynxchem" //unlike synxchem this one HONKS
	name = "Inflatable Clown Synx"
	desc = "Honk!, made this here with all the fun on in the booth. At the gate outside, when they pull up, they get me loose. Yeah, Jump Out Clowns, that's Clown gang, hoppin' out tiny cars. This shit way too funny, when we pull up give them the honk hard!"
	icon_state = "synx_pet_rainbow"
	icon_living = "synx_pet_rainbow"
	icon_gib = null
	melee_damage_lower = 1
	melee_damage_upper = 1
	//environment_smash = 0
	//destroy_surroundings = 0
	//Vore Section
	vore_default_mode = DM_HEAL
	vore_digest_chance = 0
	vore_pounce_chance = 1 //MAKE THEM HONK
	vore_bump_chance = 0 //lowered bump chance
	vore_escape_chance = 100

CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet/clown)
	configure(mob_rules(faction = "clown"))
	configure(living_rules(vore_capacity = 10))

////////////////////////////////////////
////////////////SYNX DEBUG//////////////
////////////////////////////////////////
/mob/living/simple_mob/animal/synx/ai/pet/debug
	name = "Syntox"
	desc = "ERROR Connection to translation server could not be established!"
	// a pet: no remembered voices or words, and none of the wild synx verbs (its CAPABILITIES)
	speak = list()
	voices = list()

/// A pet keeps no name of its own to fall back to.
/mob/living/simple_mob/animal/synx/ai/pet/debug/roll_realname(datum/roller/R)
	return null

/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/rename() as null
	set name = "rename"
	set desc = "Renames the synx"
	open_request(src, /datum/prompt/text/synx_debug_var, PROC_REF(debug_var_entered), answerer = src, title = "Renaming", question = "What would you like to change name to?", var_name = "name")

/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/redesc() as null
	set name = "redesc"
	set desc = "Redescribes the synx"
	open_request(src, /datum/prompt/text/synx_debug_var, PROC_REF(debug_var_entered), answerer = src, title = "Redescribing", question = "What would you like to change desc to?", var_name = "desc")

/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/resprite() as null
	set name = "resprite"
	set desc = "Resprite the synx"
	open_request(src, /datum/prompt/text/synx_debug_var, PROC_REF(debug_var_entered), answerer = src, title = "Respriting", question = "What would you like to change icon_state to?", var_name = "icon_state")

/// A debug synx var edit. `var_name` is the var set.
/datum/prompt/text/synx_debug_var
	timeout = 0
	var/var_name //: text|null

/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/debug_var_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/text/synx_debug_var/request = A.request
	switch(request.var_name)
		if("name")
			name = A.answer.value
		if("desc")
			desc = A.answer.value
		if("icon_state")
			set_icon_state(A.answer.value)

CAPABILITIES(/mob/living/simple_mob/animal/synx/ai/pet/debug)
	// a pet synx keeps to its owner: none of the wild synx verbs
	verb_entry(/mob/living/proc/ventcrawl, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/distend_stomach, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/proc/contort, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/sonar_ping, hidden = TRUE)
	verb_entry(/mob/living/proc/shred_limb, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/disguise, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/randomspeech, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/set_style, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/rename)
	verb_entry(/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/resprite)
	verb_entry(/mob/living/simple_mob/animal/synx/ai/pet/debug/proc/redesc)


////////////////////////////////////////
////////////////SYNX SPAWNER////////////
////////////////////////////////////////
/obj/random/mob/synx
	name = "This is synxes"

CAPABILITIES(/obj/random/mob/synx)
	configure(loot(table = list(/mob/living/simple_mob/animal/synx/ai)))


////////////////////////////////////////////////////////////////////////////
//////////////////////////NOT A SYNX///////but acts kinda like one/////////
////////////////////////////////////////////////////////////////////////////
/*
Content relating to the SCP Foundation, including the SCP Foundation logo, is licensed under
Creative Commons Sharealike 3.0 and all concepts originate from http://www.scp-wiki.net and its authors.
This includes the sprites of the below Mob which are based upon SCP 939.
*/
//SCP-939
//sprites to be made.
/mob/living/simple_mob/animal/synx/scp
	name = "Unknown"
	desc = "It's a red canine looking creature."
	tt_desc = "Unknown Alien Lifeform"

	poison_chance = 0 //no poison,

	icon = 'icons/mob/synxmanyvoices.dmi'
	icon_state = "939_living"
	icon_living = "939_living"
	icon_dead = "939_dead"
	pixel_x = -15

CAPABILITIES(/mob/living/simple_mob/animal/synx/scp)
	configure(living_rules(say_list_type = /datum/say_list/malf_drone))

#undef SYNX_LOWER_DAMAGE
#undef SYNX_UPPER_DAMAGE

/// Stops mimicking a voice.
/mob/living/simple_mob/animal/synx/proc/end_mimic() as null
	name = realname

CAPABILITIES(/mob/living/simple_mob/animal/synx)
	per_type(nameof(overlay_colors), PROC_REF(build_overlay_colors), copy_on_write = TRUE)
	per_type(nameof(voices), PROC_REF(build_voices), copy_on_write = TRUE)
	per_type(nameof(speak), PROC_REF(build_speak), copy_on_write = TRUE)
	configure(atom_rules(armor_spec = "bio=50;rad=100"))
	configure(mob_rules(faction = "Synx"))
	configure(living_rules(vore_capacity = 2, parasitic = TRUE))
	configure(mob_movement(bump = SIMPLE_ANIMAL))
	owns_one(nameof(mob_radio), /obj/item/radio/headset, starts = /obj/item/radio/headset/mob_headset)
	rolls(nameof(body_style), PROC_REF(roll_look))
	rolls(nameof(horns), PROC_REF(roll_look))
	rolls(nameof(markings), PROC_REF(roll_look))
	rolls(nameof(eyes), PROC_REF(roll_look))
	rolls(nameof(overlay_colors), PROC_REF(roll_look))
	rolls(nameof(realname), PROC_REF(roll_realname), from = list(nameof(name)))
	setup(PROC_REF(load_vore_at_spawn))
	verb_entry(/mob/living/proc/ventcrawl)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/distend_stomach)
	verb_entry(/mob/living/simple_mob/proc/contort)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/sonar_ping)
	verb_entry(/mob/living/proc/shred_limb)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/disguise)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/randomspeech)
	verb_entry(/mob/living/simple_mob/animal/synx/proc/set_style)


/mob/living/simple_mob/animal/synx/starting_nutrition()
	return MAX_NUTRITION // spawns fed (its max_nutrition)

/mob/living/simple_mob/animal/synx/proc/build_overlay_colors() as /list /*returns: list(text = text)*/
	return list(
			"Body" = "#FFFFFF",
			"Horns" = "#FFFFFF",
			"Marks" = "#FFFFFF",
			"Eyes" = "#FFFFFF"
		)

/mob/living/simple_mob/animal/synx/proc/build_voices() as /list /*returns: list(text)*/
	return list("Garbled voice", "Unidentifiable Voice")

/mob/living/simple_mob/animal/synx/proc/build_speak() as /list /*returns: list(text)*/
	return list("Who is there?", "What is that thing?!")

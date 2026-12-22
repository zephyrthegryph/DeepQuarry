/*
This species is meant to be used both as a base for Event species and possible future per-round RNG'd species, hence the proc var-ization in some places.

IF YOU ARE USING THIS SPECIES:

Variables you may want to make use of are:

	icobase and deform				Set both to the same thing, unless you have special deformed sprites.
	mobtemplate						The blank bounding box used by your species.
	mob_size						The size class of the species. 20 is human.
	show_ssd						What is shown when they're SSD?
	virus_immune					Immune to viruses? 1/0
	short_sighted					Permanent weldervision. 1/0
	blood_volume					Initial blood volume.
	bloodloss_rate					Multiplier for how fast a species bleeds out. Higher = Faster
	hunger_factor					Multiplier for hunger.
	active_regen_mult				Multiplier for 'Regenerate' power speed, in human_powers.dm

	scream_verb						The text descriptor of the scream. Default screams.
	male_scream_sound				Sound played when a male *scream s.
	female_scream_sound				Sound played when a female *scream s.
	male_cough_sounds				List of cough sounds for males.
	female_cough_sounds				List of cough sounds for females.
	male_sneeze_sound				Sound played when a male *sneeze s..
	female_sneeze_sound				Sound played when a female *sneeze s.

	speech_sounds					A list of sounds used randomly when the species talks.
	speech_chance					Percentile chance to do the above.

	total_health					How much damage can they take before entering crit? Default 100.

	factor_baseline					Injury multipliers are body factors: alist(STAT_INCOMING_PHYSICAL = x, STAT_INCOMING_THERMAL = x, STAT_INCOMING_TOXIC = x, ...).
	radiation_mod					Multiplier on radiation's effects.
	flash_mod						Stun from blindness modifier.
	sound_mod						Stun from sounds, I.E. flashbangs.
	chemOD_mod						Damage modifier for overdose
	siemens_coefficient				The lower, the thicker the skin and better the insulation.
	darksight						Native darksight distance.

	meat_type						The food given when they are turned into meat.
	remains_type					The effect left behind when they are ashed.
	death_sound						The sound played when they die.
	death_message					The deathgasp.
	knockout_message				The message when someone gets a lucky shot on the head.
	cloning_modifier				The modifier given when they are by chance cloned.

	Any 'heat' or 'pressure' vars.	Environmental survivability.

	speech_bubble_appearance		Part of icon_state to use for speech bubbles when talking.	See talk.dmi for available icons.

	factor_baseline				Body factors, e.g. STAT_SLOWDOWN (movement malus, or boost if negative)
	move_trail						What effect marks are left when walking
	has_floating_eyes				Whether the eyes can be shown above other icons
	water_movement					How much faster or slower the species is in water
	snow_movement					How much faster or slower the species is on snow
	item_slowdown_mod				How affected by item slowdown the species is. Multiplier.

 */

/datum/species/event1 //Essentially, by default a 'better' human.
	name = SPECIES_EVENT1
	name_plural = SPECIES_EVENT1
	primitive_form = SPECIES_MONKEY
	unarmed_types = list(/datum/unarmed_attack/stomp/event1, /datum/unarmed_attack/kick/event1, /datum/unarmed_attack/punch/event1, /datum/unarmed_attack/bite/event1)
	blurb = "We're not quite sure where these things came from. Are you?"
	num_alternate_languages = 3
	species_language = LANGUAGE_GALCOM
	secondary_langs = list()
	assisted_langs = list()
	name_language = null // Use the first-name last-name generator rather than a language scrambler

	min_age = 0
	max_age = 999

	health_hud_intensity = 1.5

	flags = NO_MINOR_CUT | NO_HALLUCINATION | NO_INFECT

	vision_flags = SEE_SELF
	darksight = 7

	factor_baseline = alist(STAT_INCOMING_PHYSICAL = 0.9, STAT_INCOMING_THERMAL = 0.9, STAT_INCOMING_TOXIC = 0.9, STAT_DEMAND = 0.9)
	radiation_mod = 0.9
	flash_mod = 0.9
	sound_mod = 0.9
	chemOD_mod = 0.9
	siemens_coefficient = 0.9

	spawn_flags = SPECIES_IS_RESTRICTED
	appearance_flags = HAS_SKIN_COLOR | HAS_EYE_COLOR
	color_mult = 1

	//Far more organs, due to the issues with adding them and their respective verbs mid round, I'll include them here.
	//Colormatch organs will change to match the blood color of the species.
	has_organ = list(
		O_HEART =    /obj/item/organ/internal/heart/grey/colormatch,
		O_LUNGS =    /obj/item/organ/internal/lungs/grey/colormatch,
		O_LIVER =    /obj/item/organ/internal/liver/grey/colormatch,
		O_KIDNEYS =  /obj/item/organ/internal/kidneys/grey/colormatch,
		O_BRAIN =    /obj/item/organ/internal/brain/grey/colormatch,
		O_EYES =     /obj/item/organ/internal/eyes/grey/colormatch,
		O_PLASMA =   /obj/item/organ/internal/xenos/plasmavessel/grey/colormatch,
		O_ACID =     /obj/item/organ/internal/xenos/acidgland/grey/colormatch,
		O_HIVE =     /obj/item/organ/internal/xenos/hivenode/grey/colormatch,
		O_RESIN =    /obj/item/organ/internal/xenos/resinspinner/grey/colormatch
		)

	var/use_bodyshape = SPECIES_HUMAN as text
	var/overcome_gravity = 0 as num
	var/hover = 0 as num

/datum/species/event1/proc/set_limbset(setnum = 1 as num) as null //Will require existing ones to be respawned for changes to take effect.
	switch(setnum)
		if(1) //Normal.
			set_has_limbs(list(
				BP_TORSO =	list("path" = /obj/item/organ/external/chest),
				BP_GROIN =	list("path" = /obj/item/organ/external/groin),
				BP_HEAD =	list("path" = /obj/item/organ/external/head),
				BP_L_ARM =	list("path" = /obj/item/organ/external/arm),
				BP_R_ARM =	list("path" = /obj/item/organ/external/arm/right),
				BP_L_LEG =	list("path" = /obj/item/organ/external/leg),
				BP_R_LEG =	list("path" = /obj/item/organ/external/leg/right),
				BP_L_HAND = list("path" = /obj/item/organ/external/hand),
				BP_R_HAND = list("path" = /obj/item/organ/external/hand/right),
				BP_L_FOOT = list("path" = /obj/item/organ/external/foot),
				BP_R_FOOT = list("path" = /obj/item/organ/external/foot/right)
				))
		if(2) //No broken bones.
			set_has_limbs(list(
				BP_TORSO =  list("path" = /obj/item/organ/external/chest, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_GROIN =  list("path" = /obj/item/organ/external/groin, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_HEAD =   list("path" = /obj/item/organ/external/head, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_L_ARM =  list("path" = /obj/item/organ/external/arm, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_R_ARM =  list("path" = /obj/item/organ/external/arm/right, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_L_LEG =  list("path" = /obj/item/organ/external/leg, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_R_LEG =  list("path" = /obj/item/organ/external/leg/right, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_L_HAND = list("path" = /obj/item/organ/external/hand, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_R_HAND = list("path" = /obj/item/organ/external/hand/right, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_L_FOOT = list("path" = /obj/item/organ/external/foot, "variant" = LIMB_VARIANT_UNBREAKABLE),
				BP_R_FOOT = list("path" = /obj/item/organ/external/foot/right, "variant" = LIMB_VARIANT_UNBREAKABLE)
				))
		if(3) //No removing from the body.
			set_has_limbs(list(
				BP_TORSO =  list("path" = /obj/item/organ/external/chest, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_GROIN =  list("path" = /obj/item/organ/external/groin, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_HEAD =   list("path" = /obj/item/organ/external/head, "variant" = LIMB_VARIANT_UNSEVERABLE_HEAD),
				BP_L_ARM =  list("path" = /obj/item/organ/external/arm, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_R_ARM =  list("path" = /obj/item/organ/external/arm/right, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_L_LEG =  list("path" = /obj/item/organ/external/leg, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_R_LEG =  list("path" = /obj/item/organ/external/leg/right, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_L_HAND = list("path" = /obj/item/organ/external/hand, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_R_HAND = list("path" = /obj/item/organ/external/hand/right, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_L_FOOT = list("path" = /obj/item/organ/external/foot, "variant" = LIMB_VARIANT_UNSEVERABLE),
				BP_R_FOOT = list("path" = /obj/item/organ/external/foot/right, "variant" = LIMB_VARIANT_UNSEVERABLE)
				))
		if(4) //No breaking, OR removing from the body. For things that are more monsterous.
			set_has_limbs(list(
				BP_TORSO =  list("path" = /obj/item/organ/external/chest, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_GROIN =  list("path" = /obj/item/organ/external/groin, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_HEAD =   list("path" = /obj/item/organ/external/head, "variant" = LIMB_VARIANT_INDESTRUCTIBLE_HEAD),
				BP_L_ARM =  list("path" = /obj/item/organ/external/arm, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_R_ARM =  list("path" = /obj/item/organ/external/arm/right, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_L_LEG =  list("path" = /obj/item/organ/external/leg, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_R_LEG =  list("path" = /obj/item/organ/external/leg/right, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_L_HAND = list("path" = /obj/item/organ/external/hand, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_R_HAND = list("path" = /obj/item/organ/external/hand/right, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_L_FOOT = list("path" = /obj/item/organ/external/foot, "variant" = LIMB_VARIANT_INDESTRUCTIBLE),
				BP_R_FOOT = list("path" = /obj/item/organ/external/foot/right, "variant" = LIMB_VARIANT_INDESTRUCTIBLE)
				))
	return

/datum/species/event1/proc/choose_limbset(mob/user) as null
	var/static/list/limb_sets /*: list(text = num) */ = list("Normal" = 1, "Unbreakable" = 2, "Unseverable" = 3, "Indestructible" = 4)
	open_request(src, /datum/prompt/choice, PROC_REF(limbset_chosen), answerer = user, question = "Choose limb set to use for future spawns.", title = "Limb types.", choices = limb_sets, timeout = 0)

/datum/species/event1/proc/limbset_chosen(datum/act/request/A) as null
	var/datum/prompt/choice/asked = A.answer
	if(asked)
		set_limbset(asked.choices[asked.value])

/datum/species/event1/proc/toggle_thermal() as null
	vision_flags ^= SEE_MOBS

/datum/species/event1/proc/toggle_meson() as null
	vision_flags ^= SEE_TURFS

/datum/species/event1/proc/toggle_material() as null
	vision_flags ^= SEE_OBJS

/datum/species/event1/proc/toggle_infection() as null
	set_flags(flags ^ NO_INFECT)

/datum/species/event1/proc/toggle_noslip() as null
	set_flags(flags ^ NO_SLIP)

/datum/species/event1/proc/toggle_cloning() as null
	set_flags(flags ^ NO_SLEEVE)

/datum/species/event1/proc/toggle_dna() as null
	set_flags(flags ^ NO_DNA)

/datum/species/event1/proc/toggle_defibbing() as null
	set_flags(flags ^ NO_DEFIB)

/datum/species/event1/proc/toggle_pain() as null
	set_flags(flags ^ NO_PAIN)
	// The flag feeds STAT_PAIN_IMMUNITY: refresh the factors of every body wearing this species.
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_HUMANS))
		if(H.species == src)
			H.body?.sync_species_factors()

/datum/species/event1/proc/toggle_embedding() as null
	set_flags(flags ^ NO_EMBED)

/datum/species/event1/proc/toggle_plant() as null //Maybe it's a distant cousin of the Venus Fly Trap.
	set_flags(flags ^ IS_PLANT)

/datum/species/event1/get_bodytype(mob/living/carbon/human/H) //Default to human sprites, if they're based on another species, var edit use_bodyshape to the correct thing in _defines/mobs.dm of the species you want to use.
	return use_bodyshape

/datum/species/event1/can_overcome_gravity(mob/living/carbon/human/H)
	return overcome_gravity

/datum/species/event1/can_fall(mob/living/carbon/human/H)
	return hover

/datum/species/event1/sub1
	name = SPECIES_EVENT2
	name_plural = SPECIES_EVENT2

/datum/species/event1/sub2
	name = SPECIES_EVENT3
	name_plural = SPECIES_EVENT3

/datum/species/event1/acceptance_bodytype_reads(mob/living/carbon/human/H, list/seen /*: list(text|path) */ = null)
	return list(list(src, nameof(use_bodyshape)))

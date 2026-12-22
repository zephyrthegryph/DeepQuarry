/datum/unarmed_attack/bite/sharp //eye teeth
	attack_name = "sharp bite"
	attack_verb = list("bit", "chomped on")
	attack_sound = SFX_WEAPONS_BITE
	shredding = 0
	sharp = TRUE
	edge = TRUE
	injury_kind = INJURY_CUT

/datum/unarmed_attack/diona
	attack_name = "tendrils"
	attack_verb = list("lashed", "bludgeoned")
	attack_noun = list("tendril")
	eye_attack_text = "a tendril"
	eye_attack_text_victim = "a tendril"
	is_punch = TRUE

/datum/unarmed_attack/claws
	attack_name = "claws"
	attack_verb = list("scratched", "clawed", "slashed")
	attack_noun = list("claws")
	eye_attack_text = "claws"
	eye_attack_text_victim = "sharp claws"
	attack_sound = SFX_WEAPONS_SLICE
	miss_sound = 'sound/weapons/slashmiss.ogg'
	sharp = TRUE
	edge = TRUE
	injury_kind = INJURY_CUT

/datum/unarmed_attack/claws/show_attack(mob/living/carbon/human/user, mob/living/carbon/human/target, zone as text, attack_damage as num)
	var/obj/item/organ/external/affecting = target.get_organ(zone)
	attack_damage = CLAMP(attack_damage, 1, 5)

	if(target == user)
		act_message(user, null, others = span_danger("%U% [pick(attack_verb)] %THEMSELVES% in the [affecting.name]!"))
		return 0

	switch(zone)
		if(BP_HEAD, O_MOUTH, O_EYES)
			// ----- HEAD ----- //
			switch(attack_damage)
				if(1 to 2)
					act_message(user, target, others = span_danger("%U% scratched %T% across [target.p_their()] cheek!"))
				if(3 to 4)
					act_message(user, target, others = span_danger("%U% [pick(attack_verb)] %T%'s [pick("head", "neck")]!")) //'with spread claws' sounds a little bit odd, just enough that conciseness is better here I think
				if(5)
					act_message(user, target, others = pick( span_danger("%U% rakes %THEIR% [pick(attack_noun)] across %T%'s face!"), span_danger("%U% tears %THEIR% [pick(attack_noun)] into %T%'s face!"), ))
		else
			// ----- BODY ----- //
			switch(attack_damage)
				if(1 to 2)	act_message(user, target, others = span_danger("%U% scratched %T%'s [affecting.name]!"))
				if(3 to 4)	act_message(user, target, others = span_danger("%U% [pick(attack_verb)] [pick("", "", "the side of")] %T%'s [affecting.name]!"))
				if(5)		act_message(user, target, others = span_danger("%U% tears %THEIR% [pick(attack_noun)] [pick("deep into", "into", "across")] %T%'s [affecting.name]!"))

/datum/unarmed_attack/claws/strong
	attack_name = "strong claws"
	attack_verb = list("slashed")
	damage = 10 // 5 to 10, makes them actually strong.
	shredding = 1

/datum/unarmed_attack/claws/strong/xeno
	attack_name = "xenomorph claws"
	attack_verb = list("slashed", "gouged", "punctured", "hacked", "ripped")
	attack_noun = list("claws", "tailblade", "talons")
	attack_sound = SFX_WEAPONS_ALIEN_CLAW_FLESH
	damage = 10
	shredding = 0

/datum/unarmed_attack/claws/strong/xeno/show_attack(mob/living/carbon/human/user, mob/living/carbon/human/target, zone as text, attack_damage)
	var/obj/item/organ/external/affecting = target.get_organ(zone)
	attack_damage = CLAMP(attack_damage, 1, 5)

	if(target == user)
		act_message(user, null, others = span_danger("%U% [pick(attack_verb)] %THEMSELVES% in the [affecting.name]!"))
		return 0

	switch(zone)
		if(BP_HEAD, O_MOUTH, O_EYES)
			// ----- HEAD ----- //
			switch(attack_damage)
				if(1 to 2)
					act_message(user, target, others = span_danger("%U% rakes %THEIR% [pick(attack_noun)] across %T%'s face!"))
				if(3 to 4)
					act_message(user, target, others = span_danger("%U% [pick(attack_verb)] %T%'s [pick("head", "neck")]!"))
				if(5)
					act_message(user, target, others = span_danger("%U% tears %THEIR% [pick(attack_noun)] into %T%'s face!"))
		else
			// ----- BODY ----- //
			switch(attack_damage)
				if(1 to 2)	act_message(user, target, others = span_danger("%U% maims %T%'s [affecting.name]!"))
				if(3 to 4)	act_message(user, target, others = span_danger("%U% [pick(attack_verb)] [pick("", "", "the side of")] %T%'s [affecting.name]!"))
				if(5)		act_message(user, target, others = span_danger("%U% impales %THEIR% [pick(attack_noun)] deep into %T%'s [affecting.name]!"))

/datum/unarmed_attack/claws/strong/xeno/queen
	attack_name = "enormous xenomorph claws"
	attack_verb = list("mutiliated", "shredded", "impaled", "lacerated", "rended")
	attack_noun = list("enormous claws", "regal tailblade", "horrific talons")
	damage = 15
	shredding = 1

/datum/unarmed_attack/bite/strong
	attack_name = "strong bite"
	attack_verb = list("mauled")
	damage = 10 // 8 to 10, makes them actually strong.
	shredding = 1

/datum/unarmed_attack/bite/strong/xeno
	attack_name = "inner jaw"
	attack_verb = list("punctured")
	attack_noun = list("inner jaw", "inner mouth")
	damage = 10
	shredding = 0
	sharp = TRUE
	injury_kind = INJURY_PIERCE

/datum/unarmed_attack/slime_glomp
	attack_name = "glomp"
	attack_verb = list("glomped")
	attack_noun = list("body")
	damage = 2

/datum/unarmed_attack/slime_glomp/apply_effects(mob/living/carbon/human/user,mob/living/carbon/human/target,armour as num,attack_damage as num,zone as text)
	..()
	user.apply_stored_shock_to(target)

/datum/unarmed_attack/stomp/weak
	attack_name = "weak stomp"
	attack_verb = list("jumped on")

/datum/unarmed_attack/stomp/weak/get_unarmed_damage()
	return damage

/datum/unarmed_attack/stomp/weak/show_attack(mob/living/carbon/human/user, mob/living/carbon/human/target, zone as text, attack_damage as num)
	var/obj/item/organ/external/affecting = target.get_organ(zone)
	act_message(user, target, others = span_warning("%U% jumped up and down on %T%'s [affecting.name]!"))
	playsound(user, attack_sound, 25, 1, -1)

/datum/unarmed_attack/bite/sharp/numbing //Is using this against someone you are truly trying to fight a bad idea? Yes. Yes it is.
	attack_name = "numbing bite"
	attack_verb = list("bit")
	attack_noun = list("fangs")
	attack_sound = SFX_WEAPONS_BITE
	shredding = 0
	sharp = TRUE
	edge = TRUE

/datum/unarmed_attack/bite/sharp/numbing/show_attack(mob/living/carbon/human/user, mob/living/carbon/human/target, zone as text, attack_damage as num)
	var/obj/item/organ/external/affecting = target.get_organ(zone)

	attack_damage = CLAMP(attack_damage, 1, 5)
	if(target == user)
		act_message(user, null, others = span_danger("%U% [pick(attack_verb)] %THEMSELVES% in the [affecting.name]!"))
		return 0 //No venom for you.
	switch(zone)
		if(BP_HEAD, O_MOUTH, O_EYES)
			// ----- HEAD ----- //
			switch(attack_damage)
				if(1 to 2)
					act_message(user, target, others = span_danger("%U%'s fangs scrape across %T%'s cheek!"))
					to_chat(target, span_danger("Your face feels tingly!"))
					target.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,attack_damage) //Have to add this here, otherwise the swtich fails.
				if(3 to 4)
					act_message(user, target, others = span_danger("%U%'s fangs pierce into %T%'s neck at an odd, awkward angle!"))
					to_chat(target, span_danger("Your neck feels like it's on fire before going numb!"))
					target.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,attack_damage)
				if(5)
					act_message(user, target, others = span_danger("%U% sinks %THEIR% [pick(attack_noun)] <b><i>deep</i></b> into %T%'s neck, causing the vein to bulge outwards at some type of chemical is pumped into it!"))
					to_chat(target, span_danger("Your neck feels like it's going to burst! Moments later, you simply can't feel your neck any longer, the numbness beginning to spread throughout your body!"))
					target.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,attack_damage)
		else
			// ----- BODY ----- //
			switch(attack_damage)
				if(1 to 2)
					act_message(user, target, others = span_danger("%U%'s fangs scrape across %T%'s [affecting.name]!"))
					to_chat(target, span_danger("Your [affecting.name] feels tingly!"))
					target.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,attack_damage)
				if(3 to 4)
					act_message(user, target, others = span_danger("%U%'s fangs pierce [pick("", "", "the side of")] %T%'s [affecting.name]!"))
					to_chat(target, span_danger("Your [affecting.name] feels like it's on fire before going numb!"))
					target.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,attack_damage)
				if(5)
					act_message(user, target, others = span_danger("%U%'s fangs sink deep into %T%'s [affecting.name], one of their veins bulging outwards from the sudden fluid pumped into it!"))
					to_chat(target, span_danger("Your [affecting.name] feels like it's going to burst! Moments later, you simply can't feel your [affecting.name] any longer, the numbness slowly spreading throughout your body!"))
					target.bloodstr.add_reagent(REAGENT_ID_NUMBENZYME,attack_damage)

/datum/unarmed_attack/claws/shadekin

/datum/unarmed_attack/claws/shadekin/apply_effects(mob/living/carbon/human/user, mob/living/carbon/human/target, zone as text, attack_damage as num)
	..()
	if(!(target == user))
		var/datum/shadekin/SK = user.get_shadekin_state()
		if(SK)
			SK.shadekin_adjust_energy(attack_damage)

/datum/unarmed_attack/bite/sharp/shadekin

/datum/unarmed_attack/bite/sharp/shadekin/apply_effects(mob/living/carbon/human/user, mob/living/carbon/human/target, zone as text, attack_damage as num)
	..()
	if(!(target == user))
		var/datum/shadekin/SK = user.get_shadekin_state()
		if(SK)
			SK.shadekin_adjust_energy(attack_damage)

/datum/unarmed_attack/claws/chimera //special feral attack that gets stronger as they get angrier
	sparring_variant_type = /datum/unarmed_attack/claws/chimera

/datum/unarmed_attack/claws/chimera/get_unarmed_damage(mob/living/carbon/human/user)
	if(has_trait(user, TRAIT_NONLETHAL_BLOWS) && !user.get_feralness())//don't add extra species strength when pulling punches, but can't pull punches when feral
		return damage
	return user.species.unarmed_bonus + damage + min(user.get_feralness()/5, 40)

/datum/unarmed_attack/claws/chimera/apply_effects(mob/living/carbon/human/user,mob/living/carbon/human/target,armour as num,attack_damage as num,zone as text)
	..()
	if(user.get_feralness() && !(target == user))
		var/selfdamage = (min((user.get_feralness()/10), 20)-7.5)
		if(selfdamage > 0)
			var/selfdamagezone = null
			if (user.hand)
				selfdamagezone=pick(BP_L_ARM, BP_L_HAND)
			else
				selfdamagezone=pick(BP_R_ARM, BP_R_HAND)
			user.injure(INJURY_BLUNT, selfdamage, selfdamagezone, target)

/// Modified to work with the Artifact Harvester
/datum/artifact_effect/resurrect
	name = "Resurrection Vitality Swap" //Lets give whoever's using this a hint of just what it does.
	effect_type = EFFECT_RESURRECT

	var/stored_life = 0 as num

	effect_state = "pulsing"
	effect_color = "#ff0000"

/datum/artifact_effect/resurrect/New()
	..()
	effect = rand(EFFECT_AURA, EFFECT_PULSE)
	trigger = pick(TRIGGER_WATER, TRIGGER_ACID, TRIGGER_VOLATILE, TRIGGER_TOXIN, TRIGGER_FORCE, TRIGGER_ENERGY, TRIGGER_HEAT, TRIGGER_COLD) //No trigger touch.

/datum/artifact_effect/resurrect/proc/steal_life(mob/living/target = null) as num
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
	if(isliving(holder.loc)) //We are being held by someone.
		holder = holder.loc
	if(!istype(target))
		return 0

	var/susceptibility = 1
	if(ishuman(target))
		var/mob/living/carbon/human/H = target
		susceptibility = GetAnomalySusceptibility(H)

	if(target.stat != DEAD && stored_life < 200)
		holder.Beam(target, icon_state = "drain_life", time = 1 SECOND)
		if(!prob(susceptibility * 100)) //Inverse. If they are not susceptible, we don't steal life. We still beam them though.
			target.injure(INJURY_BURN, 5 * susceptibility / 3, BP_TORSO)
			target.injure(INJURY_BLUNT, 5 * susceptibility * 2 / 3, BP_TORSO)
		return 25 * susceptibility //nobody actually uses this god damned thing so I'm buffing it so maybe one day someone will ACTUALLY USE IT.

	return 0

/datum/artifact_effect/resurrect/proc/give_life(mob/living/target = null) as null
	var/atom/holder = get_master_holder()

	/// ALRIGHT, LET ME EXPLAIN THIS ABOMINATION.
	/// First, we got holder = get_master_holder() that gives us either the artifact (and we skip all this nonsense)
	/// OR it returns anobattery. We then check to see if it is (it is) and then go 'alright, that's our holder now'
	/// If it's on the ground, it stops there and creates the beams and all the cool stuff.
	/// But if someone is holding us, it goes one further and sets the mob holding us as the holder
	/// To allow for proper generation of beams and whatnot.
	/// A lot of the xenoarch code does this because the harvester was never properly implemented in the 12ish years it's been here.
	/// So while this LOOKS weird, it's efficent.
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
	if(isliving(holder.loc)) //We are being held by someone.
		holder = holder.loc
	if(!isliving(target))
		return

	if(target.stat == DEAD && stored_life)
		holder.Beam(target, icon_state = "lichbeam", time = 1 SECOND)
		target.mend(TREAT_TISSUE_REPAIR, 5)
		target.mend(TREAT_BURN_CARE, 5)
		target.mend(TREAT_GENETIC_REPAIR, 5)
		target.mend(TREAT_OXYGENATION, 5)
		target.mend(TREAT_ANALGESIC, 5)
		target.mend(TREAT_ANTITOXIN, 5)
		stored_life = max(0, stored_life - 5)

		if(target.vitality() > 0.6)
			attempt_revive(target)
			stored_life = 0

/datum/artifact_effect/resurrect/proc/attempt_revive(mob/living/L = null) as null
	var/atom/holder = get_master_holder()
	if(isanimal(L))
		var/mob/living/simple_mob/SM = L
		SM.fully_heal()
		SM.injure(INJURY_BLUNT, SM.get_endurance() * 2 / 3, null, null, 0, null, INJURE_SILENT)
		SM.return_from_death("artifact resurrection", holder, REVIVE_IGNORE_WINDOW)
		holder.visible_message(span_alien("\The [SM]'s eyes open in a flash of light!"))
	else if(ishuman(L))
		var/mob/living/carbon/human/H = L

		if(!H.client && H.mind)
			for(var/mob/observer/dead/ghost in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
				if(ghost.mind == H.mind)
					to_chat(ghost, span_large(span_interface(span_bold("An artifact is trying to \
					revive you. Return to your body if you want to be resurrected!") + "\
					(Verbs -> Ghost -> Re-enter corpse)")))
					break

		H.mend(TREAT_TISSUE_REPAIR, 40)
		H.mend(TREAT_BURN_CARE, 40)
		holder.visible_message(span_alien("\The [H]'s body begins to shift and stir, loud, wet cracks emitting from within!"))
		after(H, 10 SECONDS, GLOBAL_PROC_REF(artifact_revive_wakes), with = list(H, holder), keeps_dead = TRUE)

/// Ten seconds after an artifact restarts a body: it wakes if its owner came back to it.
/proc/artifact_revive_wakes(mob/living/carbon/human/H, atom/holder) as null
	if(!H)
		return
	if(H.client && H.return_from_death("artifact resurrection", holder, REVIVE_IGNORE_WINDOW) == TRUE)
		holder?.visible_message(span_alien("\The [H]'s eyes open in a flash of light!"))
	else
		holder?.visible_message(span_alien("\The [H]'s body stays still...Perhaps their mind was not ready to rejoin their body."))

/datum/artifact_effect/resurrect/DoEffectTouch(mob/user)
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
	if(isliving(holder.loc)) //We are being held by someone.
		holder = holder.loc
	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		stored_life += 4 * steal_life(L)

	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		if(L.stat == DEAD)
			give_life(L)
			break

/datum/artifact_effect/resurrect/DoEffectAura()
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
	if(isliving(holder.loc)) //We are being held by someone.
		holder = holder.loc
	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		stored_life += steal_life(L)

	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		if(L.stat == DEAD)
			give_life(L)
			break

/datum/artifact_effect/resurrect/DoEffectPulse()
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
	if(isliving(holder.loc)) //We are being held by someone.
		holder = holder.loc
	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		stored_life += 2 * steal_life(L)

	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		if(L.stat == DEAD)
			give_life(L)
			break

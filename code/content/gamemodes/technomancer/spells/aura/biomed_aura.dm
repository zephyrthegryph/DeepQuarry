/datum/technomancer/spell/biomed_aura
	name = "Restoration Aura"
	desc = "Heals you and your allies (or everyone, if you want) of trauma and burns slowly, as long as they remain within four meters."
	spell_power_desc = "Increases the radius and healing amount of the aura."
	cost = 100
	obj_path = /obj/item/spell/aura/biomed
	ability_icon_state = "tech_biomedaura"
	category = SUPPORT_SPELLS

/obj/item/spell/aura/biomed
	name = "restoration aura"
	desc = "Allows everyone, or just your allies, to slowly regenerate."
	icon_state = "generic"
	cast_methods = CAST_USE
	aspect = ASPECT_BIOMED
	glow_color = "#33CC33"
	var/regen_tick = 0 as num
	var/heal_allies_only = 1 as num

/obj/item/spell/aura/biomed/aura_step(datum/act/timer/A)
	if(!pay_energy(75))
		spent(src)
		return
	regen_tick++
	if(regen_tick % 5 == 0)
		var/list/nearby_mobs /*: list(/atom) */ = exterior_range(calculate_spell_power(4),owner_ref())
		var/list/mobs_to_heal /*: list(/mob/living) */ = list()
		for(var/mob/living/L in nearby_mobs)
			if(heal_allies_only)
				if(is_ally(L))
					mobs_to_heal |= L
			else
				mobs_to_heal |= L // Heal everyone!
		for(var/mob/living/L in mobs_to_heal)
			L.mend(TREAT_TISSUE_REPAIR, calculate_spell_power(5))
			L.mend(TREAT_BURN_CARE, calculate_spell_power(5))
		adjust_instability(2)

/obj/item/spell/aura/biomed/on_use_cast(mob/living/user)
	heal_allies_only = !heal_allies_only
	to_chat(user, "Your aura will now heal [heal_allies_only ? "your allies" : "everyone"] near you.")

/*
Concept: Mind controlling parasite. Hostile to all mobs.
On attack if our target is a simple mob, and has no mind.
We simply engulf them, evicerating their body and stealing their form as well as some of their stats.
However we dont gain special attacks and verbs, for example, if we evicerate a dragon we dont get a breath attack suddnely.
Only physical attributes are copied.
*/
/mob/living/simple_mob/fleshtaker
	name = "Fleshtaker"
	desc = "A strange creature"
	icon = 'icons/mob/synxmanyvoices.dmi'
	icon_living = "939_living"
	icon_dead = "939_dead"
	pixel_x = -15
	//Lets write down our base stats so we can revert easily
	var/list/base_values = list() /* ALLOW(instance_list): d: per-mob base_values, sized at creation and filled in place; mobs are few */ //: list(text = /datum/armor|null|num|text)

	var/flesh_mimic = FALSE as num //are we currently posing as something else?
	var/mimic_icon = null /* the icon file of what we pose as (null while we look like ourselves) */ //: /file|/icon|null


/// Our own look, or the icon file of what we are posing as (its living, dead and rest states are our tracked icon_living/icon_dead).
/mob/living/simple_mob/fleshtaker/draw(datum/look/look)
	..()
	if(flesh_mimic && mimic_icon)
		look.set_icon(mimic_icon)

// What it looks and fights like before it copies anything, to revert to (derives(), once at init).
CAPABILITIES(/mob/living/simple_mob/fleshtaker)
	configure(mob_rules(faction = "Fleshtaker"))
	derives(nameof(base_values), PROC_REF(own_base_values))

/mob/living/simple_mob/fleshtaker/proc/own_base_values(target) as /list /*returns: list(text = /datum/armor|null|num|text)*/
	return list(
		"name" = name,
		"desc" = desc,
		"icon_living" = icon_living,
		"icon_dead" = icon_dead,
		"pixel_x" = pixel_x,
		"pixel_y" = pixel_y,
		"melee_damage_lower" = melee_damage_lower,
		"melee_damage_upper" = melee_damage_upper,
		"endurance" = endurance,
		"armor" = get_armor(),
	)

/mob/living/simple_mob/fleshtaker/proc/flesh_mimic(mob/living/simple_mob/target) as null
	set_flesh_mimic(TRUE)
	name = target.name
	desc = target.desc
	set_mimic_icon(target.icon)
	set_icon_living(target.icon_living)
	set_icon_dead(target.icon_dead)
	set_pixel_x(target.pixel_x)
	set_pixel_y(target.pixel_y)
	set_melee_damage_lower(target.melee_damage_lower)
	set_melee_damage_upper(target.melee_damage_upper)
	set_endurance(target.endurance)
	fully_heal()
	set_armor(target.get_armor())
	//steal base stats
	//possibly steal vorgans

//reset to original values
/mob/living/simple_mob/fleshtaker/proc/revert_mimic() as null
	set_flesh_mimic(FALSE)
	name = base_values["name"]
	desc = base_values["desc"]
	set_mimic_icon(null)
	set_icon_living(text_or_null(base_values["icon_living"]))
	set_icon_dead(text_or_null(base_values["icon_dead"]))
	set_pixel_x(base_values["pixel_x"])
	set_pixel_y(base_values["pixel_y"])
	set_melee_damage_lower(num_or_null(base_values["melee_damage_lower"]))
	set_melee_damage_upper(num_or_null(base_values["melee_damage_upper"]))
	set_endurance(num_or_null(base_values["endurance"]))
	fully_heal()
	set_armor(base_values["armor"])

/mob/living/simple_mob/fleshtaker/apply_melee_effects(atom/A)
	if(istype(A,/mob/living/simple_mob) && !flesh_mimic)
		var/mob/living/simple_mob/M = A
		if(!M.mind)
			flesh_mimic(M)
			M.gib()
	..()

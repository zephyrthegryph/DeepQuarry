///Trait state that gives negative effects when at low nutrition.
/datum/trait_state/diabetic
	var/nutrition_threshold = 200 as num
	var/nutrition_weak = 100 as num
	var/nutrition_danger = 50 as num
	var/nutrition_critical = 25 as num

/datum/trait_state/diabetic/life_tick()
	var/mob/living/living_guy = owner
	if(nutrition_of(living_guy) > nutrition_threshold || isbelly(living_guy.loc))
		return
	if((nutrition_of(living_guy) < nutrition_threshold) && prob(5))
		if(nutrition_of(living_guy) > nutrition_weak)
			to_chat(living_guy, span_warning("You start to feel noticeably weak as your stomach rumbles, begging for more food. Maybe you should eat something to keep your blood sugar up"))
		else if(nutrition_of(living_guy) > nutrition_danger)
			to_chat(living_guy, span_warning("You begin to feel rather weak, and your stomach rumbles loudly. You feel lightheaded and it's getting harder to think. You really need to eat something."))
		else if(nutrition_of(living_guy) > nutrition_critical)
			to_chat(living_guy, span_danger("You're feeling very weak and lightheaded, and your stomach continously rumbles at you. You really need to eat something!"), type = MESSAGE_TYPE_WARNING)
		else
			to_chat(living_guy,span_critical("You're feeling extremely weak and lightheaded. You feel as though you might pass out any moment and your stomach is screaming for food by now! You should really find something to eat!"))
	if((nutrition_of(living_guy) < nutrition_weak) && prob(10))
		living_guy.status_at_least(STAT_CONFUSED, 10)
	if((nutrition_of(living_guy) < nutrition_danger) && prob(25))
		living_guy.status_set(STAT_HALLUCINATING, min(30,living_guy.status_units(STAT_HALLUCINATING)+8))
	if((nutrition_of(living_guy) < nutrition_critical) && prob(5))
		living_guy.status_set(STAT_DROWSY, min(100,living_guy.status_units(STAT_DROWSY)+30))

/// Trait system: low blood sugar.
/// One Life step per cycle while attached (doc/rewrite/archive/retirement_log.md L1).
/datum/trait_state/diabetic/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(life_tick), after = list(LIFE_INPUT, "life_type_pre"), key = "life_trait_diabetic"))

// Passive mobs can't attack things, and will run away instead.
// They can also be displaced by all mobs.
/mob/living/simple_mob/animal/passive
	// Docile: never aggresses on sight, only fights back when struck.
	ai_attack_on_sight = FALSE

CAPABILITIES(/mob/living/simple_mob/animal/passive)
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("allow_mind_transfer" = TRUE))
	configure(mob_movement(bump = 0))

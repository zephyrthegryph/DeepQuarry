/datum/body_effect/eletricalsurge //grub
	name = "Eletrical Surge"
	desc = "You are filled with an overwhelming energy."

	on_created_text = span_critical("You feel an overwhelimg energy surge through your body!")
	on_expired_text = span_notice("The surge subsides.")
	stacks = MODIFIER_STACK_EXTEND
	factors = alist(STAT_EVASION = 20, STAT_ATTACK_SPEED = 0.75, STAT_SIEMENS = 3)

/datum/body_effect/healingtide //carp
	name = "Healing Tide"
	desc = "Your body is more receptive to chemicals."

	on_created_text = span_critical("Your body is more receptive to chemicals!")
	on_expired_text = span_notice("The healing subsides.")
	stacks = MODIFIER_STACK_EXTEND

	factors = alist(STAT_METABOLISM_MULT = 0.5, STAT_HEALING_RECEIVED = 1.25)

/datum/body_effect/radiationhide //deathclaw
	name = "Radiation Hide"
	desc = "Your body is adorn with scales."

	on_created_text = span_critical("Your body strangly mutates!")
	on_expired_text = span_notice("Your body returns to normal.")
	stacks = MODIFIER_STACK_EXTEND

	factors = alist(STAT_INCOMING_ALL = 0.9, STAT_INCOMING_GENETIC = 0, STAT_HEALING_RECEIVED = 0.5, STAT_ENDURANCE_MULT = 1.5, STAT_SCALE_MULT_X = 1.2, STAT_SCALE_MULT_Y = 1.2)

/datum/body_effect/nervoushigh //meteroid
	name = "Nervous High"
	desc = "Your senses feel everything."

	client_color = "#808080" //Za worldo

	on_created_text = span_critical("The world arounds you slows down!")
	on_expired_text = span_notice("The world returns to normal.")
	stacks = MODIFIER_STACK_EXTEND

	factors = alist(STAT_METABOLISM_MULT = 3.0, STAT_BLEEDING = 3.0, STAT_SLOWDOWN = -3, STAT_ATTACK_SPEED = 0.25, STAT_DISABLE_DURATION = 0.1, STAT_ENDURANCE_MULT = 0.25)

/datum/body_effect/protectivenumbing //spider
	name = "Protective Numbing"
	desc = "Your senses dull."

	on_created_text = span_critical("Your body becomes numb!")
	on_expired_text = span_notice("Sensation returns to your body.")
	stacks = MODIFIER_STACK_EXTEND

	factors = alist(STAT_ATTACK_SPEED = 1.25, STAT_HEAT_EXPOSURE = 0, STAT_COLD_EXPOSURE = 0)

/datum/body_effect/juggernog
	name = "Juggernog"
	desc = "Your body is prepared for conflict."

	on_created_text = span_critical("Your body becomes tougher!")
	on_expired_text = span_notice("Your body returns to normal.")
	stacks = MODIFIER_STACK_EXTEND

	factors = alist(STAT_DISABLE_DURATION = 0.2, STAT_ENDURANCE_MULT = 1.3)

/datum/body_effect/life_cloak
	tick_interval = 2 SECONDS
	name = "Life Cloak"
	desc = "Your body is protected from death."

	on_created_text = span_critical("You feel protected!")
	on_expired_text = span_notice("Your body returns to normal.")
	stacks = MODIFIER_STACK_EXTEND

/datum/body_effect/life_cloak/can_apply(mob/living/L, suppress_failure = FALSE as num)
	if(L.has_body_effect(/datum/body_effect/life_cloak_exhaustion))
		return FALSE
	return ..()

/datum/body_effect/life_cloak/on_tick(mob/living/L)
	if(L.stat != DEAD)
		L.apply_body_effect(/datum/body_effect/life_cloak_exhaustion, 360 SECONDS)
		// A revival burst from a power, not a reagent: mend by mechanism,
		// organic and synthetic alike.
		L.mend(TREAT_TISSUE_REPAIR, 150)
		L.mend(TREAT_PLATING_REPAIR, 150)
		L.mend(TREAT_BURN_CARE, 150)
		L.mend(TREAT_WIRING_REPAIR, 150)
		L.mend(TREAT_OXYGENATION, 200)
		L.set_stat(CONSCIOUS)
		STATE_SET(L, breath_hazard, failed_last_breath, 0)
		L.end_body_effect(type)

/datum/body_effect/life_cloak_exhaustion
	name = "Life Cloak Recovery"
	desc = "Your body is recovering."

	on_created_text = span_critical("Something feels wrong!")
	on_expired_text = span_notice("Your body returns to normal.")
	stacks = MODIFIER_STACK_EXTEND

	factors = alist(STAT_INCOMING_ALL = 1.5, STAT_DISABLE_DURATION = 2)

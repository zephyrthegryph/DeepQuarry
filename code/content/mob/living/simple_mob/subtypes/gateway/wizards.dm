/datum/category_item/catalogue/fauna/vrerror
	name = "VR Creations"
	desc = "Upon investigation of the strange creatures, they appear \
	to be constructed of hardlight technology, with connections to common \
	VR equipment. It is unknown what their purpose is at this time."
	value = CATALOGUER_REWARD_MEDIUM

/mob/living/simple_mob/vr
	name = "vr creation"
	desc = "A digital creature"
	icon = 'icons/mob/animal_VG.dmi'
	icon_state = "bookbat_purple"
	icon_living = "bookbat_purple"
	icon_dead = "bookbat_purple_dead"



	endurance = 100 //Old 50
	movement_cooldown = 1
	unsuitable_atoms_damage = 0
	projectiletype = /obj/item/projectile/energy/homing_bolt/wizard
	melee_attack_delay = 4 SECOND

	melee_damage_lower = 15
	melee_damage_upper = 25
	size_multiplier = 1.50

	loot_list = list(/obj/item/clothing/head/vrwizard = 10,
			/obj/item/clothing/suit/vrwizard = 10,
			/obj/item/gun/magic/firestaff/vrwizard/fire = 10,
			/obj/item/gun/magic/firestaff/vrwizard/frost = 10,
			/obj/item/gun/magic/firestaff/vrwizard/poison = 10,
			/obj/item/gun/magic/firestaff/vrwizard/lighting = 10
			)

CAPABILITIES(/mob/living/simple_mob/vr)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/vrerror)))
	configure(mob_rules(faction = "vr"))
	configure(mob_kind(mob_class = MOB_CLASS_ABERRATION))

/mob/living/simple_mob/vr/firewiz
	name = "hardlight creation fire"
	icon_state = "bookbat_red"
	icon_living = "bookbat_red"
	icon_dead = "bookbat_red_dead"
	projectiletype = /obj/item/projectile/energy/homing_bolt/wizard/fire

/mob/living/simple_mob/vr/poisonwiz
	name = "hardlight creation poison"
	icon_state = "bookbat_green"
	icon_living = "bookbat_green"
	icon_dead = "bookbat_green_dead"
	projectiletype = /obj/item/projectile/energy/homing_bolt/wizard/poison

/mob/living/simple_mob/vr/lightingwiz
	name = "hardlight creation lighting"
	icon_state = "bookbat_woody"
	icon_living = "bookbat_woody"
	icon_dead = "bookbat_woody_dead"
	projectiletype = /obj/item/projectile/energy/homing_bolt/wizard/lighting

/mob/living/simple_mob/vr/frostwiz
	name = "hardlight creation frost"
	icon_state = "bookbat_blue"
	icon_living = "bookbat_blue"
	icon_dead = "bookbat_blue_dead"
	projectiletype = /obj/item/projectile/energy/homing_bolt/wizard/frost

/mob/living/simple_mob/vr/glitch
	name = "glitch"
	desc = "You shouldn't be seeing this, run"
	icon =  'icons/mob/fish.dmi'
	icon_state = ""
	icon_living = ""
	icon_dead = ""
	projectiletype = null

	endurance = 20
	movement_cooldown = -3
	unsuitable_atoms_damage = 0
	projectiletype = null
	melee_attack_delay = 0 SECOND

	melee_damage_lower = 8
	melee_damage_upper = 8

/mob/living/simple_mob/vr/glitch/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		L.apply_body_effect(/datum/body_effect/digitizing, 60 SECONDS)

/mob/living/simple_mob/vr/doomknight
	name = "hardlight creation doomknight"
	projectiletype = null

	endurance = 70
	movement_cooldown = 4
	unsuitable_atoms_damage = 0
	projectiletype = null
	melee_attack_delay = 8 SECOND

	melee_damage_lower = 30
	melee_damage_upper = 30

/mob/living/simple_mob/vr/doomknight/apply_melee_effects(atom/A) //If you get hit by this slow thing, you have 5 minuites to live.
	if(isliving(A))
		var/mob/living/L = A
		L.apply_body_effect(/datum/body_effect/doomed, 300 SECONDS)


//Spells
/obj/item/projectile/energy/homing_bolt/wizard
	damage = 15
	speed = 1.0

/obj/item/projectile/energy/homing_bolt/wizard/fire
	modifier_type_to_apply = /datum/body_effect/wizfire
	modifier_duration = 6 SECONDS
	icon_state = "fireball2"

/obj/item/projectile/energy/homing_bolt/wizard/lighting
	modifier_type_to_apply = /datum/body_effect/wizfire/lighting
	modifier_duration = 6 SECONDS

/obj/item/projectile/energy/homing_bolt/wizard/poison
	modifier_type_to_apply = /datum/body_effect/wizpoison
	modifier_duration = 6 SECONDS
	icon_state = "green_pellet"

/obj/item/projectile/energy/homing_bolt/wizard/frost
	modifier_type_to_apply = /datum/body_effect/wizpoison/frost
	modifier_duration = 6 SECONDS
	icon_state = "ice_2"

/datum/body_effect/wizfire
	tick_interval = 2 SECONDS
	name = "wizfire"
	desc = "Can you even see this in game?"
	mob_overlay_state = "on_fire"

	on_created_text = span_warning("You are on digital fire.")
	on_expired_text = span_notice("You feel better.")
	stacks = MODIFIER_STACK_ALLOWED // Multiple instances will hurt a lot.
	var/damage_per_tick = 1.5 as num
	factors = alist(STAT_BLEEDING = 0.7)

/datum/body_effect/wizfire/on_tick(mob/living/L)
	L.inflict_heat_damage(damage_per_tick * L.body_effect_stacks(type)) // each stack burns

/datum/body_effect/wizfire/lighting
	name = "wizlighting"
	desc = "Can you even see this in game?."
	mob_overlay_state = "blue_electricity_constant"

	on_created_text = span_warning("You are filled with digital lighting.")
	on_expired_text = span_notice("You feel better.")
	stacks = MODIFIER_STACK_ALLOWED // Multiple instances will hurt a lot.
	damage_per_tick = 1.0
	factors = alist(STAT_BLEEDING = 0.7, STAT_INCOMING_THERMAL = 1.1)

/datum/body_effect/wizpoison
	tick_interval = 2 SECONDS
	name = "wizpoison"
	desc = "Can you even see this in game?."
	mob_overlay_state = "poisoned"

	on_created_text = span_warning("You are on digital poisoned.")
	on_expired_text = span_notice("You feel better.")
	stacks = MODIFIER_STACK_ALLOWED // Multiple instances will hurt a lot.
	var/damage_per_tick = 3 as num

/datum/body_effect/wizpoison/on_tick(mob/living/L)
	if(L.stat == DEAD)
		L.end_body_effect(type, TRUE)
		return
	L.inflict_poison_damage(damage_per_tick * L.body_effect_stacks(type)) // each stack poisons

/datum/body_effect/wizpoison/frost
	name = "wizfrost"
	desc = "Can you even see this in game?."
	mob_overlay_state = "chilled"

	on_created_text = span_warning("You are on freezing, digitally.")
	on_expired_text = span_notice("You feel better.")
	stacks = MODIFIER_STACK_ALLOWED // Multiple instances will hurt a lot.
	damage_per_tick = 1
	factors = alist(STAT_SLOWDOWN = 0.5)

/datum/body_effect/digitizing
	name = "digital"
	desc = "Can you even see this in game?."
	mob_overlay_state = "corana"

	on_created_text = span_warning("You feel less real.")
	on_expired_text = span_notice("You feel real again.")
	stacks = MODIFIER_STACK_ALLOWED //How does this stack?
	factors = alist(STAT_ENDURANCE_MULT = 0.7)

/datum/body_effect/aura/crumbling
	name = "crumbling"
	desc = "Can you even see this in game?."
	mob_overlay_state = "cult_aura"

	on_created_text = span_warning("You feel like the end is nigh.")
	on_expired_text = span_notice("You feel safe for now.")
	aura_max_distance = 4
	factors = alist(STAT_INCOMING_ALL = 1.2, STAT_DEMAND = 2, STAT_INCOMING_PAIN = 2, STAT_DISABLE_DURATION = 1.2, STAT_HEALING_RECEIVED = 0.8, STAT_ENDURANCE_MULT = 0.9)

/datum/body_effect/aura/crumbling/superboss
	aura_max_distance = 16

/// This file PRIMARILY contains guns for borgs. The key word being PRIMARILY.
/// Some things are included in here for relevence's sake (like the dogborg blade)


/obj/item/gun/energy/robotic/proc/gun_flag_check(flag_to_check as num) as num //Checks for the flag of the gun.
	return (borg_flags & flag_to_check)

/obj/item/melee/robotic/proc/weapon_flag_check(flag_to_check as num) as num //Checks for the flag of the gun.
	return (borg_flags & flag_to_check)

// THESE ARE OUTLIERS THAT SHOULD BE INCLUDED IN /MELEE BUT ARE SO HARDCODED THAT DOING SUCH WOULD BE A NIGHTMARE.
// THIS LIST SHOULD BE SHORT AND ONLY INCLUDE THINGS THAT ARE ABSOLUTELY NECESSARY.
/obj/item/pickaxe/proc/weapon_flag_check(flag_to_check as num) as num //Checks for the flag of the gun.
	return (borg_flags & flag_to_check)


/// The base gun types. Build off these four.
/obj/item/gun/energy/robotic
	name = "Cybernetic Gun"
	desc = "A gun commonly used by cyborgs and other robotic lifeforms to stun"
	var/borg_flags = COUNTS_AS_ROBOT_GUN as num //We add flags to this!
	self_recharge = 1
	use_external_power = 1
	projectile_type = /obj/item/projectile/beam/lasertag //This is the base gun and should never be used.

/obj/item/gun/energy/robotic/laser
	borg_flags = COUNTS_AS_ROBOT_GUN | COUNTS_AS_ROBOT_LASER
	projectile_type = /obj/item/projectile/beam

/obj/item/gun/energy/robotic/taser
	name = "Cybernetic Taser"
	desc = "An integrated taser that is used to neutralize foes."
	borg_flags = COUNTS_AS_ROBOT_GUN | COUNTS_AS_ROBOT_TASER
	icon_state = "taser"
	item_state = null	//so the human update icon uses the icon_state instead.
	projectile_type = /obj/item/projectile/beam/stun
	charge_cost = 160
	recharge_time = 5 //Time it takes for shots to recharge (in ticks)

/obj/item/gun/energy/robotic/disabler
	borg_flags = COUNTS_AS_ROBOT_GUN | COUNTS_AS_ROBOT_DISABLER
	name = "disabler"
	desc = "A small and nonlethal gun produced by NT.."
	icon = 'icons/mob/dogborg_vr.dmi'
	icon_state = "ertgunstun"
	fire_sound = SFX_WEAPONS_ELUGER
	projectile_type = /obj/item/projectile/beam/disable
	charge_cost = 240
	recharge_time = 10



/// Variant gun types


/// Tasers
/obj/item/gun/energy/robotic/taser/xeno/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This gun will stun a slime or other lesser slimy lifeform for about two seconds if hit with the projectile it fires.") + additional_information)

/obj/item/gun/energy/robotic/taser/xeno
	name = "xeno taser gun"
	desc = "Straight out of NT's testing laboratories, this small gun is used to subdue non-humanoid xeno life forms. \
	While marketed towards handling slimes, it may be useful for other creatures."
	icon_state = "taserblue"
	fire_sound = SFX_WEAPONS_TASER2
	charge_cost = 120
	projectile_type = /obj/item/projectile/beam/stun/xeno
	accuracy = 30
	recharge_time = 3

CAPABILITIES(/obj/item/gun/energy/robotic/taser/xeno)
	configure(atom_rules(description_fluff = "An easy to use weapon designed by NanoTrasen, for NanoTrasen. This weapon is based on the NT Mk30 NL, \
	it's core components swaped out for a new design made to subdue lesser slime-based xeno lifeforms at a distance.  It is \
	ineffective at stunning non-slimy lifeforms such as humanoids."))

/obj/item/gun/energy/robotic/taser/swarm
	name = "disabler"
	desc = "An archaic device which attacks the target's nervous-system or control circuits."
	icon_state = "disabler"
	projectile_type = /obj/item/projectile/beam/stun/disabler
	charge_cost = 800
	recharge_time = 5 //0.5 SECONDS


/// Lasers
/obj/item/gun/energy/robotic/laser/retro
	name = "retro laser"
	icon_state = "retro"
	item_state = "retro"
	desc = "A 23rd century model of the basic lasergun. Nevertheless, it is still quite deadly and easy to maintain, making it a favorite amongst pirates and other outlaws."
	projectile_type = /obj/item/projectile/beam
	fire_delay = 10

/obj/item/gun/energy/robotic/laser/rifle
	name = "Mounted Laser Rifle"
	desc = "A Hephaestus Industries G40E rifle, designed to kill with concentrated energy blasts.  This variant has the ability to \
	switch between standard fire and a more efficent but weaker 'suppressive' fire."
	icon_state = "laser"
	item_state = "laser"
	wielded_item_state = "laser-wielded"
	fire_delay = 8
	projectile_type = /obj/item/projectile/beam/midlaser
	firemodes = list(
		list(mode_name="normal", fire_delay=8, projectile_type=/obj/item/projectile/beam/midlaser, charge_cost = 240),
		list(mode_name="suppressive", fire_delay=5, projectile_type=/obj/item/projectile/beam/weaklaser, charge_cost = 60),
		)
	one_handed_penalty = 0

CAPABILITIES(/obj/item/gun/energy/robotic/laser/rifle)
	configure(atom_rules(description_fluff = "The leading arms producer in the SCG, Hephaestus typically only uses its 'top level' branding for its military-grade equipment used by armed forces across human space."))
	configure(item_combat(force = 10))

/obj/item/gun/energy/robotic/laser/heavy
	name = "mounted laser cannon"
	desc = "With the laser cannon, the lasing medium is enclosed in a tube lined with uranium-235 and subjected to high neutron \
	flux in a nuclear reactor core. This incredible technology may help YOU achieve high excitation rates with small laser volumes!"
	icon_state = "lasercannon"
	item_state = null
	wielded_item_state = "mhdhowitzer-wielded" //Placeholder (Sure it is.)
	projectile_type = /obj/item/projectile/beam/heavylaser //Fun fact: This isn't actually the normal cannon.
	recharge_time = 10
	accuracy = 0
	one_handed_penalty = 0
	charge_cost = 400
	fire_delay = 20

/obj/item/gun/energy/robotic/laser/dakkalaser
	name = "suppression gun"
	desc = "A massive weapon designed to pressure the opposition by raining down a torrent of energy pellets."
	icon_state = "dakkalaser"
	item_state = "dakkalaser"
	wielded_item_state = "dakkalaser-wielded"
	charge_cost = 24
	projectile_type = /obj/item/projectile/energy/blue_pellet
	cell_type = /obj/item/cell/device/weapon/recharge //This one doesn't use borg power, it has it's own power cell. I don't know why, but I'm not here to balance/unbalance it.
	self_recharge = 0 //Ditto
	use_external_power = 0 //Ditto
	accuracy = 75 // Suppressive weapons don't work too well if there's no risk of being hit.
	burst_delay = 1 // Burst faster than average.

	firemodes = list(
		list(mode_name="single shot", burst = 1, burst_accuracy = list(75), dispersion = list(0), charge_cost = 24),
		list(mode_name="five shot burst", burst = 5, burst_accuracy = list(75,75,75,75,75), dispersion = list(1,1,1,1,1)),
		list(mode_name="ten shot burst", burst = 10, burst_accuracy = list(75,75,75,75,75,75,75,75,75,75), dispersion = list(2,2,2,2,2,2,2,2,2,2)),
		)


/// MELEE WEAPONS

/obj/item/melee/robotic //Just the parent. Don't use this one.
	name = "Robotic Appendage"
	desc = "A robotic weapon of some sort."
	icon = 'icons/mob/dogborg_vr.dmi'
	icon_state = "swordtail"
	var/borg_flags = COUNTS_AS_ROBOTIC_MELEE as num

/obj/item/melee/robotic/jaws
	icon = 'icons/mob/dogborg_vr.dmi'
	w_class = ITEMSIZE_NORMAL
	tool_qualities = list(TOOL_CROWBAR)

CAPABILITIES(/obj/item/melee/robotic/jaws)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(item_tooling(pry = 1))
	configure(item_thrown(force = 0))
	configure(item_combat(edge = TRUE, sharp = TRUE))
	configure(item_sounds(hit = SFX_WEAPONS_BITE))

/obj/item/melee/robotic/jaws/big
	name = "combat jaws"
	icon_state = "jaws"
	desc = "The jaws of the law."
	defend_chance = 15

CAPABILITIES(/obj/item/melee/robotic/jaws/big)
	configure(item_combat(force = 30, armor_penetration = 25, attack_verbs = list("chomped", "bit", "ripped", "mauled", "enforced")))

/obj/item/melee/robotic/jaws/small
	name = "puppy jaws"
	icon_state = "smalljaws"
	desc = "The jaws of a small dog."
	defend_chance = 5
	var/emagged = 0 as num

CAPABILITIES(/obj/item/melee/robotic/jaws/small)
	configure(item_combat(force = 15, attack_verbs = list("nibbled", "bit", "gnawed", "chomped", "nommed")))
	op("jaw_mode", in_hand(), label("Toggle combat jaws"), then(PROC_REF(jaw_mode_toggled)))

/obj/item/melee/robotic/jaws/small/proc/jaw_mode_toggled(datum/act/op/A) as num
	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living/silicon/robot))
		return OP_OK
	var/mob/living/silicon/robot/R = acting_mob
	if(R.emagged || R.emag_items)
		set_emagged(!emagged)
		if(R.sprite_datum?.dogborg_sprites)
			if(emagged)
				name = "combat jaws"
				set_icon_state("jaws")
				desc = "The jaws of the law."
				set_force(30)
				set_armor_penetration(25)
				defend_chance = 15
				set_attack_verb(list("chomped", "bit", "ripped", "mauled", "enforced"))
			else
				name = "puppy jaws"
				set_icon_state("smalljaws")
				desc = "The jaws of a small dog."
				set_force(15)
				set_armor_penetration(0)
				defend_chance = 5
				set_attack_verb(list("nibbled", "bit", "gnawed", "chomped", "nommed"))
		else
			if(emagged)
				name = "claymore"
				desc = "Now this is a knife!"
				set_icon('icons/obj/tools_robot.dmi')
				set_icon_state("claymore_cyborg")
				set_hitsound(SFX_WEAPONS_SLICE)
				set_attack_verb(list("sliced", "slashed", "jabbed", "stabbed"))
				set_force(30)
				set_armor_penetration(25)
				defend_chance = 15
			else
				name = "self defense knife"
				set_icon('icons/obj/tools_robot.dmi')
				set_icon_state("knife_cyborg")
				set_hitsound(SFX_WEAPONS_SLASH)
				desc = "A sharp knife used for defending crew against hostile threats. Not effective for non-defense use."
				set_attack_verb(list("sliced", "slashed", "jabbed", "stabbed"))
				set_force(15)
				set_armor_penetration(0)
				defend_chance = 5
	return OP_OK


/obj/item/melee/robotic/borg_combat_shocker //Like a baton, but is always on.
	name = "combat shocker"
	icon = 'icons/mob/dogborg_vr.dmi'
	icon_state = "combatshocker"
	desc = "Shocking!"
	w_class = ITEMSIZE_NORMAL
	var/charge_cost = 15 as num
	var/dogborg = FALSE as num

CAPABILITIES(/obj/item/melee/robotic/borg_combat_shocker)
	configure(item_thrown(force = 0))
	configure(item_combat(force = 15, attack_verbs = list("hit")))
	configure(item_sounds(hit = SFX_WEAPONS_GENHIT1))

/obj/item/melee/robotic/borg_combat_shocker/proc/deductcharge() as num
	var/mob/living/silicon/robot/R = loc
	var/obj/item/cell/bcell
	if(istype(R))
		bcell = R.cell
	if(!bcell)
		return FALSE
	if(bcell.checked_use(600))
		return TRUE
	return null

/obj/item/melee/robotic/borg_combat_shocker/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	deductcharge(600)
	return ..()

/obj/item/melee/robotic/borg_combat_shocker/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text, attack_modifier as num, stance = I_HURT as text)
	if(isrobot(target))
		return ..()

	var/agony = 60

	var/obj/item/organ/external/affecting = null
	if(ishuman(target))
		var/mob/living/carbon/human/H = target
		affecting = H.get_organ(hit_zone)

	if(stance == I_HURT)
		. = ..()
		agony *= 0.5
	else
		if(affecting)
			if(dogborg)
				act_message(target, src, others = span_danger("%U% has been zap-chomped in the [affecting.name] with %T% by [user]!"))
			else
				act_message(target, src, others = span_danger("%U% has been zapped in the [affecting.name] with %T% by [user]!"))
		else
			if(dogborg)
				act_message(target, src, others = span_danger("%U% has been zap-chomped with %T% by [user]!"))
			else
				act_message(target, src, others = span_danger("%U% has been zapped with %T% by [user]!"))

	play_sfx(src, SFX_WEAPONS_EGLOVES)
	target.stun_effect_act(0, agony, hit_zone, src, electric = TRUE)
	msg_admin_attack("[key_name(user)] stunned [key_name(target)] with the [src].")
	if(ishuman(target))
		var/mob/living/carbon/human/H = target
		H.forcesay(GLOB.hit_appends)

/obj/item/melee/robotic/proc/refresh_light(clear as num) as null
	return

/obj/item/melee/robotic/blade //For downstreams that use blade
	name = "Robotic Blade"
	desc = "A glowing blade. It appears to be extremely sharp."
	borg_flags = COUNTS_AS_ROBOTIC_MELEE | COUNTS_AS_ROBOT_BLADE
	icon = 'icons/mob/dogborg_vr.dmi'
	icon_state = "swordtail"
	w_class = ITEMSIZE_NORMAL
	var/active_force = 35 as num
	var/active = 0 as num //Off by default.
	var/lcolor = "#38e541" as text

CAPABILITIES(/obj/item/melee/robotic/blade)
	configure(item_combat(injury_kind = INJURY_CUT))
	configure(item_thrown(force = 0))
	configure(item_combat(force = 0, armor_penetration = 70, sharp = TRUE, edge = TRUE, attack_verbs = list("slashed", "stabbed", "jabbed", "mauled", "sliced")))
	configure(item_sounds(hit = SFX_WEAPONS_BLADE1))
	op("use", in_hand(), then(PROC_REF(interaction_self)))
	op("recolor", hand(), ungated(), gesture(GESTURE_ALT), needs(req_capable()),
		asks(/datum/prompt/choice, fields = list("question" = "Are you sure you want to recolor your blade?", "title" = "Confirm Recolor", "choices" = list("Yes", "No"), "buttons" = TRUE, "timeout" = 0), step = "confirm"),
		asks(/datum/prompt/color, fields = list("title" = "Choose Energy Color", "default" = nameof(lcolor), "timeout" = 0), step = "color", when_proc = PROC_REF(recolor_confirmed)),
		then(PROC_REF(interaction_alt)))

/// Old attack_self.
/obj/item/melee/robotic/blade/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(active) //turning off
		play_sfx(src, SFX_WEAPONS_SABEROFF)
		set_force(0)
	else //turning on
		play_sfx(src, SFX_WEAPONS_SABERON)
		set_force(active_force)
	set_active(!active)
	to_chat(user, span_notice("[src] is now [active ? "on" : "off"]."))
	return OP_OK


/// The look: the blade in its colour, and its glow.
/obj/item/melee/robotic/blade/draw(datum/look/look)
	..()
	look.overlay(look_appearance(icon, "[initial(icon_state)]_blade", color = lcolor), active)
	if(active)
		look.glow(2, 2, lcolor)
	else
		look.glow(GLOW_OFF)

/obj/item/melee/robotic/blade/refresh_light(clear as num)
	if(active)
		if(clear)
			set_glow(src, GLOW(0, null, null))
		set_glow(src, GLOW(2, 2, lcolor))
	else
		set_glow(src, GLOW(0, null, null))

/// Old click_alt.
/obj/item/melee/robotic/blade/proc/interaction_alt(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!in_range(src, user))	//Basic checks to prevent abuse
		return OP_OK

	if(A.step_value("confirm") == "Yes")
		var/picked = A.step_value("color")
		if(picked)
			set_lcolor(sanitize_hexcolor(picked))
	return OP_OK

/// The recolor was confirmed: the colour is asked.
/obj/item/melee/robotic/blade/proc/recolor_confirmed(datum/act/op/A) as num
	return A.step_value("confirm") == "Yes"

/obj/item/melee/robotic/blade/examine(mob/user)
	. = ..()
	. += span_notice("Alt-click to recolor it.")

///Syndicate version. Just had a red glow.
/obj/item/melee/robotic/blade/syndicate
	lcolor = "#ff0000"

///Ninja version. Has more damage and 100% armor pen, along with parry chance.
/obj/item/melee/robotic/blade/ninja
	lcolor = "#38e541"
	active_force = 40
	projectile_parry_chance = 60

CAPABILITIES(/obj/item/melee/robotic/blade/ninja)
	configure(item_combat(armor_penetration = 100))

/obj/item/melee/robotic/blade/dagger //For downstreams that use dagger
	name = "Robotic Dagger"
	desc = "A glowing dagger. It appears to be extremely sharp."
	borg_flags = COUNTS_AS_ROBOTIC_MELEE | COUNTS_AS_ROBOT_DAGGER

/obj/item/melee/robotic/blade/ionic/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Delivers a moderately powerful electromagnetic pulse to whatever it strikes. Striking a lesser robotic entity will compel it to attack you. \
	It does extra burn damage to robotic entities, but very little damage to purely organic targets.") + additional_information)

/obj/item/melee/robotic/blade/ionic
	name = "ionic rapier"
	desc = "Designed specifically for disrupting electronics at close range, it is extremely deadly against synthetics, but almost harmless to pure organic targets."

/obj/item/melee/robotic/blade/ionic/afterattack(atom/movable/AM, mob/living/user, proximity as num)
	if(istype(AM, /obj) && proximity)
		// EMP stuff.
		var/obj/O = AM
		O.emp_act(3) // A weaker severity is used because this has infinite uses.
		play_sfx(O, SFX_EFFECTS_EMPULSE)
		user.setClickCooldown(user.get_attack_speed(src)) // A lot of objects don't set click delay.
	return ..()

/obj/item/melee/robotic/blade/ionic/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text)
	. = ..()
	if(HAS_SYNTHETIC_BIOLOGY(target))
		// Do some extra damage.  Not a whole lot more since emp_act() is pretty nasty on FBPs already.
		target.emp_act(3) // A weaker severity is used because this has infinite uses.
		play_sfx(target, SFX_EFFECTS_EMPULSE)
		target.injure(INJURY_BURN, combat_of(src).force * 3, hit_zone, src) // 15 Burn, for 20 total.
		play_sfx(target, SFX_WEAPONS_BLADE1, 2)

		// Make lesser robots really mad at us.
		if(kind_of(target).mob_class & MOB_CLASS_SYNTHETIC)
			if((target.ai_brain != null))
				target.taunt(user)
			target.injure(INJURY_BURN, combat_of(src).force * 6, hit_zone, src) // 30 Burn, for 50 total.

/obj/item/melee/robotic/blade/ionic/lance
	name = "zero-point lance"
	desc = "Designed specifically for disrupting electronics at relatively close range, however it is still capable of dealing some damage to living beings."

CAPABILITIES(/obj/item/melee/robotic/blade/ionic/lance)
	configure(item_combat(force = 20, armor_penetration = 15, reach = 2))

/obj/item/melee/robotic/baton
	name = "stunbaton"
	desc = "A stun baton for incapacitating people with."
	icon = 'icons/obj/weapons.dmi'
	icon_state = "stunbaton"
	item_state = "baton"
	flags = NOCONDUCT
	w_class = ITEMSIZE_NORMAL
	var/stunforce = 0 as num
	var/agonyforce = 60 as num
	var/hitcost = 500 as num
	var/status = 0 as num //Off by default.
	var/lightcolor = "#FF6A00" as text
	borg_flags = COUNTS_AS_ROBOTIC_MELEE

/// The look: the active state and its glow.
/obj/item/melee/robotic/baton/draw(datum/look/look)
	..()
	look.state(status ? "[initial(name)]_active" : initial(name))
	if(status)
		look.glow(2, 1, lightcolor)
	else
		look.glow(GLOW_OFF)

/obj/item/melee/robotic/baton/refresh_light(clear as num)
	if(status)
		if(clear)
			set_glow(src, GLOW(0, null, null))
		set_glow(src, GLOW(2, 1, lightcolor))
	else
		set_glow(src, GLOW(0, null, null))


CAPABILITIES(/obj/item/melee/robotic/baton)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_combat(force = 15, sharp = FALSE, edge = FALSE, attack_verbs = list("beaten")))
	configure(item_sounds(drop = SFX_ITEMS_DROP_METALWEAPON, pickup = SFX_ITEMS_PICKUP_METALWEAPON))
	op("blocked_pickup", hand(), when(req_empty_hand()), label("Touch baton"), then(PROC_REF(baton_pickup_blocked)))
	op("power", in_hand(), label("Toggle baton"), then(PROC_REF(baton_power_toggled)))
	op("item_pass", item(/obj/item), when(req(PROC_REF(baton_used_by_other_item))), label("Use item on baton"), then(PROC_REF(baton_item_passed)), passes())

/obj/item/melee/robotic/baton/proc/baton_pickup_blocked(datum/act/op/A) as num
	return OP_OK

/obj/item/melee/robotic/baton/proc/baton_power_toggled(datum/act/op/A) as num
	var/mob/user = A.actor
	set_status(!status)
	to_chat(user, span_notice("[src] is now [status ? "on" : "off"]."))
	play_sfx(src, SFX_SPARKS, 1.5, extrarange = -1)
	return OP_OK

/obj/item/melee/robotic/baton/proc/baton_used_by_other_item(datum/act/op/A) /*returns: path*/
	return (A.held != A.target) ? null : /datum/msg/req_failed

/obj/item/melee/robotic/baton/proc/baton_item_passed(datum/act/op/A) as num
	return OP_OK

/obj/item/melee/robotic/baton/proc/deductcharge() as num
	var/mob/living/silicon/robot/R = loc
	var/obj/item/cell/bcell
	if(istype(R))
		bcell = R.cell
	if(!bcell)
		return FALSE
	if(bcell.checked_use(hitcost))
		return TRUE
	return null

/obj/item/melee/robotic/baton/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(status)
		deductcharge(hitcost)
	return ..()

/obj/item/melee/robotic/baton/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text, attack_modifier as num, stance = I_HURT as text)
	if(isrobot(target))
		return ..()

	var/agony = agonyforce
	var/stun = stunforce
	var/obj/item/organ/external/affecting = null
	if(ishuman(target))
		var/mob/living/carbon/human/H = target
		affecting = H.get_organ(hit_zone)

	if(stance == I_HURT)
		. = ..()
		//whacking someone causes a much poorer electrical contact than deliberately prodding them.
		agony *= 0.5
		stun *= 0.5

	//We are off!
	if(!status)
		if(affecting)
			act_message(target, src, others = span_warning("%U% has been prodded in the [affecting.name] with %T% by [user]. Luckily it was off."))
		else
			act_message(target, src, others = span_warning("%U% has been prodded with %T% by [user]. Luckily it was off."))
		return

	//We are on!
	if(affecting)
		act_message(target, src, others = span_danger("%U% has been prodded in the [affecting.name] with %T% by [user]!"))
	else
		act_message(target, src, others = span_danger("%U% has been prodded with %T% by [user]!"))
	play_sfx(src, SFX_WEAPONS_EGLOVES)
	target.stun_effect_act(stun, agony, hit_zone, src, electric = TRUE)
	msg_admin_attack("[key_name(user)] stunned [key_name(target)] with the [src].")
	if(ishuman(target))
		var/mob/living/carbon/human/H = target
		H.forcesay(GLOB.hit_appends)

/obj/item/melee/robotic/baton/arm
	name = "electrified arm"
	icon = 'icons/obj/decals.dmi'
	icon_state = "shock"

	hitcost = 750
	agonyforce = 70

/obj/item/melee/robotic/baton/shocker/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Hitting a lesser lifeform with this while it is on will compel them to attack you above other nearby targets. \
	Otherwise it works like a regular stun baton, just less effectively.") + additional_information)

/obj/item/melee/robotic/baton/shocker
	name = "shocker"
	desc = "A device that appears to arc electricity into a target to incapacitate or otherwise hurt them, similar to a stun baton.  It looks inefficent."
	icon_state = "shocker"
	agonyforce = 25 // Less efficent than a regular baton.

CAPABILITIES(/obj/item/melee/robotic/baton/shocker)
	configure(item_combat(force = 10, attack_verbs = list("poked")))

/obj/item/melee/robotic/baton/shocker/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text, attack_modifier as num, stance = I_HURT as text)
	..(target, user, hit_zone, attack_modifier, stance)
	if((target.ai_brain != null))
		target.taunt(user)

/obj/item/melee/robotic/baton/slime
	name = "slimebaton"
	desc = "A modified stun baton designed to stun slimes and other lesser slimy xeno lifeforms for handling."
	icon_state = "slimebaton_active"
	item_state = "slimebaton"
	lightcolor = "#33CCFF"
	agonyforce = 10	//It's not supposed to be great at stunning human beings.
	hitcost = 48	//Less zap for less cost

CAPABILITIES(/obj/item/melee/robotic/baton/slime)
	configure(item_combat(force = 10))


/obj/item/melee/robotic/baton/slime/attack(mob/living/L, mob/living/user, target_zone as text, attack_modifier as num)
	if(!istype(L))
		return ..()

	if(kind_of(L).mob_class & MOB_CLASS_SLIME) // Are they some kind of slime? (Prommies might pass this check someday).
		if(isslime(L))
			var/mob/living/simple_mob/slime/S = L
			S.slimebatoned(user, 5) // Feral and xenobio slimes will react differently to this.
		else
			L.status_at_least(STAT_WEAKENED, 5)

	// Now for prommies.
	if(ishuman(L))
		var/mob/living/carbon/human/H = L
		if(H.species?.is_slime_bodied)
			H.injure(INJURY_PAIN, 35, source = src)
	..()

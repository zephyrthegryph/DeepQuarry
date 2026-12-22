
/*
 * Beartraps.
 * Buckles crossing individuals, doing moderate brute damage.
 */

/obj/item/beartrap
	name = "mechanical trap"
	gender = PLURAL
	icon = 'icons/obj/items.dmi'
	icon_state = "beartrap0"
	desc = "A mechanically activated leg trap. Low-tech, but reliable. Looks like it could really hurt if you set it off."
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(MAT_STEEL, 6000)
	var/deployed = FALSE as num
	var/camo_net = FALSE as num
	var/stun_length = 0.25 SECONDS as num

/obj/item/beartrap/start_active
	deployed = TRUE


/obj/item/beartrap/proc/can_use(mob/user) as num
	return (user.IsAdvancedToolUser() && !issilicon(user) && !user.stat && !user.restrained())

MSG_DEF(beartrap/deploying, "You begin deploying %T%!", "%U% starts to deploy %T%.")
MSG_DEF(beartrap/deployed, "You have deployed %T%!", "%U% has deployed %T%.")
MSG_DEF(beartrap/disarming, "You begin disarming %T%!", "%U% starts to disarm %T%.")
MSG_DEF(beartrap/disarmed, "You have disarmed %T%!", "%U% has disarmed %T%.")

CAPABILITIES(/obj/item/beartrap)
	configure(movable_motion(throw_range = 1, throw_speed = 2))
	configure(item_handling(randpixel = 0, center_x = 0, center_y = 0))
	configure(item_worn(slots = SLOT_MASK))
	configure(item_thrown(force = 0))
	op("deploy", in_hand(), label("Deploy trap"), needs(req(PROC_REF(can_deploy), silent = TRUE)),
		begins(MSG(beartrap/deploying), blind = "You hear the slow creaking of a spring."), wait(6 SECONDS),
		then(PROC_REF(deploy_trap)), says(MSG(beartrap/deployed), blind = "You hear a latch click loudly."))
	op("free", hand(), label("Free the victim"), when_proc(PROC_REF(can_free)), priority(OP_PRIORITY_TAKE_OUT), begins(PROC_REF(freeing_text)), wait(6 SECONDS),
		then(PROC_REF(free_victim)), says(PROC_REF(freed_text)))
	op("disarm", hand(), label("Disarm"), when_proc(PROC_REF(can_disarm)),
		begins(MSG(beartrap/disarming), blind = "You hear a latch click followed by the slow creaking of a spring."), plays(SFX_MACHINES_CLICK, at_start = TRUE), wait(6 SECONDS),
		then(PROC_REF(disarm_trap)), says(MSG(beartrap/disarmed)))

/obj/item/beartrap/proc/can_deploy(datum/act/op/A) /*returns: path*/
	return (!deployed && can_use(A.actor)) ? null : /datum/msg/req_silent

/obj/item/beartrap/proc/can_free(datum/act/op/A) as num
	return has_buckled_mobs() && can_use(A.actor)

/obj/item/beartrap/proc/can_disarm(datum/act/op/A) as num
	return !has_buckled_mobs() && deployed && can_use(A.actor)

/obj/item/beartrap/proc/deploy_trap(datum/act/op/A) as null
	var/mob/user = A.actor
	play_sfx(src, SFX_MACHINES_CLICK, 1.4)

	set_deployed(TRUE)
	user.drop_from_inventory(src)
	set_anchored(TRUE)
	log_and_message_admins("has set up a [name] at \the [get_area(loc)]", user)

/// The lines of the freeing name the one who is caught.
/obj/item/beartrap/proc/freeing_text(datum/act/op/A) as /list /*returns: list(text)*/
	var/victims = english_list(buckled_mob_list())
	return msg_text(span_notice("You carefully begin to free [victims] from %T%."), span_notice("%U% begins freeing [victims] from %T%."))

/obj/item/beartrap/proc/freed_text(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text(null, span_notice("The one caught has been freed from %T% by %U%."))

/obj/item/beartrap/proc/free_victim(datum/act/op/A) as null
	for(var/mob/victim in src?.buckled_mob_list())
		unbuckle_mob(victim)
	set_anchored(FALSE)

/obj/item/beartrap/proc/disarm_trap(datum/act/op/A) as null
	set_deployed(FALSE)
	set_anchored(FALSE)

/obj/item/beartrap/proc/attack_mob(mob/living/L) as num

	var/target_zone
	if(L.lying)
		target_zone = ran_zone()
	else
		target_zone = pick(BP_L_FOOT, BP_R_FOOT, BP_L_LEG, BP_R_LEG)

	//armour
	var/blocked = L.armor_against(INJURY_PIERCE, target_zone)

	if(blocked >= 100)
		return

	if(!L.injure(INJURY_PIERCE, 30, target_zone, src, flags = INJURE_ARMORED))
		return 0

	if(ishuman(L))
		var/mob/living/carbon/human/H = L
		var/obj/item/organ/external/affected = H.get_organ(check_zone(target_zone))
		if(!affected) // took it clean off!
			to_chat(H, span_danger("The steel jaws of \the [src] take your limb clean off!"), type = MESSAGE_TYPE_WARNING)
			L.status_at_least(STAT_STUNNED, stun_length*2)
			set_deployed(FALSE)
			set_anchored(FALSE)
			return

	//trap the victim in place
	set_dir(L.dir)
	set_can_buckle(TRUE)
	buckle_mob(L)
	L.status_at_least(STAT_STUNNED, stun_length)
	to_chat(L, span_danger("The steel jaws of \the [src] bite into you, trapping you in place!"), type = MESSAGE_TYPE_WARNING)
	set_deployed(FALSE)
	set_anchored(FALSE)
	set_can_buckle(initial(can_buckle))

/obj/item/beartrap/Crossed(atom/movable/AM as mob|obj)
	if(AM.is_incorporeal())
		return
	if(deployed && isliving(AM))
		var/mob/living/L = AM
		if(L.m_intent == I_RUN)
			act_message(L, src, MSG_SELF(span_danger("You step on %T%!")), \
				MSG_OTHERS(span_danger("%U% steps on %T%.")), \
				MSG_BLIND(span_infoplain(span_bold("You hear a loud metallic snap!"))), chat_type = MESSAGE_TYPE_WARNING)
			SSmotiontracker.ping(src,100) // Clunk!
			attack_mob(L)
			if(!has_buckled_mobs())
				set_anchored(FALSE)
			set_deployed(FALSE)
			log_and_message_admins("has sprung a [name] at \the [get_area(loc)], last touched by [forensic_data?.get_lastprint()]", L)
	..()

/obj/item/beartrap/draw(datum/look/look)
	..()

	if(!deployed)
		if(camo_net)
			look.set_alpha(255)

		look.state("beartrap0")
	else
		if(camo_net)
			look.set_alpha(50)

		look.state("beartrap1")

/obj/item/beartrap/hunting
	name = "hunting trap"
	desc = "A mechanically activated leg trap. High-tech and reliable. Looks like it could really hurt if you set it off."
	stun_length = 1 SECOND
	camo_net = TRUE
	color = "#C9DCE1"

/*
 * Barbed-Wire.
 * Slows individuals crossing it. Barefoot individuals will be cut. Can be electrified by placing over a cable node.
 */

/obj/item/material/barbedwire
	name = "barbed wire"
	desc = "A coil of wire."
	icon = 'icons/obj/trap.dmi'
	icon_state = "barbedwire"
	anchored = FALSE
	layer = TABLE_LAYER
	w_class = ITEMSIZE_LARGE
	can_dull = TRUE
	fragile = TRUE
	force_divisor = 0.20
	thrown_force_divisor = 0.25


/obj/item/material/barbedwire/set_material(new_material as text)
	..()

	if(!QDELETED(src))
		set_max_integrity(max(1, round(material.toughness * MATERIAL_HP_PER_TOUGHNESS / 3)) * MATERIAL_WEAR_UNIT)
		update_integrity(max_integrity)
		name = (material.edge_damage() * force_divisor > 15) ?  "[material.display_name] razor wire" : "[material.display_name] [initial(name)]"

/obj/item/material/barbedwire/proc/can_use(mob/user) as num
	return (user.IsAdvancedToolUser() && !issilicon(user) && !user.stat && !user.restrained())

MSG_DEF(barbedwire/deploying, "You begin deploying %T%!", "%U% starts to deploy %T%.")
MSG_DEF(barbedwire/deployed, "You have deployed %T%!", "%U% has deployed %T%.")
MSG_DEF(barbedwire/collecting, "You begin collecting %T%!", "%U% starts to collect %T%.")
MSG_DEF(barbedwire/collected, "You have collected %T%!", "%U% has collected %T%.")

CAPABILITIES(/obj/item/material/barbedwire)
	configure(item_combat(injury_kind = INJURY_PIERCE))
	configure(obj_rules(explosion_resistance = 1))
	configure(item_combat(sharp = TRUE))
	op("deploy", in_hand(), label("Deploy trap"), needs(req(PROC_REF(can_deploy), silent = TRUE)),
		begins(MSG(barbedwire/deploying), blind = "You hear the rustling of wire."), wait(6 SECONDS),
		then(PROC_REF(deploy_wire)), says(MSG(barbedwire/deployed), blind = "You hear the rustling of wire."))
	op("use_wirecutter", tool(TOOL_WIRECUTTER), wait(0), then(PROC_REF(wirecutter_used)))
	op("collect", hand(), label("Collect"), when_proc(PROC_REF(can_collect)),
		begins(MSG(barbedwire/collecting), blind = "You hear the sound of rustling wire."), plays(SFX_MACHINES_CLICK, at_start = TRUE), wait(PROC_REF(collect_time)),
		then(PROC_REF(collect_wire)), says(MSG(barbedwire/collected)))
	// a hit wears the coil, then the material's own repair still has its turn
	op("barbedwire_hit", item(/obj/item), priority(OP_PRIORITY_PART + 1), then(PROC_REF(barbedwire_interaction_item)))

/obj/item/material/barbedwire/proc/can_deploy(datum/act/op/A) /*returns: path*/
	return (!anchored && can_use(A.actor)) ? null : /datum/msg/req_silent

/obj/item/material/barbedwire/proc/can_collect(datum/act/op/A) as num
	return anchored && can_use(A.actor)

/// Collecting takes as long as the coil's wear says.
/obj/item/material/barbedwire/proc/collect_time(datum/act/A) as num
	return get_integrity() / MATERIAL_WEAR_UNIT

/obj/item/material/barbedwire/proc/collect_wire(datum/act/op/A) as null
	set_anchored(FALSE)

/obj/item/material/barbedwire/proc/deploy_wire(datum/act/op/A) as null
	var/mob/user = A.actor
	play_sfx(src, SFX_ITEMS_WIRECUTTER, 0.7)
	after(src, 0.2 SECONDS, GLOBAL_PROC_REF(playsound), key = "deploy_sound", with = list(src, 'sound/items/Wirecutter.ogg', 40, 1))
	user.drop_from_inventory(src)
	forceMove(get_turf(src))
	set_anchored(TRUE)

/// Old attackby: wear from being hit, then falls through as its ..() did.
/obj/item/material/barbedwire/proc/barbedwire_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(!istype(W))
		return OP_PASS

	if((W.flags & NOCONDUCT) || !shock(user, 70, pick(BP_L_HAND, BP_R_HAND)))
		user.setClickCooldown(user.get_attack_speed(W))
		user.do_attack_animation(src)
		play_sfx(src, SFX_EFFECTS_GRILLEHIT, 0.8)

		var/inc_damage = combat_of(W).force

		if(W.obj_damage_type() != BRUTE)
			inc_damage *= 0.3

		material_wear(inc_damage * MATERIAL_WEAR_UNIT)

	return OP_DECLINE

/obj/item/material/barbedwire/proc/wirecutter_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!istype(tool))
		return OP_OK

	if((tool.flags & NOCONDUCT) || !shock(user, 70, pick(BP_L_HAND, BP_R_HAND)))
		user.setClickCooldown(user.get_attack_speed(tool))
		user.do_attack_animation(src)
		play_sfx(src, SFX_EFFECTS_GRILLEHIT, 0.8)

		var/inc_damage = combat_of(tool).force

		if(!shock(user, 100, pick(BP_L_HAND, BP_R_HAND)))
			playsound(src, sounds_of(tool).use, 100, 1)
			inc_damage *= 3

		if(tool.obj_damage_type() != BRUTE)
			inc_damage *= 0.3

		material_wear(inc_damage * MATERIAL_WEAR_UNIT)

	return OP_OK

/// The look (the draw sweep: from its template).
/obj/item/material/barbedwire/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][anchored ? "-out" : ""]")

/obj/item/material/barbedwire/Crossed(atom/movable/AM as mob|obj)
	if(AM.is_incorporeal())
		return
	if(anchored && isliving(AM))
		var/mob/living/L = AM
		if(L.m_intent == I_RUN)
			act_message(L, src, MSG_SELF(span_danger("You step in %T%!")), \
				MSG_OTHERS(span_danger("%U% steps in %T%.")), \
				MSG_BLIND(span_infoplain(span_bold("You hear a sharp rustling!"))), chat_type = MESSAGE_TYPE_WARNING)
			attack_mob(L)
	..()

/obj/item/material/barbedwire/proc/shock(mob/user as mob, prb as num, target_zone = BP_TORSO as text) as num
	if(!anchored || get_integrity() <= 0)		// anchored/destroyed grilles are never connected
		return 0
	if(material.conductivity <= 0)
		return 0
	if(!prob(prb))
		return 0
	if(!in_range(src, user))//To prevent TK and mech users from getting shocked
		return 0
	var/turf/T = get_turf(src)
	var/obj/structure/cable/C = T.get_cable_node()
	if(C)
		var/PN = C.get_power_region()
		if(PN)

			if(PN)
				power_warn(PN)

				var/PN_damage = power_electrocute_damage(PN) * (material.conductivity / 50)

				var/drained_energy = PN_damage * 10 / CELLRATE

				power_draw(PN, drained_energy)

				if(ishuman(user))
					var/mob/living/carbon/human/H = user

					H.electrocute_act(PN_damage, src, 1.0, check_zone(target_zone))

				else
					if(isliving(user))
						var/mob/living/L = user
						L.electrocute_act(PN_damage, src, 0.8)

			fx_sparks(src, 3)
			if(user.has_status(STAT_STUNNED))
				return 1
		else
			return 0
	return 0

/obj/item/material/barbedwire/proc/attack_mob(mob/living/L) as null
	var/target_zone
	if(L.lying)
		target_zone = ran_zone()
	else
		target_zone = pick(BP_L_FOOT, BP_R_FOOT, BP_L_LEG, BP_R_LEG)

	//armour
	var/blocked = L.armor_against(combat_of(src).injury_kind, target_zone)

	if(blocked >= 100)
		return

	if(L?.buckled_to()) //wheelchairs, office chairs, rollerbeds
		return

	shock(L, 100, target_zone)

	L.apply_body_effect(/datum/body_effect/entangled, 3 SECONDS)

	if(!L.injure(combat_of(src).injury_kind, combat_of(src).force * (issilicon(L) ? 0.25 : 1), target_zone, src, flags = INJURE_ARMORED))
		return

	play_sfx(src, SFX_EFFECTS_GLASS_STEP) // not sure how to handle metal shards with sounds
	if(ishuman(L))
		var/mob/living/carbon/human/H = L

		if(H.species.siemens_coefficient<0.5) //Thick skin.
			return

		if( H.get_equipped_item(SLOT_ID_SHOES) || ( H.get_equipped_item(SLOT_ID_SUIT) && (worn_of(H.get_equipped_item(SLOT_ID_SUIT)).covers & FEET) ) )
			return

		if(H.species.flags & NO_MINOR_CUT)
			return

		to_chat(H, span_danger("You step directly on \the [src]!"), type = MESSAGE_TYPE_WARNING)

		var/list/check /*: list(text) */ = list(BP_L_FOOT, BP_R_FOOT)
		while(check.len)
			var/picked = pick(check)
			var/obj/item/organ/external/affecting = H.get_organ(picked)
			if(affecting)
				if(affecting.is_robotic())
					return
				H.injure(INJURY_BLUNT, combat_of(src).force, affecting, src)
				if(affecting.organ_can_feel_pain())
					H.status_at_least(STAT_WEAKENED, 3)
				return
			check -= picked

	if(material.is_brittle() && prob(material.strength))
		material_wear(get_integrity())
	else if(!prob(material.strength))
		material_wear(MATERIAL_WEAR_UNIT)

	return

/obj/item/material/barbedwire/plastic
	name = "snare wire"
	default_material = MAT_PLASTIC


// === merged from traps_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/item/beartrap
	item_icons = list(
		slot_wear_mask_str = 'icons/inventory/face/mob.dmi'
		)

/obj/item/beartrap/equipped()
	if(ishuman(src.loc))
		var/mob/living/carbon/human/H = src.loc
		if(H.get_equipped_item(SLOT_ID_MASK) == src)
			grant(H, granted_verb(/mob/living/proc/shred_limb_temp), src)
		else
			revoke(H, granted_verb(/mob/living/proc/shred_limb_temp), src)
	..()

/obj/item/beartrap/dropped(mob/user, equipping as num, slot as text)
	if(user)
		revoke(user, granted_verb(/mob/living/proc/shred_limb_temp), src)
	..()

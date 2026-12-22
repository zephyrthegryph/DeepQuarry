/obj/item/grab
	/// Zone held for the neck grab action.
	var/inspect_zone = null as text|null

/obj/item/grab/proc/inspect_organ_text(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text(null, span_notice("%U% starts inspecting [grab_target()]'s [parse_zone(A.arg("zone"))] carefully."))

/obj/item/grab/proc/inspect_organ(mob/living/carbon/human/H, mob/user, target_zone as text) as /datum/op_result
	return perform_op(user, src, "inspect_organ", null, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("zone" = target_zone))

/obj/item/grab/proc/inspect_organ_grab_failed(datum/act/op/A) as null
	to_chat(A.actor, span_notice("Your examination was interrupted."))

/obj/item/grab/proc/inspect_organ_grab_done(datum/act/op/A) as null
	var/mob/living/carbon/human/H = grab_target()
	var/mob/user = A.actor
	var/zone = A.arg("zone")
	if(!istype(H) || !user.Adjacent(H))
		return
	H.report_part_exam(user, zone, "examine_part")
	var/obj/item/organ/external/E = H.get_organ(zone)
	if(!E || E.is_stump() || H.exam_covered(zone) || zone == O_EYES || zone == O_MOUTH)
		return
	H.report_part_exam(user, zone, "palpate_part")
	var/list/open_lines /*: list(null|text) */ = surgical_inspection_lines(H, E)
	if(length(open_lines))
		to_chat(user, span_notice(jointext(open_lines, "<br>")))
		log_game("SURGERY: [key_name(user)] inspected the open [E] of [key_name(H)]: [length(open_lines) - 1] lines")

/obj/item/grab/proc/jointlock(mob/living/carbon/human/target, mob/attacker, target_zone as text) as null
	if(state < GRAB_AGGRESSIVE)
		to_chat(attacker, span_warning("You require a better grab to do this."))
		return

	var/obj/item/organ/external/organ = target.get_organ(check_zone(target_zone))
	if(!organ || organ.dislocated == -1)
		return

	act_message(attacker, target, others = span_danger("%U% [pick("bent", "twisted")] %T%'s [organ.name] into a jointlock!"))

	if(!target.can_feel_pain(organ))
		return

	var/armor = target.armor_against(INJURY_PAIN)
	if(armor < 60)
		to_chat(target, span_danger("You feel extreme pain!"))

		var/max_pain = round(target.get_endurance() * 0.8) //up to 80% of passing out
		target.injure(INJURY_PAIN, CLAMP(max_pain - target.current_pain(), 0, 30), organ.organ_tag, attacker)

/obj/item/grab/proc/attack_eye(mob/living/carbon/human/target, mob/living/carbon/human/attacker) as null
	if(!istype(attacker))
		return

	var/datum/unarmed_attack/attack = attacker.get_unarmed_attack(target, O_EYES)

	if(!attack)
		return
	if(state < GRAB_NECK)
		to_chat(attacker, span_warning("You require a better grab to do this."))
		return
	for(var/obj/item/protection in list(target.get_equipped_item(SLOT_ID_HEAD), target.get_equipped_item(SLOT_ID_MASK), target.get_equipped_item(SLOT_ID_EYES)))
		if(protection && (worn_of(protection).covers & EYES))
			to_chat(attacker, span_danger("You're going to need to remove the eye covering first."), type = MESSAGE_TYPE_WARNING)
			return
	if(!target.has_eyes())
		to_chat(attacker, span_danger("You cannot locate any eyes on [target]!"), type = MESSAGE_TYPE_WARNING)
		return

	add_attack_logs(attacker,target,"Eye gouge using grab")

	attack.handle_eye_attack(attacker, target)

/obj/item/grab/proc/headbutt(mob/living/carbon/human/target, mob/living/carbon/human/attacker) as null
	if(!istype(attacker))
		return
	if(target.lying)
		return
	act_message(attacker, target, others = span_danger("%U% thrusts %THEIR% head into %T%'s skull!"))

	var/damage = 20
	var/obj/item/equipped_item = attacker.get_equipped_item(SLOT_ID_HEAD)
	if(istype(equipped_item, /obj/item/clothing))
		var/obj/item/clothing/hat = equipped_item
		damage += combat_of(hat).force * 3

	var/armor = target.armor_against(INJURY_BLUNT, BP_HEAD)
	target.injure(INJURY_BLUNT, damage, BP_HEAD, attacker, flags = INJURE_ARMORED)
	attacker.injure(INJURY_BLUNT, 10, BP_HEAD, target, flags = INJURE_ARMORED)

	if(!armor && target.headcheck(BP_HEAD) && prob(damage))
		target.apply_effect(20, PARALYZE)
		act_message(target, null, others = span_danger("%U% [target.species.get_knockout_message(target)]"))

	play_sfx(attacker, SFX_SWING_HIT)
	add_attack_logs(attacker,target,"Headbutted using grab")

	attacker.drop_from_inventory(src)
	src.moveToNullspace()
	spent(src, attacker)
	return

/obj/item/grab/proc/dislocate(mob/living/carbon/human/target, mob/living/attacker, target_zone as text) as null
	if(state < GRAB_NECK)
		to_chat(attacker, span_warning("You require a better grab to do this."))
		return
	if(target.grab_joint(attacker, target_zone))
		play_sfx(src, SFX_WEAPONS_THUDSWOOSH)
		return

/obj/item/grab/proc/pin_down(mob/target, mob/attacker) as null
	var/mob/living/carbon/human/assailant = src?.grab_assailant()
	if(state < GRAB_AGGRESSIVE)
		to_chat(attacker, span_warning("You require a better grab to do this."))
		return
	if(force_down)
		to_chat(attacker, span_warning("You are already pinning [target] to the ground."))
		return
	if(size_difference(src?.grab_target(), assailant) > 0)
		to_chat(attacker, span_warning("You are too small to do that!"))
		return

	act_message(attacker, target, others = span_danger("%U% starts forcing %T% to the ground!"))
	perform_op(attacker, src, "pin_down", null, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("victim" = target, "from" = target.loc))

/obj/item/grab/proc/pin_down_grab_done(datum/act/op/A) as null
	var/mob/target = A.arg("victim")
	var/mob/attacker = A.actor
	if(QDELETED(target) || target.loc != A.arg("from"))
		return
	note_action()
	act_message(attacker, target, others = span_danger("%U% forces %T% to the ground!"))
	apply_pinning(target, attacker)

/obj/item/grab/proc/apply_pinning(mob/target, mob/attacker) as null
	force_down = 1
	target.status_at_least(STAT_WEAKENED, 3)
	target.set_lying(1)
	step_to(attacker, target)
	attacker.set_dir(EAST) //face the victim
	target.set_dir(SOUTH) //face up

/obj/item/organ/internal/eyes
	name = "eyeballs"
	icon_state = "eyes"
	gender = PLURAL
	organ_tag = O_EYES
	parent_organ = BP_HEAD
	/// r, g, b; null until update_colour() (black).
	var/list/eye_colour //: list(num)
	var/innate_flash_protection = FLASH_PROTECTION_NONE as num

/obj/item/organ/internal/eyes/robotize()
	..()
	name = "optical sensor"
	handle_organ_mod_special()

/obj/item/organ/internal/eyes/robot
	name = "optical sensor"
	starts_prosthetic = FBP_MECHANICAL

/obj/item/organ/internal/eyes/grey
	icon_state = "eyes_grey"


CAPABILITIES(/obj/item/organ/internal/eyes/grey/colormatch)
	after_init(0, then(PROC_REF(match_blood_color)))

/// Robotic eyes let their owner pick the eye colour from the Abilities tab (the General section; no hotkey). The organ is the source, so
/// the ability goes when the eyes are removed or stop being robotic.
/obj/item/organ/internal/eyes/handle_organ_mod_special(removed = FALSE as num)
	..()
	if(!istype(owner))
		return
	if(!removed && robotic == ORGAN_ROBOT && check_verb_compatability())
		grant(owner, robotic_eyes(), src)
	else
		revoke(owner, robotic_eyes(), src)

CAPABILITY_DEF(robotic_eyes, CAP_ROBOTIC_EYES, key = NONE)

/datum/capability/def/robotic_eyes/entries()
	return list(
		op("change_eye_color", label("Change Eye Color"), menu(button = "Change Eye Color", desc = "Changes your robotic eye color instantly.", category = ABILITY_CATEGORY_GENERAL),
			needs(req_self(), req(TYPE_PROC_REF(/mob/living/carbon/human, ability_has_eyes))),
			asks(/datum/prompt/color, fields = list("title" = "Eye Color", "question" = "Pick a new color for your eyes.", "default" = computed(TYPE_PROC_REF(/mob/living/carbon/human, ability_eye_color_now)), "timeout" = 0), step = "color"),
			then(TYPE_PROC_REF(/mob/living/carbon/human, ability_change_eye_color))))

/mob/living/carbon/human/proc/ability_has_eyes(datum/act/op/A) /*returns: path*/
	return istype(organ_in(O_EYES), /obj/item/organ/internal/eyes) ? null : /datum/msg/req_failed

/mob/living/carbon/human/proc/ability_eye_color_now(datum/act/op/A) as text
	var/obj/item/organ/internal/eyes/E = organ_in(O_EYES)
	return istype(E) ? E.eye_rgb() : rgb(0, 0, 0)

/mob/living/carbon/human/proc/ability_change_eye_color(datum/act/op/A) as num
	var/obj/item/organ/internal/eyes/E = organ_in(O_EYES)
	var/new_color = A.step_value("color")
	if(!istype(E) || !new_color)
		log_input("Eye color: [key_name(src)] picked no colour or has no eyes.")
		return OP_FAILED
	E.apply_eye_color(new_color)
	log_input("Eye color: [key_name(src)] changed their eye colour to [new_color].")
	return OP_OK

/// Asks the owner for a new eye colour (the makeover kit opens this beside its appearance window).
/obj/item/organ/internal/eyes/proc/change_eye_color() as null
	if(!owner)
		return
	open_request(src, /datum/prompt/color/eye_color, PROC_REF(eye_color_picked), answerer = owner, default = eye_rgb())

/datum/prompt/color/eye_color
	timeout = 0
	title = "Eye Color"
	question = "Pick a new color for your eyes."

/datum/prompt/color/eye_color/recheck_extra()
	. = ..()
	if(.)
		return
	var/obj/item/organ/internal/eyes/E = owner
	if(!istype(E) || E.owner != answerer)
		return "no longer your eyes"
	return null

/obj/item/organ/internal/eyes/proc/eye_color_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	apply_eye_color(A.answer.value)

/// Sets the owner's eye colour to the hex colour `new_color` and syncs the organ's own colour list.
/obj/item/organ/internal/eyes/proc/apply_eye_color(new_color as text) as null
	if(!new_color || !owner)
		return
	// input() supplies us with a hex color, which we can't use, so we convert it to rbg values.
	var/list/new_color_rgb_list /*: list(num) */ = hex2rgb(new_color)
	// First, update mob vars.
	owner.looks.set_eyes_color(rgb(new_color_rgb_list[1], new_color_rgb_list[2], new_color_rgb_list[3]))
	// Now sync the organ's eye_colour list.
	update_colour()

/obj/item/organ/internal/eyes/replaced(mob/living/carbon/human/target)

	// Apply our eye colour to the target.
	if(istype(target) && eye_colour)
		target.looks.set_eyes_color(rgb(eye_colour[1], eye_colour[2], eye_colour[3]))
	..()

/// The eye colour as a hex string.
/obj/item/organ/internal/eyes/proc/eye_rgb() as text
	return eye_colour ? rgb(eye_colour[1], eye_colour[2], eye_colour[3]) : rgb(0, 0, 0)

/obj/item/organ/internal/eyes/proc/update_colour() as null
	if(!owner)
		return
	eye_colour = hex2rgb(owner.looks.eyes_color)

/obj/item/organ/internal/eyes/apply_lesion_damage(amount as num, lesion_type /*: path */ = null, silent = FALSE as num)
	var/oldbroken = is_broken()
	. = ..()
	if(is_broken() && !oldbroken && owner && !owner.stat)
		to_chat(owner, span_danger("You go blind!"), type = MESSAGE_TYPE_WARNING)

/obj/item/organ/internal/eyes/organ_tick(cycles as num) //Eye damage replaces the old eye_stat var.
	..()
	if(!owner) return

	if(is_bruised())
		owner.status_set(STAT_BLURRY, 20)
	if(is_broken())
		owner.status_at_least(STAT_BLINDED, 20)

/obj/item/organ/internal/eyes/handle_germ_effects(cycles as num)
	. = ..() //Up should return an infection level as an integer
	if(!.) return

	//Conjunctivitis
	if (. >= 1)
		if(prob(1))
			owner.custom_pain("The corners of your eyes itch! It's quite frustrating.",0)
	if (. >= 2)
		if(prob(1))
			owner.custom_pain("Your eyes are watering, making it harder to see clearly for a moment.",1)
			owner.status_adjust(STAT_BLURRY, 10)

/obj/item/organ/internal/eyes/proc/get_total_protection(flash_protection = FLASH_PROTECTION_NONE as num) as num
	return (flash_protection + innate_flash_protection)

/obj/item/organ/internal/eyes/proc/additional_flash_effects(intensity as num) as num
	return -1

/// Robotic eyes blur their owner's sight on a pulse.
/obj/item/organ/internal/eyes/organ_emp(datum/act/A)
	..()
	var/datum/notice/hit/emp/N = A
	var/datum/damage_packet/packet = N.packet
	if(!robotic || !owner)
		return
	owner.status_adjust(STAT_BLURRY, (4/packet.severity))

// When this organ's organ_tick() has nothing to do: the organ clock may park (/obj/item/organ/proc/life_step_idle()).
/obj/item/organ/internal/eyes/life_step_idle()
	return ..() && !is_bruised()

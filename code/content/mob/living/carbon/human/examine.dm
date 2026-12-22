/mob/living/carbon/human/examine(mob/user)
	SHOULD_CALL_PARENT(FALSE) // We build the list ourselves.

	if(alpha <= EFFECTIVE_INVIS)
		return src.loc.examine(user) // Returns messages as if they examined wherever the human was

	var/looks_synth = looksSynthetic()
	var/list/coverage /*: list(num) */ = examine_coverage()
	var/skip_gear = coverage[1]
	var/skip_body = coverage[2]

	var/list/hidden = examine_hidden_limbs(skip_body)

	var/list/msg = list("This is [icon2html(src, user.client)] <EM>[src.name]</EM>[examine_name_ender(skip_gear, skip_body, looks_synth)]")
	msg += examine_gear_lines(user, skip_gear, skip_body)
	msg += examine_status_lines(user, hidden)
	var/list/limb_result = examine_limb_lines(user, hidden, looks_synth)
	msg += limb_result[1]
	var/applying_pressure = limb_result[2]
	msg += examine_diagnosis_lines(user)
	msg += examine_record_lines(user)
	msg += examine_profile_lines()

	msg = list(span_info(jointext(msg, "<br>")))
	if(applying_pressure)
		msg += applying_pressure

	var/current_pose = STATE_GET(src, posing, pose)
	if(current_pose)
		if(!findtext(current_pose, regex("\[.?!]$"))) // Will be zero if the last character is not a member of [.?!]
			current_pose = addtext(current_pose,".") //Makes sure all emotes end with a period.
			STATE_SET(src, posing, pose, current_pose)
		msg += "<br>[p_They()] [current_pose]" //<br> intentional, extra gap.

	return msg

/// Which limbs worn gear hides from view: limb tag to nonzero when hidden.
/mob/living/carbon/human/proc/examine_hidden_limbs(skip_body) as /list /*returns: list(text = num)*/
	return list(
		BP_GROIN = skip_body & EXAMINE_SKIPGROIN,
		BP_TORSO = skip_body & EXAMINE_SKIPBODY,
		BP_HEAD  = skip_body & EXAMINE_SKIPHEAD,
		BP_L_ARM = skip_body & EXAMINE_SKIPARMS,
		BP_R_ARM = skip_body & EXAMINE_SKIPARMS,
		BP_L_HAND= skip_body & EXAMINE_SKIPHANDS,
		BP_R_HAND= skip_body & EXAMINE_SKIPHANDS,
		BP_L_FOOT= skip_body & EXAMINE_SKIPFEET,
		BP_R_FOOT= skip_body & EXAMINE_SKIPFEET,
		BP_L_LEG = skip_body & EXAMINE_SKIPLEGS,
		BP_R_LEG = skip_body & EXAMINE_SKIPLEGS)

/// What worn gear hides: list(EXAMINE_SKIP* gear flags, EXAMINE_SKIP* body flags).
/mob/living/carbon/human/proc/examine_coverage() as /list /*returns: list(num)*/
	var/skip_gear = 0
	var/skip_body = 0
	//exosuits and helmets obscure our view and stuff.
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(suit)
		if(worn_of(suit).hides & HIDESUITSTORAGE)
			skip_gear |= EXAMINE_SKIPSUITSTORAGE
		if(worn_of(suit).hides & HIDEJUMPSUIT)
			skip_body |= EXAMINE_SKIPARMS | EXAMINE_SKIPLEGS | EXAMINE_SKIPBODY | EXAMINE_SKIPGROIN
			skip_gear |= EXAMINE_SKIPJUMPSUIT | EXAMINE_SKIPTIE | EXAMINE_SKIPHOLSTER
		else if(worn_of(suit).hides & HIDETIE)
			skip_gear |= EXAMINE_SKIPTIE | EXAMINE_SKIPHOLSTER
		else if(worn_of(suit).hides & HIDEHOLSTER)
			skip_gear |= EXAMINE_SKIPHOLSTER
		if(worn_of(suit).hides & HIDESHOES)
			skip_gear |= EXAMINE_SKIPSHOES
			skip_body |= EXAMINE_SKIPFEET
		if(worn_of(suit).hides & HIDEGLOVES)
			skip_gear |= EXAMINE_SKIPGLOVES
			skip_body |= EXAMINE_SKIPHANDS

	var/obj/item/uniform = get_equipped_item(SLOT_ID_UNIFORM)
	if(uniform)
		if(worn_of(uniform).covers & LEGS)
			skip_body |= EXAMINE_SKIPLEGS
		if(worn_of(uniform).covers & ARMS)
			skip_body |= EXAMINE_SKIPARMS
		if(worn_of(uniform).covers & UPPER_TORSO)
			skip_body |= EXAMINE_SKIPBODY
		if(worn_of(uniform).covers & LOWER_TORSO)
			skip_body |= EXAMINE_SKIPGROIN

	var/obj/item/gloves = get_equipped_item(SLOT_ID_GLOVES)
	if(gloves && (worn_of(gloves).covers & HANDS))
		skip_body |= EXAMINE_SKIPHANDS

	var/obj/item/shoes = get_equipped_item(SLOT_ID_SHOES)
	if(shoes && (worn_of(shoes).covers & FEET))
		skip_body |= EXAMINE_SKIPFEET

	var/obj/item/head = get_equipped_item(SLOT_ID_HEAD)
	if(head)
		if(worn_of(head).hides & HIDEMASK)
			skip_gear |= EXAMINE_SKIPMASK
		if(worn_of(head).hides & HIDEEYES)
			skip_gear |= EXAMINE_SKIPEYEWEAR
			skip_body |= EXAMINE_SKIPEYES
		if(worn_of(head).hides & HIDEEARS)
			skip_gear |= EXAMINE_SKIPEARS
		if(worn_of(head).hides & HIDEFACE)
			skip_body |= EXAMINE_SKIPFACE

	var/obj/item/mask = get_equipped_item(SLOT_ID_MASK)
	if(mask && (worn_of(mask).hides & HIDEFACE))
		skip_body |= EXAMINE_SKIPFACE
	return list(skip_gear, skip_body)

/// ", a <species>" after the name, when the face or uniform shows it.
/mob/living/carbon/human/proc/examine_name_ender(skip_gear as num, skip_body as num, looks_synth as num) as text
	if((skip_gear & EXAMINE_SKIPJUMPSUIT) && (skip_body & EXAMINE_SKIPFACE))
		return ""
	if(bio.custom_species)
		return ", a " + span_bold("[bio.custom_species]")
	if(looks_synth)
		var/use_gender = "a synthetic"
		if(gender == MALE)
			use_gender = "an android"
		else if(gender == FEMALE)
			use_gender = "a gynoid"
		return ", " + span_bold(span_gray("[use_gender]!")) + "[species.get_additional_examine_text(src)]"
	if(species.name != "Human")
		return ", " + span_bold("<font color='[species.get_flesh_colour(src)]'>\a [species.get_examine_name()]!</font>") + "[species.get_additional_examine_text(src)]"
	return ""

/// One worn-item line: "<lead> <icon> <item><where>.<extra>", or a warning when the item is stained.
/mob/living/carbon/human/proc/examine_worn_line(obj/item/I, mob/user, lead as text, where as text, extra = "" as text) as text
	var/link = "<a href='byond://?src=[REF(src)];lookitem_desc_only=[REF(I)]'>"
	if(I.forensic_data?.has_blooddna())
		var/stain = (get_blood_color(I) != "#030303") ? "blood" : "oil"
		return span_warning("[lead] [icon2html(I, user.client)] [I.gender == PLURAL ? "some" : "a"] [stain]-stained [link][I.name]</a>[where]![extra]")
	return "[lead] [icon2html(I, user.client)] [link]\a [I]</a>[where].[extra]"

/// ". Attached to it is ..." for a garment's visible accessories.
/mob/living/carbon/human/proc/examine_accessory_text(list/accessories /*: list(/obj/item/clothing/accessory) */, skip_holsters = FALSE as num, linked = TRUE as num) as text
	if(!LAZYLEN(accessories))
		return null
	var/list/accessory_descs /*: list(text) */ = list()
	for(var/obj/item/clothing/accessory/A in accessories)
		if(skip_holsters)
			if(rules_of(A).show_examine && !istype(A, /obj/item/clothing/accessory/holster)) // If we're supposed to skip holsters, actually skip them
				accessory_descs += "\a [A]"
		else if(!linked || (A.concealed_holster == 0 && rules_of(A).show_examine))
			accessory_descs += "<a href='byond://?src=[REF(src)];lookitem_desc_only=[REF(A)]'>\a [A]</a>"
	return ". Attached to it is [lowertext(english_list(accessory_descs))]."

/// Lines for everything worn or held that isn't hidden.
/mob/living/carbon/human/proc/examine_gear_lines(mob/user, skip_gear, skip_body) as /list /*returns: list(null|text)*/
	. = list()
	var/obj/item/I

	I = get_equipped_item(SLOT_ID_UNIFORM)
	if(I && !(skip_gear & EXAMINE_SKIPJUMPSUIT) && rules_of(I).show_examine)
		var/tie_msg
		if(istype(I, /obj/item/clothing/under) && !(skip_gear & EXAMINE_SKIPTIE))
			var/obj/item/clothing/under/U = I
			tie_msg = examine_accessory_text(U.accessories, skip_holsters = (skip_gear & EXAMINE_SKIPHOLSTER))
		. += examine_worn_line(I, user, "[p_Theyre()] wearing", "", tie_msg)

	I = get_equipped_item(SLOT_ID_HEAD)
	if(I && !(skip_gear & EXAMINE_SKIPHELMET) && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_Theyre()] wearing", " on [p_their()] head")

	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(suit)
		var/tie_msg
		if(istype(suit, /obj/item/clothing/suit))
			var/obj/item/clothing/suit/S = suit
			tie_msg = examine_accessory_text(S.accessories, linked = FALSE)
		. += examine_worn_line(suit, user, "[p_Theyre()] wearing", "", tie_msg)
		I = get_equipped_item(SLOT_ID_SUIT_STORAGE)
		if(I && !(skip_gear & EXAMINE_SKIPSUITSTORAGE) && rules_of(I).show_examine)
			. += examine_worn_line(I, user, "[p_Theyre()] carrying", " on [p_their()] [suit.name]")

	I = get_equipped_item(SLOT_ID_BACK)
	if(I && !(skip_gear & EXAMINE_SKIPBACKPACK) && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_They()] [p_have()]", " on [p_their()] back")

	I = get_equipped_item(SLOT_ID_HAND_L)
	if(I && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_Theyre()] holding", " in [p_their()] left hand")

	I = get_equipped_item(SLOT_ID_HAND_R)
	if(I && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_Theyre()] holding", " in [p_their()] right hand")

	I = get_equipped_item(SLOT_ID_GLOVES)
	if(I && !(skip_gear & EXAMINE_SKIPGLOVES) && rules_of(I).show_examine)
		var/gloves_acc_msg
		if(istype(I, /obj/item/clothing/gloves))
			var/obj/item/clothing/gloves/G = I
			gloves_acc_msg = examine_accessory_text(G.accessories, linked = FALSE)
		. += examine_worn_line(I, user, "[p_They()] [p_have()]", " on [p_their()] hands", gloves_acc_msg)
	else if(forensic_data?.has_blooddna() && !(skip_body & EXAMINE_SKIPHANDS))
		. += span_warning("[p_They()] [p_have()] [(hand_blood_color != SYNTH_BLOOD_COLOUR) ? "blood" : "oil"]-stained hands!")

	I = get_equipped_item(SLOT_ID_HANDCUFFED)
	if(I && rules_of(I).show_examine)
		if(istype(I, /obj/item/handcuffs/cable))
			. += span_warning("[p_Theyre()] [icon2html(I, user.client)] restrained with cable!")
		else
			. += span_warning("[p_Theyre()] [icon2html(I, user.client)] handcuffed!")

	var/atom/buckled_thing = buckled_to()
	if(buckled_thing)
		. += span_warning("[p_Theyre()] [icon2html(buckled_thing, user.client)] buckled to [buckled_thing]!")

	I = get_equipped_item(SLOT_ID_BELT)
	if(I && !(skip_gear & EXAMINE_SKIPBELT) && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_They()] [p_have()]", " about [p_their()] waist")

	I = get_equipped_item(SLOT_ID_SHOES)
	if(I && !(skip_gear & EXAMINE_SKIPSHOES) && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_Theyre()] wearing", " on [p_their()] feet")
	else if(feet_blood_DNA && !(skip_body & EXAMINE_SKIPHANDS))
		. += span_warning("[p_They()] [p_have()] [(feet_blood_color != SYNTH_BLOOD_COLOUR) ? "blood" : "oil"]-stained feet!")

	I = get_equipped_item(SLOT_ID_MASK)
	if(I && !(skip_gear & EXAMINE_SKIPMASK) && rules_of(I).show_examine)
		var/descriptor = " on [p_their()] face"
		if(istype(I, /obj/item/grenade) && check_has_mouth())
			descriptor = " in [p_their()] mouth"
		. += examine_worn_line(I, user, "[p_They()] [p_have()]", descriptor)

	I = get_equipped_item(SLOT_ID_EYES)
	if(I && !(skip_gear & EXAMINE_SKIPEYEWEAR) && rules_of(I).show_examine)
		. += examine_worn_line(I, user, "[p_They()] [p_have()]", " covering [p_their()] eyes")

	I = get_equipped_item(SLOT_ID_EAR_L)
	if(I && !(skip_gear & EXAMINE_SKIPEARS) && rules_of(I).show_examine)
		. += "[p_They()] [p_have()] [icon2html(I, user.client)] <a href='byond://?src=[REF(src)];lookitem_desc_only=[REF(I)]'>\a [I]</a> on [p_their()] left ear."

	I = get_equipped_item(SLOT_ID_EAR_R)
	if(I && !(skip_gear & EXAMINE_SKIPEARS) && rules_of(I).show_examine)
		. += "[p_They()] [p_have()] [icon2html(I, user.client)] <a href='byond://?src=[REF(src)];lookitem_desc_only=[REF(I)]'>\a [I]</a> on [p_their()] right ear."

	I = get_equipped_item(SLOT_ID_ID)
	if(I && rules_of(I).show_examine)
		. += "[p_Theyre()] wearing [icon2html(I, user.client)]<a href='byond://?src=[REF(src)];lookitem_desc_only=[REF(I)]'>\a [I]</a>."

/// Jitters, splints, vore and size lines, responsiveness, fire and SSD.
/mob/living/carbon/human/proc/examine_status_lines(mob/user, list/hidden /*: list(text = num) */) as /list /*returns: list(null|text)*/
	. = list()
	var/jitter = status_units(STAT_JITTERY)
	if(jitter >= 300)
		. += span_boldwarning("[p_Theyre()] convulsing violently!")
	else if(jitter >= 200)
		. += span_warning("[p_Theyre()] extremely jittery.")
	else if(jitter >= 100)
		. += span_warning("[p_Theyre()] twitching ever so slightly.")

	for(var/organ in BP_ALL)
		var/obj/item/organ/external/o = get_organ(organ)
		if(o && o.splinted && o.splinted.loc == o)
			. += span_warning("[p_They()] [p_have()] \a [o.splinted] on [p_their()] [o.name]!")

	if(STATE_GET(src, mob_misc, suiciding))
		. += span_warning("[p_They()] appears to have commited suicide... there is no hope of recovery.")

	var/list/vorestrings /*: list(null|text) */ = list()
	vorestrings += examine_weight()
	vorestrings += examine_nutrition()
	vorestrings += formatted_vore_examine()
	vorestrings += examine_pickup_size()
	vorestrings += examine_step_size()
	vorestrings += examine_nif()
	vorestrings += examine_chimera()
	vorestrings += examine_body_writing(hidden)
	for(var/entry in vorestrings)
		if(entry == "" || entry == null)
			vorestrings -= entry
	. += vorestrings

	if(has_mutation(mSmallsize))
		. += "[p_Theyre()] very short!"

	if(src.stat || (status_flags & FAKEDEATH))
		. += span_warning("[p_Theyre()] not responding to anything around [p_them()] and seems to be asleep.")
		var/obj/item/organ/internal/lungs/L = organ_in(O_LUNGS)
		if(((stat == DEAD || losebreath() || !L || (status_flags & FAKEDEATH)) && exterior_dist(user, src) <= 3))
			. += span_warning("[p_They()] [user.p_do()] not appear to be breathing.")
		if(ishuman(user) && !user.stat && Adjacent(user))
			act_message(user, src, MSG_SELF(span_infoplain("You check %T%'s pulse.")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " checks %T%'s pulse.")))
		after(src, 1.5 SECONDS, PROC_REF(pulse_check_result), with = list(user))

	if(fire_stacks_of(src))
		. += "[p_Theyre()] covered in some liquid."
	if(stat_value(src, STAT_ON_FIRE))
		. += span_warning("[p_Theyre()] on fire!.")

	. += examine_ssd_lines()

/// Sleep-disorder, AFK and disconnect lines.
/mob/living/carbon/human/proc/examine_ssd_lines() as /list /*returns: list(text)*/
	. = list()
	var/ssd_msg = species.get_ssd(src)
	if(!ssd_msg || (should_have_organ(O_BRAIN) && !has_brain()) || stat == DEAD || (status_flags & FAKEDEATH))
		return
	if(!key)
		. += span_deadsay("[p_Theyre()] [ssd_msg]. It doesn't look like [p_theyre()] waking up anytime soon.")
	else if(!client)
		. += span_deadsay("[p_Theyre()] [ssd_msg].")
	if(client && STATE_GET(src, connection, away_from_keyboard) && STATE_GET(src, connection, manual_afk))
		. += "\[Away From Keyboard for [round((client.inactivity/10)/60)] minutes\]"
	else if(client && ((client.inactivity / 10) / 60 > 10)) //10 Minutes
		. += "\[Inactive for [round((client.inactivity/10)/60)] minutes\]"
	else if(STATE_GET(src, connection, disconnect_time))
		. += "\[Disconnected/ghosted [round(((world.realtime - STATE_GET(src, connection, disconnect_time))/10)/60)] minutes ago\]"

/// Visible limb state: missing limbs and stumps, prostheses, wounds, dislocations, fractures,
/// necrosis, bleeding and protruding implants. Infection is not read here: it reaches examine
/// as the glance diagnosis' signs. Returns list(lines, applying-pressure line).
/mob/living/carbon/human/proc/examine_limb_lines(mob/user, list/hidden /*: list(text = num) */, looks_synth as num) as /list /*returns: tuple(list(text), /mob|num|null)*/
	var/list/wound_flavor_text = list()
	var/list/is_bleeding = list()
	var/applying_pressure = ""

	for(var/organ_tag in species.has_limbs)
		var/list/organ_data = species.has_limbs[organ_tag]
		var/organ_descriptor = organ_data["descriptor"]
		var/obj/item/organ/external/E = organs_by_name[organ_tag]
		if(!E)
			wound_flavor_text["[organ_descriptor]"] = span_boldwarning("[p_Theyre()] missing [p_their()] [organ_descriptor].")
		else if(E.is_stump())
			wound_flavor_text["[organ_descriptor]"] = span_boldwarning("[p_They()] [p_have()] a stump where [p_their()] [organ_descriptor] should be.")

	for(var/obj/item/organ/external/temp in organs)
		if((temp.organ_tag in hidden) && hidden[temp.organ_tag])
			continue //Organ is hidden, don't talk about it
		if(temp.status & ORGAN_DESTROYED)
			wound_flavor_text["[temp.name]"] = span_boldwarning("[p_Theyre()] missing [p_their()] [temp.name].")
			continue

		if(!looks_synth && temp.robotic == ORGAN_ROBOT)
			if(!(temp.get_trauma() + temp.get_burn()))
				wound_flavor_text["[temp.name]"] = "[p_They()] [p_have()] a [temp.name]."
			else
				wound_flavor_text["[temp.name]"] = span_warning("[p_They()] [p_have()] a [temp.name] with [temp.get_wounds_desc()]!")
			continue
		else if(temp.open || (length(temp.get_wounds()) && (temp.get_trauma() >= 25 || (temp.status & ORGAN_BLEEDING))))
			if(temp.is_stump() && temp.parent_organ && organs_by_name[temp.parent_organ])
				var/obj/item/organ/external/parent = organs_by_name[temp.parent_organ]
				wound_flavor_text["[temp.name]"] = span_warning("[p_They()] [p_have()] [temp.get_wounds_desc()] on [p_their()] [parent.name].")
			else
				wound_flavor_text["[temp.name]"] = span_warning("[p_They()] [p_have()] [temp.get_wounds_desc()] on [p_their()] [temp.name].")
		else
			wound_flavor_text["[temp.name]"] = ""
		if(temp.dislocated == 1)
			wound_flavor_text["[temp.name]"] += span_warning("[p_Their()] [temp.joint] is dislocated!")
		if(temp.get_trauma() > temp.min_broken_damage || (temp.status & ORGAN_MUTATED))
			wound_flavor_text["[temp.name]"] += span_warning("[p_Their()] [temp.name] is dented and swollen!")
		if(temp.status & ORGAN_DEAD)
			wound_flavor_text["[temp.name]"] += span_warning("[p_Their()] [temp.name] looks rotten!")
		if(temp.status & ORGAN_BLEEDING)
			is_bleeding["[temp.name]"] += span_danger("[p_Their()] [temp.name] is bleeding!")
		if(temp.applied_pressure == src)
			applying_pressure = span_info("[p_They()] is applying pressure to [p_their()] [temp.name].")

	var/list/lines = list()
	for(var/limb in wound_flavor_text)
		if(wound_flavor_text[limb])
			lines += wound_flavor_text[limb]
	for(var/limb in is_bleeding)
		if(is_bleeding[limb])
			lines += is_bleeding[limb]
	for(var/implant in get_visible_implants(0))
		lines += span_danger("[src] [user.p_have()] \a [implant] sticking out of [p_their()] flesh!")
	if(STATE_GET(src, mob_misc, digitalcamo))
		lines += "[p_Theyre()] repulsively uncanny!"
	return list(lines, applying_pressure)

/// What the naked eye sees: the glance diagnosis profile's signs (bleeding, pallor, blue lips,
/// laboured breathing, visible infection). Patient-only sensations (pain, dizziness) stay hidden.
/mob/living/carbon/human/proc/examine_diagnosis_lines(mob/viewer) as /list /*returns: list(text)*/
	. = list()
	var/medical = viewer && hasHUD(viewer, "medical")
	var/datum/diagnosis/glance = diagnose(medical ? /datum/diagnostic_profile/medical_hud : /datum/diagnostic_profile/glance)
	if(medical && !isnull(glance?.heart_rate))
		. += span_notice("HUD pulse: [glance.heart_rate] bpm.")
	var/list/signs /*: list(text) */ = list()
	for(var/line in glance?.examine_lines())
		signs |= line
	spent(glance)
	if(length(signs))
		. += span_warning("You notice [english_list(signs.Copy(1, min(4, length(signs) + 1)))].")
	if(viewer == src)
		var/current = medical_sensations()
		if(current)
			. += span_notice("You experience [current].")

/mob/living/carbon/human/proc/medical_sensations(zone = null as text) as text
	if(stat != CONSCIOUS)
		return null
	var/list/cues /*: list(text) */ = list()
	for(var/datum/affliction/A as anything in get_afflictions())
		for(var/datum/affliction_symptom/S as anything in body.observed_symptoms(A, zone))
			if((S.audiences & SYMPTOM_AUDIENCE_PATIENT))
				cues |= S.patient_line || S.name
	return length(cues) ? english_list(cues) : null

/// The name records are filed under: the worn ID's, else ours.
/mob/living/carbon/human/proc/examine_record_name() as text
	var/obj/item/worn_id = get_equipped_item(SLOT_ID_ID)
	if(istype(worn_id, /obj/item/card/id))
		var/obj/item/card/id/I = worn_id
		return I.registered_name
	if(istype(worn_id, /obj/item/pda))
		var/obj/item/pda/P = worn_id
		return P.owner
	return name

/// Security, medical and employment record links for HUD wearers.
/mob/living/carbon/human/proc/examine_record_lines(mob/user) as /list /*returns: list(text)*/
	. = list()
	if(hasHUD(user,"security"))
		var/perpname = examine_record_name()
		var/criminal = "None"
		for(var/datum/data/record/R in GLOB.data_core.security)
			if(R.fields["name"] == perpname)
				criminal = R.fields["criminal"]
		. += "Criminal status: <a href='byond://?src=[REF(src)];criminal=1'>\[[criminal]\]</a>"
		. += "Security records: <a href='byond://?src=[REF(src)];secrecord=`'>\[View\]</a>  <a href='byond://?src=[REF(src)];secrecordadd=`'>\[Add comment\]</a>"

	if(hasHUD(user,"medical"))
		var/perpname = examine_record_name()
		var/medical = "None"
		for(var/datum/data/record/R in GLOB.data_core.medical)
			if(R.fields["name"] == perpname)
				medical = R.fields["p_stat"]
		. += "Physical status: <a href='byond://?src=[REF(src)];medical=1'>\[[medical]\]</a>"
		. += "Medical records: <a href='byond://?src=[REF(src)];medrecord=`'>\[View\]</a> <a href='byond://?src=[REF(src)];medrecordadd=`'>\[Add comment\]</a>"

	if(hasHUD(user,"best"))
		. += "Employment records: <a href='byond://?src=[REF(src)];emprecord=`'>\[View\]</a> <a href='byond://?src=[REF(src)];emprecordadd=`'>\[Add comment\]</a>"

/// Flavour text, custom link, OOC notes and vore preference links.
/mob/living/carbon/human/proc/examine_profile_lines() as /list /*returns: list(text)*/
	. = list()
	var/flavor_text = print_flavor_text()
	if(flavor_text)
		. += "[flavor_text]"
	if(STATE_GET(src, living_misc, custom_link))
		. += "Custom link: " + span_linkify("[STATE_GET(src, living_misc, custom_link)]")
	if(identity().ooc_notes)
		. += "OOC Notes: <a href='byond://?src=[REF(src)];ooc_notes=1'>\[View\]</a> - <a href='byond://?src=[REF(src)];print_ooc_notes_chat=1'>\[Print\]</a>"
	. += "<a href='byond://?src=[REF(src)];vore_prefs=1'>\[Mechanical Vore Preferences\]</a>"

//Helper procedure. Called by /mob/living/carbon/human/examine() and /mob/living/carbon/human/Topic() to determine HUD access to security and medical records.
/proc/hasHUD(mob/M as mob, hudtype as text) as num
	return M?.records_hud_access(hudtype)


/mob/living/carbon/human/proc/examine_weight() as text
	if(!show_pudge() || !vore_prefs.weight_message_visible) //Some clothing or equipment can hide this.
		return ""
	var/message = ""
	var/weight_examine = round(STATE_GET(src, bodyweight, weight))
	switch(weight_examine)
		if(0 to 74)
			message = vore_prefs.weight_messages[1]
		if(75 to 99)
			message = vore_prefs.weight_messages[2]
		if(100 to 124)
			message = vore_prefs.weight_messages[3]
		if(125 to 174)
			message = vore_prefs.weight_messages[4]
		if(175 to 224)
			message = vore_prefs.weight_messages[5]
		if(225 to 274)
			message = vore_prefs.weight_messages[6]
		if(275 to 325)
			message = vore_prefs.weight_messages[7]
		if(325 to 374)
			message = vore_prefs.weight_messages[8]
		if(375 to 474)
			message = vore_prefs.weight_messages[9]
		else
			message = vore_prefs.weight_messages[10]
	if(message)
		message = span_notice("[message]")
	return message //Credit to Aronai for helping me actually get this working!

/mob/living/carbon/human/proc/examine_nutrition() as text
	if(!show_pudge() || !vore_prefs.nutrition_message_visible) //Some clothing or equipment can hide this.
		return ""
	if(STATE_GET(src, human_misc, nutrition_hidden))
		return ""
	var/message = ""
	var/nutrition_examine = round(nutrition_of(src))
	switch(nutrition_examine)
		if(0 to 49)
			message = vore_prefs.nutrition_messages[1]
		if(50 to 99)
			message = vore_prefs.nutrition_messages[2]
		if(100 to 499)
			message = vore_prefs.nutrition_messages[3]
		if(500 to 999) // Fat.
			message = vore_prefs.nutrition_messages[4]
		if(1000 to 1399)
			message = vore_prefs.nutrition_messages[5]
		if(1400 to 1934) // One person fully digested.
			message = vore_prefs.nutrition_messages[6]
		if(1935 to 3004) // Two people.
			message = vore_prefs.nutrition_messages[7]
		if(3005 to 4074) // Three people.
			message = vore_prefs.nutrition_messages[8]
		if(4075 to 5124) // Four people.
			message = vore_prefs.nutrition_messages[9]
		if(5125 to INFINITY) // More.
			message = vore_prefs.nutrition_messages[10]
	if(message)
		message = span_notice("[message]")
	return message

//For OmniHUD records access for appropriate models
/proc/hasHUD_vr(mob/living/carbon/human/H, hudtype as text) as num
	if(H.nif)
		switch(hudtype)
			if("security")
				if(H.nif.flag_check(NIF_V_AR_SECURITY,NIF_FLAGS_VISION))
					return TRUE
			if("medical")
				if(H.nif.flag_check(NIF_V_AR_MEDICAL,NIF_FLAGS_VISION))
					return TRUE

	if(istype(H.get_equipped_item(SLOT_ID_EYES), /obj/item/clothing/glasses/omnihud))
		var/obj/item/clothing/glasses/omnihud/omni = H.get_equipped_item(SLOT_ID_EYES)
		switch(hudtype)
			if("security")
				if(omni.mode == "sec" || omni.mode == "best")
					return TRUE
			if("medical")
				if(omni.mode == "med" || omni.mode == "best")
					return TRUE
			if("best")
				if(omni.mode == "best")
					return TRUE

	return FALSE

/mob/living/carbon/human/proc/examine_pickup_size(mob/living/H) as text
	var/message = ""
	if(istype(H) && H.size_over(src) >= 0.50)
		message = span_blue("They are small enough that you could easily pick them up!")
	return message

/mob/living/carbon/human/proc/examine_step_size(mob/living/H) as text
	var/message = ""
	if(istype(H) && H.size_over(src) >= 0.75)
		message = span_red("They are small enough that you could easily trample them!")
	return message

/mob/living/carbon/human/proc/examine_nif(mob/living/carbon/human/H) as text
	if(nif && nif.examine_msg) //If you have one set, anyway.
		return span_notice("[nif.examine_msg]")

/mob/living/carbon/human/proc/examine_chimera(mob/living/carbon/human/H) as text
	var/t_He 	= "It" //capitalised for use at the start of each line.
	var/t_his 	= "its"
	var/t_His 	= "Its"
	var/t_appear 	= "appears"
	var/t_has 	= "has"
	switch(identifying_gender) //Gender is their "real" gender. Identifying_gender is their "chosen" gender.
		if(MALE)
			t_He 	= "He"
			t_His 	= "His"
			t_his 	= "his"
		if(FEMALE)
			t_He 	= "She"
			t_His 	= "Her"
			t_his 	= "her"
		if(PLURAL)
			t_He	= "They"
			t_His 	= "Their"
			t_his 	= "their"
			t_appear 	= "appear"
			t_has 	= "have"
		if(NEUTER)
			t_He 	= "It"
			t_His 	= "Its"
			t_his 	= "its"
		if(HERM)
			t_He 	= "Shi"
			t_His 	= "Hir"
			t_his 	= "hir"
	var/datum/xenochimera/xc = get_xenochimera_state()
	if(xc)
		if((xc.revive_ready == REVIVING_NOW || xc.revive_ready == REVIVING_DONE))
			if(stat == DEAD)
				return span_warning("[t_His] body is twitching subtly.")
			else
				return span_notice("[t_He] [t_appear] to be in some sort of torpor.")
		else if(xc.feral)
			return span_warning("[t_He] [t_has] a crazed, wild look in [t_his] eyes!")

/mob/living/carbon/human/proc/examine_body_writing(list/hidden) as /list /*returns: list(text)*/
	. = list()

	var/list/written = STATE_GET(src, human_misc, body_writing)
	for(var/bodypart in hidden)
		var/is_hidden = hidden[bodypart]
		if(is_hidden)
			continue

		var/writing = LAZYACCESS(written, bodypart)
		if(writing)
			var/obj/item/organ/external/affecting = get_organ(bodypart)
			if(!affecting || affecting.is_stump())
				written -= bodypart
				if(!length(written))
					STATE_SET(src, human_misc, body_writing, null)
				continue

			. += span_notice("[p_They()] [p_have()] \"[writing]\" written on [p_their()] [parse_zone(bodypart)].")

/// The result of a pulse check started from examine, a moment later.
/mob/living/carbon/human/proc/pulse_check_result(mob/user) as null
	if(user && (isobserver(user) || (Adjacent(user) && !user.stat))) // If you're a corpse then you can't exactly check their pulse, but ghosts can see anything
		if(!body.measured_pulse())
			to_chat(user, span_deadsay("[p_They()] [p_have()] no pulse[src.client ? "" : " and [p_their()] soul has departed"]..."))
		else
			to_chat(user, span_deadsay("[p_They()] [p_have()] a pulse!"))

/// Both the menu and the delayed check use the same anatomy and access rules.
/mob/living/carbon/human/proc/exam_covered(zone as text) as num
	var/list/coverage /*: list(num) */ = examine_coverage()
	var/list/hidden = examine_hidden_limbs(coverage[2])
	if(hidden[check_zone(zone)])
		return TRUE
	if(zone == O_MOUTH)
		return is_mouth_covered()
	if(zone == O_EYES)
		for(var/slot_id in list(SLOT_ID_HEAD, SLOT_ID_MASK, SLOT_ID_EYES))
			var/obj/item/I = get_equipped_item(slot_id)
			if(I && (worn_of(I).hides & HIDEEYES))
				return TRUE
	if(zone == BP_HEAD)
		var/obj/item/hat = get_equipped_item(SLOT_ID_HEAD)
		return hat && (worn_of(hat).covers & HEAD)
	return FALSE

/mob/living/carbon/human/proc/exam_selection(datum/act/op/A) as text
	switch(A.key)
		if("physical_exam")
			return A.arg("zone")
		if("check_forehead")
			return BP_HEAD
		if("check_pupils")
			return O_EYES
		if("listen_chest")
			return BP_TORSO
	return hud_of(A.actor)?.zone_sel?.selecting || BP_TORSO

/mob/living/carbon/human/proc/part_exam_ready(datum/act/op/A) as text
	var/zone = exam_selection(A)
	var/method = A.key == "physical_exam" ? A.arg("method") : A.key
	if(method == "check_pulse")
		var/obj/item/organ/heart = organ_in(O_HEART)
		return body.biology_of(heart) == BIOLOGY_ORGANIC ? null : "There is no biological pulse to check."
	if(method == "examine_part")
		return A.actor == src ? "Shift-click your health doll." : null
	var/obj/item/organ/external/E = get_organ(check_zone(zone))
	if(!E || E.is_stump())
		return "That part is missing."
	var/bio = exam_biology(zone)
	if(method == "check_forehead" && bio != BIOLOGY_ORGANIC)
		return "Check the head casing by touch."
	if(method == "check_reflex" && (bio != BIOLOGY_ORGANIC || !(zone in list(BP_L_ARM, BP_R_ARM, BP_L_LEG, BP_R_LEG))))
		return "Select a natural arm or leg."
	if(method == "listen_chest")
		var/obj/item/organ/lungs = organ_in(O_LUNGS)
		return lungs && body.biology_of(lungs) == BIOLOGY_ORGANIC ? null : "There are no lungs to listen to."
	if(exam_covered(zone))
		return "That area is covered."
	if(method == "listen_part" || method == "test_response")
		return bio & BIOLOGY_INORGANIC ? null : "Select a mechanical or swarm part."
	if(method == "check_pupils")
		if(bio != BIOLOGY_ORGANIC || A.actor == src || !organ_in(O_EYES))
			return "You cannot check those pupils."
	else if(zone == O_EYES || zone == O_MOUTH)
		return "Select a limb instead."
	return null

/mob/living/carbon/human/proc/choose_part_exam(datum/act/op/A) as null
	var/zone = exam_selection(A)
	if(A.key == "examine_part")
		report_part_exam(A.actor, zone, A.key)
	else
		perform_op(A.actor, src, "physical_exam", null, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("zone" = zone, "method" = A.key))

/mob/living/carbon/human/proc/physical_exam_text(datum/act/op/A) as /list /*returns: list(text)*/
	var/part = parse_zone(A.arg("zone"))
	return msg_text(span_notice("You begin checking the [part]."), span_notice("%U% checks %T%'s [part]."))

/mob/living/carbon/human/proc/physical_exam_done(datum/act/op/A) as null
	report_part_exam(A.actor, A.arg("zone"), A.arg("method"))

/mob/living/carbon/human/proc/report_part_exam(mob/viewer, zone as text, method as text) as null
	var/list/lines = part_exam_lines(viewer, zone, method)
	to_chat(viewer, span_notice("[capitalize(parse_zone(zone))] - [jointext(lines, " ")]"))
	if(viewer != src && exam_biology(zone) == BIOLOGY_ORGANIC && method == "palpate_part" && stat == CONSCIOUS && can_feel_pain() && !exam_covered(zone))
		for(var/datum/affliction/C as anything in get_afflictions())
			for(var/datum/affliction_symptom/S as anything in body.observed_symptoms(C, zone, BIOLOGY_ORGANIC))
				if(S.palpation_cue)
					medical_notice("tenderness", span_notice(S.palpation_cue))
					return

/mob/living/carbon/human/proc/part_exam_lines(mob/viewer, zone as text, method as text) as /list /*returns: list(text)*/
	. = list()
	var/obj/item/organ/external/E = get_organ(check_zone(zone))
	if(viewer == src)
		var/current = medical_sensations(zone)
		if(current)
			. += "You experience [current]."
	var/prior = length(.)
	if(method != "listen_chest" && exam_covered(zone))
		. += "Clothing obscures the area."
		return
	if(!E || E.is_stump())
		. += "The [parse_zone(zone)] is missing."
		return
	var/bio = exam_biology(zone)
	if((bio & BIOLOGY_INORGANIC) && method != "listen_chest")
		. += technical_exam_lines(E, zone, method, bio)
		return
	var/inactive = stat == DEAD || (status_flags & FAKEDEATH)
	if(method == "check_reflex" && (inactive || (E.status & (ORGAN_DEAD | ORGAN_DESTROYED))))
		. += "There is no visible response to the tap."
		return
	switch(method)
		if("check_forehead")
			var/delta = body_temperature() - normal_body_temperature()
			. += delta >= 1 ? "The forehead feels hot." : (delta <= -1 ? "The forehead feels cool." : "The forehead feels normal.")
			return
		if("listen_chest")
			. += breath_observations(FALSE)
			return
		if("check_pupils")
			. += pupil_observations(FALSE)
			return
		if("palpate_part")
			if(E.is_fractured())
				. += "You feel abnormal movement beneath the surface."
			if(E.dislocated > 0)
				. += "The joint feels out of place."
		if("examine_part")
			if(zone != O_EYES && zone != O_MOUTH)
				if(length(E.get_wounds()))
					. += "You see [E.get_wounds_desc()]."
				if(E.open)
					. += "The tissue is open."
				if(E.dislocated > 0)
					. += "The joint sits at an odd angle."
				if(E.status & ORGAN_DEAD)
					. += "The tissue looks discolored and lifeless."
	var/list/visible /*: list(text) */ = list()
	for(var/datum/affliction/C as anything in get_afflictions())
		if(C.location == E && zone == E.organ_tag && istype(C, /datum/affliction/wound_infection))
			var/band = qualitative_damage_band(C.diagnostic_severity(), 100)
			if(_band_rank(band) >= _band_rank(DIAG_BAND_MODERATE))
				if(method == "examine_part")
					visible |= "redness spreading from the wound"
				if(method == "palpate_part")
					. |= "The skin around the wound feels unusually warm."
		for(var/datum/affliction_symptom/S as anything in body.observed_symptoms(C, zone, BIOLOGY_ORGANIC))
			switch(method)
				if("palpate_part")
					if(S.touch_line)
						. |= S.touch_line
					if(S.palpation_cue && viewer == src && stat == CONSCIOUS && can_feel_pain())
						. |= S.palpation_cue
				if("check_reflex")
					if(S.reflex_line)
						. |= S.reflex_line
				else
					if((S.audiences & SYMPTOM_AUDIENCE_PUBLIC) && S.examine_line && !S.pupil_check)
						visible |= S.examine_line
	if(method == "palpate_part" && zone == BP_GROIN && viewer != src && stat == CONSCIOUS)
		. |= "Ask whether the pressure causes discomfort."
	if(length(visible))
		. += "You notice [english_list(visible)]."
	if(length(.) == prior)
		switch(method)
			if("check_reflex")
				. += "The limb twitches briefly after a light tap."
			if("palpate_part")
				. += "You feel no obvious irregularities."
			else
				. += "You see no obvious surface changes."

/// The body plan owns part biology. An implanted optic can differ from the surrounding head.
/mob/living/carbon/human/proc/exam_biology(zone as text) as num
	var/obj/item/organ/site = zone == O_EYES ? organ_in(O_EYES) : null
	return body.biology_of(site ? site : get_organ(check_zone(zone)))

/mob/living/carbon/human/proc/part_exam_label(zone as text, method) as text
	var/part = parse_zone(zone)
	var/bio = exam_biology(zone)
	switch(method)
		if("listen_part")
			return "Listen to [part]"
		if("test_response")
			return bio == BIOLOGY_NANOFORM ? "Test [part] cohesion" : "Test [part] response"
		if("check_reflex")
			return "Check [part] reflex"
		if("palpate_part")
			return "[bio == BIOLOGY_ORGANIC ? "Palpate" : "Feel"] [part]"
	return "Examine [part]"

/mob/living/carbon/human/proc/technical_exam_lines(obj/item/organ/external/E, zone as text, method as text, bio as num) as /list /*returns: list(text)*/
	. = list()
	var/swarm = bio == BIOLOGY_NANOFORM
	if(method == "test_response" || method == "listen_part")
		var/offline = stat == DEAD || (status_flags & FAKEDEATH) || (E.status & ORGAN_DESTROYED)
		if(swarm && body.has_affliction(/datum/affliction/core_dormancy))
			offline = TRUE
		if(!swarm && biology() == BIOLOGY_SYNTHETIC && (nutrition_of(src) <= 0 || (should_have_organ(O_CELL) && !organ_in(O_CELL))))
			offline = TRUE
		if(offline)
			. += method == "listen_part" ? "You hear no activity." : "There is no response to pressure."
			return
	if(zone != O_EYES && zone != O_MOUTH)
		if(method == "examine_part")
			if(E.get_trauma())
				. += swarm ? "The outline is broken in places." : "The casing is dented."
			if(E.get_burn())
				. += swarm ? "Dark clumps interrupt the surface." : "There are scorch marks on the casing."
			if(E.open)
				. += swarm ? "A gap exposes the inner swarm." : "The access panel is open."
		if(method == "palpate_part" && E.dislocated > 0)
			. += "The joint sits out of alignment."
		if(method == "test_response" && (E.dislocated > 0 || (E.status & ORGAN_DESTROYED)))
			. += "The part cannot complete the movement."
	var/list/visible /*: list(text) */ = list()
	for(var/datum/affliction/C as anything in get_afflictions())
		for(var/datum/affliction_symptom/S as anything in body.observed_symptoms(C, zone, bio))
			switch(method)
				if("examine_part")
					if((S.audiences & SYMPTOM_AUDIENCE_PUBLIC) && S.examine_line)
						visible |= S.examine_line
				if("palpate_part")
					if(S.touch_line)
						. |= S.touch_line
				if("listen_part")
					if(S.sound_line)
						. |= S.sound_line
				if("test_response")
					if(S.response_line)
						. |= S.response_line
	if(length(visible))
		. += "You notice [english_list(visible)]."
	if(!length(.))
		switch(method)
			if("palpate_part")
				. += swarm ? "The surface yields evenly." : "The casing feels secure."
			if("listen_part")
				. += swarm ? "The swarm hums evenly." : "You hear no unusual mechanical noise."
			if("test_response")
				. += swarm ? "The surface closes smoothly behind the pressure." : "The mechanism responds smoothly."
			else
				. += "You see no obvious surface changes."

/// Both the unaided check and the light use the same pupil size and visible signs.
/mob/living/carbon/human/proc/pupil_observations(with_light as num) as /list /*returns: list(text)*/
	var/obj/item/organ/eye = species.vision_organ ? organ_in(species.vision_organ) : null
	if(!eye)
		return list("There are no eyes to examine.")
	if(body.biology_of(eye) & BIOLOGY_INORGANIC)
		return technical_exam_lines(get_organ(BP_HEAD), O_EYES, "examine_part", body.biology_of(eye)) + list("There is no biological pupil reflex to test.")
	var/size_change = 0
	var/list/signs /*: list(text) */ = list()
	var/asymmetric = FALSE
	for(var/datum/affliction/C as anything in get_afflictions())
		for(var/datum/affliction_symptom/S as anything in body.observed_symptoms(C, O_EYES, BIOLOGY_ORGANIC))
			size_change += S.pupil_effect
			if(S.examine_line && (S.audiences & SYMPTOM_AUDIENCE_PUBLIC))
				signs |= S.examine_line
				if(S.pupil_check)
					asymmetric = TRUE
	// Count a drug only once even if present in both compartments.
	var/list/seen /*: list(text) */ = list()
	for(var/datum/reagents/compartment in list(reagents, ingested))
		for(var/datum/reagent/R as anything in compartment?.reagent_list)
			if(!R.pupil_threshold || R.volume < abs(R.pupil_threshold) || (R.id in seen))
				continue
			seen += R.id
			size_change += R.pupil_threshold > 0 ? 1 : -1
	. = list()
	if(length(signs))
		. += "You notice [english_list(signs)]."
	if(size_change)
		. += size_change > 0 ? "The pupils are dilated." : "The pupils are pinpoint."
	else if(!asymmetric)
		. += "The pupils appear equal in size."
	if(!with_light)
		return
	if(eye.is_bruised())
		. += "The light reveals damage to the eye."
	if(is_dead() || (status_flags & FAKEDEATH) || blinded)
		. += "The pupils do not react to light."
		return
	if(has_mutation(XRAY))
		. += "The pupils give off an eerie glow."
	if(injury_load(INJURY_CATEGORY_NEURAL) > 15)
		. += "One pupil reacts later than the other."
	else if(has_status(STAT_BLURRY))
		. += "The response to light is sluggish."
	else if(size_change < 0)
		. += "There is little room for further constriction."
	else
		. += size_change > 0 ? "The pupils narrow only slightly." : "The pupils narrow in the light."

/// The loudest finding wins when airflow stops. An isolated gasp is not sustained ventilation.
/mob/living/carbon/human/proc/breath_observations(amplified as num) as /list /*returns: list(text)*/
	var/obj/item/organ/lungs = organ_in(O_LUNGS)
	if(is_dead() || (status_flags & FAKEDEATH) || !lungs)
		return list("You hear no breath sounds.")
	if(body.biology_of(lungs) & BIOLOGY_INORGANIC)
		return list("There are no biological breath sounds to assess.")
	var/rate = get_respiratory_rate()
	var/silent = !isnull(rate) && rate <= 0
	. = list()
	for(var/datum/affliction/C as anything in get_afflictions())
		for(var/datum/affliction_symptom/S as anything in body.observed_symptoms(C, BP_TORSO, BIOLOGY_ORGANIC))
			if(istype(S, /datum/affliction_symptom/agonal_gasping))
				return list(S.breath_line)
			if(istype(S, /datum/affliction_symptom/absent_breath_sounds))
				silent = TRUE
			if(amplified && S.scope_line)
				. |= S.scope_line
			else if(S.breath_line)
				. |= S.breath_line
	if(silent)
		return list("You hear no breath sounds.")
	if(!length(.))
		. += amplified ? "Air entry sounds even on both sides." : "You can hear breathing."
	if(amplified && rate)
		. += "Respiratory rate is about [rate] per minute."

/mob/living/carbon/human/proc/stethoscope_observations(zone as text) as /list /*returns: list(text)*/
	if(is_dead() || (status_flags & FAKEDEATH))
		return list("You hear no activity.")
	if(zone != BP_TORSO && zone != BP_GROIN)
		if(exam_biology(zone) & BIOLOGY_INORGANIC)
			return part_exam_lines(null, zone, "listen_part")
		return list("You cannot distinguish any sounds here.")
	. = list()
	if(zone == BP_TORSO)
		var/obj/item/organ/internal/heart/heart = organ_in(O_HEART)
		var/rate = body.measured_pulse(FALSE)
		if(!heart || (heart.status & ORGAN_DEAD))
			. += "You hear no heartbeat."
		else if(heart.robotic == ORGAN_ASSISTED)
			. += "You hear a continuous electronic hum."
		else if(body.biology_of(heart) & BIOLOGY_INORGANIC)
			. += heart.is_broken() ? "The pump is silent." : "You hear rhythmic mechanical clicking."
		else if(!rate)
			. += "You hear no effective heartbeat."
		else
			. += heart.is_bruised() ? "Heart sounds are muffled." : "You can distinguish the heart sounds."
			. += "Heart rate is about [rate] bpm."
		. += breath_observations(TRUE)
	else
		var/obj/item/organ/internal/intestine/gut = organ_in(O_INTESTINE)
		var/obj/item/organ/internal/stomach/stomach = organ_in(O_STOMACH)
		var/obj/item/organ/internal/kidneys/kidneys = organ_in(O_KIDNEYS)
		var/obj/item/organ/internal/liver/liver = organ_in(O_LIVER)
		if(!gut && !stomach)
			. += "You hear no digestive sounds."
		else
			. += (gut?.is_bruised() || stomach?.is_bruised()) ? "Digestive sounds are infrequent." : "You hear intermittent bowel sounds."
		if(kidneys?.is_bruised())
			. += "You hear a rushing sound over the flank."
		if(liver?.is_bruised())
			. += "You hear a rough sound over the upper abdomen."
	if(exam_biology(zone) & BIOLOGY_INORGANIC)
		. += part_exam_lines(null, zone, "listen_part")

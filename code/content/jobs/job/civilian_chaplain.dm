//Due to how large this one is it gets its own file
/datum/job/chaplain
	title = JOB_CHAPLAIN
	flag = CHAPLAIN
	departments = list(DEPARTMENT_CIVILIAN)
	department_flag = CIVILIAN
	faction = FACTION_STATION
	total_positions = 1
	spawn_positions = 1
	pto_type = PTO_CIVILIAN
	supervisors = "the " + JOB_HEAD_OF_PERSONNEL
	selection_color = "#515151"
	access = list(ACCESS_MORGUE, ACCESS_CHAPEL_OFFICE, ACCESS_CREMATORIUM, ACCESS_MAINT_TUNNELS)
	minimal_access = list(ACCESS_CHAPEL_OFFICE, ACCESS_CREMATORIUM)

	outfit_type = /datum/decl/hierarchy/outfit/job/chaplain
	job_description = "The " + JOB_CHAPLAIN + " ministers to the spiritual needs of the crew."
	alt_titles = list(JOB_ALT_MISSIONARY = /datum/alt_title/missionary, JOB_ALT_PREACHER = /datum/alt_title/preacher, JOB_ALT_PRIEST = /datum/alt_title/priest,
							JOB_ALT_NUN = /datum/alt_title/nun, JOB_ALT_MONK = /datum/alt_title/monk, JOB_ALT_COUNSELOR = /datum/alt_title/counselor,
						JOB_ALT_GURU = /datum/alt_title/guru)

// Chaplain Alt Titles
/datum/alt_title/counselor
	title = JOB_ALT_COUNSELOR
	title_blurb = "The " + JOB_ALT_COUNSELOR + " attends to the emotional needs of the crew, without a specific medicinal or spiritual focus."

/datum/alt_title/guru
	title = JOB_ALT_GURU
	title_blurb = "The " + JOB_ALT_GURU + " primarily tries to offer spiritual guidance to those who come seeking it."

/datum/alt_title/missionary
	title = JOB_ALT_MISSIONARY

/datum/alt_title/preacher
	title = JOB_ALT_PREACHER

/datum/alt_title/priest
	title = JOB_ALT_PRIEST

/datum/alt_title/nun
	title = JOB_ALT_NUN

/datum/alt_title/monk
	title = JOB_ALT_MONK

/datum/job/chaplain/equip(mob/living/carbon/human/H, alt_title as text, ask_questions = TRUE as num)
	. = ..()
	if(!.)
		return
	if(!ask_questions)
		return

	var/obj/item/storage/bible/B = locate_within(H, /obj/item/storage/bible)
	var/obj/item/card/id/I = locate_within(H, /obj/item/card/id)

	if(!B || !I)
		return

	religion_prompts(H, B, I)

/datum/job/chaplain/proc/religion_prompts(mob/living/carbon/human/H, obj/item/storage/bible/B, obj/item/card/id/I) as null
	if(QDELETED(H) || (!isnull(B) && QDELETED(B)) || (!isnull(I) && QDELETED(I)))
		return
	open_request(src, /datum/prompt/text/chaplain_religion, PROC_REF(religion_entered), answerer = H, bible = B, id = I, question = "You are the crew services officer. Would you like to change your religion? Default is Unitarianism", default = "Unitarianism", title = "Name change")

/// The chaplain's religion, deity and title, asked in turn, then applied to their bible and ID.
/datum/prompt/text/chaplain_religion
	max_len = MAX_NAME_LEN
	name_text = TRUE
	timeout = 0
	var/obj/item/storage/bible/bible
	var/obj/item/card/id/id
	var/bible_required = FALSE as num
	var/id_required = FALSE as num
	var/religion //: text|null
	var/deity //: text|null

CAPABILITIES(/datum/prompt/text/chaplain_religion)
	ref_one(nameof(bible), /obj/item/storage/bible)
	ref_one(nameof(id), /obj/item/card/id)

/datum/prompt/text/chaplain_religion/prepare(datum/act/A)
	..()
	var/obj/item/storage/bible/captured_bible = bible
	var/obj/item/card/id/captured_id = id
	bible_required = !isnull(captured_bible)
	id_required = !isnull(captured_id)
	rel_clear(src, nameof(bible))
	rel_clear(src, nameof(id))
	rel_set(src, nameof(bible), captured_bible)
	rel_set(src, nameof(id), captured_id)

/datum/prompt/text/chaplain_religion/recheck_extra()
	return (bible_required && QDELETED(bible)) || (id_required && QDELETED(id)) ? "gone" : null

/datum/job/chaplain/proc/religion_entered(datum/act/request/A) as null
	if(!A.answer || isnull(A.answer.value))
		return
	var/datum/prompt/text/chaplain_religion/ask = A.answer
	var/mob/answering_mob = ask.answerer
	if(!istype(answering_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = answering_mob
	if(QDELETED(H))
		return
	open_request(src, /datum/prompt/text/chaplain_religion, PROC_REF(deity_entered), answerer = H, bible = ask.bible, id = ask.id, religion = ask.value, question = "Would you like to change your deity? Default is Hashem", default = "Hashem", title = "Name change")

/datum/job/chaplain/proc/deity_entered(datum/act/request/A) as null
	if(!A.answer || isnull(A.answer.value))
		return
	var/datum/prompt/text/chaplain_religion/ask = A.answer
	var/mob/answering_mob = ask.answerer
	if(!istype(answering_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = answering_mob
	if(QDELETED(H))
		return
	open_request(src, /datum/prompt/text/chaplain_religion, PROC_REF(title_entered), answerer = H, bible = ask.bible, id = ask.id, religion = ask.religion, deity = ask.value, title = "Title Change", question = "Would you like to change your title?", default = ask.id.assignment)

/datum/job/chaplain/proc/title_entered(datum/act/request/A) as null
	if(!A.answer || isnull(A.answer.value))
		return
	var/datum/prompt/text/chaplain_religion/ask = A.answer
	var/mob/answering_mob = ask.answerer
	if(!istype(answering_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = answering_mob
	if(QDELETED(H))
		return
	chaplain_religion_chosen(H, ask.bible, ask.id, ask.religion, ask.deity, ask.value)

/proc/chaplain_religion_chosen(mob/living/carbon/human/H, obj/item/storage/bible/B, obj/item/card/id/I, new_religion as text, new_deity as text, new_title as text) as null
	var/religion_name = "Unitarianism"
	if(!new_religion)
		new_religion = religion_name

	switch(lowertext(new_religion))
		if("unitarianism")
			B.name = "The Great Canon"
		if("christianity")
			B.name = "The Holy Bible"
		if("judaism")
			B.name = "The Torah"
		if("islam")
			B.name = "Quran"
		if("buddhism")
			B.name = "Tripitakas"
		if("hinduism")
			B.name = pick("The Srimad Bhagvatam", "The Four Vedas", "The Shiv Mahapuran", "Devi Mahatmya")
		if("neopaganism")
			B.name = "Neopagan Hymnbook"
		if("phact shintoism")
			B.name = "The Kojiki"
		if("kishari national faith")
			B.name = "The Scriptures of Kishar"
		if("pleromanism")
			B.name = "The Revised Great Canon"
		if("spectralism")
			B.name = "The Book of the Spark"
		if("hauler")
			B.name = "Histories of Captaincy"
		if("nock")
			B.name = "The Book of the First"
		if("singulitarian worship")
			B.name = "The Book of the Precursors"
		if("starlit path of angessa martei")
			B.name = "Quotations of Exalted Martei"
		if("sikhism")
			B.name = "Guru Granth Sahib"
		else
			B.name = "The Holy Book of [new_religion]"

	var/deity_name = "Hashem"

	if((length(new_deity) == 0) || (new_deity == "Hashem"))
		new_deity = deity_name

	var/list/all_jobs /*: list(/datum/job) */ = get_job_datums()

	// Are they trying to fake an actual existent job
	var/faking_job = FALSE

	for (var/datum/job/J in all_jobs)
		if (J.title == new_title || (new_title in get_alternate_titles(J.title)))
			faking_job = TRUE

	if (length(new_title) != 0 && !faking_job)
		I.set_assignment(new_title)

	rel_set(H.mind, nameof(/datum/mind::my_religion), new /datum/religion(new_religion, new_deity, B.name, "bible", "bible", new_title))

	B.deity_name = H.mind.my_religion.deity
	I.set_assignment(H.mind.my_religion.title)
	I.name = text("[I.registered_name]'s ID Card ([I.assignment])")
	GLOB.data_core.manifest_modify(I.registered_name, I.assignment, I.rank)

/datum/religion
	var/religion = "Unitarianism" as text
	var/deity = "Hashem" as text
	var/bible_name = "Bible" as text
	var/bible_icon_state = "bible" as text
	var/bible_item_state = "bible" as text
	var/title = JOB_CHAPLAIN as text
	var/configured = FALSE as num

/datum/religion/New(r as text, d as text, bn as text, bis as text, bits as text, t as text)
	. = ..()
	religion = r
	deity = d
	bible_name = bn
	bible_icon_state = bis
	bible_item_state = bits
	title = t

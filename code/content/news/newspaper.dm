//########################################################################################################################
//###################################### NEWSPAPER! ######################################################################
//########################################################################################################################

/obj/item/newspaper
	name = "newspaper"
	desc = "An issue of The Griffon, the newspaper circulating aboard most stations."
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "newspaper"
	w_class = ITEMSIZE_SMALL	//Let's make it fit in trashbags!
	var/screen = 0 as num
	var/pages = 0 as num
	var/curr_page = 0 as num
	/// The news network's channels at print time (relation list: the network owns them, the paper only reads them).
	var/list/datum/feed_channel/news_content
	var/tmp/datum/feed_message/important_message
	var/scribble="" as text
	var/scribble_page = null as num|null
	resistance_flags = FLAMMABLE

// TGUI migration. The 3-screen browse() pager becomes a
// single TGUI window with all channels/messages shipped in one payload
// and curr_page driving the view. Photo embedding (browse_rsc) is not
// yet wired through TGUI assets, so message photos are omitted.

MSG_DEF_SELF(newspaper/unintelligible, "the paper is full of unintelligible symbols")

/// Old attack_self.
/obj/item/newspaper/proc/interaction_self(datum/act/op/A) as num
	tgui_interact(A.actor)
	return OP_OK

CAPABILITIES(/obj/item/newspaper)
	ref_many(nameof(news_content), /datum/feed_channel) // the network owns the channels; a deleted one leaves the paper
	configure(item_combat(attack_verbs = list("bapped")))
	configure(item_sounds(drop = SFX_ITEMS_DROP_WRAPPER, pickup = SFX_ITEMS_PICKUP_WRAPPER))
	op("self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), needs(req_actor_kind(/mob/living/carbon/human, because = MSG(newspaper/unintelligible))), then(PROC_REF(interaction_self)))
	op("scribble", item(/obj/item/pen), priority(OP_PRIORITY_DEFAULT - 2), needs(req(PROC_REF(scribble_refusal))), asks(/datum/prompt/text, fields = list("question" = "Write something", "title" = "Newspaper"), step = "scribble", when_proc = PROC_REF(scribble_free)), passes(), then(PROC_REF(interaction_item)))
	interface("Newspaper", title = "The Griffon")
	ui_shape(curr_page = int(), company_name = schema_text(), scribble_page = int(), scribble = schema_text(), channels = list_of(row(name = schema_text(), author = schema_text(), censored = bool(), messages = list_of(row(title = schema_text(), body = schema_text(), author = schema_text(), message_type = schema_text())))), wanted = nullable(row(author = schema_text(), body = schema_text())))
	op("next_page", ui_act("next_page"), then(PROC_REF(ui_act_next_page)))
	op("prev_page", ui_act("prev_page"), then(PROC_REF(ui_act_prev_page)))
	ref_one(nameof(important_message))

/obj/item/newspaper/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["curr_page"] = curr_page
	var/list/merged_1 = ui_data_obj_item_newspaper(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/newspaper's window data.
/obj/item/newspaper/proc/ui_data_obj_item_newspaper(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = list(list(text = text))|num|text))|list(text = text)|null|num|text)*/
	var/list/data = list()
	data["company_name"] = using_map.company_name
	data["scribble_page"] = isnum(scribble_page) ? scribble_page : -1
	data["scribble"] = scribble || ""
	var/list/chs /*: list(list(text = list(list(text = text))|num|text)) */ = list()
	set_pages(0)
	for(var/datum/feed_channel/NP in news_content)
		set_pages(pages + 1)
		var/list/msgs /*: list(list(text = text)) */ = list()
		if(!NP.censored)
			for(var/datum/feed_message/M in NP.messages)
				msgs += list(list(
					"title" = M.title,
					"body" = M.body,
					"author" = M.author,
					"message_type" = M.message_type,
				))
		chs += list(list(
			"name" = NP.channel_name,
			"author" = NP.author,
			"censored" = !!NP.censored,
			"messages" = msgs,
		))
	data["channels"] = chs
	if(important_message())
		data["wanted"] = list(
			"author" = important_message().author,
			"body" = important_message().body,
		)
	else
		data["wanted"] = null
	return data

/obj/item/newspaper/proc/ui_act_next_page(datum/act/op/A) as num
	if(curr_page == pages + 1)
		return TRUE
	if(curr_page == pages)
		screen = 2
	else if(curr_page == 0)
		screen = 1
	set_curr_page(curr_page + 1)
	play_sfx(src, SFX_PAGETURN)
	return TRUE

/obj/item/newspaper/proc/ui_act_prev_page(datum/act/op/A) as num
	if(curr_page == 0)
		return TRUE
	if(curr_page == 1)
		screen = 0
	else if(curr_page == pages + 1)
		screen = 1
	set_curr_page(curr_page - 1)
	play_sfx(src, SFX_PAGETURN)
	return TRUE

/// A pen can write on a page that has no scribble yet: only then is the text asked.
/obj/item/newspaper/proc/scribble_free(datum/act/op/A) as num
	return scribble_page != curr_page

/// Why the page can't take a scribble, or null.
/obj/item/newspaper/proc/scribble_refusal(datum/act/op/A) as /datum/msg/instance
	return scribble_free(A) ? null : msg_reason("There's already a scribble in this page... You wouldn't want to make things too cluttered, would you?")

/// Old attackby with a pen: the answer is written on the current page; the click goes on either way.
/obj/item/newspaper/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/s = text_or_null(A.step_value("scribble"))
	if(!s)
		return OP_PASS
	if(!in_range(src, user) && src.loc != user)
		return OP_PASS
	set_scribble_page(curr_page)
	set_scribble(s)
	attack_self(user)
	return OP_PASS

/// The important_message this refers to (a relation view: null once that is deleted).
/obj/item/newspaper/proc/important_message() as /datum/feed_message
	return important_message

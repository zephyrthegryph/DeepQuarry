/obj/item/selectable_item
	name = "selectable item"
	desc = "If you find this, you should definitely report this..."
	icon = 'icons/obj/gifts.dmi'
	icon_state = "gift1"
	var/preface_string = "You are about to select an item. Are you sure you want to use it and select one?" as text
	var/preface_title = "selectable item" as text
	var/selection_string = "Select an item:" as text
	var/selection_title = "Item Selection" as text

TYPE_TABLE_DECLARE(/obj/item/selectable_item, selectable_item_options, list("Gift" = /obj/item/a_gift, \
									"Health Analyzer" = /obj/item/healthanalyzer))

CAPABILITIES(/obj/item/selectable_item)
	op("self", in_hand(),
		asks(/datum/prompt/yes_no, fields = list("title" = computed(PROC_REF(preface_title_text)), "question" = computed(PROC_REF(preface_question_text)), "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "preface", ends_on_no = TRUE),
		asks(/datum/prompt/choice, fields = list("title" = computed(PROC_REF(selection_title_text)), "question" = computed(PROC_REF(selection_question_text)), "choices" = computed(PROC_REF(selection_options)), "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "item"),
		then(PROC_REF(interaction_self)))

/obj/item/selectable_item/proc/preface_title_text(datum/act/op/A) as text
	return preface_title

/obj/item/selectable_item/proc/preface_question_text(datum/act/op/A) as text
	return preface_string

/obj/item/selectable_item/proc/selection_title_text(datum/act/op/A) as text
	return selection_title

/obj/item/selectable_item/proc/selection_question_text(datum/act/op/A) as text
	return selection_string

/obj/item/selectable_item/proc/selection_options(datum/act/op/A) as /list /*returns: list(text = path /obj/item)*/
	return TYPE_TABLE_GET(src, selectable_item_options)

/// Old attack_self: the item picked after the preface was confirmed.
/obj/item/selectable_item/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	var/picked = A.step_value("item")
	if(isnull(picked))
		return TRUE
	var/chosen_item = TYPE_TABLE_GET(src, selectable_item_options)[picked]
	if(chosen_item)
		if(!consume(src, user))
			return
		var/obj/item/result = new chosen_item(get_turf(user))
		user.put_in_active_hand(result)
		result.add_fingerprint(user)


/obj/item/selectable_item/chemistrykit
	icon = 'icons/obj/chemical.dmi'
	icon_state = "chemkit"
	selection_string = "Select a chemical:"
	selection_title = "Chemical Selection"

/obj/item/selectable_item/chemistrykit/size
	name = "size chemistry kit"
	desc = "A pre-arranged home chemistry kit. This one is for rather specific set of size-altering chemicals."
	preface_string = "This kit can be used to create a vial of a size-altering chemical, but there's only enough material for one."
	preface_title = "Size Chemistry Kit"

TYPE_TABLE(/obj/item/selectable_item/chemistrykit/size, selectable_item_options, list("Macrocillin" = /obj/item/reagent_containers/glass/beaker/vial/macrocillin, \
						"Microcillin" = /obj/item/reagent_containers/glass/beaker/vial/microcillin, \
						"Normalcillin" = /obj/item/reagent_containers/glass/beaker/vial/normalcillin))

/obj/item/selectable_item/chemistrykit/gender
	name = "gender chemistry kit"
	desc = "A pre-arranged home chemistry kit. This one is for rather specific set of gender-altering chemicals."
	preface_string = "This kit can be used to create a vial of a gender-altering chemical, but there's only enough material for one."
	preface_title = "Gender Chemistry Kit"

TYPE_TABLE(/obj/item/selectable_item/chemistrykit/gender, selectable_item_options, list(REAGENT_ANDROROVIR = /obj/item/reagent_containers/glass/beaker/vial/androrovir, \
						REAGENT_GYNOROVIR = /obj/item/reagent_containers/glass/beaker/vial/gynorovir, \
						REAGENT_ANDROGYNOROVIR = /obj/item/reagent_containers/glass/beaker/vial/androgynorovir))

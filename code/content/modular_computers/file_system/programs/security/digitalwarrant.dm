/datum/datacore
	var/list/warrants //: list(/datum/data/record)

/datum/data/record/warrant

/datum/computer_file/program/digitalwarrant
	filename = "digitalwarrant"
	filedesc = "Warrant Assistant"
	extended_desc = "Official NTsec program for creation and handling of warrants."
	size = 8
	program_icon_state = "warrant"
	program_key_state = "security_key"
	program_menu_icon = "star"
	requires_ntnet = TRUE
	available_on_ntnet = TRUE
	required_access = ACCESS_SECURITY
	usage_flags = PROGRAM_ALL
	category = PROG_SEC

	var/tmp/datum/data/record/warrant/activewarrant_ref

CAPABILITIES(/datum/computer_file/program/digitalwarrant)
	interface("NtosDigitalWarrant")
	ui_shape(warrantname = nullable(schema_text()), warrantcharges = nullable(schema_text()), warrantauth = nullable(schema_text()), type = nullable(schema_text()), allwarrants = list_of(row(warrantname = schema_text(), charges = schema_text(), auth = schema_text(), id = int(), arrestsearch = schema_text())), PC_device_theme = schema_text(), PC_batteryicon = schema_text(), PC_batterypercent = schema_text(), PC_showbatteryicon = bool(), PC_apclinkicon = nullable(schema_text()), PC_ntneticon = nullable(schema_text()), PC_programheaders = list_of(row(icon = schema_text())), PC_stationtime = schema_text(), PC_hasheader = bool(), PC_showexitprogram = bool())
	op("back", ui_act("back"), then(PROC_REF(ui_act_back)))
	op("editwarrant", ui_act("editwarrant", arg("id", schema_ref(/datum/data/record/warrant))), then(PROC_REF(ui_act_editwarrant)))
	op("addwarrant", ui_act("addwarrant"), needs(req(PROC_REF(warrant_id_ok))), asks(/datum/prompt/choice, fields = list("title" = "Warrant Type", "question" = "Do you want to create a search-, or an arrest warrant?", "choices" = list("Search", "Arrest", "Cancel"))), then(PROC_REF(ui_act_addwarrant)))
	op("savewarrant", ui_act("savewarrant"), needs(req(PROC_REF(warrant_id_ok))), then(PROC_REF(ui_act_savewarrant)))
	op("deletewarrant", ui_act("deletewarrant"), needs(req(PROC_REF(warrant_id_ok))), then(PROC_REF(ui_act_deletewarrant)))
	op("editwarrantname", ui_act("editwarrantname"), needs(req(PROC_REF(warrant_id_ok))), asks(/datum/prompt/choice, fields = list("title" = "Name Choice", "question" = "Please input name:", "choices" = computed(PROC_REF(general_names)))), then(PROC_REF(ui_act_editwarrantname)))
	op("editwarrantnamecustom", ui_act("editwarrantnamecustom"), needs(req(PROC_REF(warrant_id_ok))), asks(/datum/prompt/text, fields = list("title" = "Name", "question" = "Please input name")), then(PROC_REF(ui_act_editwarrantnamecustom)))
	op("editwarrantcharges", ui_act("editwarrantcharges"), needs(req(PROC_REF(warrant_id_ok))), asks(/datum/prompt/text, fields = list("title" = "Charges", "question" = "Please input charges", "default" = computed(PROC_REF(charges_default)))), then(PROC_REF(ui_act_editwarrantcharges)))
	op("editwarrantauth", ui_act("editwarrantauth"), needs(req(PROC_REF(warrant_id_ok))), needs(req(PROC_REF(warrant_hos_ok))), then(PROC_REF(ui_act_editwarrantauth)))
	ref_one(nameof(activewarrant_ref))

/datum/computer_file/program/digitalwarrant/ui_data(datum/act/eval/A)
	var/list/data = get_header_data()

	data["warrantname"] = null
	data["warrantcharges"] = null
	data["warrantauth"] = null
	data["type"] = null

	if(activewarrant())
		data["warrantname"] = activewarrant().fields["namewarrant"]
		data["warrantcharges"] = activewarrant().fields["charges"]
		data["warrantauth"] = activewarrant().fields["auth"]
		data["type"] = activewarrant().fields["arrestsearch"]

	var/list/allwarrants = list()
	for(var/datum/data/record/warrant/W in GLOB.data_core.warrants)
		allwarrants.Add(list(list(
			"warrantname" = W.fields["namewarrant"],
			"charges" = "[copytext(W.fields["charges"],1,min(length(W.fields["charges"]) + 1, 50))]...",
			"auth" = W.fields["auth"],
			"id" = handle_of(W), // the window names a warrant by its handle (relations.md D9a)
			"arrestsearch" = W.fields["arrestsearch"]
		)))
	data["allwarrants"] = allwarrants

	return data

/datum/computer_file/program/digitalwarrant/proc/ui_act_back(datum/act/op/A) as num
	rel_clear(src, nameof(/datum/computer_file/program/digitalwarrant::activewarrant_ref))
	return OP_OK

/datum/computer_file/program/digitalwarrant/proc/ui_act_editwarrant(datum/act/op/A, id /*: /datum/data/record/warrant */) as num
	. = TRUE
	if(id in GLOB.data_core.warrants)
		rel_set(src, nameof(/datum/computer_file/program/digitalwarrant::activewarrant_ref), id)

	// The following actions will only be possible if the user has an ID with security access equipped. This is in line with modular computer framework's authentication methods,
	// which also use RFID scanning to allow or disallow access to some functions. Anyone can view warrants, editing requires ID. This also prevents situations where you show a tablet
	// to someone who is to be arrested, which allows them to change the stuff there.

/// The person holds an ID with security access (editing warrants needs one: anyone may view them).
/datum/computer_file/program/digitalwarrant/proc/warrant_id_ok(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	var/obj/item/card/id/I = user.GetIdCard()
	return (istype(I) && I.registered_name && (ACCESS_SECURITY in I.GetAccess())) ? null : MSG(digitalwarrant/no_id)

MSG_DEF_SELF(digitalwarrant/no_id, "Authentication error: Unable to locate ID with appropriate access to allow this operation.")

/// Only a head of security's ID may authorize a warrant.
/datum/computer_file/program/digitalwarrant/proc/warrant_hos_ok(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	var/obj/item/card/id/I = user.GetIdCard()
	return (istype(I) && (ACCESS_HOS in I.GetAccess())) ? null : MSG(digitalwarrant/no_hos)

MSG_DEF_SELF(digitalwarrant/no_hos, "You don't have the access to do this!")

/datum/computer_file/program/digitalwarrant/proc/general_names(datum/act/op/A) as /list /*returns: list(text)*/
	var/list/namelist = list()
	for(var/datum/data/record/t in GLOB.data_core.general)
		namelist += t.fields["name"]
	return namelist

/datum/computer_file/program/digitalwarrant/proc/charges_default(datum/act/op/A) as text
	return activewarrant()?.fields["charges"]

/datum/computer_file/program/digitalwarrant/proc/ui_act_addwarrant(datum/act/op/A) as num
	. = TRUE
	var/datum/request/P = A.answer
	var/temp = P?.value
	if(!temp || temp == "Cancel")
		return
	var/datum/data/record/warrant/W = new()
	if(temp == "Arrest")
		W.set_fields_at("namewarrant", "Unknown")
		W.set_fields_at("charges", "No charges present")
		W.set_fields_at("auth", "Unauthorized")
		W.set_fields_at("arrestsearch", "arrest")
	if(temp == "Search")
		W.set_fields_at("namewarrant", "No suspect/location given")
		W.set_fields_at("charges", "No reason given")
		W.set_fields_at("auth", "Unauthorized")
		W.set_fields_at("arrestsearch", "search")
	rel_set(src, nameof(/datum/computer_file/program/digitalwarrant::activewarrant_ref), W)

/datum/computer_file/program/digitalwarrant/proc/ui_act_savewarrant(datum/act/op/A) as num
	. = TRUE
	rel_add(GLOB.data_core, nameof(/datum/datacore::warrants), activewarrant())
	rel_clear(src, nameof(/datum/computer_file/program/digitalwarrant::activewarrant_ref))

/datum/computer_file/program/digitalwarrant/proc/ui_act_deletewarrant(datum/act/op/A) as num
	. = TRUE
	rel_remove(GLOB.data_core, nameof(/datum/datacore::warrants), activewarrant())
	rel_clear(src, nameof(/datum/computer_file/program/digitalwarrant::activewarrant_ref))

/datum/computer_file/program/digitalwarrant/proc/ui_act_editwarrantname(datum/act/op/A) as num
	. = TRUE
	var/datum/request/P = A.answer
	var/new_name = P?.value
	if(!new_name || !activewarrant())
		return
	activewarrant().fields["namewarrant"] = new_name

/datum/computer_file/program/digitalwarrant/proc/ui_act_editwarrantnamecustom(datum/act/op/A) as num
	. = TRUE
	var/datum/request/P = A.answer
	var/new_name = P?.value
	if(!new_name || !activewarrant())
		return
	activewarrant().fields["namewarrant"] = new_name

/datum/computer_file/program/digitalwarrant/proc/ui_act_editwarrantcharges(datum/act/op/A) as num
	. = TRUE
	if(!activewarrant())
		return
	var/datum/request/P = A.answer
	var/new_charges = P?.value
	if(!new_charges || !activewarrant())
		return
	activewarrant().fields["charges"] = new_charges

/datum/computer_file/program/digitalwarrant/proc/ui_act_editwarrantauth(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/card/id/I = user.GetIdCard()
	. = TRUE
	if(!activewarrant())
		return
	activewarrant().fields["auth"] = "[I.registered_name] - [I.assignment ? I.assignment : "(Unknown)"]"

/// A strong internal reference (tmp): this holder is what keeps it alive.
/datum/computer_file/program/digitalwarrant/proc/activewarrant() as /datum/data/record/warrant
	return activewarrant_ref

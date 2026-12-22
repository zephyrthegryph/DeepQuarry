/datum/tgui_module/email_client
	name = "Email Client"

	var/stored_login = "" as text
	var/stored_password = "" as text
	var/error = "" as text

	var/msg_title = "" as text
	var/msg_body = "" as text
	var/msg_recipient = "" as text
	var/datum/computer_file/msg_attachment = null
	var/folder = "Inbox" as text
	var/addressbook = FALSE as num
	var/new_message = FALSE as num

	var/last_message_count = 0 as num	// How many messages were there during last check.
	var/read_message_count = 0 as num	// How many messages were there when user has last accessed the UI.

	var/datum/computer_file/downloading = null
	var/download_progress = 0 as num
	var/download_speed = 0 as num

	var/tmp/datum/computer_file/data/email_account/current_account
	var/tmp/datum/computer_file/data/email_message/current_message

CAPABILITIES(/datum/tgui_module/email_client)
	op("login", ui_act("login"), then(PROC_REF(ui_act_login)))
	op("logout", ui_act("logout"), then(PROC_REF(ui_act_logout)))
	op("reset", ui_act("reset"), then(PROC_REF(ui_act_reset)))
	op("new_message", ui_act("new_message"), then(PROC_REF(ui_act_new_message)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))
	op("addressbook", ui_act("addressbook"), then(PROC_REF(ui_act_addressbook)))
	op("canceldownload", ui_act("canceldownload"), then(PROC_REF(ui_act_canceldownload)))
	op("remove_attachment", ui_act("remove_attachment"), then(PROC_REF(ui_act_remove_attachment)))
	owns_one(nameof(downloading), /datum/computer_file)
	owns_one(nameof(msg_attachment), /datum/computer_file)
	interface("NtosEmailClient")
	ui_shape(PC_device_theme = schema_text(), accounts = nullable(list_of(row(login = schema_text()))), addressbook = nullable(bool()), cur_attachment_filename = nullable(schema_text()), cur_attachment_size = nullable(num()), cur_body = nullable(schema_text()), cur_hasattachment = nullable(bool()), cur_source = nullable(schema_text()), cur_timestamp = nullable(schema_text()), cur_title = nullable(schema_text()), cur_uid = nullable(schema_text()), current_account = nullable(schema_text()), down_filename = nullable(schema_text()), down_progress = nullable(num()), down_size = nullable(num()), down_speed = nullable(num()), downloading = nullable(bool()), error = nullable(schema_text()), folder = nullable(schema_text()), messagecount = nullable(int()), messages = nullable(list_of(row(title = schema_text(), source = schema_text(), timestamp = schema_text(), uid = schema_text()))), msg_attachment_filename = nullable(schema_text()), msg_attachment_size = nullable(num()), msg_body = nullable(schema_text()), msg_hasattachment = nullable(bool()), msg_recipient = nullable(schema_text()), msg_title = nullable(schema_text()), new_message = nullable(bool()), stored_login = nullable(schema_text()), stored_password = nullable(schema_text()))
	extend(TAG_UI, then(PROC_REF(ui_typed), early = TRUE))
	op("set_recipient", ui_act("set_recipient", arg("set_recipient", schema_text(4096))), then(PROC_REF(ui_act_set_recipient)))
	op("edit_title", ui_act("edit_title", arg("val", schema_text(4096))), then(PROC_REF(ui_act_edit_title)))
	op("edit_body", ui_act("edit_body"), asks(/datum/prompt/text, fields = list("title" = "Message Editor", "question" = "Enter your message. You may use most tags from paper formatting", "default" = computed(PROC_REF(body_default)), "max_len" = 20000, "multiline" = TRUE)), then(PROC_REF(ui_act_edit_body)))
	op("edit_recipient", ui_act("edit_recipient", arg("val", schema_text(4096))), then(PROC_REF(ui_act_edit_recipient)))
	op("edit_login", ui_act("edit_login", arg("val", schema_text(4096))), then(PROC_REF(ui_act_edit_login)))
	op("edit_password", ui_act("edit_password", arg("val", schema_text(4096))), then(PROC_REF(ui_act_edit_password)))
	op("delete", ui_act("delete", arg("delete", schema_text(64))), then(PROC_REF(ui_act_delete)))
	op("send", ui_act("send"), then(PROC_REF(ui_act_send)))
	op("set_folder", ui_act("set_folder", arg("set_folder", schema_text(4096))), then(PROC_REF(ui_act_set_folder)))
	op("reply", ui_act("reply", arg("reply", schema_text(64))), then(PROC_REF(ui_act_reply)))
	op("view", ui_act("view", arg("view", schema_text(64))), then(PROC_REF(ui_act_view)))
	op("changepassword", ui_act("changepassword"), asks(/datum/prompt/text, fields = list("title" = "Password Change", "question" = "Please enter your old password:", "max_len" = 100), step = "old"), asks(/datum/prompt/text, fields = list("title" = "Password Change", "question" = "Please enter your new password:", "max_len" = 100), step = "new1"), asks(/datum/prompt/text, fields = list("title" = "Password Change", "question" = "Please re-enter your new password:", "max_len" = 100), step = "new2"), then(PROC_REF(ui_act_changepassword)))
	op("save", ui_act("save", arg("save", schema_text(64))), asks(/datum/prompt/text, fields = list("title" = "Message export", "question" = "Please specify file name:", "max_len" = 100), when_proc = PROC_REF(drive_ok)), then(PROC_REF(ui_act_save)))
	op("addattachment", ui_act("addattachment"), asks(/datum/prompt/choice, fields = list("title" = "Select Attachment", "question" = "Please pick a file to send as attachment (max 32GQ)", "choices" = computed(PROC_REF(attachable_files))), when_proc = PROC_REF(drive_ok)), then(PROC_REF(ui_act_addattachment)))
	op("downloadattachment", ui_act("downloadattachment"), then(PROC_REF(ui_act_downloadattachment)))
	ref_one(nameof(current_account))
	ref_one(nameof(current_message))

/datum/tgui_module/email_client/proc/log_in() as num
	for(var/datum/computer_file/data/email_account/account in GLOB.ntnet_global.email_accounts)
		if(!account.can_login)
			continue
		if(account.login == stored_login)
			if(account.password == stored_password)
				if(account.suspended)
					set_error("This account has been suspended. Please contact the system administrator for assistance.")
					return 0
				rel_set(src, nameof(current_account), account)
				return 1
			else
				set_error("Invalid Password")
				return 0
	set_error("Invalid Login")
	return 0

// Returns 0 if no new messages were received, 1 if there is an unread message but notification has already been sent.
// and 2 if there is a new message that appeared in this tick (and therefore notification should be sent by the program).
/datum/tgui_module/email_client/proc/check_for_new_messages(messages_read = FALSE as num) as num
	if(!current_account())
		return 0

	var/list/allmails /*: list(/datum/computer_file/data/email_message) */ = current_account().all_emails()

	if(allmails.len > last_message_count)
		. = 2
	else if(allmails.len > read_message_count)
		. = 1
	else
		. = 0

	last_message_count = allmails.len
	if(messages_read)
		read_message_count = allmails.len

/datum/tgui_module/email_client/proc/log_out() as null
	rel_clear(src, nameof(current_account))
	rel_take(src, nameof(downloading))
	set_download_progress(0)
	last_message_count = 0
	read_message_count = 0

/datum/tgui_module/email_client/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = num|text))|list(list(text = text))|null|num|text) */ = list()

	// Password has been changed by other client connected to this email account
	if(current_account())
		if(current_account().password != stored_password)
			log_out()
			set_error("Invalid Password")
		// Banned.
		if(current_account().suspended)
			log_out()
			set_error("This account has been suspended. Please contact the system administrator for assistance.")

	// So, TGUI has a bug/feature where it just conveniently doesn't bother to clear out old data if it only gets
	// a partial data update; as such, we have to make sure to null all of these out ourselves so the UI works properly.
	data["accounts"] = null
	data["addressbook"] = null
	data["cur_attachment_filename"] = null
	data["cur_attachment_size"] = null
	data["cur_body"] = null
	data["cur_hasattachment"] = null
	data["cur_source"] = null
	data["cur_timestamp"] = null
	data["cur_title"] = null
	data["cur_uid"] = null
	data["current_account"] = null
	data["down_filename"] = null
	data["down_progress"] = null
	data["down_size"] = null
	data["down_speed"] = null
	data["downloading"] = null
	data["error"] = null
	data["folder"] = null
	data["messagecount"] = null
	data["messages"] = null
	data["msg_attachment_filename"] = null
	data["msg_attachment_size"] = null
	data["msg_body"] = null
	data["msg_hasattachment"] = null
	data["msg_recipient"] = null
	data["msg_title"] = null
	data["new_message"] = null
	data["stored_login"] = null
	data["stored_password"] = null

	if(error)
		data["error"] = error
	else if(downloading)
		data["downloading"] = 1
		data["down_filename"] = "[downloading.filename].[downloading.filetype]"
		data["down_progress"] = download_progress
		data["down_size"] = downloading.size
		data["down_speed"] = download_speed

	else if(istype(current_account(), /datum/computer_file/data/email_account))
		data["current_account"] = current_account().login
		if(addressbook)
			var/list/all_accounts /*: list(list(text = text)) */ = list()
			for(var/datum/computer_file/data/email_account/account in GLOB.ntnet_global.email_accounts)
				if(!account.can_login)
					continue
				all_accounts.Add(list(list(
					"login" = account.login
				)))
			data["addressbook"] = 1
			data["accounts"] = all_accounts
		else if(new_message)
			data["new_message"] = 1
			data["msg_title"] = msg_title
			data["msg_body"] = pencode2html(msg_body)
			data["msg_recipient"] = msg_recipient
			if(msg_attachment)
				data["msg_hasattachment"] = 1
				data["msg_attachment_filename"] = "[msg_attachment.filename].[msg_attachment.filetype]"
				data["msg_attachment_size"] = msg_attachment.size
		else if (current_message())
			data["cur_title"] = current_message().title
			data["cur_body"] = pencode2html(current_message().stored_data)
			data["cur_timestamp"] = current_message().timestamp
			data["cur_source"] = current_message().source
			data["cur_uid"] = current_message().uid
			if(istype(current_message().attachment))
				data["cur_hasattachment"] = 1
				data["cur_attachment_filename"] = "[current_message().attachment.filename].[current_message().attachment.filetype]"
				data["cur_attachment_size"] = current_message().attachment.size
		else
			var/list/message_source /*: list(/datum/computer_file/data/email_message) */
			if(folder == "Inbox")
				message_source = current_account().inbox
			else if(folder == "Spam")
				message_source = current_account().spam
			else if(folder == "Deleted")
				message_source = current_account().deleted

			if(message_source)
				data["folder"] = folder
				var/list/all_messages /*: list(list(text = num|text)) */ = list()
				for(var/datum/computer_file/data/email_message/message in message_source)
					all_messages.Add(list(list(
						"title" = message.title,
						"source" = message.source,
						"timestamp" = message.timestamp,
						"uid" = message.uid
					)))
				data["messages"] = all_messages
				data["messagecount"] = all_messages.len
	else
		data["stored_login"] = stored_login
		data["stored_password"] = stars(stored_password, 0)

	return data

/datum/tgui_module/email_client/proc/find_message_by_fuid(fuid as text) as /datum/computer_file/data/email_message
	if(!istype(current_account(), /datum/computer_file/data/email_account))
		return

	for(var/datum/computer_file/data/email_message/message in current_account().all_emails())
		if(message.uid == fuid)
			return message

/datum/tgui_module/email_client/proc/clear_message() as null
	set_new_message(FALSE)
	set_msg_title("")
	set_msg_body("")
	set_msg_recipient("")
	rel_take(src, nameof(msg_attachment))
	rel_clear(src, nameof(current_message))

/datum/tgui_module/email_client/proc/relayed_process(netspeed as num) as num
	set_download_speed(netspeed)
	if(!downloading)
		return
	set_download_progress(min(download_progress + netspeed, downloading.size))
	if(download_progress >= downloading.size)
		var/obj/item/modular_computer/MC = tgui_host()
		if(!istype(MC) || !MC.hard_drive || !MC.hard_drive.check_functionality())
			set_error("Error uploading file. Are you using a functional and NTOSv2-compliant device?")
			rel_take(src, nameof(downloading))
			set_download_progress(0)
			return 1

		if(MC.hard_drive.store_file(downloading))
			set_error("File successfully downloaded to local device.")
		else
			set_error("Error saving file: I/O Error: The hard drive may be full or nonfunctional.")
		rel_take(src, nameof(downloading))
		set_download_progress(0)
	return 1

/// Any actual interaction (button pressing) is considered as acknowledging received message, for the purpose of notification icons.
/datum/tgui_module/email_client/proc/ui_typed(datum/act/op/A) as num
	check_for_new_messages(1)
	return OP_OK

/// The computer has a working hard drive to read from and write to.
/datum/tgui_module/email_client/proc/drive_ok(datum/act/op/A) as num
	var/obj/item/modular_computer/MC = tgui_host()
	return istype(MC) && MC.hard_drive && MC.hard_drive.check_functionality()

/datum/tgui_module/email_client/proc/body_default(datum/act/op/A) as text
	var/oldtext = html_decode(msg_body)
	return replacetext(oldtext, "\[editorbr\]", "\n")

/// The files the computer may attach.
/datum/tgui_module/email_client/proc/attachable_files(datum/act/op/A) as /list /*returns: list(text)*/
	var/obj/item/modular_computer/MC = tgui_host()
	var/list/filenames /*: list(text) */ = list()
	if(!istype(MC) || !MC.hard_drive)
		return filenames
	for(var/datum/computer_file/CF in MC.hard_drive.stored_files)
		if(CF.unsendable)
			continue
		filenames.Add(CF.filename)
	return filenames

/datum/tgui_module/email_client/proc/ui_act_login(datum/act/op/A) as num
	check_for_new_messages(1)
	log_in()
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_logout(datum/act/op/A) as num
	check_for_new_messages(1)
	log_out()
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_reset(datum/act/op/A) as num
	check_for_new_messages(1)
	set_error("")
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_new_message(datum/act/op/A) as num
	check_for_new_messages(1)
	set_new_message(TRUE)
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_cancel(datum/act/op/A) as num
	check_for_new_messages(1)
	if(addressbook)
		set_addressbook(FALSE)
	else
		clear_message()
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_addressbook(datum/act/op/A) as num
	check_for_new_messages(1)
	set_addressbook(TRUE)
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_set_recipient(datum/act/op/A, set_recipient as text) as num
	set_msg_recipient(sanitize(set_recipient))
	set_addressbook(FALSE)
	return 1

/datum/tgui_module/email_client/proc/ui_act_edit_title(datum/act/op/A, val as text) as num
	var/newtitle = sanitize(val, 100)
	if(newtitle)
		set_msg_title(newtitle)
	return 1

// This uses similar editing mechanism as the FileManager program, therefore it supports various paper tags and remembers formatting.

/datum/tgui_module/email_client/proc/ui_act_edit_body(datum/act/op/A) as num
	var/datum/request/P = A.answer
	var/newtext = replacetext(P?.value, "\n", "\[editorbr\]")
	if(newtext)
		set_msg_body(newtext)
	return 1

/datum/tgui_module/email_client/proc/ui_act_edit_recipient(datum/act/op/A, val as text) as num
	var/newrecipient = sanitize(val, 100)
	if(newrecipient)
		set_msg_recipient(newrecipient)
	return 1

/datum/tgui_module/email_client/proc/ui_act_edit_login(datum/act/op/A, val as text) as num
	var/newlogin = sanitize(val, 100)
	if(newlogin)
		set_stored_login(newlogin)
	return 1

/datum/tgui_module/email_client/proc/ui_act_edit_password(datum/act/op/A, val as text) as num
	var/newpass = sanitize(val, 100)
	if(newpass)
		set_stored_password(newpass)
	return 1

/datum/tgui_module/email_client/proc/ui_act_delete(datum/act/op/A, delete as text) as num
	if(!istype(current_account(), /datum/computer_file/data/email_account))
		return 1
	var/datum/computer_file/data/email_message/M = find_message_by_fuid(delete)
	if(!istype(M))
		return 1
	if(folder == "Deleted")
		rel_remove(current_account(), nameof(/datum/computer_file/data/email_account::deleted), M)
		spent(M)
	else
		var/datum/computer_file/data/email_account/mailbox = current_account()
		rel_add(mailbox, nameof(/datum/computer_file/data/email_account::deleted), M)
		rel_remove(mailbox, nameof(/datum/computer_file/data/email_account::inbox), M)
		rel_remove(mailbox, nameof(/datum/computer_file/data/email_account::spam), M)
	if(current_message() == M)
		rel_clear(src, nameof(/datum/tgui_module/email_client::current_message))
	return 1

/datum/tgui_module/email_client/proc/ui_act_send(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!current_account())
		return 1
	if((msg_title == "") || (msg_body == "") || (msg_recipient == ""))
		set_error("Error sending mail: Title or message body is empty!")
		return 1

	var/datum/computer_file/data/email_message/message = new()
	message.title = msg_title
	message.set_stored_data(msg_body)
	message.source = current_account().login
	rel_set(message, nameof(/datum/computer_file/data/email_message::attachment), msg_attachment)
	if(!current_account().send_mail(msg_recipient, message, FALSE, user))
		set_error("Error sending email: this address doesn't exist.")
		return 1
	else
		set_error("Email successfully sent.")
		clear_message()
		return 1

/datum/tgui_module/email_client/proc/ui_act_set_folder(datum/act/op/A, set_folder as text) as num
	set_folder(set_folder)
	return 1

/datum/tgui_module/email_client/proc/ui_act_reply(datum/act/op/A, reply as text) as num
	var/datum/computer_file/data/email_message/M = find_message_by_fuid(reply)
	if(!istype(M))
		return 1

	set_new_message(TRUE)
	set_msg_recipient(M.source)
	set_msg_title("Re: [M.title]")
	set_msg_body("\[editorbr\]\[editorbr\]\[editorbr\]\[br\]==============================\[br\]\[editorbr\]")
	set_msg_body(msg_body + ("Received by [current_account().login] at [M.timestamp]\[br\]\[editorbr\][M.stored_data]"))
	return 1

/datum/tgui_module/email_client/proc/ui_act_view(datum/act/op/A, view as text) as num
	var/datum/computer_file/data/email_message/M = find_message_by_fuid(view)
	if(istype(M))
		rel_set(src, nameof(/datum/tgui_module/email_client::current_message), M)
	return 1

/datum/tgui_module/email_client/proc/ui_act_changepassword(datum/act/op/A) as num
	var/datum/prompt/old_answer = A.step_answer("old")
	var/datum/prompt/new1_answer = A.step_answer("new1")
	var/datum/prompt/new2_answer = A.step_answer("new2")
	var/oldpassword = old_answer?.value
	var/newpassword1 = text_or_null(new1_answer?.value)
	var/newpassword2 = new2_answer?.value
	if(!oldpassword || !newpassword1 || !newpassword2)
		return 1

	if(!istype(current_account(), /datum/computer_file/data/email_account))
		set_error("Please log in before proceeding.")
		return 1

	if(current_account().password != oldpassword)
		set_error("Incorrect original password")
		return 1

	if(newpassword1 != newpassword2)
		set_error("The entered passwords do not match.")
		return 1

	current_account().password = newpassword1
	set_stored_password(newpassword1)
	set_error("Your password has been successfully changed!")
	return 1

// The following entries are Modular Computer framework only, and therefore won't do anything in other cases (like AI View)

/datum/tgui_module/email_client/proc/ui_act_save(datum/act/op/A, save as text) as num
	// Fully dependant on modular computers here.
	var/obj/item/modular_computer/MC = tgui_host()

	if(!istype(MC) || !MC.hard_drive || !MC.hard_drive.check_functionality())
		set_error("Error exporting file. Are you using a functional and NTOS-compliant device?")
		return 1

	var/datum/request/P = A.answer
	var/filename = text_or_null(P?.value)
	if(!filename)
		return 1

	var/datum/computer_file/data/email_message/M = find_message_by_fuid(save)
	var/datum/computer_file/data/mail = istype(M) ? M.export() : null
	if(!istype(mail))
		return 1
	mail.set_filename(filename)
	if(!MC.hard_drive || !MC.hard_drive.store_file(mail))
		set_error("Internal I/O error when writing file, the hard drive may be full.")
	else
		set_error("Email exported successfully")
	return 1

/datum/tgui_module/email_client/proc/ui_act_addattachment(datum/act/op/A) as num
	var/obj/item/modular_computer/MC = tgui_host()
	rel_take(src, nameof(/datum/tgui_module/email_client::msg_attachment))

	if(!istype(MC) || !MC.hard_drive || !MC.hard_drive.check_functionality())
		set_error("Error uploading file. Are you using a functional and NTOSv2-compliant device?")
		return 1

	var/datum/request/P = A.answer
	var/picked_file = P?.value
	if(!picked_file)
		return 1

	if(!istype(MC) || !MC.hard_drive || !MC.hard_drive.check_functionality())
		set_error("Error uploading file. Are you using a functional and NTOSv2-compliant device?")
		return 1

	for(var/datum/computer_file/CF in MC.hard_drive.stored_files)
		if(CF.unsendable)
			continue
		if(CF.filename == picked_file)
			rel_set(src, nameof(/datum/tgui_module/email_client::msg_attachment), CF.clone())
			break
	if(!istype(msg_attachment))
		rel_take(src, nameof(/datum/tgui_module/email_client::msg_attachment))
		set_error("Unknown error when uploading attachment.")
		return 1

	if(msg_attachment.size > 32)
		set_error("Error uploading attachment: File exceeds maximal permitted file size of 32GQ.")
		rel_take(src, nameof(/datum/tgui_module/email_client::msg_attachment))
	else
		set_error("File [msg_attachment.filename].[msg_attachment.filetype] has been successfully uploaded.")
	return 1

/datum/tgui_module/email_client/proc/ui_act_downloadattachment(datum/act/op/A) as num
	if(!current_account() || !current_message() || !current_message().attachment)
		return 1
	var/obj/item/modular_computer/MC = tgui_host()
	if(!istype(MC) || !MC.hard_drive || !MC.hard_drive.check_functionality())
		set_error("Error downloading file. Are you using a functional and NTOSv2-compliant device?")
		return 1

	rel_set(src, nameof(/datum/tgui_module/email_client::downloading), current_message().attachment.clone())
	set_download_progress(0)
	return 1

/datum/tgui_module/email_client/proc/ui_act_canceldownload(datum/act/op/A) as num
	check_for_new_messages(1)
	rel_take(src, nameof(/datum/tgui_module/email_client::downloading))
	set_download_progress(0)
	return OP_OK

/datum/tgui_module/email_client/proc/ui_act_remove_attachment(datum/act/op/A) as num
	check_for_new_messages(1)
	rel_take(src, nameof(/datum/tgui_module/email_client::msg_attachment))
	return OP_OK

/// The current_account this refers to (a relation view: null once that is deleted).
/datum/tgui_module/email_client/proc/current_account() as /datum/computer_file/data/email_account
	return current_account

/// The current_message this refers to (a relation view: null once that is deleted).
/datum/tgui_module/email_client/proc/current_message() as /datum/computer_file/data/email_message
	return current_message

// Currently not actually represented in file systems, though the support for it is in place already.
/datum/computer_file/data/email_message
	stored_data = ""
	var/title = "" as text
	var/source = "" as text
	var/spam = FALSE as num
	var/timestamp = "" as text
	var/datum/computer_file/attachment = null

CAPABILITIES(/datum/computer_file/data/email_message)
	owns_one(nameof(attachment), /datum/computer_file)

/datum/computer_file/data/email_message/clone()
	var/datum/computer_file/data/email_message/temp = ..()
	temp.title = title
	temp.source = source
	temp.spam = spam
	temp.timestamp = timestamp
	if(attachment)
		rel_set(temp, nameof(temp.attachment), attachment.clone())
	return temp


// Turns /email_message/ file into regular /data/ file.
/datum/computer_file/data/email_message/proc/export() as /datum/computer_file/data
	var/datum/computer_file/data/dat = new/datum/computer_file/data()
	dat.set_stored_data("Received from [source] at [timestamp].")
	dat.set_stored_data(dat.stored_data + ("\[b\][title]\[/b\]"))
	dat.set_stored_data(dat.stored_data + stored_data)
	dat.calculate_size()
	return dat

/datum/computer_file/data/email_message/proc/set_timestamp() as null
	timestamp = stationtime2text()
	tracked_changed(src, nameof(timestamp))


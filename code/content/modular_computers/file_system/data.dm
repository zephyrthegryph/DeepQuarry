// /data/ files store data in string format.
// They don't contain other logic for now.
/datum/computer_file/data
	filetype = "DAT"

	var/stored_data = "" as text|null 			// Stored data in string format.
	var/block_size = 250 as num
	var/do_not_edit = FALSE as num			// Whether the user will be reminded that the file probably shouldn't be edited.

/datum/computer_file/data/clone()
	var/datum/computer_file/data/temp = ..()
	temp.set_stored_data(stored_data)
	return temp

// Calculates file size from amount of characters in saved string
/datum/computer_file/data/proc/calculate_size() as null
	set_size(max(1, round(length(stored_data) / block_size)))

/datum/computer_file/data/proc/generate_file_data(mob/user) as text
	return digitalPencode2html(stored_data)

/datum/computer_file/data/logfile
	filetype = "LOG"

/datum/computer_file/data/text
	filetype = "TXT"

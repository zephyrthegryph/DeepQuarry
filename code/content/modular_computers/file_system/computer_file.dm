/datum/computer_file/
	/// Placeholder. Whitespace and most special characters are not allowed.
	var/filename = "NewFile" as text
	/// File full names are [filename].[filetype] so like NewFile.XXX in this case
	var/filetype = "XXX" as text
	/// File size in GQ. Integers only!
	var/size = 1 as num
	/// Holder that contains this file.
	var/tmp/obj/item/computer_hardware/hard_drive/holder
	//// Whether the file may be sent to someone via NTNet transfer, email or other means.
	var/unsendable = FALSE as num
	/// Whether the file may be deleted. Setting to TRUE prevents deletion/renaming/etc.
	var/undeletable = FALSE as num
	/// Whether the file is hidden from view in the OS
	var/hidden = FALSE as num
	/// Protects files that should never be edited by the user due to special properties.
	var/read_only = FALSE as num
	/// The file's handle (handle_of(src), relations.md D9a): how windows and drives name it. A clone is a new file with its own.
	var/uid //: num|text|null
	/// Any metadata the file uses.
	var/list/metadata //: list(text = json)

/datum/computer_file/New(list/md = null)
	..()
	uid = handle_of(src)
	if(islist(md))
		metadata = md.Copy()

// leaves its drive; a running program is killed.
/datum/computer_file/on_destroy(force as num)
	if(holder())
		holder().remove_file(src)
		// holder.holder is the computer that has drive installed. If we are deleting the program that's currently running kill it.
		var/obj/item/modular_computer/computer = holder().holder2()
		if(computer && (computer.active_program == src))
			rel_clear(computer, nameof(computer.active_program)) // active_program() no longer resolves us
			computer.kill_program(1)
	..()

// Returns independent copy of this file.
/datum/computer_file/proc/clone(rename = 0 as num) as /datum/computer_file
	var/datum/computer_file/temp = new type
	temp.unsendable = unsendable
	temp.undeletable = undeletable
	temp.hidden = hidden
	temp.set_size(size)
	if(metadata)
		temp.metadata = metadata.Copy()
	if(rename)
		temp.set_filename(filename + "(Copy)")
	else
		temp.set_filename(filename)
	temp.set_filetype(filetype)
	return temp

/// The holder this refers to (a relation view: null once that is deleted).
/datum/computer_file/proc/holder() as /obj/item/computer_hardware/hard_drive
	return holder

CAPABILITIES(/datum/computer_file)
	ref_one(nameof(holder))

/**
 * A savefile implementation that handles all data using json.
 * Also saves it using JSON too, fancy.
 * If you pass in a null path, it simply acts as a memory tree instead, and cannot be saved.
 */
/datum/json_savefile
	var/path = "" as text
	VAR_PRIVATE/list/tree
	/// A failed read must never become a blank save at logout.
	var/load_failed = FALSE as num
	var/write_failed = FALSE as num
	/// If this is set to true, calling set_entry or remove_entry will automatically call save(), this does not catch modifying a sub-tree, nor do I know how to do that
	var/auto_save = FALSE as num

GENERAL_PROTECT_DATUM(/datum/json_savefile)

/datum/json_savefile/New(path as text)
	src.path = path
	tree = list()
	if(path && fexists(path))
		load()

/**
 * Gets an entry from the json tree, with an optional default value.
 * If no key is specified it throws the entire tree at you instead
 */
/datum/json_savefile/proc/get_entry(key, default_value)
	if(!key)
		return tree
	return (key in tree) ? tree[key] : default_value

/// Sets an entry in the tree to the given value
/datum/json_savefile/proc/set_entry(key, value)
	set_tree_at(key, value)
	if(auto_save)
		save()

/// Removes the given key from the tree
/datum/json_savefile/proc/remove_entry(key)
	if(key)
		remove_tree(key)
	if(auto_save)
		save()

/// Wipes the entire tree
/datum/json_savefile/proc/wipe()
	tree?.Cut()

/datum/json_savefile/proc/load()
	if(!path || !fexists(path))
		return FALSE
	try
		load_failed = TRUE
		var/list/decoded = json_decode(rustg_file_read(path))
		if(!islist(decoded))
			log_world("Expected a JSON tree at '[path]'. Refusing to replace it.")
			return FALSE
		set_tree(decoded)
		load_failed = FALSE
		return TRUE
	catch(var/exception/err)
		report_caught_exception(err, "failed to load json savefile at '[path]'")
		return FALSE

/datum/json_savefile/proc/save()
	if(!path || load_failed)
		return FALSE
	write_failed = TRUE
	try
		var/write_error = rustg_file_write(json_encode(tree, JSON_PRETTY_PRINT), path)
		if(length(write_error))
			log_world("Unable to write JSON savefile at '[path]': [write_error]")
			return FALSE
	catch(var/exception/err)
		report_caught_exception(err, "failed to write JSON savefile at '[path]'")
		return FALSE
	write_failed = FALSE
	return TRUE

/// Writes the entire JSON tree back into a BYOND savefile.
/// This is the reverse of import_byond_savefile() and is used by the admin save conversion verb.
/// Nested lists become savefile directories; all other values are written as savefile entries.
/datum/json_savefile/proc/export_to_byond_savefile(savefile/savefile)
	_write_subtree_to_savefile(savefile, "", tree)

/// Recursive helper: walks 'subtree' and writes each key under 'path_prefix' in the savefile.
/datum/json_savefile/proc/_write_subtree_to_savefile(savefile/savefile, path_prefix, list/subtree)
	for(var/key, value in subtree)
		var/full_path = "[path_prefix]/[key]"
		// Only recurse if value is a non-empty associative list (JSON object).
		// A regular list (JSON array) has no associations, so value[first_item] == null.
		// Writing a regular list as a subdirectory would corrupt it on re-import
		// (each element becomes a key with null value instead of an array entry).
		var/first_key = islist(value) && length(value) ? value[1] : null
		if(istext(first_key) && value[first_key] != null)
			// Non-empty associative list → savefile subdirectory.
			_write_subtree_to_savefile(savefile, full_path, value)
		else
			// Primitive, empty list, or regular (non-associative) list → direct value.
			savefile.cd = full_path
			WRITE_FILE(savefile, value)

/// Traverses the entire dir tree of the given savefile and dynamically assembles the tree from it
/datum/json_savefile/proc/import_byond_savefile(savefile/savefile)
	clear_tree()
	var/list/dirs_to_go = list("/" = tree)
	while(length(dirs_to_go))
		var/dir = dirs_to_go[1]
		var/list/region = dirs_to_go[dir]
		dirs_to_go.Cut(1, 2)
		savefile.cd = dir
		for(var/entry in savefile.dir)
			var/entry_value
			savefile.cd = "[dir]/[entry]"
			//eof refers to the path you are cd'ed into, not the savefile as a whole. being false right after cding into an entry means this entry has no buffer, which only happens with nested save file directories
			if (savefile.eof)
				region[entry] = list()
				dirs_to_go["[dir]/[entry]"] = region[entry]
				continue
			READ_FILE(savefile, entry_value) //we are cd'ed to the entry, so we don't need to specify a path to read from
			region[entry] = entry_value

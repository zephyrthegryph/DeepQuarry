// The one way text becomes a path (runtime/docs/typed_contracts.md section 8): text2path() is called only here (the `open_call` lint).
// A path read from text may be any proc as well as any type, so a value made by text2path() could reach every proc through call() and
// the type analysis could bound no call by a computed proc. These helpers return a type path only, or say whether a path exists; the
// admin's Call Proc alone takes a global proc by name (admin_global_proc()).

/// The type path `text` names, or null: never a proc or verb path. Each test below narrows the value to a type for the analysis
/// (runtime/crates/type-infer reads the two-argument ispath() like istype()).
/proc/text2type(text)
	var/path = text2path(text)
	if(ispath(path, /datum))
		return path
	if(ispath(path, /client))
		return path
	if(ispath(path, /list))
		return path
	return null

/// Whether `text` names a path that exists (a type, or a proc or verb branch such as "/mob/proc/x"). The path itself is not returned.
/proc/path_text_exists(text)
	return !isnull(text2path(text))

/// The global proc an admin's Call Proc names, or null (`WrapAdminProcCall()`). This is the one open boundary: the name is text the
/// admin typed, so the proc may be any global proc, and runtime/crates/type-infer treats a call by it as reaching every proc
/// (runtime/docs/typed_contracts.md section 8). Nothing else may call it.
/proc/admin_global_proc(name)
	return text2path("/proc/[name]")

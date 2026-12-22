/**
 * # asset_cache_item
 *
 * An internal datum containing info on items in the asset cache. Mainly used to cache md5 info for speed.
 */
/datum/asset_cache_item
	/// the name of this asset item, becomes the key in SSassets.cache list
	var/name as text|null
	/// md5() of the file this asset item represents.
	var/hash //: text
	/// the file this asset represents
	/// The file the asset represents: a file, an icon or a path, as the registering code handed it.
	var/resource //: text|/file|/icon|null
	/// our file extension e.g. .png, .gif, etc
	var/ext = "" as text
	/// Should this file also be sent via the legacy browse_rsc system
	/// when cdn transports are enabled?
	var/legacy = FALSE as num
	/// Used by the cdn system to keep legacy css assets with their parent
	/// css file. (css files resolve urls relative to the css file, so the
	/// legacy system can't be used if the css file itself could go out over
	/// the cdn)
	var/namespace = null //: text|null
	/// True if this is the parent css or html file for an asset's namespace
	var/namespace_parent = FALSE as num
	/// TRUE for keeping local asset names when browse_rsc backend is used
	var/keep_local_name = FALSE as num

///pass in a valid file_hash if you have one to save it from needing to do it again.
///pass in a valid dmi file path string e.g. "icons/path/to/dmi_file.dmi" to make generating the hash less expensive
/datum/asset_cache_item/New(name as text, file /*: text|/file|/icon */, file_hash as text, dmi_file_path as text)
	// A compiled-in resource is the same bytes for the whole build, so its
	// hash is kept in the cross-round cache (asset_cache_known_hash()).
	var/compiled = isfile(file)
	if(!compiled)
		file = fcopy_rsc(file)
	if(!file_hash && compiled)
		file_hash = asset_cache_known_hash(name)

	if(length(file) == 0)
		log_asset("WARNING: [name] is an empty file, this is almost certainly not intended and could indicate a bad boot!")
		message_admins("ASSET WARNING: [name] is an empty file, this is almost certainly not intended and could indicate a bad boot!")

	hash = file_hash
	//the given file is directly from a dmi file and is thus in the rsc already, we know that its file_hash will be correct
	if(!hash)
		if(dmi_file_path)
			hash = md5(file)
		else
			hash = md5asfile(file) //icons sent to the rsc md5 incorrectly when theyre given incorrect data
	if(!hash)
		hash = md5(fcopy_rsc(file))
		if (!hash)
			CRASH("invalid asset sent to asset cache")
		log_runtime("asset cache unexpected success of second fcopy_rsc")
	if(compiled)
		asset_cache_remember_hash(name, hash)
	src.name = name
	var/extstart = findlasttext(name, ".")
	if(extstart)
		ext = ".[copytext(name, extstart+1)]"
	resource = file

/datum/asset_cache_item/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	return FALSE

/datum/asset_cache_item/CanProcCall(procname as text)
	return FALSE

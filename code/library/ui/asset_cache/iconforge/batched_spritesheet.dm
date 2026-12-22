#define SPR_SIZE "size_id"
#define SPR_IDX "position"
#define CACHE_WAIT "wait"
#define CACHE_INVALID TRUE
#define CACHE_VALID FALSE
/// This is used to invalidate the cache if something changes on the DM side. For example, if the CSS generator was changed.
#define SPRITESHEET_SYSTEM_VERSION 1

/datum/asset/spritesheet_batched
	var/queued_generation_active = FALSE as num
	_abstract = /datum/asset/spritesheet_batched
	var/name as text|null
	/// list("32x32")
	var/list/sizes //: list(text = json)
	/// "foo_bar" -> list("32x32", 5, entry_obj)
	var/list/sprites //: list(text = json)

	// "foo_bar" -> entry_obj
	var/list/entries //: list(text = list(text = json)|null)

	/// JSON encoded version of entries.
	var/entries_json = null as text|null
	/// TRUE once create_spritesheets() has run (at the first realize_spritesheets(), not at register()).
	var/entries_created = FALSE as num

	/// If this spritesheet exists in a completed state.
	var/fully_generated = FALSE as num

	/// If this asset should be fully loaded on new
	/// Defaults to false so we can process this stuff nicely
	var/load_immediately = FALSE as num
	/// If we should avoid propogating 'invalid dir' errors from rust-g. Because sometimes, you just don't know what dirs are valid.
	var/ignore_dir_errors = FALSE as num

	/// Forces use of the smart cache. This is for unit tests, please respect the config <3
	var/force_cache = FALSE as num

	/// If there is currently an async job, its ID
	var/job_id = null //: text|null
	/// If there is currently an async cache job, its ID.
	var/cache_job_id = null //: text|null

	// Fields to store async cache task inputs.
	var/cache_data = null //: text|null
	var/list/cache_sizes_data = null //: list(text = json)
	var/list/cache_sprites_data = null //: list(text = json)
	var/cache_input_hash = null //: text|null
	var/cache_dmi_hashes = null //: list(text = text)|null
	var/cache_dmi_hashes_json = null as text|null
	/// Used to prevent async cache refresh jobs from looping on failure.
	var/cache_result = null //: num|text|null
	var/getting_genned = FALSE as num
	/// The entry_sources() still being built (build_entries()), and the next one to build.
	var/list/pending_sources //: list(path|text|/datum)
	var/next_source = 1 as num

/datum/asset/spritesheet_batched/proc/should_load_immediately() as num
#ifdef DO_NOT_DEFER_ASSETS
	return TRUE
#else
	return load_immediately
#endif

/// Returns true if the cache should be invalidated/doesn't exist.
/datum/asset/spritesheet_batched/should_refresh(yield as num)
	. = CACHE_INVALID // in the case of any errors, we need to regenerate.
	if(!fexists("[ASSET_CROSS_ROUND_SMART_CACHE_DIRECTORY]/spritesheet_cache.[name].json"))
		return CACHE_INVALID
	if(!fexists("[SPRITESHEET_DIR]spritesheet_[name].css"))
		return CACHE_INVALID
	if(isnull(cache_data) || isnull(cache_dmi_hashes_json))
		cache_data = rustg_file_read("[ASSET_CROSS_ROUND_SMART_CACHE_DIRECTORY]/spritesheet_cache.[name].json")
		if(!findtext(cache_data, "{", 1, 2)) // cache isn't valid JSON
			log_asset("Cache for spritesheet_[name] was not valid JSON. This is abnormal. Likely tampered with or IO failure.")
			return CACHE_INVALID
		var/cache_json = json_decode(cache_data)
		// Best to invalidate if rustg updates, since the way icons are handled can change.
		var/cached_rustg_version = cache_json["rustg_version"]
		if(isnull(cached_rustg_version))
			log_asset("Cache for spritesheet_[name] did not contain a rustg_version!")
			return CACHE_INVALID
		var/rustg_version = rustg_get_version()
		if(cached_rustg_version != rustg_version)
			log_asset("Invalidated cache for spritesheet_[name] due to rustg updating from [cached_rustg_version] to [rustg_version].")
			return CACHE_INVALID
				// Invalidate cache if the DM version changes
		var/cached_dm_version = cache_json["dm_version"]
		if(isnull(cached_dm_version))
			log_asset("Cache for spritesheet_[name] did not contain a dm_version!")
			return CACHE_INVALID
		if(cached_dm_version != SPRITESHEET_SYSTEM_VERSION)
			log_asset("Invalidated cache for spritesheet_[name] due to DM spritesheet system updating from [cached_dm_version] to [SPRITESHEET_SYSTEM_VERSION].")
			return CACHE_INVALID
		var/list/cached_sizes = cache_json["sizes"]
		cache_sizes_data = cached_sizes
		var/list/cached_sprites = cache_json["sprites"]
		cache_sprites_data = cached_sprites
		cache_input_hash = cache_json["input_hash"]
		cache_dmi_hashes = cache_json["dmi_hashes"]
		if(!length(cache_dmi_hashes) || !length(cache_input_hash) || !length(cache_sizes_data) || !length(cache_sprites_data))
			log_asset("Cache for spritesheet_[name] did not contain the correct data. This is abnormal. Likely tampered with.")
			return CACHE_INVALID
		cache_dmi_hashes_json = json_encode(cache_dmi_hashes)
	var/data_out

	if(yield || !isnull(cache_job_id))
		if(isnull(cache_job_id))
			cache_job_id = rustg_iconforge_cache_valid_async(cache_input_hash, cache_dmi_hashes_json, entries_json)
		. = CACHE_WAIT // if we return during this, WAIT!!
		UNTIL((data_out = rustg_iconforge_check(cache_job_id)) != RUSTG_JOB_NO_RESULTS_YET)
		cache_job_id = null
		. = CACHE_INVALID // reset back to normal, invalid on CRASH
	else
		data_out = rustg_iconforge_cache_valid(cache_input_hash, cache_dmi_hashes_json, entries_json)
	if (data_out == RUSTG_JOB_ERROR)
		CRASH("Spritesheet [name] cache JOB PANIC")
	else if(!findtext(data_out, "{", 1, 2))
		rustg_file_write(cache_data, "[GLOB.log_directory]/spritesheet_cache_debug.[name].json")
		rustg_file_write(entries_json, "[GLOB.log_directory]/spritesheet_debug_[name].json")
		CRASH("Spritesheet [name] cache check UNKNOWN ERROR: [data_out]")
	var/result = json_decode(data_out)
	var/fail = result["fail_reason"]
	if(length(fail) || result["result"] != "1")
		if(findtextEx(fail, "ERROR:"))
			CRASH("Spritesheet [name] cache check UNKNOWN [fail]")
		log_asset("Invalidated cache for spritesheet_[name]: [fail]")
		return CACHE_INVALID
	// Populate the sizes and sprites list.
	sizes = cache_sizes_data
	sprites = cache_sprites_data
	log_asset("Validated cache for spritesheet_[name]!")
	return CACHE_VALID

/// Consumes the temporary icon. The sheet keeps only the serialized drawing instructions.
/datum/asset/spritesheet_batched/proc/insert_icon(sprite_name as text, datum/universal_icon/entry) as null
	if(!istext(sprite_name) || !length(sprite_name))
		CRASH("Invalid sprite_name \"[sprite_name]\" given to insert_icon()! Providing non-strings will break icon generation.")
	if(!istype(entry))
		CRASH("Invalid type provided to insert_icon()! Value: [entry] (type: [entry?.type])")
	LAZYSET(entries, sprite_name, entry.to_list())
	qdel(entry)

/datum/asset/spritesheet_batched/register()
	SHOULD_NOT_OVERRIDE(TRUE)

	if (!name)
		CRASH("spritesheet [type] cannot register without a name")

	// The input data is made when the sheet is realized (realize_spritesheets()): a deferred sheet builds it in the asset loading service after boot,
	// not in the Assets system's init (the vending sheet makes and deletes every vending machine type to list their products, ~3 s of boot).
	if(should_load_immediately())
		build_entries(budgeted = FALSE)
		realize_spritesheets(yield = FALSE)
	else
		SSasset_loading.queue_asset(src)

/datum/asset/spritesheet_batched/unregister()
	CRASH("unregister() called on batched spritesheet! Bad!")

/// Call insert_icon or insert_all_icons here, building a spritesheet!
/datum/asset/spritesheet_batched/proc/create_spritesheets() as num
	CRASH("create_spritesheets() not implemented for [type]!")

/// The inputs a large sheet builds its entries from, one at a time (add_entry_for()), so the asset loader spreads the work over
/// ticks instead of stalling the round start. Null (the default): the sheet builds every entry at once in create_spritesheets().
/datum/asset/spritesheet_batched/proc/entry_sources() as /list /*returns: list(path)*/
	return null

/// Inserts the entries for one of entry_sources().
/datum/asset/spritesheet_batched/proc/add_entry_for(source) as null
	return

/// Builds the sheet's entries; `budgeted` stops when the tick is over budget and picks up where it left off on the next call.
/// TRUE once every entry is in.
/datum/asset/spritesheet_batched/proc/build_entries(budgeted as num) as num
	if(entries_created)
		return TRUE
	if(isnull(pending_sources))
		pending_sources = entry_sources()
		if(isnull(pending_sources))
			entries_created = TRUE
			create_spritesheets()
			return TRUE
	while(next_source <= length(pending_sources))
		add_entry_for(pending_sources[next_source++])
		if(budgeted && KERNEL_OVER_BUDGET)
			return FALSE
	entries_created = TRUE
	pending_sources = null
	return TRUE

/datum/asset/spritesheet_batched/proc/insert_all_icons(prefix as text, icon/I, list/directions /*: list(num) */, prefix_with_dirs = TRUE as num) as null
	if (length(prefix))
		prefix = "[prefix]-"

	if (!directions)
		directions = list(SOUTH)

	for (var/icon_state_name in icon_states_fast(I))
		for (var/direction in directions)
			var/prefix2 = (directions.len > 1 && prefix_with_dirs) ? "[dir2text(direction)]-" : ""
			insert_icon("[prefix][prefix2][icon_state_name]", uni_icon(I, icon_state_name, direction))

/datum/asset/spritesheet_batched/proc/realize_spritesheets(yield as num) as null
	if(fully_generated)
		finish_queued_generation()
		return
	if(!entries_created)
		// The input data, compared with the cache below. A deferred sheet makes it inside the asset loading service's generation: a fault here
		// (a runtime, or a stack_trace() inside the service's try) must still end this sheet's generation, or the service's count of sheets in
		// flight stays up and deferred assets never settle.
		try
			build_entries(budgeted = FALSE) // the rest of it, when the asset loader built part a step at a time
		catch(var/exception/fault)
			realize_failed()
			report_caught_exception(fault, "spritesheet [name] ([type]): build_entries()")
			return
	if(!length(entries))
		realize_failed()
		CRASH("Spritesheet [name] ([type]) is empty! What are you doing?")

	if(getting_genned)
		stack_trace("Spritesheet batching has been called twice. This is illegal!")
	if(isnull(entries_json))
		entries_json = json_encode(entries)

	if(isnull(cache_result))
		cache_result = should_refresh(yield)
		if(cache_result == CACHE_WAIT) // sleep interrupted by MC. We'll get queried again later.
			cache_result = null
			finish_queued_generation()
			SSasset_loading.queue_asset(src)
			return

	// read_from_cache returns false if config is disabled, otherwise it fully loads the spritesheet.
	if (cache_result == CACHE_VALID && read_from_cache())
		SSasset_loading.dequeue_asset(src)
		fully_generated = TRUE
		finish_queued_generation()
		return
	// Remove the cache, since it's invalid if we get to this point.
	fdel("[ASSET_CROSS_ROUND_SMART_CACHE_DIRECTORY]/spritesheet_cache.[name].json")

	var/do_cache = CONFIG_GET(flag/smart_cache_assets) || force_cache
	var/data_out
	if(yield || !isnull(job_id))
		if(isnull(job_id))
			getting_genned = TRUE
			job_id = rustg_iconforge_generate_async(SPRITESHEET_DIR, name, entries_json, do_cache, FALSE, TRUE)
		UNTIL((data_out = rustg_iconforge_check(job_id)) != RUSTG_JOB_NO_RESULTS_YET)
		getting_genned = FALSE
	else
		data_out = rustg_iconforge_generate(SPRITESHEET_DIR, name, entries_json, do_cache, FALSE, TRUE)
	if (data_out == RUSTG_JOB_ERROR)
		CRASH("Spritesheet [name] JOB PANIC")
	else if(!findtext(data_out, "{", 1, 2))
		rustg_file_write(entries_json, "[GLOB.log_directory]/spritesheet_debug_[name].json")
		CRASH("Spritesheet [name] UNKNOWN ERROR: [data_out]")
	var/data = json_decode(data_out)
	var/list/decoded_sizes = data["sizes"]
	sizes = decoded_sizes
	var/list/decoded_sprites = data["sprites"]
	sprites = decoded_sprites
	var/input_hash = data["sprites_hash"]
	var/dmi_hashes = data["dmi_hashes"] // this only contains values if do_cache is TRUE.

	for(var/size_id in sizes)
		var/png_name = "[name]_[size_id].png"
		var/file_directory = "[SPRITESHEET_DIR][png_name]"
		var/file_hash = rustg_hash_file(RUSTG_HASH_MD5, file_directory)
		SSassets.register_asset(png_name, fcopy_rsc(file_directory), file_hash)
		if(CONFIG_GET(flag/save_spritesheets))
			save_to_logs(file_name = png_name, file_location = file_directory)
	var/css_name = "spritesheet_[name].css"
	var/file_directory = "[SPRITESHEET_DIR][css_name]"

	fdel(file_directory)
	var/css = generate_css()
	rustg_file_write(css, file_directory)
	var/css_hash = rustg_hash_string(RUSTG_HASH_MD5, css)
	SSassets.register_asset(css_name, fcopy_rsc(file_directory), file_hash=css_hash)

	if(CONFIG_GET(flag/save_spritesheets))
		save_to_logs(file_name = css_name, file_location = file_directory)

	if (do_cache)
		write_cache_meta(input_hash, dmi_hashes)
	fully_generated = TRUE
	finish_queued_generation()
	// If we were ever in there, remove ourselves
	SSasset_loading.dequeue_asset(src)
	if(data["error"] && !(ignore_dir_errors && findtext(data["error"], "is not in the set of valid dirs")))
		CRASH("Error during spritesheet generation for [name]: [data["error"]]")

/datum/asset/spritesheet_batched/queued_generation()
	if(queued_generation_active)
		return
	queued_generation_active = TRUE
	SSasset_loading.assets_generating++
	INVOKE_ASYNC(src, PROC_REF(realize_spritesheets), TRUE) // The proc is called inside a subsystem and waits with an UNTIL // ALLOW(scheduler): realize_spritesheets waits with UNTIL

/// The sheet cannot be built: its queued generation ends (the asset loading service's count of sheets in flight goes back down) and it leaves the
/// queue. The sheet stays unbuilt; what asks for it later builds it again (ensure_ready()), and that may report the same fault.
/datum/asset/spritesheet_batched/proc/realize_failed() as null
	entries_created = FALSE
	entries = null
	pending_sources = null
	next_source = 1
	finish_queued_generation()
	SSasset_loading.dequeue_asset(src)

/datum/asset/spritesheet_batched/proc/finish_queued_generation() as null
	if(!queued_generation_active)
		return
	queued_generation_active = FALSE
	SSasset_loading.assets_generating = max(SSasset_loading.assets_generating - 1, 0)

/datum/asset/spritesheet_batched/ensure_ready()
	// A queued async generation may be in flight: wait for that job instead of
	// re-entering realize_spritesheets() and polling the same job twice.
	if(getting_genned)
		UNTIL(!getting_genned)
	if(!fully_generated)
		realize_spritesheets(yield = FALSE)
	return ..()

/datum/asset/spritesheet_batched/send(client/client)
	if (!name)
		return

	var/list/all = list("spritesheet_[name].css")
	for(var/size_id in sizes)
		all += "[name]_[size_id].png"
	. = SSassets.send_assets(client, all)

/datum/asset/spritesheet_batched/get_url_mappings()
	if (!name)
		return

	. = list("spritesheet_[name].css" = SSassets.get_asset_url("spritesheet_[name].css"))
	for(var/size_id in sizes)
		.["[name]_[size_id].png"] = SSassets.get_asset_url("[name]_[size_id].png")

/datum/asset/spritesheet_batched/proc/generate_css() as text
	var/list/out /*: list(text) */ = list()

	for (var/size_id in sizes)
		var/size_split = splittext(size_id, "x")
		var/width = text2num(size_split[1])
		var/height = text2num(size_split[2])
		out += ".[name][size_id]{display:inline-block;width:[width]px;height:[height]px;background-image:url('[get_background_url("[name]_[size_id].png")]');background-repeat:no-repeat;}"

	for (var/sprite_id in sprites)
		var/sprite = LAZYACCESS(sprites, sprite_id)
		var/size_id = sprite[SPR_SIZE]
		var/idx = sprite[SPR_IDX]

		var/size_split = splittext(size_id, "x")
		var/width = text2num(size_split[1])
		var/x = idx * width
		var/y = 0

		out += ".[name][size_id].[sprite_id]{background-position:-[x]px -[y]px;}"

	return out.Join("\n")

/datum/asset/spritesheet_batched/proc/read_from_cache() as num
	if(!CONFIG_GET(flag/smart_cache_assets) && !force_cache)
		return FALSE
	// this is already guaranteed to exist.
	var/css_name = "spritesheet_[name].css"
	var/css_file_directory = "[SPRITESHEET_DIR][css_name]"

	// sizes gets filled during should_refresh()
	for(var/size_id in sizes)
		var/fname = "[SPRITESHEET_DIR][name]_[size_id].png"
		if(!fexists(fname))
			return FALSE

	var/css_hash = rustg_hash_file(RUSTG_HASH_MD5, css_file_directory)
	SSassets.register_asset(css_name, fcopy_rsc(css_file_directory), file_hash=css_hash)
	for(var/size_id in sizes)
		var/fname = "[SPRITESHEET_DIR][name]_[size_id].png"
		var/hash = rustg_hash_file(RUSTG_HASH_MD5, fname)
		SSassets.register_asset("[name]_[size_id].png", fcopy_rsc(fname), file_hash=hash)

	if(CONFIG_GET(flag/save_spritesheets))
		save_to_logs(file_name = css_name, file_location = css_file_directory)

	return TRUE

/// Returns the URL to put in the background:url of the CSS asset
/datum/asset/spritesheet_batched/proc/get_background_url(asset as text) as text
	return SSassets.get_asset_url(asset)

/datum/asset/spritesheet_batched/proc/write_cache_meta(input_hash, dmi_hashes) as null
	var/list/cache_data = list(
		"input_hash" = input_hash,
		"dmi_hashes" = dmi_hashes,
		"sizes" = (sizes || list()),
		"sprites" = (sprites || list()),
		"rustg_version" = rustg_get_version(),
		"dm_version" = SPRITESHEET_SYSTEM_VERSION,
	)
	rustg_file_write(json_encode(cache_data), "[ASSET_CROSS_ROUND_SMART_CACHE_DIRECTORY]/spritesheet_cache.[name].json")

/**
 * Third party helpers
 * ===================
 */

/datum/asset/spritesheet_batched/proc/css_filename() as text
	return SSassets.get_asset_url("spritesheet_[name].css")

/datum/asset/spritesheet_batched/proc/icon_tag(sprite_name /*: text */) as text
	var/sprite = LAZYACCESS(sprites, sprite_name)
	if (!sprite)
		return null
	var/size_id = sprite[SPR_SIZE]
	return "<span class='[name][size_id] [sprite_name]'></span>"

/datum/asset/spritesheet_batched/proc/icon_class_name(sprite_name /*: text */) as text
	var/sprite = LAZYACCESS(sprites, sprite_name)
	if (!sprite)
		return null
	var/size_id = sprite[SPR_SIZE]
	return "[name][size_id] [sprite_name]"

/**
 * Returns the size class (ex design32x32) for a given sprite's icon
 *
 * Arguments:
 * * sprite_name - The sprite to get the size of
 */
/datum/asset/spritesheet_batched/proc/icon_size_id(sprite_name as text) as text
	var/sprite = LAZYACCESS(sprites, sprite_name)
	if (!sprite)
		return null
	var/size_id = sprite[SPR_SIZE]
	return "[name][size_id]"

#undef SPR_SIZE
#undef SPR_IDX
#undef CACHE_WAIT
#undef CACHE_INVALID
#undef CACHE_VALID
#undef SPRITESHEET_SYSTEM_VERSION

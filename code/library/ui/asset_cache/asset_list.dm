/// SPRITESHEET_DIR: data/spritesheets/, or the `spritesheet-dir` world param (which
/// must end in a slash). Read once.
/proc/spritesheet_dir() as text
	var/static/dir
	if(isnull(dir))
		dir = world.params?["spritesheet-dir"] || "data/spritesheets/"
	return dir

//These datums are used to populate the asset cache, the proc "register()" does this.
//Place any asset datums you create in asset_list_items.dm

//all of our asset datums, used for referring to these later
GLOBAL_LIST_EMPTY(asset_datums) //: list(path = /datum/asset)

/// The identity of this build for the cross-round asset cache: the commit,
/// the compiler, and a hash of every compiled .dmb and .rsc in the working
/// directory (code and resources). A cache written by another build is stale.
/proc/asset_cache_build_key() as text
	var/static/key
	if(!isnull(key))
		return key
	var/list/parts /*: list(text) */ = list("[GLOB.revdata?.commit]", "[DM_VERSION].[DM_BUILD]")
	var/list/files = sortList(flist("./"))
	for(var/file in files)
		var/extension = lowertext(copytext(file, -4))
		if(extension != ".dmb" && extension != ".rsc")
			continue
		if(findtext(file, ".dyn.rsc"))
			continue // runtime resources change during the round
		parts += "[file]=[rustg_hash_file(RUSTG_HASH_XXH64, file)]"
	key = parts.Join("|")
	return key

/// Wipes the cross-round asset cache once per boot if it was written by a
/// different build (asset_cache_build_key()), and stamps it with this one.
/proc/asset_cache_validate() as null
	var/static/validated = FALSE
	if(validated)
		return
	validated = TRUE
	var/stamp_file = "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/build_key.txt"
	var/key = asset_cache_build_key()
	if(fexists(stamp_file) && rustg_file_read(stamp_file) == key)
		return
	fdel("[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/")
	rustg_file_write(key, stamp_file)

/// name -> md5 of compiled-in asset files, kept across boots of one build
/// (the cache directory is wiped when the build changes).
GLOBAL_LIST(asset_known_hashes) //: list(text = text)
GLOBAL_VAR_INIT(asset_known_hashes_dirty, FALSE) //: num|null

/proc/asset_cache_known_hash(name as text) as text
	if(!CONFIG_GET(flag/cache_assets))
		return null
	if(isnull(GLOB.asset_known_hashes))
		asset_cache_validate()
		GLOB.asset_known_hashes = list()
		var/path = "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/hashes.json"
		if(fexists(path))
			var/list/loaded /*: json */ = json_decode(rustg_file_read(path))
			if(islist(loaded))
				GLOB.asset_known_hashes = loaded
	return GLOB.asset_known_hashes[name]

/proc/asset_cache_remember_hash(name as text, hash as text) as null
	if(!CONFIG_GET(flag/cache_assets) || isnull(GLOB.asset_known_hashes))
		return
	if(GLOB.asset_known_hashes[name] == hash)
		return
	GLOB.asset_known_hashes[name] = hash
	GLOB.asset_known_hashes_dirty = TRUE

/// Writes the hash table if it changed (SSassets init end).
/proc/asset_cache_save_hashes() as null
	if(!GLOB.asset_known_hashes_dirty)
		return
	GLOB.asset_known_hashes_dirty = FALSE
	rustg_file_write(json_encode(GLOB.asset_known_hashes), "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/hashes.json")

//get an assetdatum or make a new one
//does NOT ensure it's filled, if you want that use get_asset_datum()
/proc/load_asset_datum(type /*: path /datum/asset */) as /datum/asset
	return GLOB.asset_datums[type] || new type()

/proc/get_asset_datum(type /*: path */) as /datum/asset
	var/datum/asset/loaded_asset = GLOB.asset_datums[type] || new type()
	return loaded_asset.ensure_ready()

/datum/asset
	var/_abstract = /datum/asset //: path

	/// Whether or not this asset should be loaded in the "early assets" SS
	var/early = FALSE as num

	/// Whether or not this asset can be cached across rounds of the same commit under the `CACHE_ASSETS` config.
	/// This is not a *guarantee* the asset will be cached. Not all asset subtypes respect this field, and the
	/// config can, of course, be disabled.
	/// Disable this if your asset can change between rounds on the same exact version of the code.
	var/cross_round_cachable = FALSE as num

/datum/asset/New()
	GLOB.asset_datums[type] = src // ALLOW(registry): GLOB.asset_datums is the REGISTRY_TYPE store for /datum/asset (registry_types.dm): one registered instance per type
	register()

/// Stub that allows us to react to something trying to get us
/// Not useful here, more handy for sprite sheets
/datum/asset/proc/ensure_ready() as /datum/asset
	return src

/// Stub to hook into if your asset is having its generation queued by SSasset_loading
/datum/asset/proc/queued_generation() as null
	CRASH("[type] inserted into SSasset_loading despite not implementing /proc/queued_generation")

/datum/asset/proc/get_url_mappings() as /list /*returns: list(text = text)*/
	return list()

/// The URL mappings of an asset type for one transport type, as the url-encoded JSON payload of an `asset/mappings` message (each window
/// wraps it in its own envelope, tgui_window.dm wrap_message()): regenerating an asset drops them all.
DECLARE_SHARED_CACHE(asset_url_mappings, GLOBAL_PROC_REF(build_asset_url_mappings), SC_EXPLICIT) //: list(text = text)

/proc/build_asset_url_mappings(datum/asset/asset) as text
	return url_encode(json_encode(asset.get_url_mappings()))

/// The cached, encoded payload of this asset's `asset/mappings` message.
/datum/asset/proc/get_encoded_url_mappings() as text
	return CACHED_KEY(asset_url_mappings, "[type]|[SSassets.transport_type()]", src)

/datum/asset/proc/register() as null
	return

/datum/asset/proc/send(client /*: /client */) /*returns: num|list(text|list(text))*/
	return

/// Returns whether or not the asset should attempt to read from cache
/datum/asset/proc/should_refresh() as num|text
	return !cross_round_cachable || !CONFIG_GET(flag/cache_assets)

/// Immediately regenerate the asset, overwriting any cache.
/datum/asset/proc/regenerate() as null
	SHOULD_CALL_PARENT(FALSE)
	unregister()
	INVALIDATE_SHARED_CACHE(asset_url_mappings)
	register()

/// Unregisters any assets from the transport.
/datum/asset/proc/unregister() as null
	SHOULD_CALL_PARENT(FALSE)
	CRASH("unregister() not implemented for asset [type]!")

/// Simply takes any generated file and saves it to the round-specific /logs folder. Useful for debugging potential issues with spritesheet generation/display.
/// Only called when the SAVE_SPRITESHEETS config option is uncommented.
/datum/asset/proc/save_to_logs(file_name as text, file_location as text) as null
	var/asset_path = "[GLOB.log_directory]/generated_assets/[file_name]"
	fdel(asset_path) // just in case, sadly we can't use rust_g stuff here.
	fcopy(file_location, asset_path)

/// If you don't need anything complicated.
/datum/asset/simple
	_abstract = /datum/asset/simple
	/// list of assets for this datum in the form of:
	/// asset_filename = asset_file. At runtime the asset_file will be
	/// converted into a asset_cache datum.
	/// name => the file the subtype lists, replaced by its /datum/asset_cache_item when the asset registers.
	var/assets //: list(text = text|/icon|/file|/datum/asset_cache_item)|null
	/// Set to true to have this asset also be sent via the legacy browse_rsc
	/// system when cdn transports are enabled?
	var/legacy = FALSE as num
	/// TRUE for keeping local asset names when browse_rsc backend is used
	var/keep_local_name = FALSE as num

/datum/asset/simple/register()
	for(var/asset_name in assets)
		var/datum/asset_cache_item/ACI = SSassets.register_asset(asset_name, assets[asset_name])
		if(!istype(ACI))
			log_asset("ERROR: Invalid asset: [type]:[asset_name]:[ACI]")
			continue
		if(legacy)
			ACI.legacy = legacy
		if(keep_local_name)
			ACI.keep_local_name = keep_local_name
		assets[asset_name] = ACI

/datum/asset/simple/send(client /*: /client */)
	. = SSassets.send_assets(client, assets || list())

/datum/asset/simple/get_url_mappings()
	. = list()
	for (var/asset_name in assets)
		.[asset_name] = SSassets.get_asset_url(asset_name, assets[asset_name])

/datum/asset/simple/unregister()
	for (var/asset_name in assets)
		SSassets.unregister_asset(asset_name)

// For registering or sending multiple others at once
/datum/asset/group
	_abstract = /datum/asset/group
	var/list/children //: list(path)

/datum/asset/group/register()
	for(var/type in children)
		load_asset_datum(type)

/datum/asset/group/send(client/C)
	for(var/type in children)
		var/datum/asset/A = get_asset_datum(type)
		. = A.send(C) || .

/datum/asset/group/get_url_mappings()
	. = list()
	for(var/type in children)
		var/datum/asset/A = get_asset_datum(type)
		. += A.get_url_mappings()

/datum/asset/group/unregister()
	for(var/type in children)
		var/datum/asset/A = get_asset_datum(type)
		A.unregister()

// spritesheet implementation - coalesces various icons into a single .png file
// and uses CSS to select icons out of that file - saves on transferring some
// 1400-odd individual PNG files
#define SPR_SIZE 1
#define SPR_IDX 2
#define SPRSZ_COUNT 1
#define SPRSZ_ICON 2
#define SPRSZ_STRIPPED 3

/datum/asset/spritesheet
	_abstract = /datum/asset/spritesheet
	cross_round_cachable = TRUE
	var/name as text|null
	/// List of arguments to pass into queuedInsert
	/// Exists so we can queue icon insertion, mostly for stuff like preferences
	var/list/to_generate //: list(text = list(text|num|/file|/icon))
	var/list/sizes /* "32x32" -> list(10, icon/normal, icon/stripped) */ //: list(text = list(num|/icon|null))
	var/list/sprites /* "foo_bar" -> list("32x32", 5) */ //: list(text = list(num|text))
	var/list/spritesheets_needed //: list(text)
	var/generating_cache = FALSE as num
	var/fully_generated = FALSE as num
	/// If this asset should be fully loaded on new
	/// Defaults to false so we can process this stuff nicely
	var/load_immediately = FALSE as num
	/// Allows resizing all icons it comes across by a multiplier (32x32 * 2 = 64x64)
	var/resize = 1 as num
	/// If this asset should CRASH or ignore when duplicate sprite keys are added
	var/duplicates_allowed = FALSE as num
	/// Whether this sheet must be generated rather than read from the
	/// cross-round cache (null until should_refresh() first decides).
	var/cache_refresh_needed as num|null

/datum/asset/spritesheet/proc/should_load_immediately() as num
#ifdef DO_NOT_DEFER_ASSETS
	return TRUE
#else
	return load_immediately
#endif

/datum/asset/spritesheet/should_refresh()
	if (..())
		return TRUE

	// Decided once per sheet, so the answer stays the same for this run even
	// after the sheet writes its cache files. (It was one static shared by
	// every spritesheet: the first sheet's check decided for all of them.)
	if (isnull(cache_refresh_needed))
		asset_cache_validate()
		cache_refresh_needed = !fexists("[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name].css")

	return cache_refresh_needed

/datum/asset/spritesheet/unregister()
	SSassets.unregister_asset("spritesheet_[name].css")
	if(length(sizes))
		for(var/size_id in sizes)
			SSassets.unregister_asset("[name]_[size_id].png")
	else
		for(var/sheet in spritesheets_needed)
			SSassets.unregister_asset(sheet)

/datum/asset/spritesheet/regenerate()
	unregister()
	sprites = list()
	fdel("[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name].css")
	for(var/sheet in spritesheets_needed)
		fdel("[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[sheet].png")
	fdel("[SPRITESHEET_DIR]spritesheet_[name].css")
	for(var/size_id in sizes)
		fdel("[SPRITESHEET_DIR][name]_[size_id].png")
	sizes = list()
	to_generate = list()
	INVALIDATE_SHARED_CACHE(asset_url_mappings)
	fully_generated = FALSE
	var/old_load = load_immediately
	load_immediately = TRUE
	create_spritesheets()
	realize_spritesheets(yield = FALSE)
	load_immediately = old_load

/datum/asset/spritesheet/register()
	SHOULD_NOT_OVERRIDE(TRUE)

	if(!name)
		CRASH("spritesheet [type] cannot register without a name")

	if(!should_refresh() && read_from_cache())
		fully_generated = TRUE
		return

	if(CONFIG_GET(flag/cache_assets) && cross_round_cachable)
		load_immediately = TRUE

	create_spritesheets()
	if(should_load_immediately())
		realize_spritesheets(yield = FALSE)
	else
		SSasset_loading.queue_asset(src)

/datum/asset/spritesheet/proc/realize_spritesheets(yield as num) as null
	if(fully_generated)
		return
	while(length(to_generate))
		var/list/stored_args = to_generate[length(to_generate)]
		to_generate.len--
		queuedInsert(arglist(stored_args))
		if(yield && TICK_CHECK)
			return

	ensure_stripped()
	for(var/size_id in sizes)
		var/size = LAZYACCESS(sizes, size_id)
		var/file_path = size[SPRSZ_STRIPPED]
		var/file_hash = rustg_hash_file("md5", file_path)
		SSassets.register_asset("[name]_[size_id].png", file_path, file_hash=file_hash)
	var/res_name = "spritesheet_[name].css"
	var/fname = "[SPRITESHEET_DIR][res_name]"
	fdel(fname)
	var/css = generate_css()
	rustg_file_write(css, fname)
	var/css_hash = rustg_hash_string("md5", css)
	SSassets.register_asset(res_name, fcopy_rsc(fname), file_hash=css_hash)
	if(CONFIG_GET(flag/save_spritesheets))
		save_to_logs(file_name = res_name, file_location = fname)
	fdel(fname)

	if (CONFIG_GET(flag/cache_assets) && cross_round_cachable)
		write_to_cache()
	fully_generated = TRUE
	// If we were ever in there, remove ourselves
	SSasset_loading.dequeue_asset(src)

/datum/asset/spritesheet/queued_generation()
	realize_spritesheets(yield = TRUE)

/datum/asset/spritesheet/ensure_ready()
	if(!fully_generated)
		realize_spritesheets(yield = FALSE)
	return ..()

/datum/asset/spritesheet/send(client/client)
	if(!name)
		return

	if(!should_refresh())
		return send_from_cache(client)

	var/list/all = list("spritesheet_[name].css")
	for(var/size_id in sizes)
		all += "[name]_[size_id].png"
	. = SSassets.send_assets(client, all)

/datum/asset/spritesheet/get_url_mappings()
	if (!name)
		return

	if (!should_refresh())
		return get_cached_url_mappings()

	. = list("spritesheet_[name].css" = SSassets.get_asset_url("spritesheet_[name].css"))
	for(var/size_id in sizes)
		.["[name]_[size_id].png"] = SSassets.get_asset_url("[name]_[size_id].png")

/datum/asset/spritesheet/proc/ensure_stripped(sizes_to_strip = sizes) as null
	for(var/size_id in sizes_to_strip)
		var/size = sizes[size_id]
		if(size[SPRSZ_STRIPPED])
			continue

		// save flattened version
		var/fname = "[SPRITESHEET_DIR][name]_[size_id].png"
		fcopy(size[SPRSZ_ICON], fname)
		var/error = rustg_dmi_strip_metadata(fname)
		if(length(error))
			stack_trace("Failed to strip [name]_[size_id].png: [error]")

		// Difference from Beestation: Resizing handling
		var/icon/stripped = icon(fname)
		if(resize != 1)
			var/new_width = round(stripped.Width() * resize)
			var/new_height = round(stripped.Height() * resize)
			// Note: arguments MUST be strings or they don't make it past ffi
			var/error_two = rustg_dmi_resize_png(fname, "[new_width]", "[new_height]", "nearest")
			if(error_two)
				stack_trace("Failed to resize [name]_[size_id].png to [new_width]x[new_height]: [error_two]")

			size[SPRSZ_STRIPPED] = icon(fname)
		else
			size[SPRSZ_STRIPPED] = stripped

		// this is useful here for determining if weird sprite issues (like having a white background) are a cause of what we're doing DM-side or not since we can see the full flattened thing at-a-glance.
		if(CONFIG_GET(flag/save_spritesheets))
			save_to_logs(file_name = "[name]_[size_id].png", file_location = fname)

		fdel(fname)

/datum/asset/spritesheet/proc/generate_css() as text
	var/list/out /*: list(text) */ = list()

	for(var/size_id in sizes)
		var/size = LAZYACCESS(sizes, size_id)
		var/icon/tiny = size[SPRSZ_ICON]
		// Difference from Beestation: * resize on width and height
		out += ".[name][size_id]{display:inline-block;width:[round(tiny.Width() * resize)]px;height:[round(tiny.Height() * resize)]px;background:url('[get_background_url("[name]_[size_id].png")]') no-repeat;}"

	for(var/sprite_id in sprites)
		var/sprite = LAZYACCESS(sprites, sprite_id)
		var/size_id = sprite[SPR_SIZE]
		var/idx = sprite[SPR_IDX]
		var/size = LAZYACCESS(sizes, size_id)

		var/icon/tiny = size[SPRSZ_ICON]
		var/icon/big = size[SPRSZ_STRIPPED]
		// Difference from Beestation: Resizing handling
		var/per_line = big.Width() / round(tiny.Width() * resize)
		var/x = (idx % per_line) * round(tiny.Width() * resize)
		var/y = round(idx / per_line) * round(tiny.Height() * resize)

		out += ".[name][size_id].[sprite_id]{background-position:-[x]px -[y]px;}"

	return out.Join("\n")

/datum/asset/spritesheet/proc/css_cache_filename() as text
	return "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name].css"

/datum/asset/spritesheet/proc/data_cache_filename() as text
	return "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name].json"

/datum/asset/spritesheet/proc/read_from_cache() as num
	var/replaced_css = rustg_file_read("[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name].css")

	var/regex/find_background_urls = regex(@"background:url\('%(.+?)%'\)", "g")
	while (find_background_urls.Find(replaced_css))
		var/asset_id = find_background_urls.group[1]
		var/file_path = "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[asset_id]"
		// Hashing it here is a *lot* faster.
		var/hash = rustg_hash_file("md5", file_path)
		var/asset_cache_item = SSassets.register_asset(asset_id, file_path, file_hash=hash)
		var/asset_url = SSassets.get_asset_url(asset_cache_item = asset_cache_item)
		replaced_css = replacetext(replaced_css, find_background_urls.match, "background:url('[asset_url]')")
		LAZYADD(spritesheets_needed, asset_id)

	var/replaced_css_filename = "[SPRITESHEET_DIR]spritesheet_[name].css"
	var/css_hash = rustg_hash_string("md5", replaced_css)
	rustg_file_write(replaced_css, replaced_css_filename)
	SSassets.register_asset("spritesheet_[name].css", replaced_css_filename, file_hash=css_hash)

	if(CONFIG_GET(flag/save_spritesheets))
		save_to_logs(file_name = "spritesheet_[name].css", file_location = replaced_css_filename)

	fdel(replaced_css_filename)

	return TRUE

/datum/asset/spritesheet/proc/send_from_cache(client/client) /*returns: num|list(text|list(text))*/
	if (isnull(spritesheets_needed))
		stack_trace("spritesheets_needed was null when sending assets from [type] from cache")
		spritesheets_needed = list()

	return SSassets.send_assets(client, spritesheets_needed + "spritesheet_[name].css")

/// Returns the URL to put in the background:url of the CSS asset
/datum/asset/spritesheet/proc/get_background_url(asset as text) as text
	if (generating_cache)
		return "%[asset]%"
	else
		return SSassets.get_asset_url(asset)

/datum/asset/spritesheet/proc/write_to_cache() as null
	for (var/size_id in sizes)
		var/datum/asset_cache_item/temp = SSassets.cached_asset("[name]_[size_id].png")
		fcopy(temp.resource, "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name]_[size_id].png")

	generating_cache = TRUE
	var/mock_css = generate_css()
	generating_cache = FALSE

	rustg_file_write(mock_css, "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/spritesheet.[name].css")

/datum/asset/spritesheet/proc/get_cached_url_mappings() as /list /*returns: list(text = null|text)*/
	var/list/mappings /*: list(text = null|text) */ = list()
	mappings["spritesheet_[name].css"] = SSassets.get_asset_url("spritesheet_[name].css")

	for (var/asset_name in spritesheets_needed)
		mappings[asset_name] = SSassets.get_asset_url(asset_name)

	return mappings

/// Override this in order to start the creation of the spritehseet.
/// This is where all your Insert, InsertAll, etc calls should be inside.
/datum/asset/spritesheet/proc/create_spritesheets() as null
	SHOULD_CALL_PARENT(FALSE)
	CRASH("create_spritesheets() not implemented for [type]!")

/datum/asset/spritesheet/proc/Insert(sprite_name as text, icon/I, icon_state="" as text, dir=SOUTH as num, frame=1 as num, moving=FALSE as num) as null
	if(should_load_immediately())
		queuedInsert(sprite_name, I, icon_state, dir, frame, moving)
	else
		var/list/generator_args = list(args.Copy())
		LAZYADD(to_generate, generator_args)

/datum/asset/spritesheet/proc/queuedInsert(sprite_name as text, icon/I, icon_state="" as text, dir=SOUTH as num, frame=1 as num, moving=FALSE as num) as null
	I = icon(I, icon_state=icon_state, dir=dir, frame=frame, moving=moving)
	if(!I || !length(icon_states_fast(I)))  // that direction or state doesn't exist
		return
	var/size_id = "[I.Width()]x[I.Height()]"
	var/size = LAZYACCESS(sizes, size_id)

	if(LAZYACCESS(sprites, sprite_name))
		if(duplicates_allowed)
			return // No crash
		CRASH("duplicate sprite \"[sprite_name]\" in sheet [name] ([type])")

	if(size)
		var/position = size[SPRSZ_COUNT]++
		// Icons are essentially representations of files + modifications
		// Because of this, byond keeps them in a cache. It does this in a really dumb way tho
		// It's essentially a FIFO queue. So after we do icon() some amount of times, our old icons go out of cache
		// When this happens it becomes impossible to modify them, trying to do so will instead throw a
		// "bad icon" error.
		// What we're doing here is ensuring our icon is in the cache by refreshing it, so we can modify it w/o runtimes.
		var/icon/sheet = size[SPRSZ_ICON]
		var/icon/sheet_copy = icon(sheet)
		size[SPRSZ_STRIPPED] = null
		sheet_copy.Insert(I, icon_state=sprite_name)
		size[SPRSZ_ICON] = sheet_copy

		LAZYSET(sprites, sprite_name, list(size_id, position))
	else
		LAZYSET(sizes, size_id, size = list(1, I, null))
		LAZYSET(sprites, sprite_name, list(size_id, 0))

/datum/asset/spritesheet/proc/InsertAll(prefix as text, icon/I, list/directions /*: list(num) */) as null
	if(length(prefix))
		prefix = "[prefix]-"

	if(!directions)
		directions = list(SOUTH)

	for(var/icon_state_name in icon_states_fast(I))
		for(var/direction in directions)
			var/prefix2 = (directions.len > 1) ? "[dir2text(direction)]-" : ""
			Insert("[prefix][prefix2][icon_state_name]", I, icon_state=icon_state_name, dir=direction)

/datum/asset/spritesheet/proc/css_filename() as text
	return SSassets.get_asset_url("spritesheet_[name].css")

/datum/asset/spritesheet/proc/icon_tag(sprite_name /*: text */) as text
	var/sprite = LAZYACCESS(sprites, sprite_name)
	if(!sprite)
		return null
	var/size_id = sprite[SPR_SIZE]
	return {"<span class="[name][size_id] [sprite_name]"></span>"}

/datum/asset/spritesheet/proc/icon_class_name(sprite_name /*: text */) as text
	var/sprite = LAZYACCESS(sprites, sprite_name)
	if (!sprite)
		return null
	var/size_id = sprite[SPR_SIZE]
	return {"[name][size_id] [sprite_name]"}

/**
 * Returns the size class (ex design32x32) for a given sprite's icon
 *
 * Arguments:
 * * sprite_name - The sprite to get the size of
 */
/datum/asset/spritesheet/proc/icon_size_id(sprite_name /*: text */) as text
	var/sprite = LAZYACCESS(sprites, sprite_name)
	if (!sprite)
		return null
	var/size_id = sprite[SPR_SIZE]
	return "[name][size_id]"

#undef SPR_SIZE
#undef SPR_IDX
#undef SPRSZ_COUNT
#undef SPRSZ_ICON
#undef SPRSZ_STRIPPED

/datum/asset/spritesheet/simple
	_abstract = /datum/asset/spritesheet/simple
	var/list/assets //: list(text = /datum/asset_cache_item|/file|text|/icon)

/datum/asset/spritesheet/simple/create_spritesheets()
	for(var/key in assets)
		Insert(key, assets[key])

/datum/asset/changelog_item
	_abstract = /datum/asset/changelog_item
	var/item_filename as text|null

/datum/asset/changelog_item/New(date)
	item_filename = sanitize_filename("[date].yml")
	SSassets.register_asset(item_filename, file("html/changelogs/archive/" + item_filename))

/datum/asset/changelog_item/send(client /*: /client */)
	if (!item_filename)
		return
	. = SSassets.send_assets(client, item_filename)

/datum/asset/changelog_item/get_url_mappings()
	if (!item_filename)
		return
	. = list("[item_filename]" = SSassets.get_asset_url(item_filename))

/datum/asset/changelog_item/unregister()
	if (!item_filename)
		return
	SSassets.unregister_asset(item_filename)

//Generates assets based on iconstates of a single icon
/datum/asset/simple/icon_states
	_abstract = /datum/asset/simple/icon_states
	var/icon //: /icon|null
	var/list/directions //: list(num)
	var/frame = 1 as num
	var/movement_states = FALSE as num

	var/prefix = "default" as text //asset_name = "[prefix].[icon_state_name].png"
	var/generic_icon_names = FALSE as num //generate icon filenames using generate_asset_name() instead the above format

/datum/asset/simple/icon_states/register(_icon = icon)
	for(var/icon_state_name in icon_states_fast(_icon))
		for(var/direction in directions)
			var/asset = icon(_icon, icon_state_name, direction, frame, movement_states)
			if(!asset)
				continue
			asset = fcopy_rsc(asset) //dedupe
			var/prefix2 = (directions.len > 1) ? "[dir2text(direction)]." : ""
			var/asset_name = sanitize_filename("[prefix].[prefix2][icon_state_name].png")
			if (generic_icon_names)
				asset_name = "[generate_asset_name(asset)].png"

			SSassets.register_asset(asset_name, asset)

/datum/asset/simple/icon_states/multiple_icons
	_abstract = /datum/asset/simple/icon_states/multiple_icons
	var/list/icons //: list(/icon|/file)

/datum/asset/simple/icon_states/multiple_icons/register()
	for(var/i in icons)
		..(i)

/// Namespace'ed assets (for static css and html files)
/// When sent over a cdn transport, all assets in the same asset datum will exist in the same folder, as their plain names.
/// Used to ensure css files can reference files by url() without having to generate the css at runtime, both the css file and the files it depends on must exist in the same namespace asset datum. (Also works for html)
/// For example `blah.css` with asset `blah.png` will get loaded as `namespaces/a3d..14f/f12..d3c.css` and `namespaces/a3d..14f/blah.png`. allowing the css file to load `blah.png` by a relative url rather then compute the generated url with get_url_mappings().
/// The namespace folder's name will change if any of the assets change. (excluding parent assets)
/datum/asset/simple/namespaced
	_abstract = /datum/asset/simple/namespaced
	/// parents - list of the parent asset or assets (in name = file assoicated format) for this namespace.
	/// parent assets must be referenced by their generated url, but if an update changes a parent asset, it won't change the namespace's identity.
	var/list/parents //: list(text = /file)

/datum/asset/simple/namespaced/register()
	if(legacy)
		if(length(parents)) LAZYOR(assets, parents)
	var/list/hashlist /*: list(text) */ = list()
	var/list/created_items = list()

	var/list/sorted_assets = sortList(assets || list())
	for(var/asset_name in sorted_assets)
		var/datum/asset_cache_item/ACI = new(asset_name, sorted_assets[asset_name], prehashed_asset_hash(asset_name))
		if (!istype(ACI) || !ACI.hash)
			log_asset("ERROR: Invalid asset: [type]:[asset_name]:[ACI]")
			continue
		hashlist += ACI.hash
		created_items[asset_name] = ACI
	var/namespace = md5(hashlist.Join())

	for(var/asset_name in parents)
		var/datum/asset_cache_item/ACI = new(asset_name, LAZYACCESS(parents, asset_name))
		if (!istype(ACI) || !ACI.hash)
			log_asset("ERROR: Invalid asset: [type]:[asset_name]:[ACI]")
			continue
		ACI.namespace_parent = TRUE
		created_items[asset_name] = ACI

	for(var/asset_name in created_items)
		var/datum/asset_cache_item/ACI = created_items[asset_name]
		if (!istype(ACI) || !ACI.hash)
			log_asset("ERROR: Invalid asset: [type]:[asset_name]:[ACI]")
			continue
		ACI.namespace = namespace

	assets = created_items
	..()

/// A content hash for `asset_name` already known without reading the file, or null to hash it at registration.
/datum/asset/simple/namespaced/proc/prehashed_asset_hash(asset_name) as text
	return null

/// Get a html string that will load a html asset.
/// Needed because byond doesn't allow you to browse() to a url.
/datum/asset/simple/namespaced/proc/get_htmlloader(filename as text) as text
	return url2htmlloader(SSassets.get_asset_url(filename, assets[filename]))

/// A subtype to generate a JSON file from a list
/datum/asset/json
	_abstract = /datum/asset/json
	/// The filename, will be suffixed with ".json"
	var/name as text|null

/datum/asset/json/send(client /*: /client */)
	return SSassets.send_assets(client, "[name].json")

/datum/asset/json/get_url_mappings()
	return list(
		"[name].json" = SSassets.get_asset_url("[name].json"),
	)

/datum/asset/json/register()
	// Cacheable json (static per build) is kept in the cross-round cache.
	if(cross_round_cachable && CONFIG_GET(flag/cache_assets))
		asset_cache_validate()
		var/cached = "[ASSET_CROSS_ROUND_CACHE_DIRECTORY]/json.[name].json"
		if(!fexists(cached))
			rustg_file_write(json_encode(generate()), cached)
		SSassets.register_asset("[name].json", fcopy_rsc(cached))
		return
	// Scratch file under SPRITESHEET_DIR, not data/: worlds sharing a worktree (a
	// sharded dm-test run) each write, load and delete their own copy.
	var/filename = "[SPRITESHEET_DIR][name].json"
	fdel(filename)
	rustg_file_write(json_encode(generate()), filename)
	SSassets.register_asset("[name].json", fcopy_rsc(filename))
	fdel(filename)

/// Returns the data that will be JSON encoded
/datum/asset/json/proc/generate() as /list /*returns: list(text = json)*/
	SHOULD_CALL_PARENT(FALSE)
	CRASH("generate() not implemented for [type]!")

/datum/asset/json/unregister()
	SSassets.unregister_asset("[name].json")

CAPABILITIES(/datum/asset/simple/icon_states)
	per_type(nameof(directions), PROC_REF(build_directions), copy_on_write = TRUE)

/datum/asset/simple/icon_states/proc/build_directions() as /list /*returns: list(num)*/
	return list(SOUTH)

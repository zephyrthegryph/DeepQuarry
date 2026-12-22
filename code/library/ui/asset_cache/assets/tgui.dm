/// The tgui shell (pooled windows). `tgui-shared.bundle.js` is the code the shell and the tgui-panel page both run
/// (React, tgui-core, the layouts; rspack.config.ts optimization.splitChunks): both datums list it, the asset cache
/// registers one item for the two (same name, same hash) and a client is sent it once. It comes first so the deferred
/// scripts run in the order they download in. A live (development) generation is one unsplit bundle and lists none.
/datum/asset/simple/tgui
	keep_local_name = TRUE
	var/is_tgui_shell = TRUE as num
	assets = list(
		"tgui-shared.bundle.js" = file("tgui/public/tgui-shared.bundle.js"),
		"tgui.bundle.js" = file("tgui/public/tgui.bundle.js"),
		"tgui.bundle.css" = file("tgui/public/tgui.bundle.css"),
	)

/// Runtime TGUI shell for one immutable live-reload generation. Asset names are
/// generation-specific so registering a new shell never replaces an older one.
/datum/asset/simple/tgui_live_generation
	keep_local_name = TRUE
	var/is_tgui_shell = TRUE as num
	var/asset_directory //: text|null
	var/generation_id //: text|null

/datum/asset/simple/tgui_live_generation/New(directory as text, id /*: text|null */)
	. = ..()
	asset_directory = directory
	generation_id = id
	assets = list(
		"tgui-[generation_id].bundle.js" = file("[asset_directory]/tgui.bundle.js"),
		"tgui-[generation_id].bundle.css" = file("[asset_directory]/tgui.bundle.css"),
	)
	register()

/datum/asset/simple/tgui_live_generation/register()
	if(!asset_directory)
		return
	return ..()

// Code-split interface chunks. The tgui main bundle no longer contains every
// interface — each interface is emitted by rspack as its own self-contained
// `*.chunk.js` (+ optional `*.chunk.css`) and loaded on demand. These are registered
// here with keep_local_name so browse_rsc serves them under the exact filenames the
// webpack runtime requests (publicPath is '' — see rspack.config.ts), and shipped per
// interface by tgui datum/proc/send_assets() using tgui-chunk-manifest.json.
//
// The asset list is built dynamically from the build output dir because chunk
// filenames are content-derived and change every build; flist() enumerates whatever
// the current build produced. Registered at boot via get_asset_datum() in SStgui.
/datum/asset/simple/namespaced/tgui_chunks
	keep_local_name = TRUE
	cross_round_cachable = TRUE
	var/asset_directory = "tgui/public" as text
	var/list/allowed_assets //: list(text)

/datum/asset/simple/namespaced/tgui_chunks/register()
	// Only the chunks the manifest names (Q1). tgui/public keeps stale chunks from
	// older builds, and hashing those roughly doubled the boot asset cost.
	var/list/wanted = allowed_assets
	if(!wanted)
		wanted = list()
		for(var/filename in tgui_chunk_files())
			wanted[filename] = TRUE
	for(var/filename in wanted)
		if(fexists("[asset_directory]/[filename]"))
			LAZYSET(assets, filename, file("[asset_directory]/[filename]"))
		else
			log_asset("ERROR: tgui chunk [filename] is in the manifest but missing from [asset_directory]")
	return ..()

/datum/asset/simple/namespaced/tgui_chunks/prehashed_asset_hash(asset_name as text)
	return tgui_chunk_content_hash(asset_name)

/// Returns the build-time content hash rspack put in a chunk filename
/// (`[name].[contenthash].chunk.js` / `.chunk.css`), or null if it has none.
/// It stands in for md5 so registering a chunk never reads the file.
/proc/tgui_chunk_content_hash(filename as text) as text
	var/stem
	if(copytext(filename, -9) == ".chunk.js")
		stem = copytext(filename, 1, -9)
	else if(copytext(filename, -10) == ".chunk.css")
		stem = copytext(filename, 1, -10)
	else
		return null
	var/dot = findlasttext(stem, ".")
	if(!dot)
		return null
	var/content_hash = copytext(stem, dot + 1)
	var/static/regex/hex_hash = regex(@"^[0-9a-f]{8,}$")
	if(!hex_hash.Find(content_hash))
		return null
	return content_hash

/datum/asset/simple/namespaced/tgui_chunks/proc/get_public_base_url() as text
	if(!length(assets))
		return null
	var/filename
	for(var/name in assets)
		filename = name
		break
	var/url = SSassets.get_asset_url(filename, assets[filename])
	if(!url)
		return null
	return copytext(url, 1, length(url) - length(url_encode(filename)) + 1)

/// Chunk namespace pinned to one live TGUI generation. Numeric rspack chunk
/// names may repeat between builds; the namespaced asset hash keeps the complete
/// generations distinct and leaves old URLs valid for already-open windows.
/datum/asset/simple/namespaced/tgui_live_generation_chunks
	keep_local_name = TRUE
	cross_round_cachable = TRUE
	var/asset_directory //: text|null
	var/list/allowed_assets //: list(text)

/datum/asset/simple/namespaced/tgui_live_generation_chunks/New(directory as text, list/filenames /*: list(text) */)
	. = ..()
	asset_directory = directory
	allowed_assets = filenames
	register()

/datum/asset/simple/namespaced/tgui_live_generation_chunks/register()
	if(!asset_directory)
		return
	for(var/filename in allowed_assets)
		LAZYSET(assets, filename, file("[asset_directory]/[filename]"))
	return ..()

/datum/asset/simple/namespaced/tgui_live_generation_chunks/prehashed_asset_hash(asset_name as text)
	return tgui_chunk_content_hash(asset_name)

/datum/asset/simple/namespaced/tgui_live_generation_chunks/proc/get_public_base_url() as text
	if(!length(assets))
		return null
	var/filename
	for(var/name in assets)
		filename = name
		break
	var/url = SSassets.get_asset_url(filename, assets[filename])
	if(!url)
		return null
	return copytext(url, 1, length(url) - length(url_encode(filename)) + 1)

/datum/asset/simple/namespaced/tgui_live_generation_chunks/proc/get_assets(list/filenames) as /list /*returns: list(text = /datum/asset_cache_item)*/
	var/list/result = list()
	for(var/filename in filenames)
		if(assets[filename])
			result[filename] = assets[filename]
	return result

/datum/asset/simple/tgui_panel
	keep_local_name = TRUE
	assets = list(
		"tgui-shared.bundle.js" = file("tgui/public/tgui-shared.bundle.js"),
		"tgui-panel.bundle.js" = file("tgui/public/tgui-panel.bundle.js"),
		"tgui-panel.bundle.css" = file("tgui/public/tgui-panel.bundle.css"),
	)

// Let TGUI use all of our custom fonts
/datum/asset/simple/namespaced/tgui_extra_fonts
	assets = list(
		"Grand9K_Pixel.ttf" = file("interface/fonts/Grand9K_Pixel.ttf"),
		"Pixellari.ttf" = file("interface/fonts/Pixellari.ttf"),
		"TinyUnicode.ttf" = file("interface/fonts/TinyUnicode.ttf"),
		"VCR_OSD_Mono.ttf" = file("interface/fonts/VCR_OSD_Mono.ttf"),
	)

	parents = list(
		"fonts.css" = file("interface/fonts/fonts.css"),
	)

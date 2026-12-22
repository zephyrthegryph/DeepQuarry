// Composite preference editors. Where a single /datum/preference + widget is too
// thin to express the UI (trait picker with conflict detection, marking color/zone matrix,
// loadout slot builder, language pref tied to runechat color, etc.), a /datum/preference_editor
// owns the workflow.
//
// On the DM side, an editor:
//   - declares which prefs it reads and writes (pref_keys)
//   - declares which category/group page it appears on
//   - produces a JSON payload for the UI via build_ui_data()
//   - handles atomic multi-pref actions sent from the UI via handle_action()
//
// On the TGUI side, the auto-renderer looks up a component by editor.key in a static table
// and instantiates it with the data returned from build_ui_data().
//
// Editors are singletons registered in GLOB.preference_editors.

/// Keeps the singletons if the invalidator index (character_setup.dm, earlier in the compile order) already built them.
GLOBAL_LIST_INIT(preference_editors, preference_editors || init_preference_editors()) //: list(/datum/preference_editor)
GLOBAL_LIST_INIT(preference_editors_by_key, init_preference_editors_by_key()) //: list(text = /datum/preference_editor)

/proc/init_preference_editors() as /list /*returns: list(/datum/preference_editor)*/
	var/list/output /*: list(/datum/preference_editor) */ = list()
	for(var/datum/preference_editor/editor_type /*: path /datum/preference_editor */ as anything in subtypesof(/datum/preference_editor))
		if(is_abstract(editor_type))
			continue
		output += new editor_type
	return output

/proc/init_preference_editors_by_key() as /list /*returns: list(text = /datum/preference_editor)*/
	var/list/output /*: list(text = /datum/preference_editor) */ = list()
	for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
		output[editor.key] = editor
	return output

/datum/preference_editor
	abstract_type = /datum/preference_editor

	/// Unique stable identifier. The TGUI side dispatches to a React component by this key.
	var/key as text|null

	/// Which prefs this editor reads / writes. The auto-renderer hides individual widgets
	/// for these prefs (they're owned by the editor instead).
	var/list/pref_keys //: list(text)

	/// Category page this editor appears on. Mirrors /datum/preference.category.
	var/category as text|null

	/// Group within the category, if the category uses groups. Mirrors /datum/preference.group.
	var/group as text|null

	/// Sort order within the group (lower = earlier). Editors and widgets share a single sort
	/// ordering on the page; pick a number that fits.
	var/sort_order = 100 as num

	/// Display name shown above the editor in the UI. If null the UI doesn't render a header.
	var/display_name as text|null

	/// If TRUE, the middleware doesn't expose this editor in the per-category page list, but it
	/// stays registered so tgui_act("editor_action") can still dispatch to it. Used when a
	/// larger composite editor (e.g. loadout) integrates several smaller editors into one panel
	/// — the smaller editors keep their action handlers but don't render on their own.
	var/hidden = FALSE as num

	// / Pref savefile_keys whose change forces this editor's static_data
	/// cache entry to rebuild. Most editors have a constant catalog (markings,
	/// hair, traits, etc.) and don't need invalidation at all; loadout filters
	/// by species/tail, robot_chassis filters by play_mode, etc.
	/// Empty list (default) means "never invalidate after first build".
	var/list/static_invalidator_keys //: list(text)

	/// TRUE when build_ui_data() reads state outside the settings (the body's vore state, the belly setup body): its data is built on every
	/// answer that carries its tab. FALSE (default): built again only after a setting, an editor action or a slot load changed something.
	var/data_reads_outside_prefs = FALSE as num

/// Produce the editor-specific UI payload. Free-form list; the matching React component
/// owns the schema on the other side. Called every time the UI refreshes.
/datum/preference_editor/proc/build_ui_data(datum/preferences/preferences) as /list /*returns: list(text = json)*/
	return list()

/// Optional static (per-round constant) UI payload. Cached, not refreshed on every tick.
/datum/preference_editor/proc/build_ui_static_data(datum/preferences/preferences) as /list /*returns: list(text = json)*/
	return list()

/// What this editor's static payload depends on, as a string: payloads are built once per server per key and
/// shared by every player (GLOB.editor_static_shared), and the key is the catalog's version, so a slot load or
/// an edit that leaves it alone resends nothing. "" = depends on nothing. null = depends on the player in a way a
/// key can't name: built per prefs datum and versioned by a counter. Override with every input your
/// build_ui_static_data reads.
/datum/preference_editor/proc/static_cache_key(datum/preferences/preferences) as text
	return ""

/// editor key -> (static_cache_key -> payload). Shared, read-only once built: never write into a payload.
GLOBAL_LIST_EMPTY(editor_static_shared) //: list(text = list(text = list(text = json)))

/// The shared payload for an editor at its current key (built on first use), or null when the editor is per-player.
/proc/editor_static_shared_payload(datum/preference_editor/editor, datum/preferences/preferences) as /list /*returns: list(text = json)*/
	var/cache_key = editor.static_cache_key(preferences)
	if(isnull(cache_key))
		return null
	var/list/by_key /*: list(text = list(text = json)) */ = GLOB.editor_static_shared[editor.key]
	if(!islist(by_key))
		by_key = list()
		GLOB.editor_static_shared[editor.key] = by_key
	if(!(cache_key in by_key))
		if(preferences && !preferences.catalog_step_running)
			preferences.creator_catalogs_built_inline++
			log_world("PREFS_CATALOG: [editor.key] built inline (outside the catalog job) for [preferences.client_ckey]")
		by_key[cache_key] = editor.build_ui_static_data(preferences) || list()
	return by_key[cache_key]

/// Handle an atomic multi-pref action sent from the UI: each editor routes its own actions (its handle_action() override, arguments through their
/// schemas) and runs before_action() first. Returns one of:
///   PREF_UPDATE_ACCEPTED  — apply preview, persist, refresh UI
///   PREF_UPDATE_REJECTED  — show an error (also: an argument failed its schema)
///   PREF_UPDATE_UNCHANGED — no-op (also: no handler for `action`)
/// `window` is the creator's tgui window the action was sent from (A.window_ui() of its editor_action), or null (a test, a call from code): an
/// editor that runs another holder's ops passes it on, so their questions belong to the window the button was pressed in.
/datum/preference_editor/proc/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user, datum/tgui/window) as num
	return PREF_UPDATE_UNCHANGED

/// Runs before each of this editor's actions (after its args validated).
/datum/preference_editor/proc/before_action(datum/preferences/preferences, mob/user, action as text) as null
	return

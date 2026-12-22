// mob_misc: lazy owned state of /mob (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, mob_misc, field), write with STATE_SET(M, mob_misc, field, value), end it with mob_misc_clear(M).

/datum/mob_misc_state
	var/accumulated_rads = 0 as num
	var/ajourn = 0 as num
	var/bhunger = 0 as num
	/// / Blood on the bare hands, in blood units (lazy state field bloody_hands, default 0).
	var/bloody_hands = 0 as num
	/// A bed or nest raising its buckled mob (the old /atom/movable old_y): added to default_pixel_y as the offset a shake or float returns to.
	var/buckle_pixel_y = 0 as num
	var/damageoverlaytemp = 0 as num
	var/digitalcamo = 0 as num
	/// base_vars wave 11: rare numeric state of a mob. Each reads 0 while unset and a write of 0 clears it. (losebreath, read by every breathing step, lives on the physiology.)
	var/disabilities = 0 as num
	var/emote_sound_mode = EMOTE_SOUND_VOICE_FREQ as text
	var/facing_dir //: num|null
	var/floatiness = 0 as num
	var/forbid_seeing_deadchat = FALSE as num
	var/get_rig_stats = 0 as num
	var/hive_lang_range = 0 as num
	var/in_throw_mode = 0 as num
	var/inertia_dir = 0 as num
	/// base_vars wave 3
	var/is_floating = 0 as num
	var/is_slipping = FALSE as num
	/// /mob
	var/last_emote_summary //: text|null
	var/lastareachange = 0 as num
	var/m_int //: num|null
	var/muffled = FALSE as num
	var/name_archive //: text|null
	var/image/narglow
	var/image/narsimage
	var/other_mobs //: num|null
	var/registered_z //: num|null
	var/image/riftimage
	var/seer = 0 as num
	var/skip_buckled_move_redirect = FALSE as num
	/// /mob
	var/suiciding = 0 as num
	var/updating_fullness = FALSE as num
	var/vantag_hud = 0 as num
	var/voice_freq = 42500 as num
	var/list/active_genes //: list(text)
	var/list/global_hud_claims //: list(/atom/movable/screen|list(/atom/movable/screen)|text = num)
	var/list/logging //: list(text = list(list(text = text|num|null)))
	var/list/misc_tabs //: list(text = list(list(null|text)))
	var/list/progressbars //: list(/atom = list(/datum/progressbar))
	var/list/skincmds //: list(text = /obj)
	var/list/ventcraw_item_admin_allow //: list(path /atom/movable)
	var/list/voice_sounds_list //: list(/file|text)
	var/teleop //: /mob|null

	/// Oldest first. Each holder owns its view, the viewer only indexes it.
	var/list/open_grids //: list(/datum/cell_grid_view)

CAPABILITIES(/datum/mob_misc_state)
	ref_many(nameof(open_grids), /datum/cell_grid_view)
	ref_one(nameof(teleop), /mob, weak = TRUE)


/mob
	var/datum/mob_misc_state/mob_misc

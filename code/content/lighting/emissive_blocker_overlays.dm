// The emissive blocker: the layer a movable carries so its sprite blocks light that glows through it from behind. It is a priority
// overlay (it must sit above every layer a look draws), and it is the only overlay a movable keeps outside the look builder, so
// the raw overlay writes live in this engine file (dx_raw_overlays exempts it by path, tools/ci/lint_scopes.toml).

#if EMISSIVE_BLOCK_GENERIC != 0
	#error EMISSIVE_BLOCK_GENERIC is expected to be 0 to facilitate a weird optimization hack where we rely on it being the most common.
	#error Read the comment above blocks_emissive in code/__defines/lighting.dm for details.
#endif

/// Puts the blocker on a movable that is being initialized: nothing for a type that blocks none, the shared generic overlay for
/// EMISSIVE_BLOCK_GENERIC, an owned blocker object (watched, so a blocker deleted from outside is dropped) for EMISSIVE_BLOCK_UNIQUE.
/atom/movable/proc/emissive_blocker_attach() as null
	if(motion_of(src).blocks_emissive)
		if(motion_of(src).blocks_emissive == EMISSIVE_BLOCK_UNIQUE)
			render_target = ref(src)
			rel_set(src, nameof(/atom/movable::em_block), new /atom/movable/emissive_blocker(null, src))
			if(ismob(src))
				em_block.set_layer(EMISSIVE_MOB_LAYER) // over every floor object's blocker whatever plane they are on; same layer as the mob's glows, which it precedes in the overlay list
			add_overlay(list(em_block), TRUE)
			observe(em_block, /datum/notice/qdeleting, src, then(PROC_REF(emblocker_gc)))
	else
		add_overlay(list(emissive_blocker_generic(icon, icon_state, alpha, dir, appearance_flags)), TRUE)

/// The generic blocker for a look, one appearance per (icon file, state, alpha, dir, flags): about 91 k movables take one at boot, and
/// they share a few hundred looks, so most attach without building a mutable appearance. An icon object (not a file) is built every time.
/proc/emissive_blocker_generic(icon /*: /icon */, icon_state as text, alpha as num, dir as num, appearance_flags as num) as /appearance
	if(isnull(icon) || isfile(icon))
		return CACHED_KEY(emissive_blocker_generic, "[icon]|[icon_state]|[alpha]|[dir]|[appearance_flags]", icon, icon_state, alpha, dir, appearance_flags)
	return emissive_blocker_generic_build(icon, icon_state, alpha, dir, appearance_flags)

DECLARE_SHARED_CACHE(emissive_blocker_generic, GLOBAL_PROC_REF(emissive_blocker_generic_build), SC_NEVER) //: list(text = /appearance)

/// `dir` only keys the cache: a dir assigned to an appearance after it is built is dropped on an overlay, so the blocker takes its holder's dir.
/proc/emissive_blocker_generic_build(icon /*: /icon */, icon_state as text, alpha as num, dir as num, appearance_flags as num) as /appearance
	var/mutable_appearance/gen_emissive_blocker = mutable_appearance(icon, icon_state, plane = PLANE_EMISSIVE, alpha = alpha)
	gen_emissive_blocker.color = GLOB.em_block_color
	gen_emissive_blocker.appearance_flags |= appearance_flags
	return gen_emissive_blocker.appearance

/// Takes the unique blocker off in the destroy transaction (the generic overlay dies with the movable).
/atom/movable/proc/emissive_blocker_detach() as null
	if(em_block)
		cut_overlay(em_block)
		unobserve(em_block, /datum/notice/qdeleting, src)
		rel_clear(src, nameof(em_block))

/atom/movable/proc/emblocker_gc(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/source = N.target
	unobserve(source, /datum/notice/qdeleting, src)
	cut_overlay(source)
	// A blocker deleted from outside leaves em_block in its destroy's phase 2.

/// The client flat light is the second priority overlay a movable keeps outside the look builder (client_flat_light.dm): it must sit
/// above every layer a look draws, so its raw overlay writes live here with the blocker.
/atom/movable/proc/flat_light_overlay_add() as null
	add_overlay(list(flat_light), TRUE)

/atom/movable/proc/flat_light_overlay_cut() as null
	cut_overlay(list(flat_light), TRUE) // also out of the priority list, or a later wipe-and-redraw brings the old snapshot back

/// A movable that takes another's whole appearance (a ghost looking like the body it left) copies the body's lighting machinery with it: the
/// render_target name the body's blocker and flat light read their sprite from, the flat light's silhouette overlay (PLANE_CLIENT_FLAT, coloured
/// with the light of the turf the body stood on, a dark figure in the dark) and the emissive blocker and glow overlays (PLANE_EMISSIVE). Those belong
/// to the body (the atom that registered them), not to its look: left on the copy they are a second silhouette of the body drawn through the
/// lighting planes, and the name is a second render target the body's own copies resolve against. Takes them off; the look overlays stay.
/atom/movable/proc/lighting_copy_strip() as null
	var/had_target = render_target
	var/cut = 0
	render_target = null
	for(var/image/O as anything in overlays.Copy())
		if(O.plane == PLANE_CLIENT_FLAT || O.plane == PLANE_EMISSIVE)
			overlays -= O
			cut++
	if(client_glow_trace_line())
		log_world("lighting copy strip: [src] ([type]) dropped the copied render target [had_target || "none"] and [cut] lighting overlays, [length(overlays)] overlays left")

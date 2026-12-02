//////////////////////////////////////////////
// These planemaster objects are created on mobs when a client logs into them (lazy). We'll use them to adjust the visibility of objects, among other things.
//

/datum/plane_holder
	var/mob/my_mob
	var/list/plane_masters[VIS_COUNT] // ALLOW(instance_list): d: fixed-size list/x[VIS_COUNT] indexed by plane slot; every plane holder fills it

CAPABILITIES(/datum/plane_holder)
	ref_one(nameof(my_mob), /mob)
	owns_many(nameof(plane_masters), /atom/movable/screen/plane_master)

/datum/plane_holder/New(mob/this_guy)
	ASSERT(ismob(this_guy))
	rel_set(src, nameof(my_mob), this_guy)

	//It'd be nice to lazy init these but some of them are important to just EXIST. Like without ghost planemaster, you can see ghosts. Go figure.
	//Note, if you're adding a new plane master, please update code\modules\tgui\modules\camera.dm.

	// 'Utility' planes
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/fullbright, VIS_FULLBRIGHT) //Lighting system (lighting_overlay objects)
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/lighting, VIS_LIGHTING) //Lighting system (but different!)
	client_glow_master_compose(plane_masters[VIS_LIGHTING]) // adds the floor plane and the wall spread (client_lighting_screen.dm)
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/o_light_visual, VIS_O_LIGHT) //Object lighting (using masks)
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/emissive, VIS_EMISSIVE) //Emissive overlays
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/openspace, VIS_OPENSPACE) //Openspace drop shadows mostly
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/ghosts, VIS_GHOSTS) //Ghosts!
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_AI_EYE}, VIS_AI_EYE) //AI Eye!

	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_STATUS}, VIS_CH_STATUS) //Status is the synth/human icon left side of medhuds
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_HEALTH}, VIS_CH_HEALTH) //Health bar
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_LIFE}, VIS_CH_LIFE) //Alive-or-not icon
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_ID}, VIS_CH_ID) //Job ID icon
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_WANTED}, VIS_CH_WANTED) //Wanted status
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_IMPLOYAL}, VIS_CH_IMPLOYAL) //Loyalty implants
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_IMPTRACK}, VIS_CH_IMPTRACK) //Tracking implants
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_IMPCHEM}, VIS_CH_IMPCHEM) //Chemical implants
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_SPECIAL}, VIS_CH_SPECIAL) //"Special" role stuff
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_STATUS_OOC}, VIS_CH_STATUS_OOC) //OOC status HUD

	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_STATUS}, VIS_STATUS) //Status indicators that show over mob heads.

	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_ADMIN1}, VIS_ADMIN1) //For admin use
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_ADMIN2}, VIS_ADMIN2) //For admin use
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_ADMIN3}, VIS_ADMIN3) //For admin use

	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_MESONS}, VIS_MESONS) //Meson-specific things like open ceilings.
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_JANHUD}, VIS_JANHUD) //Meson-specific things like open ceilings.

	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_BUILDMODE}, VIS_BUILDMODE) //Things that only show up while in build mode

	// Real tangible stuff planes
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/main{plane = TURF_PLANE}, VIS_TURFS)
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/main{plane = OBJ_PLANE}, VIS_OBJS)
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/main{plane = MOB_PLANE}, VIS_MOBS)
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master/cloaked, VIS_CLOAKED) //Cloaked atoms!

	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_STATUS_R}, VIS_CH_STATUS_R) //Right-side status icon
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_HEALTH_VR}, VIS_CH_HEALTH_VR) //Health bar but transparent at 100
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_BACKUP}, VIS_CH_BACKUP) //Backup implant status
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_VANTAG}, VIS_CH_VANTAG) //Vore Antags
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_CH_STOMACH}, VIS_CH_STOMACH) //Stomach
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_SOULCATCHER}, VIS_SOULCATCHER) // Soulcatcher
	rel_add(src, nameof(plane_masters), new /atom/movable/screen/plane_master{plane = PLANE_INVIS_EVENT}, VIS_EVENT_INVIS) //Things only specific players can see at any time.

	rel_add(src, nameof(plane_masters), make(/atom/movable/screen/plane_master/augmented, at = null, my_mob = my_mob), VIS_AUGMENTED) //Augmented reality

	..()


/datum/plane_holder/proc/set_vis(which = null, state = FALSE)
	ASSERT(which)
	var/atom/movable/screen/plane_master/PM = plane_masters[which]
	if(!PM)
		stack_trace("Tried to alter [which] in plane_holder on [my_mob]!")

	if(my_mob.alpha <= EFFECTIVE_INVIS)
		state = FALSE

	PM.set_visibility(state)
	var/plane = PM.plane
	var/datum/hud/hud = hud_of(my_mob)
	if(!hud)
		return
	if(state && !(plane in hud.planes_visible))
		LAZYADD(hud.planes_visible, plane)
	else if(!state && (plane in hud.planes_visible))
		LAZYREMOVE(hud.planes_visible, plane)

/datum/plane_holder/proc/set_desired_alpha(which = null, new_alpha)
	ASSERT(which)
	var/atom/movable/screen/plane_master/PM = plane_masters[which]
	if(!PM)
		stack_trace("Tried to alter [which] in plane_holder on [my_mob]!")
	PM.set_desired_alpha(new_alpha)

/datum/plane_holder/proc/set_ao(which = null, enabled = FALSE)
	ASSERT(which)
	var/atom/movable/screen/plane_master/PM = plane_masters[which]
	if(!PM)
		stack_trace("Tried to set_ao [which] in plane_holder on [my_mob]!")
	PM.set_ambient_occlusion(enabled)

/datum/plane_holder/proc/alter_values(which = null, list/values = null)
	ASSERT(which)
	var/atom/movable/screen/plane_master/PM = plane_masters[which]
	if(!PM)
		stack_trace("Tried to alter [which] in plane_holder on [my_mob]!")
	PM.alter_plane_values(arglist(values))

////////////////////
// The Plane Master
////////////////////
/atom/movable/screen/plane_master
	screen_loc = "CENTER"
	plane = -100 //Dodge just in case someone instantiates one of these accidentally, don't end up on 0 with plane_master
	appearance_flags = PLANE_MASTER
	vis_flags = NONE
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT	//Normally unclickable
	alpha = 0	//Hidden from view
	var/desired_alpha = 255	//What we go to when we're enabled
	var/invis_toggle = FALSE

/atom/movable/screen/plane_master/proc/set_desired_alpha(new_alpha)
	if(new_alpha != alpha && new_alpha > 0 && new_alpha <= 255)
		desired_alpha = new_alpha
		tracked_changed(src, nameof(desired_alpha))
		if(alpha) //If we're already visible, update it now.
			set_alpha(new_alpha)

/atom/movable/screen/plane_master/proc/set_visibility(want = FALSE)
	if(plane == PLANE_LIGHTING)
		log_world("lighting plane master: visibility [want], alpha [alpha]") // the darkness blinking for a frame would show here
	//Invisibility-managed
	if(invis_toggle)
		if(want && invisibility)
			set_invisibility(INVISIBILITY_NONE) //Does not need a mouse_opacity toggle because these are for effects
		else if(!want && !invisibility)
			set_invisibility(INVISIBILITY_ABSTRACT)
	//Alpha-managed
	else
		if(want && !alpha)
			set_alpha(desired_alpha)
			mouse_opacity = 1 //Not bool, don't replace with true/false
		else if(!want && alpha)
			set_alpha(0)
			mouse_opacity = 0

/atom/movable/screen/plane_master/set_alpha(new_alpha = 255)
	if(new_alpha != alpha)
		new_alpha = sanitize_integer(new_alpha, 0, 255, 255)
		return ..(new_alpha)

/atom/movable/screen/plane_master/proc/set_ambient_occlusion(enabled = FALSE)
	filters -= AMBIENT_OCCLUSION
	if(enabled)
		filters += AMBIENT_OCCLUSION

/atom/movable/screen/plane_master/proc/alter_plane_values()
	return //Stub

////////////////////
// Special masters
////////////////////

/////////////////
//Lighting is weird and has matrix shenanigans. Think of this as turning on/off darkness.
/atom/movable/screen/plane_master/fullbright
	plane = PLANE_LIGHTING
	layer = LAYER_HUD_BASE+1 // This MUST be above the lighting plane_master
	color = null //To break lighting when visible (this is sorta backwards)
	alpha = 0 //Starts full opaque
	invisibility = INVISIBILITY_ABSTRACT
	invis_toggle = TRUE

/atom/movable/screen/plane_master/lighting
	plane = PLANE_LIGHTING
	blend_mode = BLEND_MULTIPLY
	alpha = 255

/*!
 * This system works by exploiting BYONDs color matrix filter to use layers to handle emissive blockers.
 *
 * Emissive overlays are pasted with an atom color that converts them to be entirely some specific color.
 * Emissive blockers are pasted with an atom color that converts them to be entirely some different color.
 * Emissive overlays and emissive blockers are put onto the same plane.
 * The layers for the emissive overlays and emissive blockers cause them to mask eachother similar to normal BYOND objects.
 * A color matrix filter is applied to the emissive plane to mask out anything that isn't whatever the emissive color is.
 * This is then used to alpha mask the lighting plane.
 */

/// Declared setup: prepare lighting filters, after the complete parent chain.
/atom/movable/screen/plane_master/lighting/proc/prepare_lighting_filters()
	add_filter("emissives", 1, alpha_mask_filter(render_source = EMISSIVE_RENDER_TARGET, flags = MASK_INVERSE))
	add_filter("object_lighting", 2, alpha_mask_filter(render_source = O_LIGHTING_VISUAL_RENDER_TARGET, flags = MASK_INVERSE))

/atom/movable/screen/plane_master/o_light_visual
	plane = PLANE_O_LIGHTING_VISUAL
	render_target = O_LIGHTING_VISUAL_RENDER_TARGET
	blend_mode = BLEND_MULTIPLY
	alpha = 255
	appearance_flags = PLANE_MASTER|NO_CLIENT_COLOR // NO_CLIENT_COLOR because it has some naughty interactions with colorblindness that I can't figure out. Byond bug?

/atom/movable/screen/plane_master/emissive
	plane = PLANE_EMISSIVE
	render_target = EMISSIVE_RENDER_TARGET
	alpha = 255

/// Declared setup: prepare emissive filter, after the complete parent chain.
/atom/movable/screen/plane_master/emissive/proc/prepare_emissive_filter()
	add_filter("em_block_masking", 1, color_matrix_filter(GLOB.em_mask_matrix))

/////////////////
//Openspace gets some magic filters for layers
/atom/movable/screen/plane_master/openspace
	plane = OPENSPACE_BACKDROP_PLANE
	blend_mode = BLEND_MULTIPLY
	alpha = 255

/// Declared setup: prepare openspace filters, after the complete parent chain.
/atom/movable/screen/plane_master/openspace/proc/prepare_openspace_filters()
	//add_filter("multiz_lighting_mask", 1, alpha_mask_filter(render_source = O_LIGHTING_VISUAL_RENDER_TARGET, flags = MASK_INVERSE)) // Makes fake planet lights not work right
	add_filter("first_stage_openspace", 2, drop_shadow_filter(color = "#04080FAA", size = -10))
	add_filter("second_stage_openspace", 3, drop_shadow_filter(color = "#04080FAA", size = -15))
	//add_filter("third_stage_openspace", 4, drop_shadow_filter(color = "#04080FAA", size = -20)) // TOO dark

/////////////////
//Ghosts has a special alpha level
/atom/movable/screen/plane_master/ghosts
	plane = PLANE_GHOSTS
	desired_alpha = 127 //When enabled, they're like half-transparent

/////////////////
//Cloaked atoms are visible to ghosts (or for other reasons?)
/atom/movable/screen/plane_master/cloaked
	plane = CLOAKED_PLANE
	desired_alpha = 80
	color = "#0000FF"

/////////////////
//The main game planes start normal and visible
/atom/movable/screen/plane_master/main
	alpha = 255
	mouse_opacity = 1

/////////////////
//AR planemaster does some special image handling
/atom/movable/screen/plane_master/augmented
	plane = PLANE_AUGMENTED
	var/state = FALSE //Saves cost with the lists
	var/mob/my_mob

CAPABILITIES(/atom/movable/screen/plane_master/augmented)
	ref_one(nameof(my_mob), /mob)
	param(nameof(my_mob), pos = 1)

/// Phase 2: its mob leaves the entopic users.
/atom/movable/screen/plane_master/augmented/lifecycle_dematerialize()
	. = ..()
	registry_leave(REGISTRY_ENTOPIC_USERS, my_mob)

/atom/movable/screen/plane_master/augmented/set_visibility(want = FALSE)
	. = ..()
	state = want
	apply()

/atom/movable/screen/plane_master/augmented/proc/apply()
	if(!my_mob.client)
		return

	if(state)
		registry_join(REGISTRY_ENTOPIC_USERS, my_mob)
		if(my_mob.client)
			client_images_include(my_mob.client, GLOB.entopic_images)
	else
		registry_leave(REGISTRY_ENTOPIC_USERS, my_mob)
		if(my_mob.client)
			client_images_remove(my_mob.client, GLOB.entopic_images)
// /mob/Destroy() cleanup of REGISTRY_MEMBERS(REGISTRY_ENTOPIC_USERS) folded into the canonical /mob/Destroy() in mob.dm


CAPABILITIES(/atom/movable/screen/plane_master/lighting)
	setup(PROC_REF(prepare_lighting_filters))

CAPABILITIES(/atom/movable/screen/plane_master/emissive)
	setup(PROC_REF(prepare_emissive_filter))

CAPABILITIES(/atom/movable/screen/plane_master/openspace)
	setup(PROC_REF(prepare_openspace_filters))

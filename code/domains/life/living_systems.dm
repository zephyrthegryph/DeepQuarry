// Living core steps: the old /mob/living/Life() sequence, one step per concern (declared in life_steps.dm). The edges
// and `when =` conditions reproduce the old control flow (doc/rewrite/life_sequences.md):
//
//	type_pre overrides         (subtype code that ran before ..(); may F.abort())
//	trait steps                (per-trait Life work, contributed by trait states)
//	upkeep, instability, modifiers
//	[placed]                   light
//	[placed, alive]            breathing, mutations, radiation, blood, random events, AFK
//	[placed]                   chemicals, diseases, environment, ambience, movement,
//	                           status (the body tick; it re-reads "alive" afterwards)
//	[placed, alive]            disabilities, addictions
//	[placed]                   TF holder, VR derez
//	subtype tails (carbon germs, human, alien, simple mob, bot), then type_post overrides
//
// canmove, HUD and vision are on_change() reactions on /mob/living ("Reactive output" below).
//
// Sleeping: each step's life_<step>_due() (its should_run) says it has work, and `woken_by` names the producers that
// raise the channels in its `reads`. A subtype that overrides a step's proc overrides its _due() too when its own
// work differs.

// --- Per-type pre and post chains ---------------------------------------------------------------

/// Code a mob subtype ran before calling ..() in its old Life() override. A variant runs its own
/// code, then `return ..()`. `return ctx.abort()` without calling ..() ends the frame, as the
/// old early `return` before ..() did.
/mob/living/proc/life_type_pre(datum/seq_frame/life/F) as text
	return

/// Code a mob subtype ran after ..() in its old Life() override. A variant starts with `..()`,
/// which runs its parent's post code, then runs its own; code that only runs for a living mob
/// checks `ctx.fact("alive")`.
/mob/living/proc/life_type_post_rewake() as num
	return 0

/mob/living/proc/life_type_post(datum/seq_frame/life/F) as null
	return

/// The root and the carbon and simple mob variants do nothing.
/mob/living/proc/life_type_post_due() as num
	return FALSE

/mob/living/carbon/life_type_post_due()
	return FALSE

/// Mobs whose Life() only takes them out of the mob lists (preview dummies, announcers).
/mob/living/proc/life_delist(datum/seq_frame/life/F) as null
	return

// --- Trait systems ------------------------------------------------------------------------------

// Per-trait Life work is contributed: a trait state (code/modules/mob/living/carbon/human/species/station/traits/states/_trait_state.dm) declares its
// step in its own seq_steps() and joins the mob's Life table while attached (seq_extra_add()).

// --- Upkeep ---------------------------------------------------------------------------------------

/// Every mob's base upkeep (the old /mob/Life() chain): followers.
/mob/living/proc/life_upkeep(datum/seq_frame/life/F) as null
	// to catch teleports etc which directly set loc
	src.update_following()

/// Followers are dragged along on Moved.
/mob/living/proc/life_upkeep_due() as num
	return LAZYLEN(src?.follower_list())

// --- Light --------------------------------------------------------------------------------------

/// Mob glow (glow_toggle, technomancer instability). Also run on demand by refresh_glow().
/mob/living/proc/life_light(datum/seq_frame/life/F) as num
	if(src.glow_override)
		return FALSE

	// Determine the desired light params, then only call set_glow() if they differ from the light it casts
	// (this runs every Life() tick for every glowing mob).
	var/want_range
	var/want_intensity
	var/want_color
	. = FALSE

	if(src.instability >= TECHNOMANCER_INSTABILITY_MIN_GLOW)
		var/distance = round(sqrt(src.instability / 2))
		if(distance)
			want_range = distance
			want_intensity = distance * 4
			want_color = "#660066"
			. = TRUE
		else
			return FALSE // Preserve old behavior: distance 0 leaves the existing light untouched.

	else if(src.glow_toggle && !STATE_GET(src, vent_crawl, is_ventcrawling)) // Hide the light in vents
		want_range = src.glow_range
		want_intensity = src.glow_intensity
		want_color = src.glow_color

	else
		want_range = 0

	var/datum/type_trait/light_glow/now = glow_of(src)
	var/now_range = light_on ? now.range : 0
	if(want_range ? (want_range != now_range || want_intensity != now.power || want_color != now.color) : now_range)
		if(want_range)
			set_glow(src, GLOW(want_range, want_intensity, want_color))
		else
			set_glow(src, GLOW(0, null, null))

/// Re-evaluates this mob's glow now (light system).
/mob/living/proc/refresh_glow() as num
	return run_step_now(src, PROC_REF(life_light), /datum/sequence/life)

/// Idle once the applied light matches what tick() would ask for.
/mob/living/proc/life_light_due() as num
	if(src.glow_override)
		return FALSE
	if(src.instability >= TECHNOMANCER_INSTABILITY_MIN_GLOW)
		return TRUE
	var/datum/type_trait/light_glow/now = glow_of(src)
	if(src.glow_toggle && !STATE_GET(src, vent_crawl, is_ventcrawling))
		return !light_on || now.range != src.glow_range || now.power != src.glow_intensity || now.color != src.glow_color
	return light_on && now.range

// --- Alive block -----------------------------------------------------------------------------------

/// Breathing. The carbon variant takes a breath on its own cadence (breathe()).
/mob/living/proc/life_breathing_rewake() as num
	return 0

/mob/living/proc/life_breathing(datum/seq_frame/life/F) as null
	return

/mob/living/proc/life_breathing_due() as num
	return FALSE

/// Genetic mutation effects.
/mob/living/proc/life_mutations(datum/seq_frame/life/F) as null
	SHOULD_CALL_PARENT(TRUE)
	return

/// The root has nothing to do (humans override it).
/mob/living/proc/life_mutations_due() as num
	return FALSE

/// Radiation dose decay and effects.
/mob/living/proc/life_radiation_rewake() as num
	return 0

/mob/living/proc/life_radiation_applies() as num
	return TRUE

/mob/living/proc/life_radiation(datum/seq_frame/life/F) as num
	SHOULD_CALL_PARENT(TRUE)
	var/datum/act/live_radiation/tick = ACT_ATTEMPT(src, live_radiation)
	if(ACT_REFUSED_BY(tick))
		return COMPONENT_BLOCK_LIVING_RADIATION
	act_cancel(tick)

/// The root only feeds its signal's listeners (the radiation effects component).
/mob/living/proc/life_radiation_due() as num
	return act_wanted(src, /datum/act/live_radiation)

/// Random episodes (vomiting, ...).
/mob/living/proc/life_random_events(datum/seq_frame/life/F) as null
	return

/mob/living/proc/life_random_events_due() as num
	return FALSE

/// Automatic AFK marking for idle clients.
/mob/living/proc/life_afk(datum/seq_frame/life/F) as null
	var/client/C = src.client
	if(!C)
		return
	var/idle_limit = 10 MINUTES
	if(C.inactivity >= idle_limit && !STATE_GET(src, connection, away_from_keyboard))	//if we're not already afk and we've been idle too long, and we have automarking enabled... then automark it
		src.add_status_indicator("afk")
		to_chat(src, span_notice("You have been idle for too long, and automatically marked as AFK."))
		STATE_SET(src, connection, away_from_keyboard, TRUE)
	else if(STATE_GET(src, connection, away_from_keyboard) && C.inactivity < idle_limit && !STATE_GET(src, connection, manual_afk)) //if we're afk but we do something AND we weren't manually flagged as afk, unmark it
		src.remove_status_indicator("afk")
		to_chat(src, span_notice("You have been automatically un-marked as AFK."))
		STATE_SET(src, connection, away_from_keyboard, FALSE)

/// Any input from the player (a click, speech, a step) ends AFK at once, however it was set: the verb, or the idle timer.
/mob/living/input_activity()
	if(!STATE_GET(src, connection, away_from_keyboard))
		return
	remove_status_indicator("afk")
	to_chat(src, span_notice("You are no longer marked as AFK."))
	STATE_SET(src, connection, away_from_keyboard, FALSE)
	STATE_SET(src, connection, manual_afk, FALSE)

/// Lazy: a client's idle time is checked on a timer, not every cycle.

/mob/living/proc/life_afk_rewake() as num
	return src.client ? 30 SECONDS : 0

// --- Core -------------------------------------------------------------------------------------

/// Chemicals in the body. Runs dead or alive, so blood can be added after death.
/mob/living/proc/life_chemicals_rewake() as num
	return 0

/mob/living/proc/life_chemicals(datum/seq_frame/life/F) as num
	return

/mob/living/proc/life_chemicals_due() as num
	return FALSE

/// Runs the chemicals system now (extra circulation from CPR, horror modifiers, ...).
/// A run-now frame has no stasis fact of its own, so the paused biology clock is honoured here:
/// extra circulation can't metabolise faster than stasis allows (P2-S6).
/mob/living/proc/process_chemicals() as num
	if(body?.stasis_paused)
		return null
	return run_step_now(src, PROC_REF(life_chemicals), /datum/sequence/life)

/// Environment: temperature and pressure differences between body and surroundings.
/mob/living/proc/life_environment_rewake() as num
	return 0

/mob/living/proc/life_environment(datum/seq_frame/life/F) as null
	if(F.environment())
		life_environment_exchange(F.environment())
	// What wakes this step (and breathing) once it sleeps: the air it now stands in, and its body temperature.
	src.air_watch_arm()
	src.body_heat_watch_arm()

/// Handle temperature/pressure differences between body and environment.
/mob/living/proc/life_environment_exchange(datum/gas_mixture/environment) as num
	return

/mob/living/proc/life_environment_due() as num
	return FALSE

/// Re-plays area ambience to a client that has stayed in one area.
/mob/living/proc/life_ambience(datum/seq_frame/life/F) as null
	if(!src.client)
		return
	// If you're in an ambient area and have not moved out of it for x time as configured per-client, and do not have it disabled, we're going to play ambience again to you, to help break up the silence.
	var/pref = 5
	if(!pref)
		return

	if(world.time - STATE_GET(src, mob_misc, lastareachange) >= pref MINUTES) // Every 5 minutes (by default, set per-client), we're going to run a 35% chance (by default, also set per-client) to play ambience.
		var/area/A = get_area(src)
		if(A)
			STATE_SET(src, mob_misc, lastareachange, world.time) // This will refresh the last area change to prevent this call happening LITERALLY every life tick.
			A.play_ambience(src, initial = FALSE)

/// Lazy: sleeps until the next replay is due.

/mob/living/proc/life_ambience_rewake() as num
	if(!src.client)
		return 0
	var/pref = 5
	if(!pref)
		return 0
	return max(1 SECONDS, STATE_GET(src, mob_misc, lastareachange) + pref MINUTES - world.time)

/// Gravity, pulling and grabs.
/mob/living/proc/life_movement(datum/seq_frame/life/F) as null
	src.update_gravity(src.mob_get_gravity())

	src.update_pulling()

	FOR_CONTENTS(var/obj/item/grab/G, src)
		G.grab_tick()

/// Busy while pulling or grabbing. Gravity is re-read on Moved and when the ground changes (MOB_KEY_GROUND).
/mob/living/proc/life_movement_due() as /atom/movable
	return src?.pulling_target() || (locate_in_list(src, /obj/item/grab))

/// Status & health update: are we dead or alive, conscious or not. When it returns false the
/// disabilities and addictions systems skip this cycle.
/mob/living/proc/life_status_rewake() as num
	return 0

/// The body tick decides death: "alive" is read again for the stages after this one, and
/// "status_ok" (what update_status() returned) gates disabilities and addictions.
/mob/living/proc/life_status(datum/seq_frame/life/F) as null
	F.status_ok = !!life_status_update_status()
	F.forget("alive")

/// This updates the health and status of the mob (conscious, unconscious, dead).
/mob/living/proc/life_status_update_status() as num
	src.body?.life_tick()
	if(src.stat != DEAD)
		src.set_stat(CONSCIOUS)
		return TRUE

/// The root sleeps while the mob is conscious (or dead) and its body has nothing to tick. The dead have nothing to update (a killed simple body still holds the
/// load afflictions that killed it): set_stat() wakes this again on revival.
/mob/living/proc/life_status_due() as num
	if(src.stat == DEAD)
		return FALSE
	if(src.stat == UNCONSCIOUS)
		return TRUE
	return src.body && !src.body.life_settled()

/// TRUE when life_tick() has nothing to do: no afflictions, no factor effects, nothing
/// stale. Plans that evaluate every tick (humanoids) never settle.
/datum/body/proc/life_settled() as num
	return !always_evaluate && !LAZYLEN(afflictions) && !factor_effects_due() && !(dirty & BODY_DIRTY_VITALS)

/// The simple plan's life_tick() ignores factors: it works only on afflictions and vitals.
/datum/body/simple/life_settled()
	return !LAZYLEN(afflictions) && !(dirty & BODY_DIRTY_VITALS)

// --- Status block -----------------------------------------------------------------------------

/// Eye and ear damage recovery.
/// Temporary blindness, blur and deafness end on their own (timed statuses); this keeps the
/// ones that don't (a disability, unconsciousness) topped up and heals ear damage.
/mob/living/proc/life_disabilities(datum/seq_frame/life/F) as null
	//Eyes: blindness from disability or unconsciousness doesn't get better on its own. It is an
	// untimed hold while the cause lasts, not a one-cycle top-up: re-topping a timed status every
	// frame raised a status change on the mob's own frame and kept it from ever parking.
	life_disability_hold(src, STAT_BLINDED, SRC_DISABILITY_BLIND, (src.sdisabilities & BLIND) || src.stat)
	if(src.has_status(STAT_BLINDED))
		src.throw_alert("blind", /atom/movable/screen/alert/blind)
	else
		src.clear_alert("blind")

	//Ears
	life_disability_hold(src, STAT_DEAFENED, SRC_DISABILITY_DEAF, src.sdisabilities & DEAF) //disabled-deaf, doesn't get better on its own
	if(!(src.sdisabilities & DEAF) && src.ear_damage > 0 && src.ear_damage < 100)
		// ear damage heals slowly over time, unless it is over 100
		src.adjustEarDamage(-0.05, 0)

/// Busy while a disability or unconsciousness keeps blindness or deafness up, ears are healing,
/// or the blind alert doesn't match the status yet. (Trait disabilities tick on their own every(): disability.dm.)
/mob/living/proc/life_disabilities_due() as num
	if(!life_disability_hold_matches(src, STAT_BLINDED, SRC_DISABILITY_BLIND, (src.sdisabilities & BLIND) || src.stat))
		return TRUE
	if(!life_disability_hold_matches(src, STAT_DEAFENED, SRC_DISABILITY_DEAF, src.sdisabilities & DEAF))
		return TRUE
	if(src.ear_damage > 0 && src.ear_damage < 100)
		return TRUE
	return !src.alerts?["blind"] == src.has_status(STAT_BLINDED)

/// Holds status `status_id` on `self` under `source` (a disability) while `wanted`, releases it otherwise.
/// Holding what is already held and releasing what isn't are no-ops, so no change is raised.
/proc/life_disability_hold(mob/living/self, status_id as num, source /*: num|text|/datum */, wanted as num) as null
	if(life_disability_hold_matches(self, status_id, source, wanted))
		return
	if(wanted)
		hold(self, status_id, 1, source)
	else
		release(self, status_id, source)

/proc/life_disability_hold_matches(mob/living/self, status_id as num, source /*: num|text|/datum */, wanted as num) as num
	return held_by_source(self, status_id, source) == !!wanted

// --- Output -----------------------------------------------------------------------------------

// --- Reactive output: canmove, HUD and sight (doc/rewrite/life_sequences.md S2) -------------------
// Three on_change(cond_published(...)) entries in CAPABILITIES(/mob/living) (combat_ai/integration/mob_living.dm), not Life steps:
// each runs when one of its keys is published (the mob's tracked stat, or a MOB_KEY_* fact its producer publishes:
// PUBLISH_CHANGE), once per drain. HUD and sight are coalesce(leading = TRUE): the first change runs at once, the rest
// inside one LIFE_PRESENT_MIN_INTERVAL are held for one trailing run (a walking player raises a location change most ticks and the HUD needs only
// the latest state). The HUD entry's `when` is life_hud_wanted(): a mob without a client opens no window. Rewakes (darksight re-adapting, a fading overlay, a remote-view listener) are keyed after()
// timers. There is no manual refresh: each reaction declares the facts below by hand (published keys), and
// tools/ci/derived_reads_lint.py generates the rest from what its procs and their helpers read
// (reaction_reads() in code/_generated/reads.dm: every such var is tracked, a relation, or PUBLISHED_BY a key).

/// The Life sets that derive canmove / draw a HUD and sight (the decoy and delisted mobs do neither).
#define LIFE_CANMOVE_SETS (LIFE_SET_LIVING | LIFE_SET_ROBOT)
#define LIFE_PRESENT_SETS (LIFE_SET_LIVING | LIFE_SET_ROBOT | LIFE_SET_AI | LIFE_SET_PAI)
// What each reaction reads: the facts its old stages woke on (their wake_on channels plus their pipeline's
// wake_all), as change keys. The catch-all channel is gone: a hand change that should redraw writes its
// var through a setter or publishes the fact (MOB_KEY_VIEW for what the client looks through).
/// after() keys of the rewakes.
#define LIFE_HUD_REWAKE "life_hud"
#define LIFE_VISION_REWAKE "life_vision"

/// Not transforming and somewhere (the Life frame's "placed").
/mob/living/proc/life_placed() as num
	return loc && !transforming

/mob/living/proc/life_canmove_wanted(datum/act/A) as num
	return living_rules_of(src).life_set & LIFE_CANMOVE_SETS

/// The HUD reaction's gate: only a mob with a client draws one.
/mob/living/proc/life_hud_wanted(datum/act/A) as num
	return client && (living_rules_of(src).life_set & LIFE_PRESENT_SETS)

/// Sight flags matter for every living mob, client or not.
/mob/living/proc/life_vision_wanted(datum/act/A) as num
	return living_rules_of(src).life_set & LIFE_PRESENT_SETS

/mob/living/proc/life_canmove_changed(datum/act/A) as null
	if(QDELETED(src) || !life_canmove_wanted())
		return
	life_canmove()

/// Whether the mob can move (lying, stunned, buckled, ...). Resting and buckling update canmove
/// themselves, and the statuses when they start or end.
/mob/living/proc/life_canmove() as null
	if(life_placed())
		update_canmove()

/mob/living/proc/life_hud_changed(datum/act/A) as null
	if(QDELETED(src) || !life_hud_wanted())
		return
	life_hud_pass()

/// A move changed the place the mob stands in: only what the HUD reads from the place is redrawn (life_hud_place()), never the whole pass.
/mob/living/proc/life_hud_place_changed(datum/act/A) as null
	if(QDELETED(src) || !life_hud_wanted() || !life_placed())
		return
	life_hud_place()

/// The part of the HUD that depends on where the mob is. A type whose life_hud() reads its place (a robot's air, a pAI's card) overrides this and calls ..().
/mob/living/proc/life_hud_place() as num
	SHOULD_CALL_PARENT(TRUE)
	if(!hud_available())
		return FALSE
	var/place_started = TICK_USAGE
	life_hud_darksight()
	KM_SLOW_INNER(place_started, "life_hud_place darksight [type]") // the tick ledger names a step's HUD place pass when it passes KM_SLOW_SPAN_MIN_MS
	return TRUE

/// One reactive HUD pass: draw it, then arm its rewake (darksight, fading overlays) or, while it
/// still has work (life_hud_idle() FALSE), run again a Life cycle later.
/mob/living/proc/life_hud_pass() as null
	if(!life_placed())
		return
	var/pass_started = TICK_USAGE
	life_hud()
	KM_SLOW_INNER(pass_started, "life_hud pass [type]")
	var/delay = life_hud_idle() ? life_hud_rewake_delay() : LIFE_CYCLE
	if(delay > 0 && client)
		after(src, delay, PROC_REF(life_hud_rewake), key = LIFE_HUD_REWAKE, clock = CLOCK_WORLD)

/mob/living/proc/life_hud_rewake() as null
	if(QDELETED(src) || !life_hud_wanted())
		return
	life_hud_pass()

/mob/living/proc/life_vision_changed(datum/act/A) as null
	if(QDELETED(src) || !life_vision_wanted())
		return
	life_vision_pass()

/// One reactive sight pass, then its rewake (a player's view) or, while a listener (remote view)
/// wants the signal, again a Life cycle later.
/mob/living/proc/life_vision_pass() as null
	life_vision()
	var/delay = life_vision_idle() ? life_vision_rewake_delay() : LIFE_CYCLE
	if(delay > 0)
		after(src, delay, PROC_REF(life_vision_rewake), key = LIFE_VISION_REWAKE, clock = CLOCK_WORLD)

/mob/living/proc/life_vision_rewake() as null
	if(QDELETED(src) || !life_vision_wanted())
		return
	life_vision_pass()

/// The player HUD. Returns FALSE when there is no HUD to update. Only the HUD reaction runs it (life_hud_pass()).
/mob/living/proc/life_hud() as num
	SHOULD_CALL_PARENT(TRUE)
	if(!hud_available())
		return FALSE
	var/darksight_started = TICK_USAGE
	life_hud_darksight()
	KM_SLOW_INNER(darksight_started, "life_hud darksight [type]")
	var/icons_started = TICK_USAGE
	life_hud_health_icons()
	KM_SLOW_INNER(icons_started, "life_hud health icons [type]")
	return TRUE


/mob/proc/claim_global_hud(overlay) as null
	if(!overlay)
		return
	var/list/claims = STATE_GET(src, mob_misc, global_hud_claims)
	if(!claims)
		claims = list()
		STATE_SET(src, mob_misc, global_hud_claims, claims)
	claims[overlay] = TRUE

GLOBAL_TABLE(global_hud_overlays, GLOBAL_PROC_REF(build_global_hud_overlays))

/// The overlays the global HUD owns, in the order reconcile_global_huds() walks them.
/proc/build_global_hud_overlays() as /list /*returns: list(/atom/movable/screen|list(/atom/movable/screen))*/
	return list(GLOB.global_hud.blurry, GLOB.global_hud.druggy, GLOB.global_hud.vimpaired, GLOB.global_hud.darkMask, GLOB.global_hud.nvg, GLOB.global_hud.thermal, GLOB.global_hud.meson, GLOB.global_hud.science, GLOB.global_hud.material, GLOB.global_hud.whitense, GLOB.global_hud.heavy_whitense)

/mob/proc/reconcile_global_huds() as null
	var/list/claims = STATE_GET(src, mob_misc, global_hud_claims)
	STATE_SET(src, mob_misc, global_hud_claims, null)
	if(!client)
		return
	var/list/owned /*: list(/atom/movable/screen|list(/atom/movable/screen)) */ = GLOBAL_TABLE_GET(global_hud_overlays)
	for(var/overlay in owned)
		var/shown = islist(overlay) ? (overlay[1] in client.screen) : (overlay in client.screen)
		if(claims?[overlay])
			if(!shown)
				client_screen_include(client, overlay)
		else if(shown)
			client_screen_remove(client, overlay)
	for(var/overlay in claims)
		if(!(overlay in owned))
			client_screen_include(client, overlay)

/// The root's health icon is event-driven; darksight re-adapts on a timer for players.
/// Mob types with their own HUD (life_hud() overrides) keep it awake unless they say otherwise.
/mob/living/proc/life_hud_idle() as num
	return !act_wanted(src, /datum/act/draw_hud)

/mob/living/proc/life_hud_rewake_delay() as num
	return src.client ? 5 SECONDS : 0

/// Health doll / health icon. Returns FALSE when a component draws it instead.
/mob/living/proc/life_hud_health_icons() as num
	SHOULD_CALL_PARENT(TRUE)
	var/datum/act/draw_health_icon/draw = ACT_ATTEMPT(src, draw_health_icon)
	if(ACT_REFUSED_BY(draw))
		return FALSE
	act_cancel(draw)
	return TRUE

/// How strong night vision is for `sight` tiles of darksight, 0..1: none with no darksight, DARKSIGHT_BASE_STRENGTH up to DARKSIGHT_MIN_SIGHT, full at DARKSIGHT_FULL_SIGHT.
/proc/darksight_strength(sight as num) as num
	if(sight <= 0)
		return 0
	return clamp((sight - DARKSIGHT_MIN_SIGHT) / (DARKSIGHT_FULL_SIGHT - DARKSIGHT_MIN_SIGHT), DARKSIGHT_BASE_STRENGTH, 1)

/// The half width, in tiles, of the smaller side of the view `view` (a number or "WxH").
/proc/darksight_view_radius(view as num|text) as num
	var/list/size /*: list(num) */ = getviewsize(view)
	return min(size[1], size[2]) / 2

/// How wide the night-vision disc reaches, in tiles: to the outer edge of the last tile the sight shows (DARKSIGHT_SIGHT_EDGE past the darksight distance), never past
/// the view. The icon fades to nothing at its rim, so the glow is gone exactly where sight ends: under the DM lighting engine BYOND hides the dark turfs past see_in_dark,
/// and a disc that was still bright there (it used to reach a tile further) ended in a hard edge; under client lighting the fade is the edge of night vision itself.
/proc/darksight_radius(sight as num, view_radius as num) as num
	if(sight <= 0)
		return 0
	return clamp(sight + DARKSIGHT_SIGHT_EDGE, 0, view_radius)

/// The scale to draw the 480 px overlay icon at so its disc reaches darksight_radius().
/proc/darksight_scale(sight as num, view_radius as num) as num
	return max(darksight_radius(sight, view_radius), 0.1) / DARKSIGHT_ICON_RADIUS

/// The overlay's alpha, 0..1, for `sight` tiles of darksight over a floor that looks `darkness` dark (0..1): it eases in with the dark, none in light.
/proc/darksight_alpha(sight as num, darkness as num) as num
	return DARKSIGHT_MAX_ALPHA * darksight_strength(sight) * clamp(darkness, 0, 1)

/// Adapts the night-vision overlay to the light level and the mob's darksight.
/mob/living/proc/life_hud_darksight() as null
	PUBLISH(src, mob_handle_hud_darksight)
	var/image/dsoverlay = hud_of(src)?.dsoverlay
	if(!dsoverlay) // no client, nothing to adapt
		return

	var/view_radius = darksight_view_radius(client?.view || world.view)
	var/sight = src.seedarkness ? src.see_in_dark : DARKSIGHT_FULL_SIGHT
	var/brightness = 0.0 //We'll assume it's superdark if we can't find something else.

	if(!src.seedarkness)
		brightness = 0
	else if(isturf(src.loc))
		var/turf/T = src.loc //Will be true 99% of the time, thus avoiding the whole elif chain
		brightness = client_darksight_brightness(T)
	//Snowflake treatment of potential locations
	else if(istype(src.loc,/obj/mecha)) //I imagine there's like displays and junk in there. Use the lights!
		brightness = 1
	else if(istype(src.loc,/obj/item/holder)) //Poor carried teshari and whatnot should adjust appropriately
		var/turf/T = get_turf(src)
		brightness = client_darksight_brightness(T)

	var/current = dsoverlay.alpha/255
	var/adjust_to = darksight_alpha(sight, 1 - brightness)
	var/scale = darksight_scale(sight, view_radius)
	var/current_scale = dsoverlay.transform.a
	var/distance = abs(current-adjust_to)		//Used for how long to animate for
	if(distance < 0.01 && abs(current_scale - scale) < 0.02) return //We're already all set

	if(abs(current_scale - scale) >= 0.02) // the disc's size follows see_in_dark and the view: rare, so always logged
		log_world("darksight: [src] ([ckey]) night-vision disc scale [round(current_scale, 0.01)] -> [round(scale, 0.01)] (see_in_dark [see_in_dark], seedarkness [seedarkness], sight [sight], radius [darksight_radius(sight, view_radius)] of view radius [view_radius])")
	if(client_glow_trace_line())
		log_world("client lighting: night vision of [src] eases from alpha [round(current * 255)] to [round(adjust_to * 255)] at scale [round(scale, 0.01)] (turf brightness [round(brightness, 0.01)], sight [sight] of view radius [view_radius])")
	animate(dsoverlay, alpha = (adjust_to*255), transform = matrix(scale, 0, 0, 0, scale, 0), time = max(distance * 10 SECONDS, 1 SECONDS))

/// Sight flags: SEE_TURFS, see_in_dark, see_invisible, vision planes. Only the sight reaction runs it (life_vision_pass()).

/// Variants set their sight, then call ..() last to send the vision signal.
/mob/living/proc/life_vision() as null
	SHOULD_CALL_PARENT(TRUE)
	sight |= SEE_BLACKNESS // the unseen area is drawn black over the planes, so a large sprite's overhang onto a dark tile is darkened (as in /tg)
	PUBLISH(src, mob_handle_vision)

/// The root only notifies listeners (remote view); sight inputs wake it.
/// Every override's inputs are channel-reported (LIFE_VISION_CHANNELS), so all of them idle once they have
/// run, unless a listener (remote view) wants the signal every cycle.
/mob/living/proc/life_vision_idle() as num
	return !notice_wanted(src, /datum/notice/mob_handle_vision)

/mob/living/proc/life_vision_rewake_delay() as num
	return src.client ? 5 SECONDS : 0

// ---------------------------------------------------------------- Life state
// Live simulation state Life stages read to decide there is work (LIFE_CONDITION_READS). Tracked in place: written only through
// the generated set_<name>() setters, and the stages that read them wake on them.

/// Technomancer instability.
/mob/living/var/instability = 0 as num
/// Gross boolean for keeping VR mobs in VR.
/mob/living/var/virtual_reality_mob = FALSE as num
/// If they're glowing!
/mob/living/var/glow_toggle = FALSE as num
/// Ignore the manual toggle.
/mob/living/var/glow_override = FALSE as num
/mob/living/var/glow_range = 2 as num
/mob/living/var/glow_intensity = null //: num|null
/// The color they're glowing!
/mob/living/var/glow_color = "#FFFFFF" as text
/// The mob this one was transformed from (vore/mob_tf.dm).
/mob/living/var/mob/living/tf_mob_holder = null
/// sdisabilities and ear_damage are /mob vars (every mob type writes them); Life reads them.
/mob/var/sdisabilities = 0 as num
/mob/var/ear_damage = 0 as num
/// Cult stuff.
/mob/living/simple_mob/var/purge = 0 as num

// ---------------------------------------------------------------- identity

/// Something this movable shows of its carrier's identity changed (the name on an ID or a PDA): the living mob carrying
/// it, however deep, hears MOB_KEY_IDENTITY (its visible name step reads it). Called by those setters only.
/atom/movable/proc/identity_changed_on_holder() as null
	var/atom/A = loc
	while(A && !isturf(A))
		if(isliving(A))
			PUBLISH_CHANGE(A, MOB_KEY_IDENTITY)
			return
		A = A.loc

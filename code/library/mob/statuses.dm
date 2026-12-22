// Mob statuses on the stat layer (doc/rewrite/final_api.html section 5 "Statuses"; doc/rewrite/archive/retirement_log.md L3).
//
// Every timed impairment a mob can suffer (stun, sleep, blindness, stutter, dizziness, ...) is a status stat: STAT(..., units =), its value the
// strongest hold. A mob's own dose is its SRC_STATUS hold, timed on the mob's biology clock (stasis pauses it); anything else that keeps a
// status on (voluntary sleep, a disability, a cryo cell) holds it under its own source. Nothing counts a status down per frame: a hold ends at
// its deadline. Its immunity is the companion stat STAT_IMMUNE(STAT_X): held by type declarations (immune_to()), mutations and godmode, it
// zeroes the status while TRUE.
//
// Amounts are units, points of a status: `wear` of them wear off per LIFE_CYCLE (a mob's status_rate() may change that: resting, a
// blindfold, a species' waking speed). A dose's hold value is the wear rate its deadline was computed with, so a rate change rescales what
// is left (status_rate_check()) and has_status() is "the value is above 0".
//
// What else a status does is its policy (status_policies()): a cap, whether increases are scaled by resistances (status_scale()), a veto
// event, a screen alert and an indicator, and hooks when it starts, ends or is increased. The stat layer calls status_flipped() the moment a
// status starts or ends, so canmove and alerts follow at once.

STAT(/mob, stunned, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, weakened, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, paralyzed, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, sleeping, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, confused, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, blinded, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, blurry, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, nearsighted, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, deafened, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, stuttering, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, muted, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, drugged, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, slurring, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, drowsy, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, hallucinating, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, dizzy, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, jittery, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
/// Fear (phobias, frights) and tiredness (vore drain): points that wear off one per cycle; a human reacts to how many are left.
STAT(/mob, fear, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
STAT(/mob, tiredness, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
/// Godmode: no harm reaches the mob, and it holds the incapacitation immunities while on.
STAT(/mob, godmode, ANY, virtual = TRUE)

SOURCE_DEF(godmode)
SOURCE_DEF(voluntary_sleep)
SOURCE_DEF(disability_blind)
/// A sight that is down for a reason that is not a timed dose: dead senses, no seeing eyes, a sleeping body (set_blinded()).
SOURCE_DEF(sight_state)
/// A rig helmet whose visor restriction blinds the wearer.
SOURCE_DEF(rig_visor)
/// A blindfold over the eyes.
SOURCE_DEF(blindfold)
SOURCE_DEF(disability_deaf)
SOURCE_DEF(mutation_hulk)

/// Blindness that is not a timed dose: a hold on STAT_BLINDED sourced SRC_SIGHT_STATE while `blind`, released otherwise. `blinded` is the status
/// stat's own var, so it is never written directly (the served value would stop following the holds); a hold already in the wanted state raises no change.
/mob/proc/set_blinded(blind as num) as null
	if(!!held_by_source(src, STAT_BLINDED, SRC_SIGHT_STATE) == !!blind)
		return
	if(blind)
		hold(src, STAT_BLINDED, 1, SRC_SIGHT_STATE)
	else
		release(src, STAT_BLINDED, SRC_SIGHT_STATE)

/// Godmode's incapacitation immunities, for /mob's CAPABILITIES block (mob_defines.dm).
/proc/godmode_immunities() as /list /*returns: list(/datum/entry|null)*/
	return list(immune_to(STAT_STUNNED, when = STAT_GODMODE), immune_to(STAT_WEAKENED, when = STAT_GODMODE), immune_to(STAT_PARALYZED, when = STAT_GODMODE))

/// The incapacitation immunities, for a type's CAPABILITIES block: mob types immune by nature.
/proc/immune_to_incapacitation() as /list /*returns: list(/datum/entry|null)*/
	return list(immune_to(STAT_STUNNED), immune_to(STAT_WEAKENED), immune_to(STAT_PARALYZED))

// ---------------------------------------------------------------- policies

/// What a status does beyond its timed holds. One per status, built once.
/datum/status_policy
	var/id //: num|null
	/// Units that wear off per LIFE_CYCLE (a mob's status_rate() may change it).
	var/wear = 1 as num
	/// The rate while the mob rests (status_resting()); 0: no difference.
	var/wear_resting = 0 as num
	/// Most units the status can hold; 0: no cap.
	var/max_units = 0 as num
	/// Increases pass through the mob's status_scale() (resistances).
	var/scaled = FALSE as num
	/// The generated publish proc of the notice an increase announces (amount), before it applies: remote view ends on it.
	var/announce //: /proc|null
	/// A screen alert while active (category and type), and a status indicator (icon state).
	var/alert //: text|null
	var/alert_type //: path|null
	var/indicator //: text|null
	/// Procs on the mob called when the status starts, ends, or is increased.
	var/on_start //: text|null
	var/on_end //: text|null
	var/on_increase //: text|null

/// A status's policy, as its row in GLOB.status_policies names it. `announce` (a global proc) and the hooks (procs of the mob) are proc-ref
/// slots: their fields hold only what a row gave.
/datum/status_policy/New(id /*: num|null */, wear = 1 as num, wear_resting = 0 as num, max_units = 0 as num, scaled = FALSE as num, announce /*: /proc */ = null, alert = null as text, alert_type /*: path */ = null, indicator = null as text, on_start = null as text, on_end = null as text, on_increase = null as text)
	PROC_SLOT(announce)
	PROC_SLOT(on_start)
	PROC_SLOT(on_end)
	PROC_SLOT(on_increase)
	src.id = id
	src.wear = wear
	src.wear_resting = wear_resting
	src.max_units = max_units
	src.scaled = scaled
	src.announce = announce
	src.alert = alert
	src.alert_type = alert_type
	src.indicator = indicator
	src.on_start = on_start
	src.on_end = on_end
	src.on_increase = on_increase

/// Status id -> /datum/status_policy, built once at global init from its rows: new /datum/status_policy(STAT_X, field = value, ...).
GLOBAL_LIST_INIT(status_policies, status_policies_build(list( //: list(text = /datum/status_policy)
		new /datum/status_policy(STAT_STUNNED, scaled = TRUE, announce = /proc/publish_living_status_stun, alert = "stunned", alert_type = /atom/movable/screen/alert/stunned, indicator = "stunned",
			on_increase = /mob/proc/status_clear_facing, on_start = /mob/proc/status_incapacitation_changed, on_end = /mob/proc/status_incapacitation_changed),
		new /datum/status_policy(STAT_WEAKENED, scaled = TRUE, announce = /proc/publish_living_status_weaken, alert = "weakened", alert_type = /atom/movable/screen/alert/weakened, indicator = "weakened",
			on_increase = /mob/proc/status_clear_facing, on_start = /mob/proc/status_knocked_down, on_end = /mob/proc/status_incapacitation_changed),
		new /datum/status_policy(STAT_PARALYZED, scaled = TRUE, announce = /proc/publish_living_status_paralyze, alert = "paralyzed", alert_type = /atom/movable/screen/alert/paralyzed, indicator = "paralysis",
			on_increase = /mob/proc/status_clear_facing, on_start = /mob/proc/status_passed_out, on_end = /mob/proc/status_incapacitation_changed),
		new /datum/status_policy(STAT_SLEEPING, scaled = TRUE, announce = /proc/publish_living_status_sleep, alert = "asleep", alert_type = /atom/movable/screen/alert/asleep, indicator = "sleeping",
			on_increase = /mob/proc/status_clear_facing, on_start = /mob/proc/status_incapacitation_changed, on_end = /mob/proc/status_incapacitation_changed),
		new /datum/status_policy(STAT_CONFUSED, scaled = TRUE, alert = "confused", alert_type = /atom/movable/screen/alert/confused, indicator = "confused"),
		new /datum/status_policy(STAT_BLINDED, scaled = TRUE, announce = /proc/publish_living_status_blind, indicator = "blinded", on_end = /mob/proc/status_sight_returned),
		new /datum/status_policy(STAT_BLURRY),
		new /datum/status_policy(STAT_NEARSIGHTED),
		new /datum/status_policy(STAT_DEAFENED, on_start = /mob/proc/status_deafness_started, on_end = /mob/proc/status_deafness_ended),
		new /datum/status_policy(STAT_STUTTERING),
		new /datum/status_policy(STAT_MUTED),
		new /datum/status_policy(STAT_DRUGGED, alert = "high", alert_type = /atom/movable/screen/alert/high),
		new /datum/status_policy(STAT_SLURRING),
		new /datum/status_policy(STAT_DROWSY),
		new /datum/status_policy(STAT_HALLUCINATING, wear = 2),
		new /datum/status_policy(STAT_FEAR),
		new /datum/status_policy(STAT_TIREDNESS),
		// Dizziness and jitters are 0-1000 points: 3 wear off per cycle, 15 while resting.
		new /datum/status_policy(STAT_DIZZY, wear = 3, wear_resting = 15, max_units = 1000, on_start = /mob/proc/status_dizzy_started, on_end = /mob/proc/status_dizzy_ended),
		new /datum/status_policy(STAT_JITTERY, wear = 3, wear_resting = 15, max_units = 1000, on_start = /mob/proc/status_jittery_started, on_end = /mob/proc/status_jittery_ended),
)))

/proc/status_policies_build(list/policies /*: list(/datum/status_policy) */) as /list /*returns: list(text = /datum/status_policy)*/
	. = list()
	for(var/datum/status_policy/P as anything in policies)
		.["[P.id]"] = P

/// Status id -> /datum/status_policy.
/proc/status_policies() as /list /*returns: list(text = /datum/status_policy)*/
	return GLOB.status_policies

/// The policy of status `id`.
/proc/status_policy(id as num) as /datum/status_policy
	var/datum/status_policy/P = status_policies()["[id]"]
	if(!P)
		CRASH("[id] is not a status")
	return P

// ---------------------------------------------------------------- reading

/// TRUE while status `id` is in effect (any source, timed or held), and no immunity zeroes it. A status starting or ending publishes
/// MOB_KEY_STATUS (status_flipped()), which a reader of has_status() subscribes to.
READS_AS(/mob/proc/has_status, MOB_KEY_STATUS)
/mob/proc/has_status(id as num) as num
	var/value = stat_value(src, id)
	return isnum(value) && value > 0

/// TRUE while this entity is immune to status `id`.
/mob/proc/status_immune(id as num) as num
	return !!stat_value(src, STAT_IMMUNE(id))

/// The own dose's hold row of `id`, or null.
/mob/proc/status_dose(id as num) as /list /*returns: list(json|path|/datum)*/
	return stat_hold_row_of(src, id, SRC_STATUS)

/// Deciseconds of biological time until the own dose of `id` ends (0 when there is none). A hold from another source has no duration and
/// doesn't count: read has_status() for "in effect at all".
/mob/proc/status_remaining(id as num) as num
	var/list/row = status_dose(id)
	if(!row || !row[H_EXPIRES])
		return 0
	return max(row[H_EXPIRES] - stat_clock_now(src, HOLD_CLOCK_BIO), 0)

/// status_remaining() in units at the current rate, rounded up.
/mob/proc/status_units(id as num) as num
	var/left = status_remaining(id)
	return left ? CEILING(left * status_rate(id) / LIFE_CYCLE, 1) : 0

/// status_remaining() in seconds, for readouts.
/mob/proc/status_seconds(id as num) as num
	return status_remaining(id) / (1 SECONDS)

// ---------------------------------------------------------------- writing

/// "Can't go below": the own dose lasts at least `amount` units from now. Never shortens.
/mob/proc/status_at_least(id as num, amount as num) as num
	var/datum/status_policy/P = status_policy(id)
	amount = status_increase(P, amount)
	if(amount <= 0)
		return FALSE
	if(P.max_units)
		amount = min(amount, P.max_units)
	var/rate = status_rate(id)
	var/now = stat_clock_now(src, HOLD_CLOCK_BIO)
	var/until = now + amount * LIFE_CYCLE / rate
	var/list/row = status_dose(id)
	if(row && row[H_EXPIRES] >= until)
		return TRUE
	hold_until(src, id, rate, SRC_STATUS, until, clock = HOLD_CLOCK_BIO)
	return TRUE

/// Exactly `amount` units from now for the own dose; 0 ends it (other sources' holds stay).
/mob/proc/status_set(id as num, amount as num) as num
	var/datum/status_policy/P = status_policy(id)
	if(amount <= 0)
		release(src, id, SRC_STATUS)
		return TRUE
	if(!status_admit(P, amount))
		return FALSE
	if(P.max_units)
		amount = min(amount, P.max_units)
	status_increased(P)
	var/rate = status_rate(id)
	hold_until(src, id, rate, SRC_STATUS, stat_clock_now(src, HOLD_CLOCK_BIO) + amount * LIFE_CYCLE / rate, clock = HOLD_CLOCK_BIO)
	return TRUE

/// Adds `amount` units to the own dose; negative shortens it, and at or below now ends it. An increase is admitted and scaled like
/// status_at_least(); a capped status never exceeds its cap.
/mob/proc/status_adjust(id as num, amount as num) as num
	var/datum/status_policy/P = status_policy(id)
	if(amount > 0)
		amount = status_increase(P, amount)
		if(amount <= 0)
			return FALSE
	var/rate = status_rate(id)
	var/now = stat_clock_now(src, HOLD_CLOCK_BIO)
	var/list/row = status_dose(id)
	var/until = max(row ? row[H_EXPIRES] : now, now) + amount * LIFE_CYCLE / rate
	if(P.max_units)
		until = min(until, now + P.max_units * LIFE_CYCLE / rate)
	if(until <= now)
		release(src, id, SRC_STATUS)
		return TRUE
	hold_until(src, id, rate, SRC_STATUS, until, clock = HOLD_CLOCK_BIO)
	return TRUE

/// Ends the own dose (other sources' holds stay).
/mob/proc/status_end(id as num) as null
	release(src, id, SRC_STATUS)

/// The rate of `id` may have changed (resting, a blindfold): what is left of the own dose is rescaled so the same number of units remains,
/// worn off at the new rate from now on.
/mob/proc/status_rate_check(id as num) as null
	var/list/row = status_dose(id)
	if(!row || !row[H_EXPIRES])
		return
	var/used = row[H_VALUE]
	var/rate = status_rate(id)
	if(!used || used == rate)
		return
	var/now = stat_clock_now(src, HOLD_CLOCK_BIO)
	hold_until(src, id, rate, SRC_STATUS, now + (row[H_EXPIRES] - now) * used / rate, clock = HOLD_CLOCK_BIO)

// ---------------------------------------------------------------- admission, rates and hooks

/// An increase: admitted, then scaled. Returns the units to add, 0 when refused.
/mob/proc/status_increase(datum/status_policy/P, amount as num) as num
	if(amount <= 0 || !status_admit(P, amount))
		return 0
	if(P.scaled)
		amount = status_scale(P.id, amount)
	if(amount > 0)
		status_increased(P)
	return amount

/mob/proc/status_increased(datum/status_policy/P) as null
	if(P.on_increase && ismob(src))
		PLANNED_CALL(src, P.on_increase)()

/// Admission of an increase: the immunity; an admitted one is announced (its notice) before it applies.
/mob/proc/status_admit(datum/status_policy/P, amount as num) as num
	if(status_immune(P.id))
		return FALSE
	if(P.announce)
		PLANNED_CALL_GLOBAL(P.announce)(src, amount)
	return TRUE

/// Units of status `id` that wear off per LIFE_CYCLE on this entity.
/mob/proc/status_rate(id as num) as num
	var/datum/status_policy/P = status_policy(id)
	if(P.wear_resting && status_resting())
		return P.wear_resting
	return P.wear

/// TRUE while this entity rests (statuses with a wear_resting wear off at it).
/mob/proc/status_resting() as num
	return FALSE

/// Scales an increase of a `scaled` status (resistances).
/mob/proc/status_scale(id as num, amount as num) as num
	return amount

/// The stat layer: status `id` started (`active`) or ended on this entity. Its hooks run, its presentation follows, and the mob's status
/// change is announced (MOB_KEY_STATUS).
PROC_SUMMARY(/mob/proc/status_flipped) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/mob/proc/status_flipped(id as num, active as num) as null
	var/datum/status_policy/P = status_policies()["[id]"]
	if(!P)
		return
	if(ismob(src))
		if(active)
			if(P.on_start)
				PLANNED_CALL(src, P.on_start)()
		else if(P.on_end)
			PLANNED_CALL(src, P.on_end)()
		if(P.alert || P.indicator)
			status_shown(P, active)
	PUBLISH_CHANGE(src, MOB_KEY_STATUS)

/// A status with an alert or indicator started (`active`) or ended.
/mob/proc/status_shown(datum/status_policy/P, active) as null
	return

// ---------------------------------------------------------------- godmode and immunity sources

/// TRUE while `M` is in godmode.
/proc/in_godmode(datum/M) as num
	return !!stat_value(M, STAT_GODMODE)

/// Puts the mob in godmode. FALSE if it already was.
/mob/proc/enable_godmode() as num
	if(in_godmode(src))
		return FALSE
	hold(src, STAT_GODMODE, source = SRC_GODMODE)
	return TRUE

/// Takes the mob out of godmode.
/mob/proc/disable_godmode() as null
	release(src, STAT_GODMODE, SRC_GODMODE)

/// Mutation -> list(the source its immunities are held under, the statuses it makes the mob immune to while it has it).
GLOBAL_LIST_INIT(mutation_immunities, list( //: list(text = list(num))
	"[HULK]" = list(SRC_MUTATION_HULK, STAT_STUNNED, STAT_WEAKENED, STAT_PARALYZED),
))

/// Holds (or releases) the status immunities mutation `mut` grants. Called by add_mutation() and remove_mutation(); each mutation has its
/// own source, so two sources never release each other.
/mob/proc/update_mutation_immunities(mut as num) as null
	var/list/row /*: list(num) */ = GLOB.mutation_immunities["[mut]"]
	if(!row)
		return
	var/source = row[1]
	var/held = has_mutation(mut)
	for(var/i in 2 to length(row))
		if(held)
			hold(src, STAT_IMMUNE(row[i]), source = source)
		else
			release(src, STAT_IMMUNE(row[i]), source)


// Effective status sources independently veto operation admission.
MSG_DEF_SELF(living_action/stunned, "You are stunned.")
MSG_DEF_SELF(living_action/weakened, "You cannot act while knocked down.")
MSG_DEF_SELF(living_action/paralyzed, "You are paralyzed.")
MSG_DEF_SELF(living_action/sleeping, "You are asleep.")
MSG_DEF_SELF(living_action/unconscious, "You are not conscious.")

/proc/living_action_status_contributions() as /list /*returns: list(/datum/entry|null)*/
	return list(
		contributes(STAT_CAN_ACT, not(STAT_STUNNED), reason = MSG(living_action/stunned)),
		contributes(STAT_CAN_ACT, not(STAT_WEAKENED), reason = MSG(living_action/weakened)),
		contributes(STAT_CAN_ACT, not(STAT_PARALYZED), reason = MSG(living_action/paralyzed)),
		contributes(STAT_CAN_ACT, not(STAT_SLEEPING), reason = MSG(living_action/sleeping)),
		contributes(STAT_CAN_ACT, TYPE_PROC_REF(/mob/living, action_is_conscious), reason = MSG(living_action/unconscious), reads = list(nameof(/mob::stat))),
	)

/mob/living/proc/action_is_conscious() as num
	return stat == CONSCIOUS

// Sensing: a holder reacts to a Rust-owned value moving to another band, and hears only the band (S5; verdigris/ffi/src/sense.rs).
//
//   sensed(id = "pressure", reading = CH_GAS_PRESSURE, bands = list(20, 100), changed = PROC_REF(pressure_band), air = nameof(air_contents))
//   sensed(id = "temperature", reading = CH_GAS_TEMPERATURE, bands_from = PROC_REF(temperature_limits), changed = PROC_REF(temperature_band))   // limits a player can edit
//
// `source` is what is sensed (SENSE_SOURCE_GAS, the default, or SENSE_SOURCE_CHARGE, a SMES's stored charge); `reading` is a channel of the sensed cell (a CH_GAS_* of the mixture the holder holds in var `air`, or of the air of the turf it stands on when
// `air` is null). `bands` are the increasing levels; the band is how many of them the value is at or over (0 below the first). `strict` counts every
// level only once the value is past it (`value > level`): Rust compares that way, DM does not nudge levels. `bands_from` is a holder proc x(reading)
// returning the levels, `limits_from` one returning list(levels, stricts) where stricts is a list parallel to the levels (a level may be strict or not
// one by one); `hysteresis` is the distance back past a level the value must travel to leave it (-1: the channel's); both are read again whenever the holder calls sensed_relevel() (a limit was edited). `id` names the declaration on the holder (the key of sensed_band() and sensed_relevel()): a holder that senses several airs or readings gives each its own. The handler is x(band, was): it runs the frame
// Rust finds the band changed, and reads whatever else it needs itself. The band the holder is in now is sensed_band().
//
// Nothing is sent per change. Rust keeps one threshold set per (cell, channel) and this holder's levels are entries on it; DM queues
// add/remove/forget commands and sends the whole queue once per frame (vg_sense_commit). Each add carries the band DM read, so a change between
// the read and the arming still reaches the holder. The holder follows its mixture (atmos_air_set() calls sensed_rearm_all()) and is forgotten
// when it is destroyed.

CAPABILITY_TYPE(sensed, CAP_SENSED, /datum/capability/lib/sensed, key = id, id /*: text|null */ = null, reading /*: num */ = CH_GAS_PRESSURE, bands /*: list(num|text)|null */ = null, bands_from /*: text|null */ = null, limits_from /*: text|null */ = null, strict /*: num */ = FALSE, hysteresis /*: num */ = -1, source /*: num */ = SENSE_SOURCE_GAS, air /*: text|null */ = null, changed /*: text|null */ = null)

/datum/capability/lib/sensed
	holder_hooks = HOLDER_HOOK_INIT | HOLDER_HOOK_DESTROY

/// The capability-data key of a declared sensing's subscription on its holder. A declaration's subscription is made the first time it has something
/// to arm (levels and a cell) and is kept there: a sensing whose limits are empty (a firedoor while it is open, an alarm reading a gas its thresholds
/// switch off) makes nothing and reads nothing. The holder's capability teardown ends it (caps_destroy()); its destroy hook and sense_forget() tell
/// Rust first.
#define SENSED_DATA_KEY(id) "sensed:[id]"

/// One subscriber of Rust's sensing: the levels of one value of one cell, and who hears the band. A declared sensed() makes one when it first arms; code that
/// senses cells it picks as it goes (a mob's air, whatever it stands next to) makes them with sense_gas() and owns them.
/datum/sense_sub
	/// The key Rust reports this subscriber under (SSsense numbers them).
	var/key as num|null
	/// The cell armed (a Rust handle: the mixture's arena id, the SMES's entity), null while unarmed, and the watch code and channel it is on.
	var/armed_cell //: num|null
	var/armed_code as num|null
	var/armed_channel //: num|null
	/// The levels armed, and which of them are strict.
	var/list/armed_levels //: list(num)
	var/list/armed_stricts //: list(num)
	/// The band the owner is told it is in.
	var/band = 0 as num
	/// Who hears the band (a plain reference, cleared when it dies) and, for a made one, the proc of it that runs, x(band, was) (sense_gas()'s
	/// and sense_heat()'s proc-ref slot). A declared one runs its declaration's `changed` (declared, below).
	var/datum/owner
	var/handler //: text|/proc|null
	/// TRUE for a declared sensed()'s subscription: its owner's declaration `id` hears the band.
	var/declared = FALSE as num
	/// The distance back past a level the value must travel to leave it (-1: the channel's).
	var/hysteresis = -1 as num
	/// A declared sensing: its id on the owner. A made one (sense_gas()): the mixture and the channel read.
	var/id //: num|text|null
	/// A weak handle of the mixture (a weak var holds a handle, not the datum): read with gas().
	var/gas //: num|text|null
	var/reading //: num|null

CAPABILITIES(/datum/sense_sub)
	ref_one(nameof(owner), /datum)
	ref_one(nameof(gas), /datum/gas_mixture, weak = TRUE)

/// `handler` is a made subscription's proc of its owner (a proc-ref slot; null for a declared one).
/datum/sense_sub/New(handler /*: /proc|text */)
	PROC_SLOT(handler)
	..()
	src.handler = handler

/datum/sense_sub/on_destroy(force as num)
	SSsense.forget(src)

/// Whether the cells this subscriber senses exist in Rust now (a gas cell or a SMES entity only once the turfs are registered).
/datum/sense_sub/proc/armable() as num
	return air_turfs_registered()

/// Registers this subscriber again on the cell its source is in now, with the levels it armed (the turfs registered, or its cell moved).
/datum/sense_sub/proc/rearm(list/levels /*: list(num) */, list/stricts /*: list(num) */) as null
	var/datum/gas_mixture/mixture = gas()
	if(mixture)
		sense_gas_arm(src, mixture, levels, stricts)
	else
		sensed_arm_by_id(owner, id)

/datum/capability/lib/sensed/on_holder_init(datum/act/eval/A)
	sensed_arm(A.holder, src)

/datum/capability/lib/sensed/on_holder_destroy(datum/act/eval/A)
	var/datum/sense_sub/sub = sensed_sub(A.holder, src)
	if(!sub)
		return
	SSsense.forget(sub)
	rel_clear(sub, nameof(sub.owner))

/// A holder is being destroyed (engine_forget()): Rust drops every entry of each of its sensings, also when its destroy hook did not run (forgetting twice is nothing).
/proc/sense_forget(datum/D) as null
	for(var/datum/capability/lib/sensed/def as anything in table_cap_defs(table_of(D), CAP_SENSED))
		var/datum/sense_sub/sub = sensed_sub(D, def)
		if(sub)
			SSsense.forget(sub)

/// The subscription of `holder`'s declaration `def`, or null while that sensing has never had anything to arm.
/proc/sensed_sub(datum/holder, datum/capability/lib/sensed/def) as /datum/sense_sub
	var/datum/sense_sub/sub = capability_data(holder)?[SENSED_DATA_KEY(def.id)]
	return istype(sub) ? sub : null

/// The holder's band changed: its declaration's `changed` runs as x(band, was).
/datum/capability/lib/sensed/proc/heard(atom/holder, band as num, was as num) as null
	holder_call(holder, changed, list(band, was)) // `changed`: a callback field

/// What `def` senses on `holder` now, as list(watch code, cell, channel, value), or null when there is nothing to sense (no mixture, a SMES not yet in Rust).
/datum/capability/lib/sensed/proc/target_of(atom/holder) as /list /*returns: list(null|num)*/
	if(source == SENSE_SOURCE_CHARGE)
		var/obj/machinery/power/smes/S = holder
		if(!istype(S) || !S.vg_entity)
			return null
		return list(VG_KIND_SMES, S.vg_entity, smes_charge_channel(), S.stored_charge())
	var/datum/gas_mixture/mixture = gas_air_of(holder, air)
	var/cell = mixture?.arena_id()
	if(isnull(cell))
		return null
	return list(VG_GAS_HANDLES, cell, reading, gas_reading(mixture, reading))

/// The levels `def` senses on `holder` now and which of them count only once the value is past them: list(levels, stricts).
/datum/capability/lib/sensed/proc/limits_of(atom/holder) as /list /*returns: tuple(list(num), list(num))*/
	if(limits_from)
		return call_named(holder, limits_from, reading)
	var/list/levels = bands_from ? call_named(holder, bands_from, reading) : bands
	var/list/stricts /*: list(num) */ = list()
	for(var/level in levels)
		stricts += strict ? TRUE : FALSE
	return list(levels, stricts)

/// The band `value` is in among `levels` (how many it is at or over, or past it where `stricts` says so).
/proc/sense_band(value as num, list/levels /*: list(num) */, list/stricts /*: list(num) */) as num
	. = 0
	for(var/i in 1 to length(levels))
		if(stricts[i] ? value <= levels[i] : value < levels[i])
			break
		.++

/// Points `holder`'s sensing `def` at its cell and levels now: nothing is sent when it is already armed on them.
/proc/sensed_arm(atom/holder, datum/capability/lib/sensed/def) as null
	if(!def.changed || (!isnull(def.bands) + !isnull(def.bands_from) + !isnull(def.limits_from)) != 1)
		declare_report("sensed on [holder.type]: it needs a handler `changed` and exactly one of bands, bands_from and limits_from")
		return
	var/datum/sense_sub/sub = sensed_sub(holder, def)
	var/list/limits = def.limits_of(holder)
	var/list/levels = limits[1]
	var/list/stricts = limits[2]
	// The cell is looked up (and its value read) only when there are levels to put on it.
	var/list/target /*: list(null|num) */ = length(levels) ? def.target_of(holder) : null
	if(!target)
		// Nothing to sense now. A sensing that never armed makes nothing (an open firedoor's nine); one that did lets its cell go.
		if(sub)
			SSsense.disarm(sub)
			sub.band = 0
		return
	if(!sub)
		sub = new
		LAZYSET(capability_runtime(holder).data, SENSED_DATA_KEY(def.id), sub)
		rel_set(sub, nameof(sub.owner), holder)
		sub.declared = TRUE
		sub.id = def.id
		sub.reading = def.reading
		sub.hysteresis = num_or_null(def.hysteresis)
	sub.band = sense_band(target[4], levels, stricts)
	SSsense.arm(sub, target[1], target[2], target[3], levels, stricts)

/// Re-points every sensing of `holder` (it moved, or its air was pointed at another mixture).
/proc/sensed_rearm_all(atom/holder) as null
	var/datum/type_table/T = table_of(holder)
	for(var/datum/capability/lib/sensed/def as anything in table_cap_defs(T, CAP_SENSED))
		sensed_arm(holder, def)

/// The holder's limits changed (`bands_from` answers differently): its levels are registered again, replacing the old ones in one batch.
/proc/sensed_relevel(atom/holder, id as text) as null
	var/datum/capability/lib/sensed/def = cap_of(holder, CAP_SENSED, id)
	if(def)
		sensed_arm(holder, def)

/// The band `holder` last sensed on its declaration `changed` (0 before the first reading).
/proc/sensed_band(atom/holder, id as text) as num
	var/datum/capability/lib/sensed/def = cap_of(holder, CAP_SENSED, id)
	var/datum/sense_sub/sub = def ? sensed_sub(holder, def) : null
	return sub ? sub.band : 0

/// The levels `holder`'s declaration `id` is registered with now (null when it senses nothing).
/proc/sensed_levels(atom/holder, id as text) as /list /*returns: list(num)*/
	var/datum/capability/lib/sensed/def = cap_of(holder, CAP_SENSED, id)
	var/datum/sense_sub/sub = def ? sensed_sub(holder, def) : null
	return sub?.armed_levels

/// Senses channel `reading` of `mixture` against the increasing `levels` (`stricts`: a list parallel to them, TRUE for a level counted only once the value is
/// past it): `owner`'s `handler` runs as x(band, was) when the band changes. The subscription is the caller's to hold (owns_many) and to qdel; it follows
/// the mixture when the turfs register, and is told the band it is in only when that is not the band read here.
/proc/sense_gas(datum/owner, handler as text, datum/gas_mixture/mixture, reading as num, list/levels /*: list(num) */, list/stricts /*: list(num) */, hysteresis = -1 as num) as /datum/sense_sub
	PROC_SLOT(handler)
	var/datum/sense_sub/sub = new(handler)
	rel_set(sub, nameof(sub.owner), owner)
	sub.reading = reading
	sub.hysteresis = hysteresis
	rel_set(sub, nameof(sub.gas), mixture)
	if(!stricts)
		stricts = list()
		for(var/level in levels)
			stricts += FALSE
	sense_gas_arm(sub, mixture, levels, stricts)
	return sub

/// Registers a made subscription on `mixture`'s cell.
/proc/sense_gas_arm(datum/sense_sub/sub, datum/gas_mixture/mixture, list/levels /*: list(num) */, list/stricts /*: list(num) */) as null
	var/cell = mixture?.arena_id()
	if(isnull(cell) || !length(levels))
		SSsense.disarm(sub)
		return
	sub.band = sense_band(gas_reading(mixture, sub.reading), levels, stricts)
	SSsense.arm(sub, VG_GAS_HANDLES, cell, sub.reading, levels, stricts)

/// The charge component's channel (a channel index Rust owns).
/proc/smes_charge_channel() as num
	var/static/channel
	if(isnull(channel))
		channel = vg_world_channel(VG_KIND_SMES, "charge")
	return channel

/// The sensing system: numbers the subscribers, queues their commands and sends them in one batch per frame.
SYSTEM_DEF(sense)
	name = "Sensing"
	/// The next subscriber key (Rust carries it in a 24-bit float, so it wraps well before it could be reused while live).
	VAR_PRIVATE/next_key = 0 as num
	/// Subscribers: key as text -> the record's token (a weak handle).
	VAR_PRIVATE/list/subs = list() //: list(/datum/sense_sub)
	/// The commands waiting for the next batch, flat (see sense_commit in sense.rs).
	VAR_PRIVATE/list/queue = list() //: list(num)
	/// Batches sent, commands sent, band records heard and handlers run (a trace for tests and the profiler).
	var/commits = 0 as num
	var/commands_sent = 0 as num
	var/records_heard = 0 as num
	var/handled = 0 as num

/datum/system/sense/reactions()
	. = ..()
	. += work_every(1, PROC_REF(flush), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/datum/system/sense/proc/key_text(key as num) as text
	return num2text(key, 12)

/// Subscribers alive.
/datum/system/sense/proc/live_count() as num
	return length(subs)

/// Registers (or replaces) `sub`'s levels on `cell`.
/datum/system/sense/proc/arm(datum/sense_sub/sub, code as num, cell as num, channel as num, list/levels /*: list(num) */, list/stricts /*: list(num) */) as null
	if(isnull(sub.key))
		sub.key = ++next_key
		if(next_key >= 16000000)
			next_key = 0
		subs[key_text(sub.key)] = handle_of(sub)
	else if(sub.armed_code == code && sub.armed_cell == cell && sub.armed_levels ~= levels && sub.armed_stricts ~= stricts)
		return
	else if(!isnull(sub.armed_cell) && (sub.armed_cell != cell || sub.armed_code != code))
		queue += list(SENSE_OP_REMOVE, sub.armed_code, sub.armed_cell, sub.armed_channel, sub.key)
	sub.armed_code = code
	sub.armed_channel = channel
	sub.armed_cell = cell
	sub.armed_levels = levels.Copy()
	sub.armed_stricts = stricts.Copy()
	var/strict_mask = 0
	for(var/i in 1 to length(stricts))
		if(stricts[i])
			strict_mask |= 1 << (i - 1)
	if(sub.armable())
		queue += list(SENSE_OP_ADD, code, cell, channel, sub.key, sub.band, strict_mask, sub.hysteresis, length(levels))
		queue += levels
		wake_work_item(PROC_REF(flush))

/// `sub` senses nothing now (no mixture, or no levels).
/datum/system/sense/proc/disarm(datum/sense_sub/sub) as null
	if(isnull(sub.key) || isnull(sub.armed_cell))
		return
	queue += list(SENSE_OP_REMOVE, sub.armed_code, sub.armed_cell, sub.armed_channel, sub.key)
	sub.armed_cell = null
	sub.armed_code = null
	sub.armed_channel = null
	sub.armed_levels = null
	sub.armed_stricts = null
	wake_work_item(PROC_REF(flush))

/// `sub`'s owner is gone: Rust drops every entry of its key.
/datum/system/sense/proc/forget(datum/sense_sub/sub) as null
	if(isnull(sub.key))
		return
	subs -= key_text(sub.key)
	queue += list(SENSE_OP_FORGET, sub.key)
	sub.key = null
	sub.armed_cell = null
	sub.armed_code = null
	sub.armed_channel = null
	sub.armed_levels = null
	sub.armed_stricts = null
	wake_work_item(PROC_REF(flush))

/// The turfs are registered (their air moved into Rust cells): every subscriber is armed again on the cell its mixture is in now.
/datum/system/sense/proc/air_ready() as null
	for(var/key in subs)
		var/datum/sense_sub/sub = handle_get(subs[key])
		var/datum/owner = sub?.owner
		if(!owner || QDELETED(owner))
			continue
		var/list/levels /*: list(num) */ = sub.armed_levels
		var/list/stricts /*: list(num) */ = sub.armed_stricts
		sub.armed_cell = null
		sub.armed_code = null
		sub.armed_channel = null
		sub.armed_levels = null
		sub.armed_stricts = null
		sub.rearm(levels, stricts)

/proc/sensed_arm_by_id(atom/holder, id as num|text) as null
	var/datum/capability/lib/sensed/def = cap_of(holder, CAP_SENSED, id)
	if(def)
		sensed_arm(holder, def)

/// Sends the queued commands: one call, however many subscribers changed this frame.
/datum/system/sense/proc/flush(dt as num) as num
	if(!length(queue))
		return STEP_PARK
	var/list/batch /*: list(num) */ = queue
	queue = list()
	commits++
	commands_sent += length(batch)
	var/list/refused = vg_sense_commit(batch)
	if(length(refused))
		log_world("SENSE_REFUSED: [length(refused)] sensing(s) refused: [vg_sense_refused()]")
	return STEP_PARK

/// Rust reported subscriber `key` in `band` (it was in `was`): its owner's handler runs.
/datum/system/sense/proc/heard(key, band as num, was as num) as null
	records_heard++
	var/datum/sense_sub/sub = handle_get(subs[key_text(key)])
	var/datum/target = sub?.owner
	if(!target || QDELETED(target))
		return
	sub.band = band
	handled++
	if(sub.declared)
		var/datum/capability/lib/sensed/def = cap_of(target, CAP_SENSED, sub.id)
		def?.heard(target, band, was)
	else
		holder_call(target, sub.handler, list(band, was))

#undef SENSED_DATA_KEY

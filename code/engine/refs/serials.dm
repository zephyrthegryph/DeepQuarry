// Serial numbers (code/defines/engine/declare/serials.dm, doc/rewrite/proposals/relations.md D9a). One counter per declared kind.

GLOBAL_LIST_EMPTY(serial_counters) //: list(path = /datum/serial)

/// A serial kind: declared with SERIAL_DEF(), one instance per kind (GLOB.serial_counters), holding its counter.
/datum/serial
	/// The first number the kind issues.
	var/first = 1 as num
	/// TRUE when the kind counts on from saved data: it is seeded before it issues.
	var/persisted = FALSE as num
	/// The number the next take returns; null until the first take (or seed).
	var/next_number //: num|null
	/// Numeric handles are keys just like names. An ordinary list would treat them as positions.
	var/alist/keyed //: alist(num|text = num)
	/// Numbers issued since the world started, for the log and the debug view.
	var/issued = 0 as num

/// Declaration lines made inside an output, logged by the next serial_for() outside one.
GLOBAL_LIST_EMPTY(serial_unlogged) //: list(text)

/// The counter of kind `kind` (a /datum/serial path), made on first use.
/proc/serial_for(kind /*: path */) as /datum/serial
	if(length(GLOB.serial_unlogged) && !OP_PURE_ACTIVE)
		var/list/pending_lines /*: list(text) */ = GLOB.serial_unlogged
		GLOB.serial_unlogged = list() // emptied first: writing a log line may itself issue a serial and come back here
		for(var/pending in pending_lines)
			log_world(pending)
	var/datum/serial/S = GLOB.serial_counters[kind]
	if(S)
		return S
	if(!ispath(kind, /datum/serial))
		stack_trace("serial_for: [kind] is not a SERIAL_DEF kind")
		return null
	S = new kind()
	GLOB.serial_counters[kind] = S
	var/line = "serial: [kind] declared, first [S.first][S.persisted ? ", persisted (waiting for its seed)" : ""]"
	if(OP_PURE_ACTIVE)
		// Declared from inside an output (a push to Rust numbering its first group): a log write there is a purity violation, so the line waits for the next call outside one.
		LAZYADD(GLOB.serial_unlogged, line)
	else
		log_world(line)
	return S

/// The next number of `kind`, or of its run for `key` when a key is given. Null (reported) from a persisted kind nobody has seeded.
/proc/serial_issue(kind /*: path */, key as num|text) as num
	READS_FROM() // a serial is a record number: the counter is identity bookkeeping, not state a draw or condition depends on
	var/datum/serial/S = serial_for(kind)
	if(!S)
		return null
	if(S.persisted && isnull(S.next_number))
		stack_trace("serial_issue: persisted kind [kind] was never seeded: seed it from its saved data first")
		return null
	S.issued++
	if(!isnull(key))
		var/value = ALAZYACCESS(S.keyed, key)
		if(isnull(value))
			value = S.first
		ALAZYSET(S.keyed, key, value + 1)
		return value
	if(isnull(S.next_number))
		S.next_number = S.first
	var/number = S.next_number
	S.next_number = number + 1
	return number

/// Seeds `kind` so the next number is last_issued + 1 (a persisted kind's start from the database or the save).
/proc/serial_seed_kind(kind /*: path */, last_issued as num) as num
	var/datum/serial/S = serial_for(kind)
	if(!S)
		return null
	if(!isnum(last_issued))
		stack_trace("serial_seed: [kind] seeded with [last_issued], not a number")
		return null
	S.next_number = max(S.first, last_issued + 1)
	log_world("serial: [kind] seeded, next [S.next_number]")
	return last_issued

/// Starts `kind` again at its first number.
/proc/serial_reset_kind(kind /*: path */) as null
	var/datum/serial/S = serial_for(kind)
	if(!S)
		return
	S.next_number = S.persisted ? null : S.first
	S.keyed = null
	log_world("serial: [kind] reset after [S.issued] issued")

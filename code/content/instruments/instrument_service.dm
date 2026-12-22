// The instrument system (was SSinstruments): instrument data and instrument sound-channel bookkeeping.
// Playing songs schedule their own notes and
// every song is in REGISTRY_SONGS, so this has no periodic work: it is a lazy system, set up on first use
// through SSinstruments.ready() (it stays out of the boot DAG).
SYSTEM_DEF(instruments)
	name = "Instruments"
	/// List of all instrument data, associative id = datum
	var/list/datum/instrument/instrument_data = list() //: list(text = /datum/instrument)
	/// Maximum instrument channels total instruments are allowed to use. This is so you don't have instruments deadlocking all sound channels.
	var/max_instrument_channels = MAX_INSTRUMENT_CHANNELS as num
	/// Current number of channels allocated for instruments
	var/current_instrument_channels = 0 as num
	/// Single cached list for synthesizer instrument ids, so you don't have to have a new list with every synthesizer.
	var/list/synthesizer_instrument_ids //: list(text)
	var/list/note_sustain_modes = list( //: list(text)
		SUSTAIN_LINEAR,
		SUSTAIN_EXPONENTIAL,
	)

/datum/system/instruments/boots_in_dag()
	return FALSE

/// Typed, so `SSinstruments.ready().var` reads as the system's own var.
/datum/system/instruments/ready()
	RETURN_TYPE(/datum/system/instruments)
	return ..()

/datum/system/instruments/initialize()
	initialized = TRUE
	initialize_instrument_data()
	synthesizer_instrument_ids = get_allowed_instrument_ids()
	log_world("Instrument service initialized: [length(instrument_data)] instruments.")

/datum/system/instruments/stat_entry(msg as text)
	return "[..()]Songs: [REGISTRY_COUNT(REGISTRY_SONGS)] | Channels: [current_instrument_channels]/[max_instrument_channels]"

/datum/system/instruments/proc/initialize_instrument_data() as null
	for(var/path /*: path /datum/instrument */ in subtypesof(/datum/instrument))
		var/datum/instrument/instrument_path /*: path /datum/instrument */ = path
		if(initial(instrument_path.abstract_type) == path)
			continue
		var/datum/instrument/I = new path
		I.prepare_samples()
		if(!I.id)
			spent(I)
			continue
		set_instrument_data_at(I.id, I)

GLOBAL_DATUM_INIT(uniqueness_repository, /datum/repository/unique, new)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/repository/unique)
/datum/repository/unique
	var/list/generators //: list(path = /datum/uniqueness_generator)

CAPABILITIES(/datum/repository/unique)
	owns_many(nameof(generators))

/datum/repository/unique/New()
	..()

/datum/repository/unique/proc/Generate(generator_type /*: path /datum/uniqueness_generator */) /*returns: num|text|list(num)*/
	var/datum/uniqueness_generator/generator = generators?[generator_type]
	if(!generator)
		generator = new generator_type()
		rel_add(src, nameof(generators), generator, generator_type)
	var/list/generator_args = args.Copy() // Cannot cut args directly, BYOND complains about it being readonly.
	generator_args -= generator_type
	return generator.Generate(arglist(generator_args))

/datum/uniqueness_generator/proc/Generate() /*returns: num|text|list(num)*/
	return

/// The sequential_id(key) numbers: one run per key, from 100.
SERIAL_DEF(sequential_id, 100, FALSE)

/datum/uniqueness_generator/id_sequential

/datum/uniqueness_generator/id_sequential/Generate(key)
	return next_serial_keyed(sequential_id, key)

/datum/uniqueness_generator/id_random
	var/list/ids_by_key //: list(text = list(num|text))

/datum/uniqueness_generator/id_random/New()
	..()
	ids_by_key = list()

/datum/uniqueness_generator/id_random/Generate(key, min, max)
	var/list/ids = ids_by_key[key]
	if(!ids)
		ids = list()
		ids_by_key[key] = ids

	if(ids.len >= (max - min) + 1)
		log_world("## ERROR Random ID limit reached for key [key].")
		ids.Cut()

	if(ids.len >= 0.6 * ((max-min) + 1)) // if more than 60% of possible ids used
		. = list()
		for(var/i = min to max)
			if(i in ids)
				continue
			. += i
		var/id = pick(.)
		ids += id
		return id
	else
		do
			. = rand(min, max)
		while(. in ids)
		ids += .


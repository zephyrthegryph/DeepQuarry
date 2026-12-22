// Per-atom catalogue scan-delay. Per-type defaults in GLOB lookup, per-instance
// overrides in /atom/var/catalogue_delay_override (was a component; an unset var
// costs an instance nothing).

GLOBAL_LIST_INIT(catalogue_delay_by_type, list( //: list(path = num)
	/mob = 10 SECONDS,
	/turf/simulated/floor/outdoors/grass/sif = 2 SECONDS,
))


// The original proc lived on /atom and is called extensively. Keep it as
// an /atom/proc (it's not a *new* proc-table entry — it already existed).
GLOBAL_LIST_EMPTY(_catalogue_delay_resolved) //: list(path = num)

/atom/proc/get_catalogue_delay() as num
	var/override = STATE_PEEK(src, atom_misc, catalogue_delay)
	if(!isnull(override))
		return override
	return _resolve_typed_default(type, GLOB.catalogue_delay_by_type, GLOB._catalogue_delay_resolved, 5 SECONDS)

/proc/assign_catalogue_delay(atom/a, delay as num) as null
	STATE_SET(a, atom_misc, catalogue_delay, delay)

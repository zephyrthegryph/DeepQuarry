// The native layer's calls for content that have no domain of their own: its allocator report, background jobs (the station layout), the
// cave generator, the EMP and radiation fields and the chemistry cycle. Content does not call the vg_ binds (lint_scopes.toml, legacy_forms).

/// The native allocator's diagnostics (a list).
/proc/native_allocator_diagnostics() as /list /*returns: list(num)*/
	return vg_verdigris_allocator_diagnostics()

/// Submits a station layout request (`payload`, JSON text) as a native job; returns the job id.
/proc/native_station_layout_submit(payload as text) as text
	return vg_verdigris_submit_station_layout(payload)

/// The status text of native job `job_id`.
/proc/native_job_poll(job_id as text) as text
	return vg_verdigris_job_poll(job_id)

/// One page of a finished station layout job's result: `section` from `offset`, at most `limit` entries (JSON text).
/proc/native_station_layout_section(job_id as text, section as text, offset as text, limit as text) as text
	return vg_verdigris_station_layout_section(job_id, section, offset, limit)

/// Frees native job `job_id` and its result.
/proc/native_job_finish(job_id as text) as num
	return vg_verdigris_job_finish(job_id)

/// The turfs an EMP from `center` reaches for the four band `ranges` and the severity each gets, as a flat list(turf, severity, ...) in block()
/// order: clipped at the map edge on its own level, and beside a page seam continuing onto the cells past it (verdigris propagate::window).
/proc/native_emp_falloff_cells(turf/center, list/ranges /*: list(num) */) as /list /*returns: list(/turf|num)*/
	return vg_emp_falloff_cells(center, ranges)

/// Loads the radiation grid's cells (`max_x` by `max_y`).
/proc/native_radiation_set_cells(max_x as num, max_y as num, list/cells /*: list(num) */) as null
	return vg_radiation_set_cells(max_x, max_y, cells)

/// Casts one radiation pulse from (x, y, z) over `range`, down to `threshold`, at `targets`.
/proc/native_radiation_pulse(x as num, y as num, z as num, range as num, threshold as num, list/targets /*: list(num) */) as /list /*returns: list(num)*/
	return vg_radiation_pulse(x, y, z, range, threshold, targets)

/// A cave map by cellular automata.
/proc/native_cave_automata(limit_x as num, limit_y as num, iterations as num, initial_wall_cell as num) as /list /*returns: list(num)*/
	return vg_generate_automata(limit_x, limit_y, iterations, initial_wall_cell)

/// One metabolism cycle over the flat `args_flat` list.
/proc/native_chem_metabolism_cycle(list/args_flat) as /list /*returns: list(num)*/
	return vg_chem_metabolism_cycle(args_flat)

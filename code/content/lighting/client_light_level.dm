// Client lighting, piece 3: the gameplay light level. With client lighting on there are no lighting corners, so a turf's
// light level (get_lumcount(), and through it stealth, plants, cameras, darkness checks) is worked out when someone asks:
// the glowing lights near the turf (the shadow masks' chunk index) whose reach covers it, each with the same distance falloff
// the corner engine uses (LUM_FALLOFF: height LIGHTING_HEIGHT, divisor the light's range), at the tile centre. Nothing is
// stored or updated per tick.

/// Cumulative reads (benchmarks).
GLOBAL_VAR_INIT(client_light_level_reads, 0) //: num|null

/// The raw light on `T` from glowing lights (the corner engine's lum_r + lum_g + lum_b averaged per channel), occluded by each
/// light's reach, plus the sunlight on it (turf.sun_light(), averaged the same way).
/proc/client_light_level(turf/T) as num
	GLOB.client_light_level_reads++
	. = 0
	var/list/sun /*: list(num) */ = T.sun_light()
	if(sun)
		. += (sun[1] + sun[2] + sun[3]) / 3
	// A light reaches this turf only from a reach box that holds it, and the index holds a light in every chunk its box overlaps: the turf's own chunk has them all.
	for(var/datum/light_source/L as anything in GLOB.client_glow_chunks[client_glow_chunk_id(T.z, CLIENT_GLOW_CHUNK_OF(T.x), CLIENT_GLOW_CHUNK_OF(T.y))])
		if(QDELETED(L) || !L.glow_reach)
			continue
		var/turf/S = L.source_turf
		var/dx
		var/dy
		if(L.glow_seam)
			// Across a seam: T's offset in the light's window (client_shadow.dm); a turf its reach does not hold is not lit by it.
			var/list/offset /*: list(num) */ = L.glow_reach[T]
			if(!offset)
				continue
			dx = offset[1]
			dy = offset[2]
		else
			dx = T.x - S.x
			dy = T.y - S.y
			if(!L.glow_reach["[dx],[dy]"])
				continue
		var/falloff = 1 - CLAMP01(sqrt(dx * dx + dy * dy + LIGHTING_HEIGHT) / max(1, L.light_range))
		if(falloff <= 0)
			continue
		. += falloff * L.light_power * (L.lum_r + L.lum_g + L.lum_b) / 3

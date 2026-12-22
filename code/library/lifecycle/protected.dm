// The one protection contract for a wipe, a batched destroy and an evacuation
// (doc/rewrite/proposals/generated_station_regions.md, "Evacuation").

/// Whether no bulk removal may delete or strand this mob. The library knows a connected
/// player; content adds a player's disconnected body (code/content/mob/mob_protected.dm).
/mob/proc/bulk_protected() as num
	return !!client

/// A mob no bulk removal may delete or strand: a player's body, connected or not.
/proc/mob_is_protected(mob/M) as num
	return M.bulk_protected()

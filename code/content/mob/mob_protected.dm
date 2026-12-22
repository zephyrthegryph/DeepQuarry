// The content half of the protection contract (code/library/lifecycle/protected.dm).

/// A disconnected body keeps its ckey or its mind.
/mob/bulk_protected()
	return ..() || !!(ckey || mind)

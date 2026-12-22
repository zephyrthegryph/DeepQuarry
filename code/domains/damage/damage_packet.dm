// --- The sinks ------------------------------------------------------------------

/// Apply a damage packet. Returns the amount actually applied after mitigation.
/// The hit action's hooks run first (extend(/datum/act/hit/x, instead(...)) in the type's CAPABILITIES block): one that
/// cancels stops the hit. Then the sink applies it. Not overridable: a type changes where damage lands by overriding damage_sink().
/atom/proc/receive_damage(datum/damage_packet/packet) as num
	SHOULD_NOT_OVERRIDE(TRUE)
	// The engine's hit action (the hit bridge): hooks of /datum/act/hit and its entry subtypes run first. A holder nothing hooks pays one act_wanted() check.
	var/hit = ACT_PASS
	if(!(packet.entry == DAMAGE_ENTRY_PROJECTILE && projectile_hit_open(src))) // bullet_act() started the round's hit action
		hit = hit_try(src, packet)
		if(isnull(hit))
			return 0
	. = damage_sink(packet)
	act_done(hit)

/// The hit action type an entry of a packet is, the most specific one (a hook of /datum/act/hit applies to every subtype of it): projectile, melee
/// (a weapon or a generic attack), explosion, emp, blob, fire (an entry-less packet flagged FIRE), shock; thrown and direct deliveries are the generic hit.
/proc/hit_act_type(datum/damage_packet/packet) /*returns: path*/
	switch(packet.entry)
		if(DAMAGE_ENTRY_PROJECTILE)
			return /datum/act/hit/projectile
		if(DAMAGE_ENTRY_EMP)
			return /datum/act/hit/emp
		if(DAMAGE_ENTRY_EXPLOSION)
			return /datum/act/hit/explosion
		if(DAMAGE_ENTRY_BLOB)
			return /datum/act/hit/blob
		if(DAMAGE_ENTRY_WEAPON, DAMAGE_ENTRY_GENERIC)
			return /datum/act/hit/melee
		if(DAMAGE_ENTRY_SHOCK)
			return /datum/act/hit/shock
	if(packet.armor_flag == FIRE)
		return /datum/act/hit/fire
	return /datum/act/hit

/// Starts the hit action for a packet. ACT_PASS (a truthy no-op) when nothing hooks or listens for it (nothing allocated); null when a hook refused the
/// hit or took it over (the caller lands nothing); else the act, which the caller ends with act_done() or act_cancel().
/proc/hit_try(atom/holder, datum/damage_packet/packet) /*returns: num|/datum/act/hit|null*/
	var/act_type = hit_act_type(packet)
	if(!act_wanted(holder, act_type))
		return ACT_PASS
	var/hit
	switch(act_type)
		if(/datum/act/hit/projectile)
			// ALLOW(handlers): the act is returned to receive_damage(), which ends it with act_done() or act_cancel()
			hit = ACT_ATTEMPT(holder, hit_projectile, packet)
		if(/datum/act/hit/emp)
			hit = ACT_ATTEMPT(holder, hit_emp, packet)
		if(/datum/act/hit/explosion)
			hit = ACT_ATTEMPT(holder, hit_explosion, packet)
		if(/datum/act/hit/blob)
			hit = ACT_ATTEMPT(holder, hit_blob, packet)
		if(/datum/act/hit/melee)
			hit = ACT_ATTEMPT(holder, hit_melee, packet)
		if(/datum/act/hit/shock)
			hit = ACT_ATTEMPT(holder, hit_shock, packet)
		if(/datum/act/hit/fire)
			hit = ACT_ATTEMPT(holder, hit_fire, packet)
		else
			hit = ACT_ATTEMPT(holder, hit, packet)
	if(ACT_REFUSED_BY(hit))
		packet.flags |= DAMAGE_PACKET_BLOCKED
		log_world("HIT: [holder.type] [act_type] refused or taken over by a hook (outcome [ACT_TAKEN_OVER(hit) ? "taken over" : "refused"])")
		return null
	return hit

/// Where a packet lands. The default sink is object integrity; /mob/living overrides it with injure().
/atom/proc/damage_sink(datum/damage_packet/packet) as num
	if(!atom_rules_of(src).uses_integrity || QDELETED(src))
		return 0
	var/list/amounts /*: list(num) */ = packet.amounts
	// §4 step 1 (shields): holders with a shield block before the hit lands
	// (/mob/living/proc/check_shields()); no object holds one. Steps 3 (innate
	// armour, get_armor()) and 4 (material response, impact_factor()) run in
	// run_atom_armor(), which reads the kind being delivered.
	var/sound = !(packet.flags & DAMAGE_PACKET_SILENT)
	. = 0
	for(var/kind in 1 to DAMAGE_KIND_COUNT)
		var/amount = amounts[kind]
		if(amount <= 0)
			continue
		var/damage_type = damage_kind_obj_damage_type(kind)
		if(!damage_type)
			continue
		if(kind == DAMAGE_IONIC)
			amount *= atom_rules_of(src).emp_integrity_factor
			if(amount <= 0)
				continue
		GLOB.incoming_damage_kind = kind
		. += take_damage(amount, damage_type, packet.armor_flag || damage_kind_armor_key(kind), sound, packet.direction, packet.penetration)
		GLOB.incoming_damage_kind = 0
		sound = FALSE
		// A destroyed wall becomes a floor in place (same turf, no integrity).
		if(QDELETED(src) || !atom_rules_of(src).uses_integrity)
			return
	// What the shell let through reaches the holder's contents (containment
	// paths, C2). A holder destroyed above has already spilled them.
	if(contents_count(src))
		propagate_damage(packet)

/atom

/// For hits whose kinds have no packet kind (asphyxia, cellular...): they
/// stay internal to the body, so only a living target takes them, directly.
/atom/proc/receive_internal_injury(datum/damage_packet/packet, injury_kind as num, alist/injury_kinds, amount as num) as num
	return 0

// --- Adapter helpers --------------------------------------------------------------
// Each builds the packet for one kind of entry point, delivers it and
// releases it. They return the amount applied.

/// One kind of damage, for adapters with nothing more to say.
/atom/proc/deal_damage(kind as num, amount as num, armor_flag = null as text, atom/source, atom/attacker, atom/weapon, flags = NONE as num, penetration = 0 as num, zone = null as text, direction = 0 as num) as num
	if(amount <= 0)
		return 0
	var/datum/damage_packet/packet = damage_packet(source, attacker, weapon, zone, flags, penetration, direction, armor_flag)
	packet.add(kind, amount)
	. = receive_damage(packet)
	packet.release()

/// Deliver `amount` of an item's (or blob's) declared kinds in `packet`, then release it.
/// A packet from an entry that lands nothing still reaches the type's hit hooks (react_to_entry()).
/atom/proc/receive_split(datum/damage_packet/packet, injury_kind as num, alist/injury_kinds, amount as num) as num
	if(amount > 0 && packet.add_split(injury_kind, injury_kinds, amount))
		. = receive_damage(packet)
	else
		if(amount > 0)
			. = receive_internal_injury(packet, injury_kind, injury_kinds, amount)
	packet.release()

/// Projectile hit. `multiplier` is for types whose shape changes how much of
/// a round they catch. Ion rounds (emp_on_hit) pulse instead of harming.
/atom/proc/receive_projectile(obj/item/projectile/P, def_zone as text, multiplier = 1 as num) as num
	if(P.nodamage || !P.damage || P.emp_on_hit)
		react_to_entry(DAMAGE_ENTRY_PROJECTILE, 0, P, P.firer)
		return 0
	var/datum/damage_packet/packet = damage_packet(P, P.firer, null, def_zone, DAMAGE_PACKET_PROJECTILE, combat_of(P).armor_penetration, P.dir, null, DAMAGE_ENTRY_PROJECTILE)
	if(combat_of(P).edge)
		packet.flags |= DAMAGE_PACKET_EDGE
	return receive_split(packet, combat_of(P).injury_kind, combat_of(P).injury_kinds, P.damage * multiplier)

/// Weapon hit. `amount` and `injury_kind` let a type react to the tool (a
/// welder burns a barricade; a blast door shrugs off most of a blow).
/atom/proc/receive_weapon_hit(obj/item/W, mob/user, amount = null as num, injury_kind = null as num, zone = null as text, silent = TRUE as num, armored = TRUE as num) as num
	if(isnull(amount))
		amount = combat_of(W).force
	var/flags = silent ? DAMAGE_PACKET_SILENT : NONE
	if(!armored)
		flags |= DAMAGE_PACKET_UNARMORED
	var/datum/damage_packet/packet = damage_packet(W, user, W, zone, flags, combat_of(W).armor_penetration, user ? get_dir(user, src) : 0, null, DAMAGE_ENTRY_WEAPON)
	if(combat_of(W).edge)
		packet.flags |= DAMAGE_PACKET_EDGE
	if(injury_kind)
		return receive_split(packet, injury_kind, null, amount)
	return receive_split(packet, combat_of(W).injury_kind, combat_of(W).injury_kinds, amount)

/// Force of a thrown atom on impact: the one formula (damage.md §3).
/// Items hit with their throwforce, mobs with their size, other objects with their weight class.
/atom/movable/proc/thrown_impact_force(datum/thrownthing/throwingdatum) as num
	var/speed_factor = (throwingdatum?.speed || THROWFORCE_SPEED_DIVISOR) / THROWFORCE_SPEED_DIVISOR
	return impact_mass() * speed_factor

/atom/movable/proc/impact_mass() as num
	return 0

/obj/impact_mass()
	return w_class

/obj/item/impact_mass()
	return thrown_of(src).force

/mob/living/impact_mass()
	return MOB_EFFECTIVE_CLASS(src)

/// Thrown-atom impact.
/atom/proc/receive_thrown(atom/movable/AM, datum/thrownthing/throwingdatum, multiplier = 1 as num, zone = null as text) as num
	var/amount = AM.thrown_impact_force(throwingdatum) * multiplier
	if(amount <= 0)
		react_to_entry(DAMAGE_ENTRY_THROWN, 0, AM, throwingdatum?.get_thrower())
		return 0
	var/datum/damage_packet/packet = damage_packet(AM, throwingdatum?.get_thrower(), null, zone, DAMAGE_PACKET_THROWN, 0, get_dir(AM, src), null, DAMAGE_ENTRY_THROWN)
	if(!isitem(AM))
		packet.add(DAMAGE_BLUNT, amount)
		. = receive_damage(packet)
		packet.release()
		return
	var/obj/item/I = AM
	packet.weapon = I // ALLOW(ownership): pooled transient packet, lives for one hit; the pool resets it on release
	packet.penetration = combat_of(I).armor_penetration
	if(combat_of(I).edge)
		packet.flags |= DAMAGE_PACKET_EDGE
	return receive_split(packet, combat_of(I).injury_kind, combat_of(I).injury_kinds, amount)

/// The kind of wound a generic (usually animal) attack from `user` leaves:
/// simple mobs declare their melee kind; anything else is a blunt blow.
/proc/generic_attack_kind(mob/user) as num
	if(istype(user, /mob/living/simple_mob))
		var/mob/living/simple_mob/S = user
		return S.attack_injury_kind
	return INJURY_BLUNT

/// Generic (usually animal) attack: kinds from the attacker's profile.
/// Armour applies only where the target says so (humans armour against animals).
/atom/proc/receive_generic_attack(mob/user, amount as num, zone = null as text, armored = FALSE as num) as num
	// Objects play their own hit sounds for animal attacks; mobs still flash pain.
	var/flags = ismob(src) ? NONE : DAMAGE_PACKET_SILENT
	if(!armored)
		flags |= DAMAGE_PACKET_UNARMORED
	var/mob/living/simple_mob/S = user
	var/datum/damage_packet/packet = damage_packet(user, user, null, zone, flags, istype(S) ? S.attack_armor_pen : 0, user ? get_dir(user, src) : 0, null, DAMAGE_ENTRY_GENERIC)
	return receive_split(packet, generic_attack_kind(user), null, amount)

/// Explosion: blast from the propagated severity. Explosions deliver it in
/// type batches (SSexplosions.deliver_blast_batches); objects are destroyed by
/// integrity, never by a severity ladder.
/atom/proc/receive_explosion(severity as num) as num
	if(resistance_flags & BOMB_PROOF)
		return 0
	if(!atom_rules_of(src).uses_integrity)
		react_to_entry(DAMAGE_ENTRY_EXPLOSION, severity)
		return 0
	var/datum/damage_packet/packet = damage_packet(null, null, null, null, DAMAGE_PACKET_SILENT, 0, 0, null, DAMAGE_ENTRY_EXPLOSION, severity)
	packet.add(DAMAGE_BLAST, max_integrity * explosion_blast_fraction(severity))
	. = receive_damage(packet)
	packet.release()

/// Severity the explosion delivers to `holder`'s contents, in bulk, in the same batch epoch: what its declared blast_contents() entry
/// (code/library/structures/blast_contents.dm) lets through, 0 when it declares none. A destroyed container spills whatever it held, so
/// contents are queued before the container's own packet lands.
/proc/explosion_contents_severity_of(atom/movable/holder, severity as num) as num
	var/datum/capability/lib/blast_contents/C = cap_of(holder, CAP_BLAST_CONTENTS)
	return C ? C.contents_severity(severity) : 0

/// An ionic hit (ion rounds): pulse the target at the ladder's severity.
/atom/proc/receive_ionic(amount as num) as null
	emp_act(emp_severity_for_ionic(amount))

/// EMP: ionic from the severity, through the shared ladder.
/atom/proc/receive_emp(severity as num) as num
	var/datum/damage_packet/packet = damage_packet(null, null, null, null, DAMAGE_PACKET_SILENT | DAMAGE_PACKET_UNARMORED, 0, 0, null, DAMAGE_ENTRY_EMP, severity)
	packet.add(DAMAGE_IONIC, emp_ionic_damage(severity))
	. = receive_damage(packet)
	packet.release()

/// Electric shock (electrocute_act): `amount` is after insulation (siemens)
/// scaling, so armour does not apply again.
/atom/proc/receive_shock(amount as num, atom/source, zone = null as text) as num
	var/datum/damage_packet/packet = damage_packet(source, null, null, zone, DAMAGE_PACKET_UNARMORED, 0, 0, null, DAMAGE_ENTRY_SHOCK)
	packet.add(DAMAGE_SHOCK, amount)
	. = receive_damage(packet)
	packet.release()

/// Blob attack: kinds from the blob type's profile.
/atom/proc/receive_blob(obj/structure/blob/B, zone = null as text) as num
	var/datum/blob_type/blob = B?.overmind?.blob_type
	if(!blob)
		var/datum/damage_packet/plain = damage_packet(B, null, null, zone, NONE, 0, 0, null, DAMAGE_ENTRY_BLOB)
		plain.add(DAMAGE_BLUNT, rand(30, 40))
		. = receive_damage(plain)
		plain.release()
		return
	var/datum/damage_packet/packet = damage_packet(B, B.overmind, null, zone, NONE, blob.armor_pen, 0, null, DAMAGE_ENTRY_BLOB)
	return receive_split(packet, blob.injury_kind, blob.injury_kinds, rand(blob.damage_lower, blob.damage_upper))

// Material response (doc/rewrite/damage.md §4 step 4, roadmap D2).
//
// What an object is made of changes how much of a hit it takes:
//   strength                          resists blunt (and blast) impacts
//   strength (as yield strength)      resists cuts
//   strength and toughness            resist punctures
//   melting point                     resists thermal damage
// Each axis reduces damage only above steel, the reference material, and never
// adds any: steel, glass, wood and plastic objects take what they always took;
// plasteel, titanium, diamond and the like shrug some of it off. Reductions cap at
// IMPACT_RESIST_CAP. Values come from the object's material template
// (get_material()), else P1 properties (items: PROP_STRENGTH & co.), else its
// material totals. Responses are interned by value like armour.

/// Strength at and below which a material resists nothing extra (steel).
#define IMPACT_HARDNESS_FLOOR 60
/// Strength above the floor per whole of damage resisted.
#define IMPACT_HARDNESS_SCALE 200
#define IMPACT_YIELD_FLOOR 300
#define IMPACT_YIELD_SCALE 1500
#define IMPACT_TOUGHNESS_FLOOR 25
#define IMPACT_TOUGHNESS_SCALE 200
/// Melting point (K) at and below which heat meets no extra resistance (steel).
#define IMPACT_MELTING_FLOOR 1800
#define IMPACT_MELTING_SCALE 8000
/// Most any one axis can take off a hit.
#define IMPACT_RESIST_CAP 0.5

/// Fraction of a hit resisted on one axis: 0 at or below `floor`, rising by
/// one per `scale` above it, capped.
/proc/impact_resist(value as num, floor as num, scale as num) as num
	if(isnull(value) || value <= floor)
		return 0
	return min((value - floor) / scale, IMPACT_RESIST_CAP)

/// The interned response of a material with these strengths. Null arguments
/// resist nothing on their axes.
/proc/impact_response_for(strength as num, toughness as num, melting_point as num) as /datum/impact_response
	var/static/list/interned /*: list(text = /datum/impact_response) */ = list()
	var/canonical = "[strength]|[toughness]|[melting_point]"
	. = interned[canonical]
	if(!.)
		var/datum/impact_response/fresh = new /datum/impact_response(strength, toughness, melting_point)
		interned[canonical] = fresh
		. = fresh

/// The response of material template `M`.
/proc/impact_response_for_material(datum/material/M) as /datum/impact_response
	if(!M)
		return null
	return impact_response_for(M.strength, M.toughness, M.melting_point())

/// The response of a matter list (material name -> amount): each axis is the
/// weakest material's, as the P1 properties fold them.
/proc/impact_response_for_matter(list/matter /*: list(text = num) */) as /datum/impact_response
	var/strength
	var/toughness
	var/melting_point
	for(var/name in matter)
		var/datum/material/M = GLOB.name_to_material[name]
		if(!M)
			continue
		strength = isnull(strength) ? M.strength : min(strength, M.strength)
		toughness = isnull(toughness) ? M.toughness : min(toughness, M.toughness)
		var/melting = M.melting_point()
		melting_point = isnull(melting_point) ? melting : min(melting_point, melting)
	if(isnull(strength))
		return null
	return impact_response_for(strength, toughness, melting_point)

/// DAMAGE_* kind a bare object damage flag stands for, for take_damage() calls
/// that come without a packet. 0 when no material axis applies.
/proc/damage_kind_for_flag(damage_flag as num|text) as num
	switch(damage_flag)
		if(MELEE)
			return DAMAGE_BLUNT
		if(BULLET)
			return DAMAGE_PIERCE
		if(LASER, FIRE)
			return DAMAGE_THERMAL
		if(BOMB)
			return DAMAGE_BLAST
		if(ACID)
			return DAMAGE_CORROSIVE
	return 0

/datum/impact_response
	/// DAMAGE_* -> multiplier on what gets through (1 = unchanged).
	var/list/factors //: list(num)

/datum/impact_response/New(strength as num, toughness as num, melting_point as num)
	..()
	factors = new /list(DAMAGE_KIND_COUNT)
	for(var/kind in 1 to DAMAGE_KIND_COUNT)
		factors[kind] = 1
	var/blunt = impact_resist(strength, IMPACT_HARDNESS_FLOOR, IMPACT_HARDNESS_SCALE)
	// A cut is resisted by the yield strength the card strength gives (a material yield_strength(), here of the weakest part).
	var/cut = impact_resist(isnull(strength) ? null : max(strength * 5, 25), IMPACT_YIELD_FLOOR, IMPACT_YIELD_SCALE)
	// A puncture also meets the fracture toughness the card toughness gives.
	var/tough = impact_resist(isnull(toughness) ? null : toughness * 0.3, IMPACT_TOUGHNESS_FLOOR, IMPACT_TOUGHNESS_SCALE)
	factors[DAMAGE_BLUNT] = 1 - blunt
	factors[DAMAGE_BLAST] = 1 - blunt
	factors[DAMAGE_SHARP] = 1 - cut
	factors[DAMAGE_PIERCE] = 1 - (cut + tough) / 2
	factors[DAMAGE_THERMAL] = 1 - impact_resist(melting_point, IMPACT_MELTING_FLOOR, IMPACT_MELTING_SCALE)

// Impact responses are shared.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/impact_response)

/// Multiplier on `kind` (DAMAGE_*): what gets through.
/datum/impact_response/proc/damage_factor(kind as num) as num
	if(kind < 1 || kind > DAMAGE_KIND_COUNT)
		return 1
	return factors[kind]

// ---- Objects ----

/// Multiplier this atom's make-up puts on a hit of `kind` (DAMAGE_*).
/atom/proc/impact_factor(kind as num) as num
	return 1

/obj/impact_factor(kind as num)
	if(!kind)
		return 1
	var/datum/impact_response/response = impact_response()
	return response ? response.damage_factor(kind) : 1

/// This object's material response, or null for none.
/obj/proc/impact_response() as /datum/impact_response
	var/datum/material/M = get_material()
	if(M)
		return impact_response_for_material(M)
	return impact_response_for_matter(material_totals())

/obj/item/impact_response()
	var/datum/material/M = get_material()
	if(M)
		return impact_response_for_material(M)
	var/strength = PROPERTY(src, PROP_STRENGTH)
	if(isnull(strength))
		return null
	return impact_response_for(strength, PROPERTY(src, PROP_TOUGHNESS), PROPERTY(src, PROP_MELTING_POINT))

#undef IMPACT_HARDNESS_FLOOR
#undef IMPACT_HARDNESS_SCALE
#undef IMPACT_YIELD_FLOOR
#undef IMPACT_YIELD_SCALE
#undef IMPACT_TOUGHNESS_FLOOR
#undef IMPACT_TOUGHNESS_SCALE
#undef IMPACT_MELTING_FLOOR
#undef IMPACT_MELTING_SCALE
#undef IMPACT_RESIST_CAP

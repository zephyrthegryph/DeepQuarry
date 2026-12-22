// There are different kinds of blobs, with different colors, properties, weaknesses, etc.  This datum tells the blob objects what kind they are, without a million typepaths.
/datum/blob_type
	var/name = "base blob" as text
	var/desc = "This shouldn't exist." as text	// Shown on examine.
	var/effect_desc = "This does nothing special." as text	// For examine panel.
	var/ai_desc = "default" as text // Shown when examining the overmind.
	var/difficulty = BLOB_DIFFICULTY_EASY as num // A rough guess on how hard a blob is to kill.
	  									// When a harder blob spawns by event, the crew is given more information than usual from the announcement.
	var/color = "#FFFFFF" as text	// The actual blob's color.
	var/complementary_color = "#000000" as text //a color that's complementary to the normal blob color.  Blob mobs are colored in this.

	var/faction = FACTION_BLOB as text				// The blob's faction.

	var/attack_message = "The blob attacks you" as text // Base message the mob gets when blob_act() gets called on them by the blob.  An exclaimation point is added to the end.
	var/attack_message_living = null as text|null	// Appended to attack_message, if the target is organic (HAS_SYNTHETIC_BIOLOGY).
	var/attack_message_synth = null as text|null		// Ditto, but if they have synthetic biology.
	var/attack_verb = "attacks" as text			// Used for the visible_message(), as the above is shown to the mob getting hit directly.
										// Format is '\The [blob name] [attack_verb] [victim]!' E.g. 'The explosive lattice blasts John Doe!'

	/// What the blob inflicts on living mobs via blob_act(); armour is looked up by this kind.
	var/injury_kind = INJURY_BLUNT as num
	/// Mixed harm (INJURY_* -> share), or null.
	var/alist/injury_kinds //: alist(num = num)
	var/armor_pen = 0 as num					// How much armor to penetrate(ignore) when attacking via blob_act().
	var/damage_lower = 30 as num				// Lower bound for amount of damage to do for attacks.
	var/damage_upper = 40 as num				// Upper bound.

	var/brute_multiplier = 0.5 as num			// Adjust to make blobs stonger or weaker against brute damage.
	var/burn_multiplier = 1.0 as num			// Ditto, for burns.
	var/spread_modifier = 0.5 as num			// A multipler on how fast the blob should naturally spread from the core and nodes.
	var/slow_spread_with_size = TRUE as num	// Blobs that get really huge will slow down in expansion.

	var/ai_aggressiveness = 10 as num			// Probability of the blob AI attempting to attack someone next to the blob, independant of the attacks from node/core pulsing.

	var/can_build_factories = FALSE as num		// Forbids this blob type from building factories.  Set to true to enable.
	var/can_build_resources = FALSE as num		// Ditto, for resource blobs.
	var/can_build_nodes = TRUE as num			// Ditto, for nodes.

	var/spore_type = /mob/living/simple_mob/blob/spore //: path
	var/ranged_spores = FALSE as num			// For proper spores of the type above.
	var/spore_firesound = 'sound/effects/slime_squish.ogg'
	var/spore_range = 7 as num					// The range the spore can fire.
	var/spore_projectile = /obj/item/projectile/energy/blob //: path
	var/spore_accuracy = 0 as num	// Projectile accuracy
	var/spore_dispersion = 0 as num	// Dispersion.

	var/factory_type = /obj/structure/blob/factory //: path
	var/resource_type = /obj/structure/blob/resource //: path
	var/node_type = /obj/structure/blob/node //: path
	var/shield_type = /obj/structure/blob/shield //: path

	var/static/list/core_tech = list(TECH_BIO = 4, TECH_MATERIAL = 3) /* Tech for the item created when a core is destroyed. */ //: list(text = num)
	var/chunk_active_type = BLOB_CHUNK_TOGGLE as num
	var/chunk_active_ability_cooldown = 20 SECONDS as num
	var/chunk_passive_ability_cooldown = 5 SECONDS as num

// Called when a blob receives damage.  This needs to return the final damage or blobs will be immortal.
/datum/blob_type/proc/on_received_damage(obj/structure/blob/B, damage as num, damage_type as text) as num
	return damage

// Called when a blob dies due to integrity depletion.  Not called if deleted by other means.
/datum/blob_type/proc/on_death(obj/structure/blob/B) as null
	return

// Called when a blob expands onto another tile.
/datum/blob_type/proc/on_expand(obj/structure/blob/B, obj/structure/blob/new_B, turf/T, mob/observer/blob/O) as null
	return

// Called when blob_act() is called on a living mob.
/datum/blob_type/proc/on_attack(obj/structure/blob/B, mob/living/victim, def_zone as text) as null
	return

// Called when the blob is pulsed by a node or the core.
/datum/blob_type/proc/on_pulse(obj/structure/blob/B) as null
	return

// Called when the core processes.
/datum/blob_type/proc/on_core_process(obj/structure/blob/B) as null
	return

// Called when a node processes.
/datum/blob_type/proc/on_node_process(obj/structure/blob/B) as null
	return

// Called when hit by EMP.
/datum/blob_type/proc/on_emp(obj/structure/blob/B, severity as num) as null
	return

// Called when hit by water.
/datum/blob_type/proc/on_water(obj/structure/blob/B, amount as num) as null
	return

// Spore death
/datum/blob_type/proc/on_spore_death(mob/living/simple_mob/blob/spore/S) as null
	return

// Spore handle_special call.
/datum/blob_type/proc/on_spore_lifetick(mob/living/simple_mob/blob/spore/S) as null
	return

// Blob core chunk process.
/datum/blob_type/proc/on_chunk_tick(obj/item/blobcore_chunk/B) as null
	return

// Blob core chunk use in-hand.
/datum/blob_type/proc/on_chunk_use(obj/item/blobcore_chunk/B, mob/user) as null
	return

// Proc that is unique to the blob type.
/datum/blob_type/proc/chunk_unique(obj/item/blobcore_chunk/B, list/extra_args /*: list(/datum) */ = null) as null
	return

// Set up the blob type for the chunk.
/datum/blob_type/proc/chunk_setup(obj/item/blobcore_chunk/B) as null
	return

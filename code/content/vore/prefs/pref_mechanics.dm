// The mechanics a character's preferences can allow, refuse or ask about (defines in code/defines/content/pref_rules.dm).
// A mechanic names one field of the preference store (/datum/record/vore_prefs, pref_store.dm); pref_allows() (pref_allows.dm) is
// the one place that answers whether it holds for an actor.

GLOBAL_LIST_INIT(pref_mechanics, pref_mechanics_build()) //: list(text = /datum/pref_mechanic)

/// id -> /datum/pref_mechanic, built once from the subtypes below.
/proc/pref_mechanics_build() as /list /*returns: list(text = /datum/pref_mechanic)*/
	var/list/all /*: list(text = /datum/pref_mechanic) */ = list()
	for(var/path /*: path /datum/pref_mechanic */ in subtypesof(/datum/pref_mechanic))
		var/datum/pref_mechanic/M = new path
		all[M.id] = M
	return all

/// The mechanic of an id; an unknown id is a bug in the caller.
/proc/pref_mechanic_of(mechanic as text) as /datum/pref_mechanic
	var/datum/pref_mechanic/M = GLOB.pref_mechanics[mechanic]
	if(!M)
		CRASH("Unknown preference mechanic [mechanic]")
	return M

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/pref_mechanic)
/datum/pref_mechanic
	/// The PREF_* id: what a saved rule and a caller name.
	var/id as text|null
	/// How the setting is labelled to its owner.
	var/name as text|null
	/// The field of /datum/record/vore_prefs that holds the setting.
	var/field as text|null
	/// A bit of that field when it is a flag set (the soulcatcher settings), else 0.
	var/flag = 0 as num
	/// The role the owner plays when this mechanic is asked about them (PREF_ROLE_*), or none.
	var/role = PREF_ROLE_NONE as num
	/// Both characters' settings must allow it, the actor's with the roles swapped.
	var/two_way = FALSE as num
	/// Happens by accident (a stumble, a slip, a drop, a throw, a step): Ask is not offered and counts as No.
	var/accidental = FALSE as num
	/// Applies only to a non-player animal acting (the setting says whether mobs may do this to its owner).
	var/ai_only = FALSE as num
	/// Applies only while its owner is a player who is away (disconnected or AFK) and alive.
	var/afk_only = FALSE as num
	/// The group the settings panel files it under.
	var/group = "vore" as text

/datum/pref_mechanic/devour
	id = PREF_DEVOUR
	name = "Be eaten"
	field = "devourable"
/datum/pref_mechanic/digest
	id = PREF_DIGEST
	name = "Be digested"
	field = "digestable"
/datum/pref_mechanic/absorb
	id = PREF_ABSORB
	name = "Be absorbed"
	field = "absorbable"
/datum/pref_mechanic/feed
	id = PREF_FEED
	name = "Be fed, or fed to others"
	field = "feeding"
	two_way = TRUE
/datum/pref_mechanic/heal
	id = PREF_HEAL
	name = "Be healed by a belly"
	field = "permit_healbelly"
/datum/pref_mechanic/mob_vore
	id = PREF_MOB_VORE
	name = "Be hunted by mobs"
	field = "allowmobvore"
	ai_only = TRUE
/datum/pref_mechanic/belly_temp
	id = PREF_BELLY_TEMP
	name = "Be heated or cooled by a belly"
	field = "allowtemp"
/datum/pref_mechanic/spont_prey
	id = PREF_SPONT_PREY
	name = "Spontaneous prey"
	field = "can_be_drop_prey"
	role = PREF_ROLE_PREY
	group = "spontaneous"
/datum/pref_mechanic/spont_pred
	id = PREF_SPONT_PRED
	name = "Spontaneous predator"
	field = "can_be_drop_pred"
	role = PREF_ROLE_PRED
	group = "spontaneous"
/datum/pref_mechanic/afk_prey
	id = PREF_AFK_PREY
	name = "Be prey while AFK"
	field = "can_be_afk_prey"
	role = PREF_ROLE_PREY
	afk_only = TRUE
	group = "spontaneous"
/datum/pref_mechanic/afk_pred
	id = PREF_AFK_PRED
	name = "Be a predator while AFK"
	field = "can_be_afk_pred"
	role = PREF_ROLE_PRED
	afk_only = TRUE
	group = "spontaneous"
/datum/pref_mechanic/throw_vore
	id = PREF_THROW_VORE
	name = "Throw vore"
	field = "throw_vore"
	two_way = TRUE
	accidental = TRUE
	group = "spontaneous"
/datum/pref_mechanic/food_vore
	id = PREF_FOOD_VORE
	name = "Food vore"
	field = "food_vore"
	two_way = TRUE
	group = "spontaneous"
/datum/pref_mechanic/drop_vore
	id = PREF_DROP_VORE
	name = "Drop vore"
	field = "drop_vore"
	two_way = TRUE
	accidental = TRUE
	group = "spontaneous"
/datum/pref_mechanic/slip_vore
	id = PREF_SLIP_VORE
	name = "Slip vore"
	field = "slip_vore"
	accidental = TRUE
	group = "spontaneous"
/datum/pref_mechanic/stumble_vore
	id = PREF_STUMBLE_VORE
	name = "Stumble vore"
	field = "stumble_vore"
	two_way = TRUE
	accidental = TRUE
	group = "spontaneous"
/datum/pref_mechanic/phase_vore
	id = PREF_PHASE_VORE
	name = "Phase vore"
	field = "phase_vore"
	two_way = TRUE
	group = "spontaneous"
/datum/pref_mechanic/resize
	id = PREF_RESIZE
	name = "Be resized by others"
	field = "resizable"
	group = "size"
/datum/pref_mechanic/step
	id = PREF_STEP
	name = "Step mechanics"
	field = "step_mechanics_pref"
	two_way = TRUE
	accidental = TRUE
	group = "size"
/datum/pref_mechanic/pickup
	id = PREF_PICKUP
	name = "Be picked up, or pick others up"
	field = "pickup_pref"
	two_way = TRUE
	group = "size"
/datum/pref_mechanic/transform
	id = PREF_TRANSFORM
	name = "Spontaneous transformation"
	field = "allow_spontaneous_tf"
	group = "body"
/datum/pref_mechanic/mind_transfer
	id = PREF_MIND_TRANSFER
	name = "Mind transfer"
	field = "allow_mind_transfer"
	group = "body"
/datum/pref_mechanic/mimicry
	id = PREF_MIMICRY
	name = "Be mimicked"
	field = "allow_mimicry"
	group = "body"
/datum/pref_mechanic/consume_liquid
	id = PREF_CONSUME_LIQUID
	name = "Have belly liquid consumed"
	field = "consume_liquid_belly"
	group = "liquids"
/datum/pref_mechanic/reagents_receive
	id = PREF_REAGENTS_RECEIVE
	name = "Receive reagents from others"
	field = "receive_reagents"
	group = "liquids"
/datum/pref_mechanic/reagents_apply
	id = PREF_REAGENTS_APPLY
	name = "Have belly reagents applied"
	field = "apply_reagents"
	group = "liquids"
/datum/pref_mechanic/reagents_give
	id = PREF_REAGENTS_GIVE
	name = "Have reagents taken from you"
	field = "give_reagents"
	group = "liquids"
/datum/pref_mechanic/strip
	id = PREF_STRIP
	name = "Be stripped by a belly"
	field = "strip_pref"
/datum/pref_mechanic/affect_worn
	id = PREF_AFFECT_WORN
	name = "Have worn items affected by a belly"
	field = "contaminate_pref"
/datum/pref_mechanic/latejoin_pred
	id = PREF_LATEJOIN_PRED
	name = "Let latejoiners spawn as your prey"
	field = "latejoin_vore"
	role = PREF_ROLE_PRED
	group = "spawn"
/datum/pref_mechanic/latejoin_prey
	id = PREF_LATEJOIN_PREY
	name = "Let latejoiners spawn as your predator"
	field = "latejoin_prey"
	role = PREF_ROLE_PREY
	group = "spawn"
/datum/pref_mechanic/soul_capture
	id = PREF_SOUL_CAPTURE
	name = "Be captured by a soulcatcher"
	field = "soulcatcher_pref_flags"
	flag = SOULCATCHER_ALLOW_CAPTURE
	group = "soulcatcher"
/datum/pref_mechanic/soul_transfer
	id = PREF_SOUL_TRANSFER
	name = "Be transferred between soulcatchers"
	field = "soulcatcher_pref_flags"
	flag = SOULCATCHER_ALLOW_TRANSFER
	group = "soulcatcher"
/datum/pref_mechanic/soul_takeover
	id = PREF_SOUL_TAKEOVER
	name = "Have your body taken over by a soulcatcher"
	field = "soulcatcher_pref_flags"
	flag = SOULCATCHER_ALLOW_TAKEOVER
	group = "soulcatcher"
/datum/pref_mechanic/soul_delete
	id = PREF_SOUL_DELETE
	name = "Be deleted from a soulcatcher"
	field = "soulcatcher_pref_flags"
	flag = SOULCATCHER_ALLOW_DELETION
	group = "soulcatcher"
/datum/pref_mechanic/soul_delete_instant
	id = PREF_SOUL_DELETE_INSTANT
	name = "Be deleted from a soulcatcher without warning"
	field = "soulcatcher_pref_flags"
	flag = SOULCATCHER_ALLOW_DELETION_INSTANT
	group = "soulcatcher"
/datum/pref_mechanic/capture_crystal
	id = PREF_CAPTURE_CRYSTAL
	name = "Be caught in a capture crystal"
	field = "allow_capture_crystal"
	group = "capture"
/datum/pref_mechanic/borg_petting
	id = PREF_BORG_PETTING
	name = "Be petted (cyborgs)"
	field = "allow_borg_petting"
	group = "capture"

/// Whether the settings panel offers Ask for a mechanic: one a player starts on purpose and a plain setting (not a flag of the soulcatcher set).
/proc/pref_can_ask(datum/pref_mechanic/M) as num
	return !M.accidental && !M.flag

GENERAL_PROTECT_DATUM(/datum/admin_verb)

/**
 * This is the admin verb datum. It is used to store the verb's information and handle the verb's functionality.
 * All of this is setup for you, and you should not be defining this manually.
 * That means you reader.
 */
/datum/admin_verb
	var/id as text|null //! The ADMIN_VERB path name: the short key the verb browser and its pins use.
	var/name as text|null //! The name of the verb.
	var/description as text|null //! The description of the verb.
	var/category as text|null //! The category of the verb.
	var/permissions as num|null //! The permissions required to use the verb.
	var/visibility_flag as text|null //! The flag that determines if the verb is visible.
	var/debug_only = FALSE as num //! Set by DEBUG_VERB: only exists in DEBUG builds; every invocation is logged.
	VAR_PROTECTED/verb_path //! The path to the verb proc.

// Admin verbs are singletons.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/admin_verb)

/// These verbs open their own picker when launched without command-line arguments.
/datum/admin_verb/proc/button_picker()
	return istype(src, /datum/admin_verb/Jump) || istype(src, /datum/admin_verb/jumptocoord) || istype(src, /datum/admin_verb/spawn_atom)

/// The command that runs the verb: its name with dashes, as the verb panel sends it.
/datum/admin_verb/proc/command()
	return replacetext(replacetext(name, "\"", ""), " ", "-")

/// Assigns the verb to the admin.
/datum/admin_verb/proc/assign_to_client(client/admin)
	grant(admin, granted_verb(verb_path), src)

/// Unassigns the verb from the admin.
/datum/admin_verb/proc/unassign_from_client(client/admin)
	revoke(admin, granted_verb(verb_path), src)

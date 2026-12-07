// Character preferences about what other characters may do (pref_allows(), code/content/vore/prefs/).

/// The settings a mechanic can hold (the stored value; Ask is offered only for a mechanic another player starts on purpose).
#define PREF_NO 0
#define PREF_YES 1
#define PREF_ASK 2

/// The role the preference's owner plays in the mechanic being asked about (for the two-way mechanics and the "my role" condition).
#define PREF_ROLE_NONE 0
#define PREF_ROLE_PREY 1
#define PREF_ROLE_PRED 2

/// What an actor is told when a preference refuses: never which preference or rule.
#define PREF_REFUSAL "That character's preferences do not allow this."

// The mechanics: one id per thing a preference can allow. The id is what a saved rule names, so it never changes once shipped.
#define PREF_DEVOUR "devour"
#define PREF_DIGEST "digest"
#define PREF_ABSORB "absorb"
#define PREF_FEED "feed"
#define PREF_HEAL "heal"
#define PREF_MOB_VORE "mob_vore"
#define PREF_BELLY_TEMP "belly_temp"
#define PREF_SPONT_PREY "spont_prey"
#define PREF_SPONT_PRED "spont_pred"
#define PREF_AFK_PREY "afk_prey"
#define PREF_AFK_PRED "afk_pred"
#define PREF_THROW_VORE "throw_vore"
#define PREF_FOOD_VORE "food_vore"
#define PREF_DROP_VORE "drop_vore"
#define PREF_SLIP_VORE "slip_vore"
#define PREF_STUMBLE_VORE "stumble_vore"
#define PREF_PHASE_VORE "phase_vore"
#define PREF_RESIZE "resize"
#define PREF_STEP "step"
#define PREF_PICKUP "pickup"
#define PREF_TRANSFORM "transform"
#define PREF_MIND_TRANSFER "mind_transfer"
#define PREF_MIMICRY "mimicry"
#define PREF_CONSUME_LIQUID "consume_liquid"
#define PREF_REAGENTS_RECEIVE "reagents_receive"
#define PREF_REAGENTS_APPLY "reagents_apply"
#define PREF_REAGENTS_GIVE "reagents_give"
#define PREF_STRIP "strip"
#define PREF_AFFECT_WORN "affect_worn"
#define PREF_LATEJOIN_PRED "latejoin_pred"
#define PREF_LATEJOIN_PREY "latejoin_prey"
#define PREF_SOUL_CAPTURE "soul_capture"
#define PREF_SOUL_TRANSFER "soul_transfer"
#define PREF_SOUL_TAKEOVER "soul_takeover"
#define PREF_SOUL_DELETE "soul_delete"
#define PREF_SOUL_DELETE_INSTANT "soul_delete_instant"
#define PREF_CAPTURE_CRYSTAL "capture_crystal"
#define PREF_BORG_PETTING "borg_petting"
#define VORE_NOT_IN_STATE_REFUSAL "They aren't in a state to be devoured."

// Rules: each mechanic has a setting and an ordered list of rules. The first rule whose conditions all hold decides; with none
// the setting applies. A list for the key PREF_RULES_GLOBAL is checked before every mechanic's own list.
// A rule is a data row: list(PRK_VERDICT = PREF_YES/PREF_NO/PREF_ASK, PRK_CONDITIONS = list(condition, ...)); a condition is
// list(PRK_KIND = PRC_*, PRK_NEGATE = 0/1, PRK_ARG = text or list, PRK_AMOUNT = number).
#define PREF_RULES_GLOBAL "all"
#define PREF_MAX_RULES 8
#define PREF_MAX_GLOBAL_RULES 8
#define PREF_MAX_CONDITIONS 4
#define PREF_MAX_SPECIES 8
/// The default tolerance of "same size" (percent) and the bounds of a percent amount.
#define PREF_SAME_TOLERANCE 10
#define PREF_AMOUNT_MAX 10000

#define PRK_VERDICT "v"
#define PRK_CONDITIONS "c"
#define PRK_KIND "k"
#define PRK_NEGATE "n"
#define PRK_ARG "a"
#define PRK_AMOUNT "p"

// Condition kinds (a fixed menu: no free text anywhere in a rule).
#define PRC_SIZE_REL "size_rel"
#define PRC_SIZE_UNDER "size_under"
#define PRC_SIZE_OVER "size_over"
#define PRC_WEIGHT_REL "weight_rel"
#define PRC_ACTOR_KIND "actor_kind"
#define PRC_ACTOR_SPECIES "actor_species"
#define PRC_MY_STATE "my_state"
#define PRC_LOCATION "location"
#define PRC_MY_ROLE "my_role"
#define PRC_ON_LIST "on_list"

// Condition arguments.
#define PRA_SMALLER "smaller"
#define PRA_SAME "same"
#define PRA_LARGER "larger"
#define PRA_PLAYER "player"
#define PRA_AI "ai"
#define PRA_AWAKE "awake"
#define PRA_ASLEEP "asleep"
#define PRA_AFK "afk"
#define PRA_RESTRAINED "restrained"
#define PRA_DEAD "dead"
#define PRA_PRIVATE "private"
#define PRA_PUBLIC "public"
#define PRA_PREY "prey"
#define PRA_PRED "pred"
#define PRA_ALLOW_LIST "allow"
#define PRA_BLOCK_LIST "block"

/// How the amount of a condition is chosen: not at all, optionally (a relation can be exact or by a percent), or it is the point of the condition.
#define PREF_AMOUNT_NONE 0
#define PREF_AMOUNT_OPTIONAL 1
#define PREF_AMOUNT_REQUIRED 2

// The allow and block lists: the names of characters, kept per character with the rules.
#define PREF_MAX_NAMES 50
#define PREF_NAME_MAX_LENGTH 60
#define PREF_LIST_ALLOW "allow"
#define PREF_LIST_BLOCK "block"

// Ask: a mechanic another player starts on purpose can ask its owner. The answer is a grant for that one player and mechanic.
#define PREF_ASK_TIMEOUT (30 SECONDS)
#define PREF_ASK_GRANT_TIME (60 SECONDS)
/// Shown to the one who tried, besides the refusal, when its target was asked.
#define PREF_ASKED "That character has been asked. Try again if they agree."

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

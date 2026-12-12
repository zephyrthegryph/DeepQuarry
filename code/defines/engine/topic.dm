// Topic ref sources: the `among =` of an href arg (arg("target", schema_ref(/mob), among = TOPIC_IN_MOBS)), resolved by topic_resolve_ref()
// (code/content/topic/topic_dispatch.dm). Omitted: /client -> TOPIC_IN_CLIENTS, /turf -> TOPIC_IN_WORLD, else TOPIC_ANY.
/// Any object of the declared type (datums, mobs in nullspace, records): the istype is the check.
#define TOPIC_ANY 1
/// An atom on the map.
#define TOPIC_IN_WORLD 2
/// A connected client.
#define TOPIC_IN_CLIENTS 3
/// A live mob (the mob registry).
#define TOPIC_IN_MOBS 4
/// Something inside the target itself (target.contents).
#define TOPIC_IN_CONTENTS 5
// Anything else is a proc name on the target (PROC_REF(my_list)) returning the list to search. The sources above are numbers, not texts:
// a text sent here reaches the named-call guard's name (the `guarded_names` lint), so a sentinel must not be one.

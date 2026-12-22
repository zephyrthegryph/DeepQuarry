GLOBAL_LIST_EMPTY(admin_log) //: list(text)
GLOBAL_PROTECT(admin_log)

GLOBAL_LIST_EMPTY(lastsignalers) /* Keeps last 100 signals here in format: "[time] : [key] used [src] @ location ([x],[y],[z]) : [freq]/[code]" */ //: list(text)
GLOBAL_PROTECT(lastsignalers)

GLOBAL_LIST_EMPTY(combatlog) //: list(text)
GLOBAL_PROTECT(combatlog)

GLOBAL_LIST_EMPTY(IClog) //: list(text)
GLOBAL_PROTECT(IClog)

GLOBAL_LIST_EMPTY(OOClog) //: list(text)
GLOBAL_PROTECT(OOClog)

GLOBAL_LIST_EMPTY(adminlog) //: list(text)
GLOBAL_PROTECT(adminlog)

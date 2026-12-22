//Languages/species/whitelist.
GLOBAL_LIST_EMPTY_TYPED(all_species, /datum/species) //: list(text = /datum/species)
GLOBAL_LIST_EMPTY(whitelisted_species) /* Species that require a whitelist check. */ //: list(text)
GLOBAL_LIST_EMPTY(playable_species) /* A list of ALL playable species, whitelisted, latejoin or otherwise. */ //: list(text)

GLOBAL_LIST_EMPTY_TYPED(all_languages, /datum/language) //: list(text = /datum/language)
GLOBAL_LIST_INIT(language_name_conflicts, list()) //: list(text = /datum/language|list(/datum/language))
GLOBAL_LIST_INIT(language_keys, list()) /* Table of say codes for all languages */ //: list(text = /datum/language)
GLOBAL_LIST_INIT(language_key_conflicts, list()) //: list(/datum/language)

// FluffStation Medical Reference: the medical half of the station wiki (code/content/wiki/). The book is a way into the wiki: reading it opens the wiki
// on the medical index. The data builders in this directory (one per kind: conditions, symptoms, reagents, triggers, surgery, purity) read the
// condition, reagent and surgery prototypes through proto_of() (.../proto_cache.dm); the wiki's medical source (code/content/wiki/sources/medical.dm)
// turns their entries into articles. Everything is built once per world (medical_book_data) and each article's body once, on first read.

/obj/item/book/medical_reference
	name = "Doctor's Encyclopedia"
	desc = "A clinical reference covering every traceable cascading condition, its presentation, and pharmacological response."
	icon_state = "book7"
	title = "Doctor's Encyclopedia"
	author = "FluffStation Medical Authority"
	unique = TRUE
	libcategory = "Reference"
	special_handling = TRUE

CAPABILITIES(/obj/item/book/medical_reference)
	op("read_reference", in_hand(), label("Read"), then(PROC_REF(read_reference)))

/// Reading the book opens the station wiki on its medical index.
/obj/item/book/medical_reference/proc/read_reference(datum/act/op/A) as num
	wiki_open(A.actor, WIKI_ID_MEDICAL_INDEX)
	return OP_OK

/// The medical data (about 550 KB, 235 ms to build): every kind's entries, built once per world.
GLOBAL_TABLE(medical_book_data, GLOBAL_PROC_REF(build_medical_book_data)) //: list(text = list(json))

/proc/medical_book_data() as /list /*returns: record(conditions = list(record(id = text, name = text, subcategory = text|null, complications = list(record(cause_id = text|null, cause_name = text, conditions = list(record(id = text, name = text, * = json)), * = json)), * = json)), symptoms = list(record(id = text, name = text, scanner_phrase = text|null, * = json)), causes = list(record(id = text, name = text, kind = text, * = json)), surgeries = list(record(id = text, name = text, * = json)), reagents = list(record(strains = list(record(organ = text, * = json)), * = json)), * = json)*/
	return GLOBAL_TABLE_GET(medical_book_data)

/proc/build_medical_book_data() as /list /*returns: record(conditions = list(record(id = text, name = text, subcategory = text|null, complications = list(record(cause_id = text|null, cause_name = text, conditions = list(record(id = text, name = text, * = json)), * = json)), * = json)), symptoms = list(record(id = text, name = text, scanner_phrase = text|null, * = json)), causes = list(record(id = text, name = text, kind = text, * = json)), surgeries = list(record(id = text, name = text, * = json)), reagents = list(record(strains = list(record(organ = text, * = json)), * = json)), * = json)*/
	var/list/data = list()
	data["conditions"] = _book_conditions()
	data["symptoms"]   = _book_symptoms()
	data["reagents"]   = _book_reagents()
	data["causes"]     = _book_causes()
	data["surgeries"]  = _book_surgeries()
	data["purity"]     = _book_purity()
	return data

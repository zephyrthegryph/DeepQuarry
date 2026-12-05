// FluffStation Medical Reference — Symptoms tab builder.
//
// Builds an index from condition prototypes back to the symptoms they
// can present, then walks every /datum/affliction_symptom subtype and
// emits one entry per symptom with audiences, scanner phrase, patient
// messages, public emotes, and the conditions it appears in.

/proc/_book_symptoms()
	var/list/condition_index = list()
	for(var/CT in GLOBAL_TABLE_GET(catalogued_affliction_types))
		var/datum/affliction/cproto = proto_of(CT)
		// Track which (condition, symptom) pairs we've already indexed
		// so a symptom shared across multiple stages of the same
		// condition shows up once with its strongest frequency, not
		// duplicated. The frequency band picked is the highest weight
		// across all its appearances (top-level pool plus every stage).
		var/list/seen_for_this_condition = list()
		var/list/best_weight = list()
		if(cproto.symptom_pool)
			for(var/sym_path in cproto.symptom_pool)
				best_weight[sym_path] = cproto.symptom_pool[sym_path]
		// Pull every stage's pool too — many staged conditions only
		// declare their symptoms inside the affliction_stages table (e.g. acute_radiation
		// keeps `skin_burns_minor` only on Moderate/Severe stages, with
		// no top-level pool), so an indexer that only walks the prototype's
		// `symptom_pool` would miss them.
		var/list/stages = TYPE_TABLE_GET(cproto, affliction_stages)
		if(islist(stages))
			for(var/stage_id in stages)
				var/list/sd = stages[stage_id]
				var/list/spool = sd && sd["symptom_pool"]
				if(!spool)
					continue
				for(var/sym_path in spool)
					var/w = spool[sym_path]
					if(isnull(best_weight[sym_path]) || w > best_weight[sym_path])
						best_weight[sym_path] = w
		for(var/sym_path in best_weight)
			if(seen_for_this_condition[sym_path])
				continue
			seen_for_this_condition[sym_path] = TRUE
			LAZYINITLIST(condition_index[sym_path])
			condition_index[sym_path] += list(list(
				"id"        = "[CT]",
				"name"      = cproto.name,
				"frequency" = describe_symptom_frequency(best_weight[sym_path]),
			))

	var/list/out = list()
	for(var/T in subtypesof(/datum/affliction_symptom))
		var/datum/affliction_symptom/proto = proto_of(T)
		// A family base only groups its subtypes (the nanite and synthetic families).
		if(proto.abstract_type == T)
			continue
		var/list/entry = list()
		entry["id"]          = "[T]"
		entry["name"]        = proto.name
		entry["category"]    = proto.category || "Subjective"
		entry["subcategory"] = proto.subcategory

		var/list/aud = list()
		if(proto.audiences & SYMPTOM_AUDIENCE_PATIENT)
			aud += "patient"
		if(proto.audiences & SYMPTOM_AUDIENCE_PUBLIC)
			aud += "public"
		if(proto.audiences & SYMPTOM_AUDIENCE_SCANNER)
			aud += "scanner"
		entry["audiences"]            = aud
		entry["clinical_description"] = proto.clinical_description || ""
		var/list/patient_messages = TYPE_TABLE_GET(proto, get_patient_messages)
		var/list/public_emotes = TYPE_TABLE_GET(proto, get_public_emotes)
		entry["patient_messages"]     = patient_messages?.Copy() || list()
		entry["public_emotes"]        = public_emotes?.Copy() || list()
		entry["scanner_phrase"]       = proto.scanner_phrase || ""
		entry["seen_in"]              = condition_index[T] || list()
		out += list(entry)
	return out

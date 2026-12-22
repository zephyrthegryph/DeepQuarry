// gear_tweak/variant — populate a loadout picker from a variant registry
// instead of typesof()-enumerating subtypes. Used together with the variant
// variant pattern (one type with a `variant` arg; see README.md here).
//
// Construction:
//   new /datum/gear_tweak/variant(list("Display Name" = "variant_key", ...))
//
// Mixed catalogs also supply concrete item paths and full VARIANT() references.
// Resolve the selection once before spawn so later item tweaks survive.

/datum/gear_data
	// Row key consumed by spawn_with_variant.
	var/variant //: text|null

/datum/gear_tweak/variant
	var/list/valid_variants //: list(text = text)

/datum/gear_tweak/variant/New(list/valid_variants /*: list(text = text) */)
	src.valid_variants = valid_variants
	..()

/// The picker choices of a variant family: display name -> key. The parent with no key is offered first, under its own name.
/proc/gear_variant_choices(obj/item/parent) as /list /*returns: list(text = text|null)*/
	var/list/choices = list()
	choices[initial(parent.name)] = null
	var/list/table = variant_table_for(parent)
	for(var/key in table)
		var/list/row = table[key]
		choices[row["name"] || key] = key
	return choices

/// Saved metadata is the display name. A save made when each variant was a type (or by key) holds the name that type had or the key.
/datum/gear_tweak/variant/migrate_metadata(metadata as text)
	if(!istext(metadata) || (metadata in valid_variants))
		return metadata
	for(var/name in valid_variants)
		if(valid_variants[name] == metadata || lowertext(name) == lowertext(metadata))
			return name
	return metadata

/datum/gear_tweak/variant/get_inline_choices()
	return valid_variants ? assoc_to_keys(valid_variants) : list()

/datum/gear_tweak/variant/validate_inline_value(value /*: json */, mob/user)
	if(!(value in valid_variants))
		return PREF_UPDATE_REJECTED
	return value

/datum/gear_tweak/variant/get_contents(metadata /*: json|path|/datum|null */)
	return "Variant: [metadata]"

/datum/gear_tweak/variant/get_default()
	for(var/k in valid_variants)
		return k

/datum/gear_tweak/variant/metadata_steps(mob/user, metadata /*: json|path|/datum|null */, datum/gear/gear, title = "Character Preference" as text)
	return list(gear_ask_choice("value", title, "Choose a variant.", valid_variants, metadata))

/datum/gear_tweak/variant/tweak_gear_data(metadata /*: json|path|/datum|null */, datum/gear_data/gear_data)
	if(!(metadata in valid_variants))
		return
	var/choice /*: path|text|null */ = valid_variants[metadata]
	if(ispath(choice) || (istext(choice) && copytext(choice, 1, 2) == "/"))
		gear_data.path = choice
		gear_data.variant = null
	else
		gear_data.variant = text_or_null(choice)

// Base hooks. A consolidated type declares its table with variants(nameof(variant), PROC_REF(x)) (code/engine/lifeforms/variants.dm),
// applied at preinit; apply_variant() applies it again when a loadout tweak sets the key after creation. A type whose table is not
// a row of vars (the crayons') overrides apply_variant() instead.
/obj/item
	var/variant //: text|null

/obj/item/proc/apply_variant() as null
	variant_apply(src)

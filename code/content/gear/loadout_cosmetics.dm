// FluffStation preferences + loadout rewrite (commit fd3e36a673). Bay preference_setup framework deleted; /datum/gear loadout catalog relocated from code/modules/client/preference_setup/loadout/ to code/datums/gear/.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

/datum/gear/cosmetic/lipstick/black
	display_name = "lipstick, black"
	path = /obj/item/lipstick/black

/datum/gear/cosmetic/lipstick/jade
	display_name = "lipstick, jade"
	path = /obj/item/lipstick/jade

/datum/gear/cosmetic/lipstick/purple
	display_name = "lipstick, purple"
	path = /obj/item/lipstick/purple

/datum/gear/cosmetic/lipstick
	display_name = "lipstick, red"
	path = /obj/item/lipstick

/datum/gear/cosmetic
	display_name = "purple comb"
	path = /obj/item/haircomb
	sort_category = "Cosmetics"

/datum/gear/cosmetic/nailpolish
	display_name = "nail polish (colorable)"
	description = "Nail polish, available in every color of the rainbow! Doesn't come with nail polish remover."
	path = /obj/item/nailpolish

/datum/gear/cosmetic/nailpolish/New()
	..()
	// can't set description, it'll look funny
	rel_clear(src, nameof(gear_tweaks))
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/color)
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/custom_name)

/datum/gear/cosmetic/nailpolish/spawn_item(location /*: /atom */, metadata /*: json|path|/datum|null */)
	var/obj/item/nailpolish/polish = ..()
	polish.set_colour(polish.color)
	polish.set_color(null)
	return polish

/datum/gear/cosmetic/nailpolish_remover
	display_name = "nail polish remover"
	description = "Nail polish remover, for when the fun's over. Doesn't come with nail polish."
	path = /obj/item/nailpolish_remover

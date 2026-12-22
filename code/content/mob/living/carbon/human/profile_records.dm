// A human's profile records (code/engine/declare/profiles.dm): the character's chosen look. Declared in the human's
// CAPABILITIES block (code/library/mob/hands.dm) with profile(nameof(looks), /datum/record/appearance).

/// How the character chose to look: colours are "#rrggbb" strings, styles are sprite accessory names.
/datum/record/appearance
	var/hair_style = "Bald" as text
	var/hair_color = "#000000" as text
	var/grad_style = "none" as text
	var/grad_color = "#000000" as text
	var/facial_style = "Shaved" as text
	var/facial_color = "#000000" as text
	var/eyes_color = "#000000" as text
	/// Skin colour for species with HAS_SKIN_COLOR.
	var/skin_color = "#eeceb3" as text
	/// Whether markings show on synthetic parts.
	/// 0 = plantigrade legs, 1+ = digitigrade.
	var/digitigrade = 0 as num
	/// Lipstick or other make-up colour name, or null.
	var/lip_style = null as text|null
	/// The ears', tail's and wings' colours (the chosen sprite accessories' colour channels) and their alpha.
	var/ears_color = "#1e1e1e" as text
	var/ears_color2 = "#1e1e1e" as text
	var/ears_color3 = "#1e1e1e" as text
	var/ears_alpha = 255 as num
	var/ears_alpha2 = 255 as num
	var/tail_color = "#1e1e1e" as text
	var/tail_color2 = "#1e1e1e" as text
	var/tail_color3 = "#1e1e1e" as text
	var/tail_alpha = 255 as num
	var/wing_color = "#1e1e1e" as text
	var/wing_color2 = "#1e1e1e" as text
	var/wing_color3 = "#1e1e1e" as text
	var/wing_alpha = 255 as num
	/// How strongly each colour glows (0-100, the emissive level): the eyes, hair, facial hair, skin, and each colour channel of the ears,
	/// second ears, tail and wings. A glowing part is drawn again on the emissive plane at this strength (human_glow_overlays()).
	var/eyes_glow = 0 as num
	/// The eyes' level the character was made with: what the eye glow toggle restores.
	var/eyes_glow_base = 0 as num
	var/hair_glow = 0 as num
	var/facial_glow = 0 as num
	var/skin_glow = 0 as num
	var/ears_glow = 0 as num
	var/ears_glow2 = 0 as num
	var/ears_glow3 = 0 as num
	var/ears2_glow = 0 as num
	var/ears2_glow2 = 0 as num
	var/ears2_glow3 = 0 as num
	var/tail_glow = 0 as num
	var/tail_glow2 = 0 as num
	var/tail_glow3 = 0 as num
	var/wing_glow = 0 as num
	var/wing_glow2 = 0 as num
	var/wing_glow3 = 0 as num

TRACKED_DATA(/datum/record/appearance, hair_style)
TRACKED_DATA(/datum/record/appearance, hair_color)
TRACKED_DATA(/datum/record/appearance, grad_style)
TRACKED_DATA(/datum/record/appearance, grad_color)
TRACKED_DATA(/datum/record/appearance, facial_style)
TRACKED_DATA(/datum/record/appearance, facial_color)
TRACKED_DATA(/datum/record/appearance, eyes_color)
TRACKED_DATA(/datum/record/appearance, skin_color)
TRACKED_DATA(/datum/record/appearance, digitigrade)
TRACKED_DATA(/datum/record/appearance, lip_style)
TRACKED_DATA(/datum/record/appearance, ears_color)
TRACKED_DATA(/datum/record/appearance, ears_color2)
TRACKED_DATA(/datum/record/appearance, ears_color3)
TRACKED_DATA(/datum/record/appearance, ears_alpha)
TRACKED_DATA(/datum/record/appearance, ears_alpha2)
TRACKED_DATA(/datum/record/appearance, tail_color)
TRACKED_DATA(/datum/record/appearance, tail_color2)
TRACKED_DATA(/datum/record/appearance, tail_color3)
TRACKED_DATA(/datum/record/appearance, tail_alpha)
TRACKED_DATA(/datum/record/appearance, wing_color)
TRACKED_DATA(/datum/record/appearance, wing_color2)
TRACKED_DATA(/datum/record/appearance, wing_color3)
TRACKED_DATA(/datum/record/appearance, wing_alpha)
TRACKED_DATA(/datum/record/appearance, eyes_glow)
TRACKED_DATA(/datum/record/appearance, eyes_glow_base)
TRACKED_DATA(/datum/record/appearance, hair_glow)
TRACKED_DATA(/datum/record/appearance, facial_glow)
TRACKED_DATA(/datum/record/appearance, skin_glow)
TRACKED_DATA(/datum/record/appearance, ears_glow)
TRACKED_DATA(/datum/record/appearance, ears_glow2)
TRACKED_DATA(/datum/record/appearance, ears_glow3)
TRACKED_DATA(/datum/record/appearance, ears2_glow)
TRACKED_DATA(/datum/record/appearance, ears2_glow2)
TRACKED_DATA(/datum/record/appearance, ears2_glow3)
TRACKED_DATA(/datum/record/appearance, tail_glow)
TRACKED_DATA(/datum/record/appearance, tail_glow2)
TRACKED_DATA(/datum/record/appearance, tail_glow3)
TRACKED_DATA(/datum/record/appearance, wing_glow)
TRACKED_DATA(/datum/record/appearance, wing_glow2)
TRACKED_DATA(/datum/record/appearance, wing_glow3)

/mob/living/carbon/human
	/// The character's chosen look (a profile record, built before init).
	var/datum/record/appearance/looks

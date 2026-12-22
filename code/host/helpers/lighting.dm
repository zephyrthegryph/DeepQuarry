/// Produces a mutable appearance glued to the [EMISSIVE_PLANE] dyed to be the [EMISSIVE_COLOR].
/// `alpha` is the glow strength (0-255). It is carried in the colour matrix (emissive_color_at()), never in the atom's alpha: the plane's mask
/// (EM_MASK_MATRIX) reads RGB only, so an overlay at a low atom alpha over empty plane still holds fully white pixels and punches a fully opaque hole
/// in the darkness, whatever its alpha. The overlay is drawn opaque with RGB = strength, so over a blocker or empty plane alike the mask alpha is the strength.
/proc/emissive_appearance(icon /*: /icon */, icon_state = "" as text, layer = FLOAT_LAYER as num, alpha = 255 as num, appearance_flags = NONE as num) as /mutable_appearance
	var/mutable_appearance/appearance = mutable_appearance(icon, icon_state, layer, PLANE_EMISSIVE, 255, appearance_flags)
	appearance.color = emissive_color_at(alpha)
	return appearance

/// The emissive colour matrix at glow strength `strength` (0-255): [EMISSIVE_COLOR] with the constant RGB scaled to the strength, a new list per call (the look caches that call the appearance builders keep the result).
/proc/emissive_color_at(strength as num) as /list /*returns: list(num)*/
	strength = round(clamp(strength, 0, 255))
	if(strength >= 255)
		return GLOB.emissive_color
	var/level = strength / 255
	return list(0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,1, level,level,level,0)

/// The glow strength (0-255) an emissive colour matrix carries: what the plane's mask turns into the overlay's opacity in the darkness.
/proc/emissive_strength_of(list/matrix /*: list(num) */) as num
	if(!islist(matrix) || length(matrix) < 17)
		return 0
	return round(matrix[17] * 255)

/proc/em_block_image_generic(image/I) as /mutable_appearance
	var/mutable_appearance/em_overlay = mutable_appearance(I.icon, I.icon_state, EMISSIVE_MOB_LAYER, PLANE_EMISSIVE, I.alpha, KEEP_APART)
	em_overlay.color = GLOB.em_block_color
	return em_overlay

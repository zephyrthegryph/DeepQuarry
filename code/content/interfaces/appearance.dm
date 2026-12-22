/**
 * hey, remember mutable appearance?
 *
 * only:
 * - this isn't a real object rather than a struct
 * - i'm making a cast for it so we can VV it
 * - this is also used to cast procs that operate on appearance-like things.
 *
 * Sue me, I need to debug things somehow
 *
 * DO NOT USE THESE UNLESS YOU KNOW WHAT YOU ARE DOING.
 */
/appearance
	var/alpha as num|null
	var/appearance_flags //: num|null
	var/blend_mode as num|null
	var/color //: text|list(num)|null
	var/desc //: text|null
	var/dir //: num|null
	var/gender //: text|null
	var/icon //: /icon|null
	var/icon_state //: text|null
	var/invisibility //: num|null
	var/infra_luminosity //: num|null
	var/list/filters //: list(/dm_filter)
	var/layer //: num|null
	var/luminosity //: num|null
	var/maptext //: text|null
	var/maptext_width //: num|null
	var/maptext_height //: num|null
	var/maptext_x //: num|null
	var/maptext_y //: num|null
	var/mouse_over_pointer //: /icon|null
	var/mouse_drag_pointer //: /icon|null
	var/mouse_drop_pointer //: /icon|null
	var/mouse_drop_zone //: num|null
	var/mouse_opacity //: num|null
	var/name //: text|null
	var/opacity //: num|null
	var/list/overlays //: list(/mutable_appearance|/image)
	var/override //: num|null
	var/pixel_x //: num|null
	var/pixel_y //: num|null
	var/pixel_w //: num|null
	var/pixel_z //: num|null
	var/plane //: num|null
	var/render_source //: text|null
	var/render_target //: text|null
	var/suffix //: text|null
	var/text //: text|null
	var/transform //: /matrix|null
	var/list/underlays //: list(/mutable_appearance|/image)

//! vis_flags missing even though byond ref says it's there, fuck off why is this possible

GLOBAL_REAL_VAR(_appearance_var_list) = list( //: list(text)
	"alpha",
	"appearance_flags",
	"blend_mode",
	"color",
	"desc",
	"dir",
	"gender",
	"icon",
	"icon_state",
	"invisibility",
	"infra_luminosity",
	"filters",
	"layer",
	"luminosity",
	"maptext",
	"maptext_width",
	"maptext_height",
	"maptext_x",
	"maptext_y",
	"mouse_over_pointer",
	"mouse_drag_pointer",
	"mouse_drop_pointer",
	"mouse_drop_zone",
	"mouse_opacity",
	"name",
	"opacity",
	"overlays",
	"override",
	"pixel_x",
	"pixel_y",
	"pixel_w",
	"pixel_z",
	"plane",
	"render_source",
	"render_target",
	"suffix",
	"text",
	"transform",
	"underlays"
	// "vis_flags"
)

/proc/__appearance_v_debug(appearance/A, name as text, mob/viewer) as text
	switch(name)
#define DEBUG_APPEARANCE_VAR(n) if(#n) return debug_variable(name, A.n, 0, null, viewer = viewer)
		DEBUG_APPEARANCE_VAR(alpha)
		DEBUG_APPEARANCE_VAR(appearance_flags)
		DEBUG_APPEARANCE_VAR(blend_mode)
		DEBUG_APPEARANCE_VAR(color)
		DEBUG_APPEARANCE_VAR(desc)
		DEBUG_APPEARANCE_VAR(dir)
		DEBUG_APPEARANCE_VAR(gender)
		DEBUG_APPEARANCE_VAR(icon)
		DEBUG_APPEARANCE_VAR(icon_state)
		DEBUG_APPEARANCE_VAR(invisibility)
		DEBUG_APPEARANCE_VAR(infra_luminosity)
		DEBUG_APPEARANCE_VAR(filters)
		DEBUG_APPEARANCE_VAR(layer)
		DEBUG_APPEARANCE_VAR(luminosity)
		DEBUG_APPEARANCE_VAR(maptext)
		DEBUG_APPEARANCE_VAR(maptext_width)
		DEBUG_APPEARANCE_VAR(maptext_height)
		DEBUG_APPEARANCE_VAR(maptext_x)
		DEBUG_APPEARANCE_VAR(maptext_y)
		DEBUG_APPEARANCE_VAR(mouse_over_pointer)
		DEBUG_APPEARANCE_VAR(mouse_drag_pointer)
		DEBUG_APPEARANCE_VAR(mouse_drop_pointer)
		DEBUG_APPEARANCE_VAR(mouse_drop_zone)
		DEBUG_APPEARANCE_VAR(mouse_opacity)
		DEBUG_APPEARANCE_VAR(name)
		DEBUG_APPEARANCE_VAR(opacity)
		DEBUG_APPEARANCE_VAR(overlays)
		DEBUG_APPEARANCE_VAR(override)
		DEBUG_APPEARANCE_VAR(pixel_x)
		DEBUG_APPEARANCE_VAR(pixel_y)
		DEBUG_APPEARANCE_VAR(pixel_w)
		DEBUG_APPEARANCE_VAR(pixel_z)
		DEBUG_APPEARANCE_VAR(plane)
		DEBUG_APPEARANCE_VAR(render_source)
		DEBUG_APPEARANCE_VAR(render_target)
		DEBUG_APPEARANCE_VAR(suffix)
		DEBUG_APPEARANCE_VAR(text)
		DEBUG_APPEARANCE_VAR(transform)
		DEBUG_APPEARANCE_VAR(underlays)
		// DEBUG_APPEARANCE_VAR(vis_flags)
#undef DEBUG_APPEARANCE_VAR

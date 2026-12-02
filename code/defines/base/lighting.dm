///Object doesn't use any of the light systems. Should be changed to add a light source to the object.
#define NO_LIGHT_SUPPORT 0
///Light made with the lighting datums, applying a matrix.
#define STATIC_LIGHT 1
///Light made by masking the lighting darkness plane.
#define MOVABLE_LIGHT 2
///Light made by masking the lighting darkness plane, and is directional.
#define MOVABLE_LIGHT_DIRECTIONAL 3

///Is a movable light source attached to another movable (its loc), meaning that the lighting component should go one level deeper.
#define LIGHT_ATTACHED (1<<0)

//Bay lighting engine shit, not in /code/modules/lighting because BYOND is being shit about it
/// frequency, in 1/10ths of a second, of the lighting process
#define LIGHTING_INTERVAL       5

#define MINIMUM_USEFUL_LIGHT_RANGE 1.4

/// type of falloff to use for lighting; 1 for circular, 2 for square
#define LIGHTING_FALLOFF        1
/// use lambertian shading for light sources
#define LIGHTING_LAMBERTIAN     0
/// height off the ground of light sources on the pseudo-z-axis, you should probably leave this alone
#define LIGHTING_HEIGHT         1
/// Value used to round lumcounts, values smaller than 1/129 don't matter (if they do, thanks sinking points), greater values will make lighting less precise, but in turn increase performance, VERY SLIGHTLY.
#define LIGHTING_ROUND_VALUE    (1 / 64)

/// icon used for lighting shading effects
#define LIGHTING_ICON 'icons/effects/lighting_object.dmi'

/// If the max of the lighting lumcounts of each spectrum drops below this, disable luminosity on the lighting objects.
/// Set to zero to disable soft lighting. Luminosity changes then work if it's lit at all.
#define LIGHTING_SOFT_THRESHOLD 0

/// If I were you I'd leave this alone.
#define LIGHTING_BASE_MATRIX \
	list                     \
	(                        \
		1, 1, 1, 0, \
		1, 1, 1, 0, \
		1, 1, 1, 0, \
		1, 1, 1, 0, \
		0, 0, 0, 1           \
	)                        \

///How many tiles standard fires glow.
#define LIGHT_RANGE_FIRE 3

#define LIGHTING_PLANE_ALPHA_VISIBLE 255
#define LIGHTING_PLANE_ALPHA_NV_TRAIT 245
#define LIGHTING_PLANE_ALPHA_MOSTLY_VISIBLE 192
/// For lighting alpha, small amounts lead to big changes. even at 128 its hard to figure out what is dark and what is light, at 64 you almost can't even tell.
#define LIGHTING_PLANE_ALPHA_MOSTLY_INVISIBLE 128
#define LIGHTING_PLANE_ALPHA_INVISIBLE 0

//lighting area defines
/// dynamic lighting disabled (area stays at full brightness)
#define DYNAMIC_LIGHTING_DISABLED 0
/// dynamic lighting enabled
#define DYNAMIC_LIGHTING_ENABLED 1
/// dynamic lighting enabled even if the area doesn't require power
#define DYNAMIC_LIGHTING_FORCED 2
#define IS_DYNAMIC_LIGHTING(A) A.dynamic_lighting


//code assumes higher numbers override lower numbers.
#define LIGHTING_NO_UPDATE 0
#define LIGHTING_VIS_UPDATE 1
#define LIGHTING_CHECK_UPDATE 2
#define LIGHTING_FORCE_UPDATE 3

#define FLASH_LIGHT_DURATION 2
#define FLASH_LIGHT_POWER 3
#define FLASH_LIGHT_RANGE 3.8

// Emissive blocking.
/// Uses vis_overlays to leverage caching so that very few new items need to be made for the overlay. For anything that doesn't change outline or opaque area much or at all.
#define EMISSIVE_BLOCK_GENERIC 0
/// Uses a dedicated render_target object to copy the entire appearance in real time to the blocking layer. For things that can change in appearance a lot from the base state, like humans.
#define EMISSIVE_BLOCK_UNIQUE 1
/// Don't block any emissives. Useful for things like, pieces of paper?
#define EMISSIVE_BLOCK_NONE 2

/// The color matrix applied to all emissive overlays. Should be solely dependent on alpha and not have RGB overlap with [EM_BLOCK_COLOR].
#define EMISSIVE_COLOR list(0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,1, 1,1,1,0)
/// A globaly cached version of [EMISSIVE_COLOR] for quick access.
GLOBAL_LIST_INIT(emissive_color, EMISSIVE_COLOR)
/// The color matrix applied to all emissive blockers. Should be solely dependent on alpha and not have RGB overlap with [EMISSIVE_COLOR].
#define EM_BLOCK_COLOR list(0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,1, 0,0,0,0)
/// A globaly cached version of [EM_BLOCK_COLOR] for quick access.
GLOBAL_LIST_INIT(em_block_color, EM_BLOCK_COLOR)
/// The color matrix used to mask out emissive blockers on the emissive plane. Alpha should default to zero, be solely dependent on the RGB value of [EMISSIVE_COLOR], and be independant of the RGB value of [EM_BLOCK_COLOR].
#define EM_MASK_MATRIX list(0,0,0,1/3, 0,0,0,1/3, 0,0,0,1/3, 0,0,0,0, 1,1,1,0)
/// A globaly cached version of [EM_MASK_MATRIX] for quick access.
GLOBAL_LIST_INIT(em_mask_matrix, EM_MASK_MATRIX)

/// Returns the red part of a #RRGGBB hex sequence as number
#define GETREDPART(hexa) hex2num(copytext(hexa, 2, 4))

/// Returns the green part of a #RRGGBB hex sequence as number
#define GETGREENPART(hexa) hex2num(copytext(hexa, 4, 6))

/// Returns the blue part of a #RRGGBB hex sequence as number
#define GETBLUEPART(hexa) hex2num(copytext(hexa, 6, 8))

/// Parse the hexadecimal color into lumcounts of each perspective.
#define PARSE_LIGHT_COLOR(source) \
do { \
	if (source.light_color != COLOR_WHITE) { \
		var/__light_color = source.light_color; \
		source.lum_r = GETREDPART(__light_color) / 255; \
		source.lum_g = GETGREENPART(__light_color) / 255; \
		source.lum_b = GETBLUEPART(__light_color) / 255; \
	} else { \
		source.lum_r = 1; \
		source.lum_g = 1; \
		source.lum_b = 1; \
	}; \
} while (FALSE)

//Fake ambient occlusion filter
#define LIGHT_OK 0
#define LIGHT_EMPTY 1
#define LIGHT_BROKEN 2
#define LIGHT_BURNED 3

#define SUNLIGHT_RADIUS 9 //Tiles that sunlight penetrates into shade
#define SUNLIGHT_NONE 0
#define SUNLIGHT_POSSIBLE 1
#define SUNLIGHT_CURRENT 2
#define SUNLIGHT_OVERHEAD 3
#define SUNLIGHT_ONLY 4
#define SUNLIGHT_ONLY_SHADE 5

// Keep in mind. Lighting corners accept the bottom left (northwest) set of cords to them as input
// Handles dynamic light
#define GENERATE_MISSING_CORNERS(gen_for) \
	if (!gen_for.lighting_corner_NE) { \
		gen_for.lighting_corner_NE = new /datum/lighting_corner(gen_for.x, gen_for.y, gen_for.z, gen_for.has_dynamic_lighting()); \
	} \
	if (!gen_for.lighting_corner_SE) { \
		gen_for.lighting_corner_SE = new /datum/lighting_corner(gen_for.x, gen_for.y - 1, gen_for.z, gen_for.has_dynamic_lighting()); \
	} \
	if (!gen_for.lighting_corner_SW) { \
		gen_for.lighting_corner_SW = new /datum/lighting_corner(gen_for.x - 1, gen_for.y - 1, gen_for.z, gen_for.has_dynamic_lighting()); \
	} \
	if (!gen_for.lighting_corner_NW) { \
		gen_for.lighting_corner_NW = new /datum/lighting_corner(gen_for.x - 1, gen_for.y, gen_for.z, gen_for.has_dynamic_lighting()); \
	} \
	gen_for.lighting_corners_initialised = TRUE;

/// The awake sunlight handlers live in the membership store under this key (relations proposal D12): a deleted handler leaves it by itself.
#define SUNLIGHT_AWAKE_KEY "lighting:sunlight_awake"

/// A light fixture draws 2 W per luminosity * range (refresh_light(); the fixtures declare it per type, lighting_fixture_glow.dm).
#define LIGHTING_POWER_FACTOR 2

// Client lighting (code/content/lighting/client_*.dm).
/// Side of the chunks glowing lights are indexed by, in turfs.
#define CLIENT_GLOW_CHUNK 8
/// The longest reach a glow is drawn and indexed for, in turfs.
#define CLIENT_GLOW_MAX_RANGE 6
/// The chunk a turf coordinate (x or y) is in.
#define CLIENT_GLOW_CHUNK_OF(coord) round(((coord) - 1) / CLIENT_GLOW_CHUNK)
/// How far a light's glow reaches from its turf on each axis, in turfs: its reach box is the square of this radius about its turf. The chunk index, the flat
/// lights and the opacity lookups all measure a light by this one number.
#define CLIENT_GLOW_RADIUS(L) clamp(CEILING((L).light_range, 1), 1, CLIENT_GLOW_MAX_RANGE)
/// TRUE when the square of radius `r` about (sx, sy) lies clear of box list(x0, y0, x1, y1).
#define CLIENT_GLOW_CLEAR_OF(sx, sy, r, box) (((sx) + (r) < (box)[1]) || ((sx) - (r) > (box)[3]) || ((sy) + (r) < (box)[2]) || ((sy) - (r) > (box)[4]))
/// Lights redrawn for an opacity change in a chunk some viewer holds per lighting step, whatever the tick budget says: a door beside a viewer never waits behind the budget.
#define CLIENT_GLOW_NEAR_REDRAW_MAX 16
/// Past this many milliseconds of one flush the near lights wait for the next step too.
#define CLIENT_GLOW_NEAR_REDRAW_MS 6
/// The bloom that carries floor light onto the wall face beside it: its blur, its growth before the blur (pixels), its strength. The growth carries the floor's own colour
/// half a tile into the wall at full strength; the blur then fades it over the back half. A blur alone (the old size 20, growth 4, alpha 160) put only its falloff tail into
/// the wall: about 0.4 of the floor at the near edge, under 0.1 past the middle, so a face beside fully lit floor read dark.
#define CLIENT_GLOW_SPREAD_SIZE 16
#define CLIENT_GLOW_SPREAD_OFFSET 16
#define CLIENT_GLOW_SPREAD_ALPHA 255
/// The gain on the bloomed coverage (the spread's alpha) after the bloom, clamped at full by the renderer: the face reads at the floor's own colour wherever the bloom covers at
/// least 1/gain of it, and never brighter than the floor it came from (the gain is on alpha only, never on the colour).
#define CLIENT_GLOW_SPREAD_GAIN 3
/// A stair tile is lit as its floor is, scaled so the way it goes reads: the piece you step onto to go up is lighter, the one you step off the top to go down is darker.
#define LIGHTING_STAIR_UP_SCALE 1.3
#define LIGHTING_STAIR_DOWN_SCALE 0.7
/// Corner lighting (code/content/lighting/lighting_smoothing.dm): each turf is shaded from four corner values (a gradient underlay per
/// lit turf). The state of LIGHTING_ICON that holds the four corner gradients (the first, unnamed one: icons/effects/lighting_object.dmi.toml).
#define LIGHTING_SMOOTH_GRADIENT_STATE ""
/// Corner mode: turfs sampled and tiles redrawn per lighting step at most, the least done before the tick budget is looked at, and how often the counters are logged.
#define LIGHTING_SMOOTH_SAMPLES_MAX 2048
#define LIGHTING_SMOOTH_RENDERS_MAX 512
#define LIGHTING_SMOOTH_MIN_SAMPLES 8
#define LIGHTING_SMOOTH_MIN_RENDERS 16
/// The most milliseconds a lighting step spends on corner sampling and drawing (once the minimum is done), in a running round.
#define LIGHTING_SMOOTH_BUDGET_MS 3
/// The steps a corner level is told apart in (a redraw that lands on the same steps keeps the underlay it has).
#define LIGHTING_SMOOTH_LEVEL_STEPS 32
#define LIGHTING_SMOOTH_LOG_EVERY (10 SECONDS)
/// A light this short (a wall device, a console) draws at CLIENT_GLOW_SMALL_SCALE of its power.
#define CLIENT_GLOW_SMALL_RANGE 2
#define CLIENT_GLOW_SMALL_SCALE 0.5
/// What a client's screen shows of client lighting (client.lighting_screen).
#define CLIENT_GLOW_SCREEN_NONE 0
#define CLIENT_GLOW_SCREEN_BASE 1

/// The darksight overlay (night vision): a flat, grey, additive disc over the dark. Any sight at all shows DARKSIGHT_BASE_STRENGTH of it, a disc as wide as the sight (the
/// small darkvision every character has: a human's 2 tiles); past DARKSIGHT_MIN_SIGHT it grows to full strength at DARKSIGHT_FULL_SIGHT, and it never adds more than DARKSIGHT_MAX_ALPHA of white. Its icon is flat over
/// its inner DARKSIGHT_ICON_FLAT (no hot spot on the player's tile) and eases out from there to nothing at its rim (smoothstep, zero slope at both ends, so there is no visible edge);
/// it is scaled so the rim lands at DARKSIGHT_SIGHT_EDGE past the last tile the sight reaches (darksight_radius()).
#define DARKSIGHT_MIN_SIGHT 2
#define DARKSIGHT_FULL_SIGHT 8
/// The share of full strength a mob with any darksight gets: a dim hint of the floor around it.
#define DARKSIGHT_BASE_STRENGTH 0.25
#define DARKSIGHT_MAX_ALPHA 0.35
/// The radius, in tiles, of the overlay icon (480 px).
#define DARKSIGHT_ICON_RADIUS 7.5
/// The share of the icon's radius that is flat before the fade starts (icons/mob/darksight.png; dq_darksight_overlay_is_flat_and_grey reads it).
#define DARKSIGHT_ICON_FLAT 0.3
/// Where sight ends, in tiles past the sight distance: see_in_dark shows whole tiles, so the last one seen ends half a tile beyond it.
#define DARKSIGHT_SIGHT_EDGE 0.5
/// The overlay's night-vision tint: a desaturated grey-green, multiplied into the disc.
#define DARKSIGHT_TINT "#9fb0a6"


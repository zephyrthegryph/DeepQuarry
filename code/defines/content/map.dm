// Z-level flags bitfield - Set these flags to determine the z level's purpose
#define MAP_LEVEL_STATION		0x001 // Z-levels the station exists on
#define MAP_LEVEL_ADMIN			0x002 // Z-levels for admin functionality (Centcom, shuttle transit, etc)
#define MAP_LEVEL_CONTACT		0x004 // Z-levels that can be contacted from the station, for eg announcements
#define MAP_LEVEL_PLAYER		0x008 // Z-levels a character can typically reach
#define MAP_LEVEL_SEALED		0x010 // Z-levels that don't allow random transit at edge
#define MAP_LEVEL_EMPTY			0x020 // Empty Z-levels that may be used for various things (currently used by bluespace jump)
#define MAP_LEVEL_CONSOLES		0x040 // Z-levels available to various consoles, such as the crew monitor (when that gets coded in). Defaults to station_levels if unset.
#define MAP_LEVEL_XENOARCH_EXEMPT 0x080	// Z-levels exempt from xenoarch digsite generation.
#define MAP_LEVEL_VORESPAWN		0x100	// Z-levels players are allowed to late join to via vorish means. Usually non-dangerous locations.
#define MAP_LEVEL_PERSIST       0x200   // Z-levels where SSpersistence should persist between rounds
#define MAP_LEVEL_MAPPABLE       0x400   // Z-levels where mapping units will work fully
#define MAP_LEVEL_BELOW_BLOCKED   0x800   // Z-levels in multiz with level below not meant to be 'normally' accessible

// The spatial contract (SSmapping.edge_kind(), code/world/systems/mapping_api.dm; doc/rewrite/proposals/continuous_space.md).
// What lies across one edge of a turf. None of them is 0, so a forgotten check never reads as "clear"; only CONTINUOUS is a known way through.
/// Nothing known lies across: no identity for the level, or a world edge with no physical continuation (never treat it as clear).
#define SPATIAL_EDGE_UNRESOLVED 1
/// The same frame continues: an ordinary step on the level, or the linked deck above or below.
#define SPATIAL_EDGE_CONTINUOUS 2
/// Closed by policy: a sealed level's world edge, or no linked deck above or below.
#define SPATIAL_EDGE_SEALED 3
/// A real connection to another backing level that is not the same grid (a dock seam).
#define SPATIAL_EDGE_PORTAL 4
/// The edge of a mission site: what crosses it is the expedition service's decision.
#define SPATIAL_EDGE_MISSION 5
/// A transit link the map keeps on purpose (its overmap travel or randomized level transit, touch_map_edge()): a jump to a place the link's
/// policy chooses, never a physical continuation and never an open connection for gas, light or reach.
#define SPATIAL_EDGE_TRANSIT 6

// Who a level belongs to (SSmapping.level_identity()), in the order they are asked; the first that names any level of a deck stack owns it.
#define LEVEL_OWNER_SITE "site"
#define LEVEL_OWNER_STATION "station"
#define LEVEL_OWNER_SECTOR "sector"
#define LEVEL_OWNER_TEMPLATE "template"
#define LEVEL_OWNER_MAP "level"
/// A level the backing allocator split into exterior pages of a route (code/world/systems/mapping_exterior.dm): its space is the route's.
#define LEVEL_OWNER_BACKING "backing"

// The exterior route (doc/rewrite/proposals/continuous_space.md step 2; code/world/systems/mapping_exterior.dm).
/// exterior_step_target(): the step needs a page that is not resident yet; it was requested and the step resumes when it is.
#define EXTERIOR_STEP_REFUSED "refused"
/// A page's states.
#define EXTERIOR_PAGE_RESIDENT "resident"
#define EXTERIOR_PAGE_LOADING "loading"
/// Why a page is kept (/datum/exterior_page reasons, recomputed by the residency sweep).
#define EXTERIOR_REASON_PLAYER "player"
#define EXTERIOR_REASON_BODY "disconnected body"
#define EXTERIOR_REASON_OCCUPANT "occupant"
#define EXTERIOR_REASON_MACHINERY "machinery"
#define EXTERIOR_REASON_CONSTRUCTION "construction"
#define EXTERIOR_REASON_PROPERTY "property"
#define EXTERIOR_REASON_MOTION "motion"
#define EXTERIOR_REASON_NEARBY "nearby"
#define EXTERIOR_REASON_PENDING "pending step"
#define EXTERIOR_REASON_LEASE "lease"
/// A timer (after(), a drift step, a door's close) is pending on the page's turfs or what stands on them: it runs on its owner's clock first.
#define EXTERIOR_REASON_CALLBACK "scheduled callback"
/// What crossed a seam (exterior_mover_kind()), for the crossing's log line and the route's per-kind count.
#define EXTERIOR_KIND_STEP "step"
#define EXTERIOR_KIND_THROW "throw"
#define EXTERIOR_KIND_PROJECTILE "projectile"
#define EXTERIOR_KIND_PULLED "pulled"
#define EXTERIOR_KIND_SEATED "seated"
#define EXTERIOR_KIND_SEAT "seat"
#define EXTERIOR_KIND_GHOST "ghost"
/// Up or down from a page cell to the canonical cell of the deck above or below (exterior_vertical_step()).
#define EXTERIOR_KIND_VERTICAL "vertical"
/// A click on a page leased less than this before the click arrived may name the slot's previous occupant (exterior_click_refusal()).
#define EXTERIOR_CLICK_SETTLE (1 SECONDS)
/// How many view lists rebuilt across a seam (exterior_view()) are logged a round; every one is counted (GLOB.exterior_view_crossings).
#define EXTERIOR_VIEW_TRACE_LIMIT 500
/// Numbers per page in GLOB.exterior_page_frames: z, ring corner x, y, span, the first cell's canonical x, y in the page's own frame (small),
/// deck, incarnation, deck level, then the frame's base page x and y as three wide limbs each (high, mid, low: mapping_wide.dm; 0, 0, 0 for
/// frame 0). A reader gets the first cell's exact canonical cell as base * (span - 2) + local (runtime/crates/bworld/src/mapnet/seam.rs).
#define EXTERIOR_FRAME_STRIDE 15
/// The purpose a route leases its backing slots under (with its space).
#define BACKING_PURPOSE_EXTERIOR "exterior"
/// The owner a route's seam connection is published under in verdigris (vg_set_seam_links()); ships use their own small ids. Exact in a float.
#define EXTERIOR_SEAM_OWNER 8388609
/// Numbers per seam pair in vg_set_seam_links()'s list: x, y, z, face, peer x, peer y, peer z, peer face.
#define EXTERIOR_SEAM_STRIDE 8
// Streaming (continuous_space.md step 5; code/world/systems/mapping_streaming.dm).
/// A page whose contents are being set aside and whose changed cells are being recorded (it leaves residency), or restored from its save or its
/// seed: not resident while it is, so a step into it waits.
#define EXTERIOR_PAGE_SAVING "saving"
#define EXTERIOR_PAGE_RESTORING "restoring"
/// Numbers per changed cell in a page save: cell index, turf type, area (its handle; 0: the vacuum area), area type (the fallback when that
/// area is gone), gas (flat key, moles), temperature, fields (flat name, value).
#define EXTERIOR_SAVE_STRIDE 7
/// A mob on a page that is doing something (mid-action, busy, its AI fighting a player): a pin. An idle AI mob is saved with its page.
#define EXTERIOR_REASON_ACTIVE "active mob"
/// A ship (a turf of a shuttle's area) stands on the page: a pin (page_reasons()); ships are never saved with a page.
#define EXTERIOR_REASON_SHIP "ship"
/// The nuclear authentication disk is on the page, at any depth: a pin (page_reasons()). An objective is never set aside with a page.
#define EXTERIOR_REASON_OBJECTIVE "objective"
/// The work of a save or restore (/datum/exterior_page work_phase): saving its cells; restoring the seed's cells, the recorded cells, the
/// set-aside movables; done and waiting for the other pages of its joined group before they become resident together.
#define EXTERIOR_WORK_SAVE 1
#define EXTERIOR_WORK_SEED 1
#define EXTERIOR_WORK_CELLS 2
#define EXTERIOR_WORK_MOVABLES 3
#define EXTERIOR_WORK_GROUP_WAIT 4
/// A restore of a save read from its file: its movables are materialised (state_materialize()) in slices before the seed's cells.
#define EXTERIOR_WORK_LOAD 5
/// 2^23: a page of frame 0 (the deck's frame, canonical cells as plain numbers) keeps its cells within half of it, so every cell, every cell
/// plus a margin and every difference of two is an integer below 2^24, exact in DM's 32-bit numbers. Pages past it are in a far frame.
#define EXTERIOR_COORD_LIMIT 8388608
/// 2^24: the largest whole number DM holds exactly. A displacement past it saturates at it (with a flag).
#define EXTERIOR_EXACT_LIMIT 16777216
/// Pages per side of a far frame (a region of pages sharing one wide base page: canonical cells in it are plain numbers relative to that base).
/// Divides WIDE_LIMB, so a base is the page coordinate with its low digits cleared.
#define EXTERIOR_REGION_PAGES 1000

// Wide integers (code/world/systems/mapping_wide.dm): exact page coordinates past 2^24.
/// The base of a wide integer's limbs (value = high * WIDE_LIMB^2 + mid * WIDE_LIMB + low).
#define WIDE_LIMB 1000000
/// The modulus of a page key's lead (exterior_page_key_lead()): a prime, so 31 and 17 (one page along x, along y) are never 0 mod it.
#define EXTERIOR_KEY_LEAD_MOD 9973
/// The largest magnitude a wide integer keeps as a plain number ("[n]" prints it exactly; past it DM prints exponent form).
#define WIDE_SMALL_MAX 999999
/// A wide integer's high limb stays below this (its value below 4 * 10^18, past 2^61): sums of two high limbs stay exact.
#define WIDE_HIGH_MAX 4000000

// Disk persistence of page saves (code/world/systems/mapping_exterior_disk.dm).
/// The format of a page's save file; a file of another format is discarded (logged, counted) and the page made from its seed.
#define EXTERIOR_DISK_FORMAT 1
/// The version of a creature's respawn record in a page's file (mapping_exterior_disk.dm, disk_respawn_record()); another is not made again.
#define EXTERIOR_RESPAWN_VERSION 1
/// A save file larger than this (bytes) is refused at read (a failed load).
#define EXTERIOR_DISK_FILE_MAX 4194304
/// A restore that faulted is retried after this, at most EXTERIOR_RESTORE_RETRIES times a save (then the next request retries).
#define EXTERIOR_RETRY_DELAY (1 SECONDS)
#define EXTERIOR_RESTORE_RETRIES 3
/// A page save whose write failed is written again after this, while any is left (disk_retry_writes()).
#define EXTERIOR_WRITE_RETRY_DELAY (10 SECONDS)
/// Why a page save is in memory only although its route writes files (/datum/exterior_page_save unwritten): its write failed (retried), or
/// its record passes EXTERIOR_DISK_FILE_MAX (kept until its page comes back). Both count toward the route's back-pressure.
#define EXTERIOR_UNWRITTEN_FAILED "failed"
#define EXTERIOR_UNWRITTEN_CAPPED "capped"
/// A single cell of a save or restore that takes longer than this (ms) is logged with what it was (the slice cost investigation).
#define EXTERIOR_SLOW_CELL_MS 50
/// A request or a change of the resident pages that took this long (ms) logs what its parts cost (the streaming step budget is 50 ms a step).
#define EXTERIOR_SLOW_STEP_MS 20
/// A step of streaming work this long (ms of tick time) is a stall: the bar of continuous_space.md step 5. A slice that did one unit of work
/// (one page's seam pairs, one cell's glow) and took this long was held up by the machine, not by its work (note_slice(), counted apart); a map
/// load counts its steps this long (map_load.stall_steps).
#define EXTERIOR_STALL_STEP_MS 50
/// Slices of the exterior's rim work or of one page's save or restore run at once after which a tracing line says it spins (a change is a few dozen).
#define EXTERIOR_RIM_SPIN_SLICES 2000
/// A ship's flight plan that has neither arrived nor been given up this long is dropped by the residency sweep (mapping_exterior.dm, Ships).
#define EXTERIOR_FLIGHT_PLAN_TTL (2 MINUTES)
/// Slices of saves and restores kept for the tick-impact distribution (/datum/exterior_route slice_samples).
#define EXTERIOR_SLICE_SAMPLES 2048
/// Cells one slice of a save or a restore handles before the job checks its budget.
#define EXTERIOR_SLICE_CELLS 256
/// The longest one slice of a save or restore runs (ms of the tick): a turf change costs milliseconds, so a slice of changed cells ends early.
#define EXTERIOR_SLICE_MS 2
/// The page generator's version, folded into each page's seed: a change to what generated_cells() makes must bump it.
#define EXTERIOR_GENERATOR_VERSION 1

// What touch_map_edge() (code/domains/world_model/atom/atoms_movable.dm) would do at a perimeter turf (SSmapping.legacy_edge_outcome()).
#define LEGACY_EDGE_NO_TRIGGER "no trigger"
#define LEGACY_EDGE_SEALED "sealed"
#define LEGACY_EDGE_OVERMAP "overmap transit"
#define LEGACY_EDGE_OVERMAP_NO_SECTOR "overmap, no sector"
#define LEGACY_EDGE_RANDOM "random level transit"
#define LEGACY_EDGE_NO_DESTINATION "no destination"

// The physical policy a disagreement of SSmapping.spatial_census() falls under.
/// A level no map fact names (an empty pooled level): the old helpers treat it as an ordinary level.
#define SPATIAL_POLICY_UNIDENTIFIED "unidentified level"
/// HasAbove()/HasBelow()/GetAbove()/GetBelow() and the logical deck links disagree (a bug: both read z_links_up).
#define SPATIAL_POLICY_VERTICAL "vertical link mismatch"
/// The atmos vertical traits (multiz_levels) disagree with the deck links: a link changed after build_multiz_atmos_levels().
#define SPATIAL_POLICY_ATMOS_STALE "atmos vertical traits stale"
/// GetConnectedZlevels() and the frame's deck stack disagree.
#define SPATIAL_POLICY_CONNECTED "connected levels mismatch"
/// A service grouping (get_map_levels(): consoles, sensors, announcements) spans more than one space: a service rule, not physical reach.
#define SPATIAL_POLICY_SERVICE_GROUPING "service grouping spans spaces"
/// One space holds several frames with no authored transform between them: displacement between them is unresolved.
#define SPATIAL_POLICY_SPLIT_FRAMES "space split into frames"
/// An expedition site's deck_levels order or deck_number disagrees with the linked deck order.
#define SPATIAL_POLICY_SITE_DECKS "site deck order mismatch"
/// The old edge moves a body to a randomized place (overmap or level transit) where the edge resolution names no transit link (it names one,
/// SPATIAL_EDGE_TRANSIT, wherever the map keeps that transit on purpose; then old and new agree).
#define SPATIAL_POLICY_LEGACY_TRANSIT "legacy randomized edge transit"
/// A mission site's edge still runs the old randomized transit.
#define SPATIAL_POLICY_MISSION_TRANSIT "mission edge runs legacy transit"
/// A cardinal step crosses to another backing level (a dock seam): reach accepts it as plain adjacency.
#define SPATIAL_POLICY_DOCK_SEAM "dock seam treated as adjacency"
/// A dock seam joins two levels in different spaces.
#define SPATIAL_POLICY_SEAM_SPACES "dock seam across spaces"

// Misc map defines.
#define SUBMAP_MAP_EDGE_PAD 8 // Automatically created submaps are forbidden from being this close to the main map's edge.

#define CELL_ALIVE(VAL) (VAL == cell_live_value)

/// A map key that corresponds to being one exclusively for Space.
#define SPACE_KEY "space"

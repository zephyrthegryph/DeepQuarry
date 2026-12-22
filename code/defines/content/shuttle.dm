// Opt-in RustyDream physical grids for every ship. Both world params are accepted during the
// migration and select the one grid configuration: read SHUTTLE_GRIDS_ENABLED, never a param.
#define SHUTTLE_GRID_PARAMETER "shuttle-grids"
#define MERCHANT_GRID_PARAMETER "merchant-grid"
#define SHUTTLE_GRIDS_ENABLED (world.params[SHUTTLE_GRID_PARAMETER] == "1" || world.params[MERCHANT_GRID_PARAMETER] == "1")
#define SHUTTLE_APPROACH_TIME (5 SECONDS)

// A player-built ship's docking state (/datum/shuttle/constructed::dock_state).
/// Free flight at home (commissioned, or back from a station).
#define CUTTER_FREE "free"
/// On the generic grid route from home to a generated station's berth.
#define CUTTER_DOCKING "docking"
/// Attached to a generated station's berth: an occupant of that station.
#define CUTTER_DOCKED "docked"
/// On the generic grid route from the station's berth back home.
#define CUTTER_UNDOCKING "undocking"
/// One leg of a cutter's route: departure, level crossing and final approach.
#define CUTTER_DOCK_TIME (2 * SHUTTLE_APPROACH_TIME)
/// Approach assists a cutter's leg may take before it is given up.
#define CUTTER_DOCK_RETRIES 3
/// The longest clear approach lane, in tiles, a cutter takes beyond a station's outer port.
#define CUTTER_APPROACH_TILES 8

// Shuttle flags
#define SHUTTLE_FLAGS_NONE    0
#define SHUTTLE_FLAGS_PROCESS 1		// Should be processed by shuttle subsystem
#define SHUTTLE_FLAGS_SUPPLY  2		// This is the supply shuttle.  Why is this a tag?
#define SHUTTLE_FLAGS_ZERO_G  4		// Shuttle has no internal gravity generation
#define SHUTTLE_FLAGS_ALL (~SHUTTLE_FLAGS_NONE)

// shuttle_landmark flags
#define SLANDMARK_FLAG_AUTOSET 1    // If set, will set base area and turf type to same as where it was spawned at
#define SLANDMARK_FLAG_ZERO_G  2    // Zero-G shuttles moved here will lose gravity unless the area has ambient gravity.

// Overmap landable shuttles (/obj/effect/overmap/visitable/ship/landable on a /datum/shuttle/autodock/overmap)
#define SHIP_STATUS_LANDED   1		// Ship is at any other shuttle landmark.
#define SHIP_STATUS_TRANSIT  2		// Ship is at it's shuttle datum's transition shuttle landmark.
#define SHIP_STATUS_OVERMAP  3		// Ship is at its "overmap" shuttle landmark (allowed to move on overmap now)

// Ferry shuttle location constants
#define FERRY_LOCATION_STATION	0
#define FERRY_LOCATION_OFFSITE	1
#define FERRY_GOING_TO_STATION	0
#define FERRY_GOING_TO_OFFSITE	1

#ifndef DEBUG_SHUTTLES
	#define log_shuttle(M)
#else
	#define log_shuttle(M) log_world("[M]")
#endif

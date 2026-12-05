// Cell grids (code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md).
//
// A placement is one number: the column (1..w), the row (1..h, row 1 at the top) and whether the thing lies rotated (its footprint's width and
// height swapped). It is never 0, so null and 0 both read as "not placed".

#define CELL_PACK 64
#define CELL_ROTATED 4096
#define CELL_MAKE(x, y, rot) ((x) + (y) * CELL_PACK + ((rot) ? CELL_ROTATED : 0))
#define CELL_X(c) ((c) % CELL_PACK)
#define CELL_Y(c) (round(((c) % CELL_ROTATED) / CELL_PACK))
#define CELL_ROT(c) ((c) >= CELL_ROTATED)

/// The widest and tallest grid a holder may have: a grid is drawn one cell per screen tile, so it must fit on the screen.
#define CELL_GRID_MAX_W 12
#define CELL_GRID_MAX_H 10

/// The key a holder publishes when a placement in its grid changes without its contents changing (a thing moved or turned in place).
#define CELL_GRID_KEY "cell_grid"

/// The kinds of rectangle cell_grid_rect_image() draws over a fw x fh footprint: a frame's edges round a stored thing, and the placement preview's fill
/// where the held or dragged thing would go (it fits) or would be refused.
#define CELL_GRID_RECT_TOP "top"
#define CELL_GRID_RECT_BOTTOM "bottom"
#define CELL_GRID_RECT_LEFT "left"
#define CELL_GRID_RECT_RIGHT "right"
#define CELL_GRID_RECT_FITS "fits"
#define CELL_GRID_RECT_REFUSED "refused"

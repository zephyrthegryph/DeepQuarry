//! Cell addressing for BYOND's turf grid (`rust_architecture.md` §4.6).
//!
//! A [`CellId`] is BYOND's zero-based turf ref number:
//! `(x - 1) + (y - 1) * max_x + (z - 1) * max_x * max_y`. Grid cells are not
//! entities; everything that lives on the grid (fields, network occupancy)
//! is keyed by `CellId`.
//!
//! - [`GridDims`] is the bounds-checked arithmetic.
//! - [`Dir`] is a BYOND direction value (`NORTH`..`DOWN` bits), which is also
//!   a set of faces: a blocked-face mask is a `Dir`.
//! - [`ChunkedLayer`] stores a per-cell value in 16x16 chunks that are only
//!   allocated once a cell in them holds a non-default value. Chunks are
//!   shared copy-on-write, so cloning a layer (the driver's per-frame
//!   snapshot for worker readers) copies pointers, and every chunk carries a
//!   revision so readers can wake exactly what changed.
//! - [`Grid`] is the one owner of every block layer ([`BlockKind`]: air,
//!   heat, movement, opacity, radiation) plus the z-level links multi-z
//!   steps follow ([`Grid::step`]). Fields read their blocked faces from it
//!   (`FieldKind::BLOCK`); nothing else keeps a mask copy.

/// One of the six grid faces. The discriminant is the bit position of the same
/// direction in BYOND's `NORTH`/`SOUTH`/`EAST`/`WEST`/`UP`/`DOWN` flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Face {
    North = 0,
    South = 1,
    East = 2,
    West = 3,
    Up = 4,
    Down = 5,
}

impl Face {
    /// This face's bit in a BYOND direction flag / [`Dir`].
    #[must_use]
    pub const fn bit(self) -> u8 {
        1 << self as u8
    }

    #[must_use]
    pub const fn opposite(self) -> Face {
        match self {
            Face::North => Face::South,
            Face::South => Face::North,
            Face::East => Face::West,
            Face::West => Face::East,
            Face::Up => Face::Down,
            Face::Down => Face::Up,
        }
    }

    pub const ALL: [Face; 6] = [
        Face::North,
        Face::South,
        Face::East,
        Face::West,
        Face::Up,
        Face::Down,
    ];

    /// The face for a BYOND direction bit position (0..6).
    #[must_use]
    pub const fn from_bit_index(bit: u8) -> Option<Face> {
        match bit {
            0 => Some(Face::North),
            1 => Some(Face::South),
            2 => Some(Face::East),
            3 => Some(Face::West),
            4 => Some(Face::Up),
            5 => Some(Face::Down),
            _ => None,
        }
    }
}

/// World dimensions. Every neighbour lookup is bounds-checked: a cell on the
/// east edge has no east neighbour (it does not wrap to the next row), and a
/// cell on the top row has no north neighbour (it does not step into the next
/// z-level).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridDims {
    max_x: u32,
    max_y: u32,
    max_z: u32,
}

impl GridDims {
    /// `None` if any dimension is zero or the grid does not fit a `u32` index.
    #[must_use]
    pub fn new(max_x: u32, max_y: u32, max_z: u32) -> Option<Self> {
        if max_x == 0 || max_y == 0 || max_z == 0 {
            return None;
        }
        max_x.checked_mul(max_y)?.checked_mul(max_z)?;
        Some(Self {
            max_x,
            max_y,
            max_z,
        })
    }

    /// Dimensions when only the plane size is known. The z range is as deep as
    /// a `u32` index allows, so `Up` is bounded only by the index space.
    #[must_use]
    pub fn planar(max_x: u32, max_y: u32) -> Option<Self> {
        let layer = max_x.checked_mul(max_y)?;
        if layer == 0 {
            return None;
        }
        Self::new(max_x, max_y, u32::MAX / layer)
    }

    #[must_use]
    pub const fn max_x(self) -> u32 {
        self.max_x
    }

    #[must_use]
    pub const fn max_y(self) -> u32 {
        self.max_y
    }

    #[must_use]
    pub const fn max_z(self) -> u32 {
        self.max_z
    }

    /// Index of zero-based (x, y, z), or `None` outside the grid.
    #[must_use]
    pub const fn index(self, x: u32, y: u32, z: u32) -> Option<u32> {
        if x >= self.max_x || y >= self.max_y || z >= self.max_z {
            return None;
        }
        Some(x + y * self.max_x + z * self.layer_len())
    }

    #[must_use]
    pub const fn layer_len(self) -> u32 {
        self.max_x * self.max_y
    }

    /// Zero-based (x, y, z) of an index, or `None` if it is outside the grid.
    #[must_use]
    pub const fn coords(self, index: u32) -> Option<(u32, u32, u32)> {
        let layer = self.layer_len();
        let z = index / layer;
        if z >= self.max_z {
            return None;
        }
        let in_layer = index % layer;
        Some((in_layer % self.max_x, in_layer / self.max_x, z))
    }

    /// The index of the cell across `face`, or `None` at the grid edge.
    #[must_use]
    pub const fn neighbor(self, index: u32, face: Face) -> Option<u32> {
        let Some((x, y, z)) = self.coords(index) else {
            return None;
        };
        match face {
            Face::North if y + 1 < self.max_y => Some(index + self.max_x),
            Face::South if y > 0 => Some(index - self.max_x),
            Face::East if x + 1 < self.max_x => Some(index + 1),
            Face::West if x > 0 => Some(index - 1),
            Face::Up if z + 1 < self.max_z => Some(index + self.layer_len()),
            Face::Down if z > 0 => Some(index - self.layer_len()),
            _ => None,
        }
    }
}

/// Cells per chunk edge.
pub const CHUNK_EDGE: u32 = 16;
/// Cells per chunk.
pub const CHUNK_CELLS: usize = (CHUNK_EDGE * CHUNK_EDGE) as usize;

#[cfg(feature = "serde")]
mod chunk_image;

/// A per-cell value stored in 16x16 chunks. Chunks whose cells all hold
/// `T::default()` are never allocated, so pure space costs one pointer per
/// chunk. Z-levels are allocated on first write, so [`GridDims::planar`]
/// grids are fine.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(bound(serialize = "T: serde::Serialize", deserialize = "T: serde::Deserialize<'de>")))]
pub struct ChunkedLayer<T> {
    dims: GridDims,
    chunks_x: u32,
    chunks_per_z: usize,
    /// `levels[z][chunk]`, shared copy-on-write between clones.
    #[cfg_attr(feature = "serde", serde(with = "chunk_image"))]
    levels: Vec<Vec<Option<std::sync::Arc<[T; CHUNK_CELLS]>>>>,
    /// `revisions[z][chunk]`: the layer revision of the chunk's last change.
    revisions: Vec<Vec<u64>>,
    revision: u64,
}

impl<T: Copy + Default + PartialEq> ChunkedLayer<T> {
    #[must_use]
    pub fn new(dims: GridDims) -> Self {
        let chunks_x = dims.max_x.div_ceil(CHUNK_EDGE);
        let chunks_y = dims.max_y.div_ceil(CHUNK_EDGE);
        Self {
            dims,
            chunks_x,
            chunks_per_z: (chunks_x * chunks_y) as usize,
            levels: Vec::new(),
            revisions: Vec::new(),
            revision: 0,
        }
    }

    /// Bumped by every write that changed a value.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// The layer revision at which the chunk holding `index` last changed
    /// (0: never).
    #[must_use]
    pub fn chunk_revision(&self, index: u32) -> u64 {
        let Some((z, chunk, _)) = self.locate(index) else {
            return 0;
        };
        self.revisions
            .get(z)
            .and_then(|l| l.get(chunk))
            .copied()
            .unwrap_or(0)
    }

    fn touch(&mut self, z: usize, chunk: usize) {
        self.revision += 1;
        if self.revisions.len() <= z {
            self.revisions.resize_with(z + 1, Vec::new);
        }
        let level = &mut self.revisions[z];
        if level.len() < self.chunks_per_z {
            level.resize(self.chunks_per_z, 0);
        }
        level[chunk] = self.revision;
    }

    #[must_use]
    pub const fn dims(&self) -> GridDims {
        self.dims
    }

    /// (z, chunk in level, cell in chunk), or `None` outside the grid.
    fn locate(&self, index: u32) -> Option<(usize, usize, usize)> {
        let (x, y, z) = self.dims.coords(index)?;
        let chunk = (y / CHUNK_EDGE) * self.chunks_x + x / CHUNK_EDGE;
        let cell = (y % CHUNK_EDGE) * CHUNK_EDGE + x % CHUNK_EDGE;
        Some((z as usize, chunk as usize, cell as usize))
    }

    /// The value at `index`; `None` only if `index` is outside the grid.
    #[must_use]
    pub fn get(&self, index: u32) -> Option<T> {
        let (z, chunk, cell) = self.locate(index)?;
        Some(
            self.levels
                .get(z)
                .and_then(|level| level.get(chunk)?.as_ref())
                .map_or_else(T::default, |c| c[cell]),
        )
    }

    /// Writes `value`; returns `false` (and does nothing) outside the grid.
    /// Writing the default into an unallocated chunk allocates nothing.
    pub fn set(&mut self, index: u32, value: T) -> bool {
        let Some((z, chunk, cell)) = self.locate(index) else {
            return false;
        };
        if self.levels.len() <= z {
            if value == T::default() {
                return true;
            }
            self.levels.resize_with(z + 1, Vec::new);
        }
        let level = &mut self.levels[z];
        if level.is_empty() {
            if value == T::default() {
                return true;
            }
            level.resize_with(self.chunks_per_z, || None);
        }
        let changed = match &mut level[chunk] {
            Some(cells) => {
                if cells[cell] == value {
                    false
                } else {
                    std::sync::Arc::make_mut(cells)[cell] = value;
                    true
                }
            }
            slot @ None => {
                if value == T::default() {
                    false
                } else {
                    let mut cells = [T::default(); CHUNK_CELLS];
                    cells[cell] = value;
                    *slot = Some(std::sync::Arc::new(cells));
                    true
                }
            }
        };
        if changed {
            self.touch(z, chunk);
        }
        true
    }

    /// Chunks currently allocated.
    #[must_use]
    pub fn allocated_chunks(&self) -> usize {
        self.levels.iter().flatten().filter(|c| c.is_some()).count()
    }

    /// Frees chunks that have returned to all-default.
    pub fn compact(&mut self) {
        for chunk in self.levels.iter_mut().flatten() {
            if chunk
                .as_ref()
                .is_some_and(|cells| cells.iter().all(|v| *v == T::default()))
            {
                *chunk = None;
            }
        }
    }

    /// Bytes held by allocated chunks, for the allocator-tag report.
    #[must_use]
    pub fn reserved_bytes(&self) -> usize {
        self.allocated_chunks() * size_of::<[T; CHUNK_CELLS]>()
            + self
                .levels
                .iter()
                .map(|l| l.capacity() * size_of::<Option<std::sync::Arc<[T; CHUNK_CELLS]>>>())
                .sum::<usize>()
    }
}

/// A BYOND direction value: `NORTH` 1, `SOUTH` 2, `EAST` 4, `WEST` 8, `UP`
/// 16, `DOWN` 32 (the same bits as [`Face::bit`]). A diagonal is two planar
/// bits; a set of blocked faces is also a `Dir`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Dir(pub u8);

impl Dir {
    pub const NONE: Dir = Dir(0);
    pub const NORTH: Dir = Dir(1);
    pub const SOUTH: Dir = Dir(2);
    pub const EAST: Dir = Dir(4);
    pub const WEST: Dir = Dir(8);
    pub const UP: Dir = Dir(16);
    pub const DOWN: Dir = Dir(32);
    /// Every face.
    pub const ALL: Dir = Dir(0b11_1111);

    #[must_use]
    pub const fn from_face(face: Face) -> Self {
        Dir(face.bit())
    }

    #[must_use]
    pub const fn contains(self, face: Face) -> bool {
        self.0 & face.bit() != 0
    }

    #[must_use]
    pub const fn with(self, face: Face) -> Self {
        Dir(self.0 | face.bit())
    }

    #[must_use]
    pub const fn without(self, face: Face) -> Self {
        Dir(self.0 & !face.bit())
    }

    #[must_use]
    pub const fn union(self, other: Dir) -> Self {
        Dir(self.0 | other.0)
    }

    #[must_use]
    pub const fn intersects(self, other: Dir) -> bool {
        self.0 & other.0 != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// `GLOB.reverse_dir`: every face flipped.
    #[must_use]
    pub const fn reverse(self) -> Self {
        let mut r = 0;
        let mut bit = 0;
        while bit < 6 {
            if self.0 & (1 << bit) != 0 {
                r |= 1 << (bit ^ 1);
            }
            bit += 1;
        }
        Dir(r)
    }

    /// The planar part (`NORTH`/`SOUTH`/`EAST`/`WEST` bits).
    #[must_use]
    pub const fn planar(self) -> Self {
        Dir(self.0 & 0b1111)
    }

    /// Two planar bits set (`NORTHEAST`, ...).
    #[must_use]
    pub const fn is_diagonal(self) -> bool {
        let planar = self.0 & 0b1111;
        planar != 0 && planar & (planar - 1) != 0
    }

    /// The faces this direction names, in [`Face::ALL`] order.
    pub fn faces(self) -> impl Iterator<Item = Face> {
        Face::ALL.into_iter().filter(move |f| self.contains(*f))
    }
}

/// The kinds of blocking a cell face can have; one layer each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BlockKind {
    Air = 0,
    Heat = 1,
    Movement = 2,
    Opacity = 3,
    Radiation = 4,
}

impl BlockKind {
    pub const COUNT: usize = 5;
    pub const ALL: [BlockKind; Self::COUNT] = [
        BlockKind::Air,
        BlockKind::Heat,
        BlockKind::Movement,
        BlockKind::Opacity,
        BlockKind::Radiation,
    ];
}

/// A face can be sealed or paired with exactly one remote face. The two
/// displaced neighbours are sealed as part of the same update. `other_face`
/// is the remote cell's own face that meets this one: the opposite face for
/// an aligned pair, any planar face when the two grids are rotated against
/// each other (a ship's local north on a station's local west).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct PortFace {
    vacuum: bool,
    owner: u32,
    cell: u32,
    face: Face,
    other: Option<u32>,
    other_face: Face,
}

impl PortFace {
    /// A paired face whose peer does not meet it on the opposite face.
    const fn rotated(&self) -> bool {
        self.other.is_some() && self.other_face as u8 != self.face.opposite() as u8
    }
}

/// One end of a field connection: the cell, the face of it that meets the
/// other end, and the generation the caller holds for that end (checked by
/// whoever later validates or removes the connection; the grid only keeps
/// it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Endpoint {
    pub cell: CellId,
    pub face: Face,
    pub generation: u32,
}

/// One face of a connection: `near` paired with `far`, or sealed (exposed to
/// vacuum when the connection is published as exposed) when `far` is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FaceLink {
    pub near: Endpoint,
    pub far: Option<Endpoint>,
}

impl FaceLink {
    /// The aligned form every caller had before rotated docking: the far
    /// end meets `face` on its opposite face, generations unknown (0).
    #[must_use]
    pub const fn aligned(cell: CellId, face: Face, other: Option<CellId>) -> Self {
        let far = match other {
            Some(cell) => Some(Endpoint {
                cell,
                face: face.opposite(),
                generation: 0,
            }),
            None => None,
        };
        Self {
            near: Endpoint {
                cell,
                face,
                generation: 0,
            },
            far,
        }
    }
}

/// An owner's published connection: the links as given, how many of them are
/// paired (the contact span, in faces), whether unpaired faces vent, and the
/// grid revision it was published at. Removing it names that revision, so a
/// connection is removed exactly once ([`Grid::clear_connection`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Connection {
    pub owner: u32,
    pub revision: u64,
    pub span: u32,
    pub exposed: bool,
    pub links: Vec<FaceLink>,
}

/// Why [`Grid::set_connection`] refused a connection (nothing changed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectError {
    /// A vertical face paired with anything but the opposite vertical face
    /// (an `Up` meets only a `Down`), or a planar face paired with a
    /// vertical one: a vertical pair is never rotated.
    VerticalFace,
    /// A cell outside the grid.
    OutsideGrid,
    /// A cell paired with itself.
    SelfLink,
    /// Two links (of this owner or another) claim the same cell face.
    FaceClaimedTwice,
}

/// One vertical link of a level ([`Grid::set_z_link_shifted`]): the
/// zero-based level `Up` or `Down` leads to, and the planar shift of the cell
/// there (the cell over `x, y` is `x + dx, y + dy` on `level`): a deck need
/// not be the next level, and its origin need not coincide with the one
/// below (`doc/rewrite/proposals/continuous_space.md` step 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ZLink {
    pub level: u32,
    pub dx: i32,
    pub dy: i32,
}

impl ZLink {
    /// An unshifted link to `level`.
    #[must_use]
    pub const fn level(level: u32) -> Self {
        Self { level, dx: 0, dy: 0 }
    }

    #[must_use]
    pub const fn shifted(self) -> bool {
        self.dx != 0 || self.dy != 0
    }
}

/// Grid addressing plus one blocked-direction layer per [`BlockKind`].
/// Every neighbour access goes through [`GridDims::neighbor`], so nothing
/// wraps across a row or z-level edge.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Grid {
    dims: GridDims,
    blocks: [ChunkedLayer<Dir>; BlockKind::COUNT],
    /// Per zero-based z: the level `UP`/`DOWN` lead to, and the planar shift
    /// of the cell there, if linked. Empty: every level links to its numeric
    /// neighbours, unshifted.
    z_links: Vec<(Option<ZLink>, Option<ZLink>)>,
    /// How many linked levels have a non-zero shift (0: every vertical
    /// neighbour is the same x, y, so a chunk's vertical neighbour is one
    /// chunk).
    shifted_links: usize,
    links_revision: u64,
    ports: Vec<PortFace>,
    /// Paired port records whose peer meets them on a face other than the
    /// opposite one (0: the fast aligned path everywhere).
    rotated_ports: usize,
    connections: Vec<Connection>,
    pub(crate) port_revision: u64,
}

/// A grid cell: BYOND's zero-based turf index ([`GridDims::index`]).
pub type CellId = u32;

impl Grid {
    #[must_use]
    pub fn new(dims: GridDims) -> Self {
        Self {
            dims,
            blocks: std::array::from_fn(|_| ChunkedLayer::new(dims)),
            z_links: Vec::new(),
            shifted_links: 0,
            links_revision: 0,
            ports: Vec::new(),
            rotated_ports: 0,
            connections: Vec::new(),
            port_revision: 0,
        }
    }

    /// Replace a single owner's planar connections atomically. None seals
    /// the face in transit. An empty slice restores the original topology.
    /// Door masks remain independent of the physical docking connection.
    /// The aligned form: each peer meets its cell on the opposite face.
    pub fn set_ports(&mut self, owner: u32, edges: &[(u32, Face, Option<u32>)]) -> bool {
        self.set_ports_with_exposure(owner, edges, false)
    }

    /// Detached flight faces look into space. The displaced berth faces
    /// stay sealed, and other systems still see no physical neighbour.
    pub fn set_ports_with_exposure(
        &mut self,
        owner: u32,
        edges: &[(u32, Face, Option<u32>)],
        exposed: bool,
    ) -> bool {
        let links: Vec<FaceLink> = edges
            .iter()
            .map(|&(cell, face, other)| FaceLink::aligned(cell, face, other))
            .collect();
        self.set_connection(owner, &links, exposed).is_ok()
    }

    /// Replace `owner`'s connection atomically with `links`, each naming both
    /// endpoint cells and both faces. A paired face leads to its far cell, and
    /// the far cell's own face leads back; the cells the two faces used to
    /// reach (the displaced backing neighbours) are sealed on the faces that
    /// met them. An unpaired face is sealed, or vents to vacuum when
    /// `exposed`. A link whose far end is the plain neighbour across an
    /// aligned face changes nothing (the home berth reuses its own edges).
    /// An empty slice removes the owner's connection. Returns the revision
    /// the connection was published at.
    ///
    /// A vertical link (`Up` paired with the far cell's `Down`, or the
    /// reverse) joins two cells one deck apart that the level-wide z links
    /// cannot (two pages of one backing level, or pages whose slots sit at
    /// different shifts: `doc/rewrite/proposals/continuous_space.md` step 4).
    /// Its displaced neighbours are the cells the z links gave each face at
    /// publication ([`Grid::base_neighbor`]), sealed as a planar link's are;
    /// a publisher whose z links change publishes again.
    ///
    /// # Errors
    /// [`ConnectError`] when a vertical face is paired with anything but the
    /// opposite vertical face, a link is outside the grid, paired with
    /// itself, or claims a face another link already holds; nothing changes.
    pub fn set_connection(
        &mut self,
        owner: u32,
        links: &[FaceLink],
        exposed: bool,
    ) -> Result<u64, ConnectError> {
        let mut next: Vec<_> = self
            .ports
            .iter()
            .copied()
            .filter(|p| p.owner != owner)
            .collect();
        let mut span = 0u32;
        for link in links {
            let FaceLink { near, far } = *link;
            let (cell, face) = (near.cell, near.face);
            if !Self::faces_meet(face, far.map(|f| f.face)) {
                return Err(ConnectError::VerticalFace);
            }
            if self.dims.coords(cell).is_none()
                || far.is_some_and(|f| self.dims.coords(f.cell).is_none())
            {
                return Err(ConnectError::OutsideGrid);
            }
            let old = self.base_neighbor(cell, face);
            if let Some(f) = far {
                if f.cell == cell {
                    return Err(ConnectError::SelfLink);
                }
                if Some(f.cell) == old && f.face == face.opposite() {
                    // The plain neighbour changes nothing, unless another
                    // link already redirected or sealed one of these faces:
                    // then the two claims disagree about what meets here.
                    if next.iter().any(|p| {
                        (p.cell, p.face as u8) == (cell, face as u8)
                            || (p.cell, p.face as u8) == (f.cell, f.face as u8)
                    }) {
                        return Err(ConnectError::FaceClaimedTwice);
                    }
                    continue;
                }
                span += 1;
            }
            next.push(PortFace {
                owner,
                cell,
                face,
                other: far.map(|f| f.cell),
                other_face: far.map_or(face.opposite(), |f| f.face),
                vacuum: exposed && far.is_none(),
            });
            if let Some(prev) = old {
                next.push(PortFace {
                    owner,
                    cell: prev,
                    vacuum: false,
                    face: face.opposite(),
                    other: None,
                    other_face: face,
                });
            }
            if let Some(f) = far {
                next.push(PortFace {
                    owner,
                    cell: f.cell,
                    vacuum: false,
                    face: f.face,
                    other: Some(cell),
                    other_face: face,
                });
                if let Some(prev) = self.base_neighbor(f.cell, f.face) {
                    next.push(PortFace {
                        owner,
                        cell: prev,
                        vacuum: false,
                        face: f.face.opposite(),
                        other: None,
                        other_face: f.face,
                    });
                }
            }
        }
        next.sort_unstable_by_key(|p| (p.cell, p.face as u8));
        if next
            .windows(2)
            .any(|p| p[0].cell == p[1].cell && p[0].face == p[1].face)
        {
            return Err(ConnectError::FaceClaimedTwice);
        }
        self.rotated_ports = next.iter().filter(|p| p.rotated()).count();
        self.ports = next;
        self.port_revision += 1;
        self.links_revision += 1;
        self.connections.retain(|c| c.owner != owner);
        if !links.is_empty() {
            self.connections.push(Connection {
                owner,
                revision: self.port_revision,
                span,
                exposed,
                links: links.to_vec(),
            });
        }
        Ok(self.port_revision)
    }

    /// [`Grid::set_connection`] that yields to the other owners: every link
    /// that would claim a face (its own, its peer's or a displaced
    /// neighbour's) another owner's connection already holds is left out,
    /// and the rest is published as one atomic replacement of `owner`'s
    /// connection. Returns the revision and the indices (into `links`) of the
    /// links left out, in order. The other owners' connections are untouched,
    /// so a ship's dock keeps every face it holds; publishing the same links
    /// again once that owner is gone takes the faces back.
    ///
    /// # Errors
    /// [`ConnectError`] for a link that is malformed on its own (vertical,
    /// outside the grid, paired with itself) or two of `owner`'s own links
    /// claiming one face; nothing changes.
    pub fn set_connection_yielding(
        &mut self,
        owner: u32,
        links: &[FaceLink],
        exposed: bool,
    ) -> Result<(u64, Vec<usize>), ConnectError> {
        let held: Vec<(u32, u8)> = {
            let mut v: Vec<(u32, u8)> = self
                .ports
                .iter()
                .filter(|p| p.owner != owner)
                .map(|p| (p.cell, p.face as u8))
                .collect();
            v.sort_unstable();
            v
        };
        if held.is_empty() {
            return self.set_connection(owner, links, exposed).map(|r| (r, Vec::new()));
        }
        let taken = |cell: u32, face: Face| held.binary_search(&(cell, face as u8)).is_ok();
        let mut kept = Vec::with_capacity(links.len());
        let mut refused = Vec::new();
        for (i, link) in links.iter().enumerate() {
            let FaceLink { near, far } = *link;
            let mut claims = vec![(near.cell, near.face)];
            if let Some(prev) = self.base_neighbor(near.cell, near.face) {
                claims.push((prev, near.face.opposite()));
            }
            if let Some(f) = far {
                claims.push((f.cell, f.face));
                if let Some(prev) = self.base_neighbor(f.cell, f.face) {
                    claims.push((prev, f.face.opposite()));
                }
            }
            if claims.iter().any(|&(c, f)| taken(c, f)) {
                refused.push(i);
            } else {
                kept.push(*link);
            }
        }
        let revision = self.set_connection(owner, &kept, exposed)?;
        Ok((revision, refused))
    }

    /// Whether a planar face `a` and an optional far face `b` may meet in a
    /// connection: planar with planar (any rotation), a vertical face only
    /// with the opposite vertical face, or unpaired.
    const fn faces_meet(a: Face, b: Option<Face>) -> bool {
        match b {
            None => true,
            Some(b) if matches!(a, Face::Up | Face::Down) || matches!(b, Face::Up | Face::Down) => {
                b as u8 == a.opposite() as u8
            }
            Some(_) => true,
        }
    }

    /// Whether any published connection seals or pairs a planar face of a
    /// cell in the square of radius `r` about `center` on its level: whether
    /// a walk of that square must read its cells through [`Grid::link`] (a
    /// seam window, [`crate::propagate::window`]) rather than as plain
    /// coordinates. Vertical connections (a page over a page on one backing
    /// level) do not count: every walk that asks is planar. One binary
    /// search a row (and a skip over the row's vertical records); `false` at
    /// once with no connection anywhere.
    #[must_use]
    pub fn has_ports_near(&self, center: CellId, r: u32) -> bool {
        if self.ports.is_empty() {
            return false;
        }
        let Some((cx, cy, z)) = self.dims.coords(center) else {
            return false;
        };
        let (r, mx, my) = (i64::from(r), i64::from(self.dims.max_x()), i64::from(self.dims.max_y()));
        let (x0, x1) = ((i64::from(cx) - r).max(0), (i64::from(cx) + r).min(mx - 1));
        let (y0, y1) = ((i64::from(cy) - r).max(0), (i64::from(cy) + r).min(my - 1));
        let base = i64::from(z) * i64::from(self.dims.layer_len());
        let (first, last) = (self.ports[0].cell, self.ports[self.ports.len() - 1].cell);
        for y in y0..=y1 {
            let lo = (base + y * mx + x0) as u32;
            let hi = (base + y * mx + x1) as u32;
            if hi < first || lo > last {
                continue;
            }
            let mut i = self.ports.partition_point(|p| p.cell < lo);
            while i < self.ports.len() && self.ports[i].cell <= hi {
                if !matches!(self.ports[i].face, Face::Up | Face::Down) {
                    return true;
                }
                i += 1;
            }
        }
        false
    }

    /// Removes `owner`'s connection if it is still the one published at
    /// `revision`: the second removal of the same connection (an undock after
    /// an abort, a deletion after an undock) finds nothing and changes
    /// nothing. Returns whether this call removed it.
    pub fn clear_connection(&mut self, owner: u32, revision: u64) -> bool {
        if !self
            .connections
            .iter()
            .any(|c| c.owner == owner && c.revision == revision)
        {
            return false;
        }
        self.set_connection(owner, &[], false).is_ok()
    }

    /// Every face `owner`'s connection seals or pairs, as (cell, face): the
    /// ownership boundary in stored coordinates, both sides of each face
    /// (the near and far cells and the displaced backing cells).
    #[must_use]
    pub fn connection_faces(&self, owner: u32) -> Vec<(CellId, Face)> {
        self.ports
            .iter()
            .filter(|p| p.owner == owner)
            .map(|p| (p.cell, p.face))
            .collect()
    }

    /// `owner`'s published connection, if any.
    #[must_use]
    pub fn connection(&self, owner: u32) -> Option<&Connection> {
        self.connections.iter().find(|c| c.owner == owner)
    }

    /// Puts back a connection exactly as [`Grid::connection`] returned it,
    /// keeping the revision it was published at: a dock transaction rolled
    /// back after a service failed leaves the caller holding that revision,
    /// and [`Grid::clear_connection`] must still remove it with it.
    ///
    /// # Errors
    /// [`ConnectError`] as [`Grid::set_connection`] (nothing changes).
    pub fn restore_connection(&mut self, previous: &Connection) -> Result<(), ConnectError> {
        self.set_connection(previous.owner, &previous.links, previous.exposed)?;
        if let Some(c) = self.connections.iter_mut().find(|c| c.owner == previous.owner) {
            c.revision = previous.revision;
        }
        Ok(())
    }

    /// Every published connection (any owner): a utility change on a cell
    /// finds the docked links that touch it here.
    #[must_use]
    pub fn connections(&self) -> &[Connection] {
        &self.connections
    }

    pub(crate) fn vacuum_faces(&self) -> impl Iterator<Item = (u32, Face)> + '_ {
        self.ports
            .iter()
            .filter(|p| p.vacuum)
            .map(|p| (p.cell, p.face))
    }

    pub(crate) fn port_faces(&self) -> impl Iterator<Item = (u32, Face, Option<u32>)> + '_ {
        self.ports.iter().map(|p| (p.cell, p.face, p.other))
    }

    /// Each paired face once, as (owning cell, its face, peer): an aligned
    /// pair is owned by its east, north or lower side (the field's positive
    /// faces: a vertical pair by the cell whose `Up` it is), a rotated pair
    /// by the side whose (cell, face) sorts first.
    pub(crate) fn owned_links(&self) -> impl Iterator<Item = (u32, Face, u32)> + '_ {
        self.ports.iter().filter_map(|p| {
            let peer = p.other?;
            let owns = if p.rotated() {
                Self::owns_rotated(p.cell, p.face, peer, p.other_face)
            } else {
                matches!(p.face, Face::East | Face::North | Face::Up)
            };
            owns.then_some((p.cell, p.face, peer))
        })
    }

    /// Which side of a rotated pair owns its edge in a field step.
    #[must_use]
    pub const fn owns_rotated(cell: u32, face: Face, peer: u32, peer_face: Face) -> bool {
        cell < peer || (cell == peer && (face as u8) < (peer_face as u8))
    }

    /// Whether any paired face meets a face other than its opposite.
    #[must_use]
    pub const fn has_rotated_links(&self) -> bool {
        self.rotated_ports > 0
    }

    fn port(&self, index: u32, face: Face) -> Option<&PortFace> {
        if self.ports.is_empty()
            || index < self.ports[0].cell
            || index > self.ports[self.ports.len() - 1].cell
        {
            return None;
        }
        self.ports
            .binary_search_by_key(&(index, face as u8), |p| (p.cell, p.face as u8))
            .ok()
            .map(|i| &self.ports[i])
    }

    /// A rotated pair on `face` of `index`: the peer and the peer's face.
    #[must_use]
    pub fn rotated_link(&self, index: u32, face: Face) -> Option<(u32, Face)> {
        if self.rotated_ports == 0 {
            return None;
        }
        let p = self.port(index, face)?;
        if p.rotated() {
            Some((p.other?, p.other_face))
        } else {
            None
        }
    }

    /// The neighbour across `face` and the neighbour's own face that meets
    /// it: the opposite face, except across a rotated connection.
    #[must_use]
    pub fn link(&self, index: u32, face: Face) -> Option<(u32, Face)> {
        if let Some(p) = self.port(index, face) {
            return p.other.map(|o| (o, p.other_face));
        }
        self.neighbor(index, face).map(|n| (n, face.opposite()))
    }

    /// Links zero-based level `z` to the levels `UP` and `DOWN` reach (a
    /// station deck above another need not be `z + 1`), unshifted. Once any
    /// link is set, an unlinked vertical step leads nowhere.
    pub fn set_z_link(&mut self, z: u32, up: Option<u32>, down: Option<u32>) {
        self.set_z_link_shifted(z, up.map(ZLink::level), down.map(ZLink::level));
    }

    /// [`Grid::set_z_link`] with each link's planar shift: the cell over
    /// `x, y` of level `z` is `x + up.dx, y + up.dy` on `up.level` (and
    /// likewise down), so a deck whose origin is not the one below it still
    /// meets it cell for cell.
    pub fn set_z_link_shifted(&mut self, z: u32, up: Option<ZLink>, down: Option<ZLink>) {
        let z = z as usize;
        if self.z_links.len() <= z {
            self.z_links.resize(z + 1, (None, None));
        }
        if self.z_links[z] != (up, down) {
            let shifted = |l: (Option<ZLink>, Option<ZLink>)| {
                usize::from(l.0.is_some_and(ZLink::shifted) || l.1.is_some_and(ZLink::shifted))
            };
            self.shifted_links = self.shifted_links - shifted(self.z_links[z]) + shifted((up, down));
            self.z_links[z] = (up, down);
            self.links_revision += 1;
        }
    }

    /// Whether any vertical link shifts its cells (then a chunk's vertical
    /// neighbours may be up to four chunks: [`Grid::neighbor`] of each of
    /// its corners).
    #[must_use]
    pub const fn has_shifted_links(&self) -> bool {
        self.shifted_links > 0
    }

    /// The cell `link` leads to from `x, y`: shifted, `None` off the grid.
    fn across(&self, x: u32, y: u32, link: ZLink) -> Option<u32> {
        let x = u32::try_from(i64::from(x) + i64::from(link.dx)).ok()?;
        let y = u32::try_from(i64::from(y) + i64::from(link.dy)).ok()?;
        self.dims.index(x, y, link.level)
    }

    /// The cell one step from `cell` in `dir`: planar bits move within the
    /// level (a diagonal moves on both axes), `UP`/`DOWN` follow the z links.
    /// `None` off the grid or across an unlinked level.
    #[must_use]
    pub fn step(&self, cell: CellId, dir: Dir) -> Option<CellId> {
        let mut at = cell;
        for face in dir.planar().faces() {
            at = self.neighbor(at, face)?;
        }
        for face in [Face::Up, Face::Down] {
            if dir.contains(face) {
                at = self.neighbor(at, face)?;
            }
        }
        Some(at)
    }

    /// The neighbour across `face` as the plane and the z links give it,
    /// ignoring every published connection: what a connection's face
    /// displaces (and seals) when it is published.
    #[must_use]
    pub fn base_neighbor(&self, index: u32, face: Face) -> Option<u32> {
        if !matches!(face, Face::Up | Face::Down) || self.z_links.is_empty() {
            return self.dims.neighbor(index, face);
        }
        let (x, y, z) = self.dims.coords(index)?;
        let link = self
            .z_links
            .get(z as usize)
            .copied()
            .unwrap_or((None, None));
        let target = if face == Face::Up { link.0 } else { link.1 }?;
        self.across(x, y, target)
    }

    #[must_use]
    pub const fn dims(&self) -> GridDims {
        self.dims
    }

    /// The neighbour across `face`, following [`Grid::set_z_link`] for
    /// `Up`/`Down` (`None` off the grid, or across an unlinked level once
    /// any link is set -- the same rule [`Grid::step`] follows). Every
    /// field's own edge traversal goes through this (not
    /// [`GridDims::neighbor`] directly), so a field with cells on more than
    /// one z-level respects the map's z-links automatically.
    ///
    /// A published connection's face is read first, vertical faces included:
    /// a cell whose `Up` is paired with a cell one deck over (two pages on one
    /// backing level) leads there whatever its level's z link says.
    #[must_use]
    pub fn neighbor(&self, index: u32, face: Face) -> Option<u32> {
        if let Some(p) = self.port(index, face) {
            return p.other;
        }
        self.base_neighbor(index, face)
    }

    #[must_use]
    pub fn layer(&self, kind: BlockKind) -> &ChunkedLayer<Dir> {
        &self.blocks[kind as usize]
    }

    /// Faces of `index` blocked for `kind` (none outside the grid).
    #[must_use]
    pub fn blocked(&self, kind: BlockKind, index: u32) -> Dir {
        self.layer(kind).get(index).unwrap_or_default()
    }

    /// The layer revision at which `index`'s chunk last changed for `kind`
    /// (a field wakes the chunks whose revision moved).
    #[must_use]
    pub fn blocked_revision(&self, kind: BlockKind, index: u32) -> u64 {
        self.layer(kind).chunk_revision(index)
    }

    /// Bumped by any change to any block layer.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.blocks.iter().map(ChunkedLayer::revision).sum::<u64>() + self.links_revision
    }

    /// Returns `false` outside the grid.
    pub fn set_blocked(&mut self, kind: BlockKind, index: u32, mask: Dir) -> bool {
        self.blocks[kind as usize].set(index, Dir(mask.0 & Dir::ALL.0))
    }

    /// The neighbour across `face` (following the z links, as
    /// [`Grid::neighbor`]) if it exists and neither side blocks the shared
    /// face for `kind`. Across a rotated connection the far side's mask is
    /// read on its own face ([`Grid::link`]), not on the opposite one.
    #[must_use]
    pub fn open_neighbor(&self, kind: BlockKind, index: u32, face: Face) -> Option<u32> {
        let (other, back) = self.link(index, face)?;
        let layer = self.layer(kind);
        let here = layer.get(index).unwrap_or_default();
        let there = layer.get(other).unwrap_or_default();
        (!here.contains(face) && !there.contains(back)).then_some(other)
    }

    /// Open neighbours of `index` for `kind`.
    pub fn open_neighbors(
        &self,
        kind: BlockKind,
        index: u32,
    ) -> impl Iterator<Item = (Face, u32)> + '_ {
        Face::ALL
            .into_iter()
            .filter_map(move |face| self.open_neighbor(kind, index, face).map(|n| (face, n)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn dims() -> GridDims {
        GridDims::new(4, 3, 2).unwrap()
    }

    fn index(x: u32, y: u32, z: u32) -> u32 {
        x + y * 4 + z * 12
    }

    #[test]
    fn dir_math_matches_byond() {
        assert_eq!(
            Dir::NORTH.union(Dir::EAST).reverse(),
            Dir::SOUTH.union(Dir::WEST)
        );
        assert_eq!(Dir::UP.reverse(), Dir::DOWN);
        assert!(Dir::NORTH.union(Dir::EAST).is_diagonal());
        assert!(!Dir::NORTH.is_diagonal());
        assert_eq!(Dir::from_face(Face::West), Dir::WEST);
    }

    #[test]
    fn step_moves_diagonally_and_follows_z_links() {
        let mut grid = Grid::new(GridDims::new(4, 4, 3).unwrap());
        let dims = grid.dims();
        let at = dims.index(1, 1, 0).unwrap();
        assert_eq!(
            grid.step(at, Dir::NORTH.union(Dir::EAST)),
            dims.index(2, 2, 0)
        );
        assert_eq!(
            grid.step(at, Dir::UP),
            dims.index(1, 1, 1),
            "no links: numeric neighbour"
        );
        grid.set_z_link(0, Some(2), None);
        assert_eq!(
            grid.step(at, Dir::UP),
            dims.index(1, 1, 2),
            "follows the link"
        );
        assert_eq!(grid.step(at, Dir::DOWN), None, "unlinked");
        assert!(!grid.has_shifted_links());
        grid.set_z_link_shifted(0, Some(ZLink { level: 2, dx: 2, dy: -1 }), None);
        grid.set_z_link_shifted(2, None, Some(ZLink { level: 0, dx: -2, dy: 1 }));
        assert!(grid.has_shifted_links());
        let shifted = dims.index(3, 0, 2);
        assert_eq!(grid.step(at, Dir::UP), shifted, "a shifted link lands on the shifted cell");
        assert_eq!(grid.neighbor(shifted.unwrap(), Face::Down), Some(at), "and back down");
        assert_eq!(
            grid.step(dims.index(3, 1, 0).unwrap(), Dir::UP),
            None,
            "a shift past the grid's edge leads nowhere"
        );
        grid.set_z_link(0, Some(2), None);
        grid.set_z_link(2, None, None);
        assert!(!grid.has_shifted_links(), "unshifting counts back down");
        let before = grid.revision();
        grid.set_blocked(BlockKind::Air, at, Dir::ALL);
        assert!(grid.revision() > before);
        assert!(grid.blocked_revision(BlockKind::Air, at) > 0);
        let snapshot = grid.clone();
        assert_eq!(
            snapshot.blocked(BlockKind::Air, at),
            Dir::ALL,
            "clones share chunks"
        );
    }

    #[test]
    fn rejects_empty_and_overflowing_grids() {
        assert!(GridDims::new(0, 3, 1).is_none());
        assert!(GridDims::new(u32::MAX, 2, 1).is_none());
        assert!(GridDims::planar(0, 5).is_none());
    }

    #[test]
    fn interior_cell_has_all_six_neighbours() {
        let dims = GridDims::new(4, 3, 3).unwrap();
        let centre = 1 + 4 + 12;
        let found = Face::ALL.map(|face| dims.neighbor(centre, face));
        assert_eq!(
            found,
            [
                Some(centre + 4),
                Some(centre - 4),
                Some(centre + 1),
                Some(centre - 1),
                Some(centre + 12),
                Some(centre - 12),
            ]
        );
    }

    /// Regression for B1: heat conducted from the east edge into the next row's
    /// west edge, and from the top row into the next z-level.
    #[test]
    fn edges_do_not_wrap() {
        let d = dims();
        for z in 0..2 {
            for y in 0..3 {
                assert_eq!(d.neighbor(index(3, y, z), Face::East), None);
                assert_eq!(d.neighbor(index(0, y, z), Face::West), None);
            }
            for x in 0..4 {
                assert_eq!(d.neighbor(index(x, 2, z), Face::North), None);
                assert_eq!(d.neighbor(index(x, 0, z), Face::South), None);
            }
        }
        assert_eq!(d.neighbor(index(1, 1, 1), Face::Up), None);
        assert_eq!(d.neighbor(index(1, 1, 0), Face::Down), None);
        assert_eq!(d.neighbor(24, Face::West), None, "index outside the grid");
    }

    #[test]
    fn neighbour_relation_is_symmetric() {
        let d = dims();
        let opposite = |face| match face {
            Face::North => Face::South,
            Face::South => Face::North,
            Face::East => Face::West,
            Face::West => Face::East,
            Face::Up => Face::Down,
            Face::Down => Face::Up,
        };
        for cell in 0..24 {
            for face in Face::ALL {
                if let Some(other) = d.neighbor(cell, face) {
                    assert_eq!(d.neighbor(other, opposite(face)), Some(cell));
                }
            }
        }
    }

    #[test]
    fn planar_dims_bound_the_plane() {
        let d = GridDims::planar(255, 255).unwrap();
        assert_eq!(d.neighbor(254, Face::East), None);
        assert_eq!(d.neighbor(254, Face::Up), Some(254 + 255 * 255));
        assert_eq!(d.neighbor(0, Face::Down), None);
    }

    #[test]
    fn layer_allocates_only_touched_chunks() {
        let dims = GridDims::new(40, 40, 3).unwrap();
        let mut layer = ChunkedLayer::<u8>::new(dims);
        assert!(layer.set(0, 0));
        assert_eq!(layer.allocated_chunks(), 0);
        assert!(layer.set(dims.index(39, 39, 2).unwrap(), 7));
        assert_eq!(layer.allocated_chunks(), 1);
        assert_eq!(layer.get(dims.index(39, 39, 2).unwrap()), Some(7));
        assert_eq!(layer.get(dims.index(38, 39, 2).unwrap()), Some(0));
        assert!(!layer.set(40 * 40 * 3, 1));
        assert_eq!(layer.get(40 * 40 * 3), None);
        layer.set(dims.index(39, 39, 2).unwrap(), 0);
        layer.compact();
        assert_eq!(layer.allocated_chunks(), 0);
    }

    #[test]
    fn blocked_faces_close_both_sides() {
        let d = dims();
        let mut grid = Grid::new(d);
        let a = index(1, 1, 0);
        let east = index(2, 1, 0);
        assert_eq!(
            grid.open_neighbor(BlockKind::Air, a, Face::East),
            Some(east)
        );
        grid.set_blocked(BlockKind::Air, east, Dir::NONE.with(Face::West));
        assert_eq!(grid.open_neighbor(BlockKind::Air, a, Face::East), None);
        assert_eq!(grid.open_neighbor(BlockKind::Air, east, Face::West), None);
        assert_eq!(
            grid.open_neighbor(BlockKind::Heat, a, Face::East),
            Some(east)
        );
        assert_eq!(grid.open_neighbors(BlockKind::Air, a).count(), 4);
    }

    /// B1 again, through `Grid`: an unblocked edge cell still has no
    /// neighbour across the edge for any block kind.
    #[test]
    fn grid_edges_do_not_wrap() {
        let grid = Grid::new(dims());
        for kind in BlockKind::ALL {
            assert_eq!(grid.open_neighbor(kind, index(3, 0, 0), Face::East), None);
            assert_eq!(grid.open_neighbor(kind, index(0, 1, 0), Face::West), None);
            assert_eq!(grid.open_neighbor(kind, index(0, 2, 0), Face::North), None);
            assert_eq!(grid.open_neighbor(kind, index(0, 2, 1), Face::Up), None);
        }
    }

    fn end(cell: u32, face: Face) -> Endpoint {
        Endpoint {
            cell,
            face,
            generation: 3,
        }
    }

    /// A ship's local north meets a station's local west: each side leads to
    /// the other through its own face, the displaced backing neighbours are
    /// sealed, and the far mask is read on the far face.
    #[test]
    fn a_rotated_connection_pairs_both_faces_and_seals_the_displaced_cells() {
        let d = GridDims::new(16, 16, 1).unwrap();
        let mut grid = Grid::new(d);
        let ship = d.index(2, 2, 0).unwrap();
        let station = d.index(10, 9, 0).unwrap();
        let link = FaceLink {
            near: end(ship, Face::North),
            far: Some(end(station, Face::West)),
        };
        let rev = grid.set_connection(4, &[link], false).unwrap();
        assert!(grid.has_rotated_links());
        assert_eq!(grid.link(ship, Face::North), Some((station, Face::West)));
        assert_eq!(grid.link(station, Face::West), Some((ship, Face::North)));
        assert_eq!(grid.rotated_link(station, Face::West), Some((ship, Face::North)));
        let ship_backing = d.neighbor(ship, Face::North).unwrap();
        let station_backing = d.neighbor(station, Face::West).unwrap();
        assert_eq!(grid.neighbor(ship_backing, Face::South), None);
        assert_eq!(grid.neighbor(station_backing, Face::East), None);
        // Exactly one side owns the pair.
        let owned: Vec<_> = grid.owned_links().collect();
        assert_eq!(owned.len(), 1);
        assert_eq!(owned[0], (ship, Face::North, station));
        // Both local masks: the far West face closes it, its South does not.
        assert_eq!(grid.open_neighbor(BlockKind::Air, ship, Face::North), Some(station));
        grid.set_blocked(BlockKind::Air, station, Dir::SOUTH);
        assert_eq!(grid.open_neighbor(BlockKind::Air, ship, Face::North), Some(station));
        grid.set_blocked(BlockKind::Air, station, Dir::WEST);
        assert_eq!(grid.open_neighbor(BlockKind::Air, ship, Face::North), None);
        assert_eq!(grid.open_neighbor(BlockKind::Air, station, Face::West), None);
        let c = grid.connection(4).unwrap();
        assert_eq!((c.revision, c.span, c.links.len()), (rev, 1, 1));
        assert_eq!(c.links[0].far.unwrap().generation, 3);
        // Removed exactly once: a stale or repeated removal changes nothing.
        assert!(!grid.clear_connection(4, rev + 1));
        assert!(grid.clear_connection(4, rev));
        assert!(!grid.clear_connection(4, rev));
        assert!(!grid.has_rotated_links());
        assert_eq!(grid.link(ship, Face::North), Some((ship_backing, Face::South)));
        assert_eq!(grid.neighbor(station_backing, Face::East), Some(station));
    }

    /// The aligned form is the old one: the same neighbours, no rotated pair.
    #[test]
    fn the_aligned_form_keeps_the_old_topology() {
        let d = GridDims::new(16, 16, 1).unwrap();
        let hatch = d.index(2, 2, 0).unwrap();
        let dock = d.index(12, 12, 0).unwrap();
        let mut old = Grid::new(d);
        assert!(old.set_ports(7, &[(hatch, Face::North, Some(dock))]));
        let mut new = Grid::new(d);
        let mut link = FaceLink::aligned(hatch, Face::North, Some(dock));
        link.far.as_mut().unwrap().generation = 5;
        new.set_connection(7, &[link], false).unwrap();
        assert!(!new.has_rotated_links());
        for cell in 0..d.layer_len() {
            for face in Face::ALL {
                assert_eq!(old.link(cell, face), new.link(cell, face));
            }
        }
        // The home berth (far end is the plain neighbour) changes nothing.
        let mut home = Grid::new(d);
        let natural = d.neighbor(hatch, Face::North);
        home.set_ports(7, &[(hatch, Face::North, natural)]);
        assert_eq!(home.ports.len(), 0);
    }

    #[test]
    fn a_bad_connection_changes_nothing() {
        let d = GridDims::new(8, 8, 2).unwrap();
        let mut grid = Grid::new(d);
        let a = d.index(2, 2, 0).unwrap();
        let b = d.index(5, 5, 0).unwrap();
        let ok = FaceLink {
            near: end(a, Face::East),
            far: Some(end(b, Face::South)),
        };
        let rev = grid.set_connection(1, &[ok], false).unwrap();
        let up_to_side = FaceLink {
            near: end(a, Face::Up),
            far: Some(end(b, Face::South)),
        };
        assert_eq!(grid.set_connection(1, &[up_to_side], false), Err(ConnectError::VerticalFace));
        let up_to_up = FaceLink {
            near: end(a, Face::Up),
            far: Some(end(b, Face::Up)),
        };
        assert_eq!(grid.set_connection(1, &[up_to_up], false), Err(ConnectError::VerticalFace));
        let side_to_down = FaceLink {
            near: end(a, Face::East),
            far: Some(end(b, Face::Down)),
        };
        assert_eq!(grid.set_connection(1, &[side_to_down], false), Err(ConnectError::VerticalFace));
        let selfie = FaceLink {
            near: end(a, Face::East),
            far: Some(end(a, Face::West)),
        };
        assert_eq!(grid.set_connection(1, &[selfie], false), Err(ConnectError::SelfLink));
        // Another owner claiming the same far face is refused.
        let clash = FaceLink {
            near: end(d.index(0, 7, 0).unwrap(), Face::East),
            far: Some(end(b, Face::South)),
        };
        assert_eq!(grid.set_connection(2, &[clash], false), Err(ConnectError::FaceClaimedTwice));
        assert_eq!(grid.connection(1).unwrap().revision, rev);
        assert!(grid.connection(2).is_none());
        assert_eq!(grid.link(a, Face::East), Some((b, Face::South)));
    }

    /// A vertical link on one level (`continuous_space.md` step 4: two decks' pages on one backing level): the lower page's cell leads `Up` to
    /// the upper page's cell on the same level and back `Down`, read before the z links by `neighbor()`, `link()` and `step()`; every other cell
    /// of the level keeps its z link (here: unlinked, nothing), so the level is not linked to itself; the cells the z links gave each face are
    /// sealed; the planar seam test (`has_ports_near`) does not see it; removing it restores the z links.
    #[test]
    fn a_vertical_link_on_one_level_pairs_two_cells_and_nothing_else() {
        let d = GridDims::new(8, 8, 3).unwrap();
        let mut grid = Grid::new(d);
        // Level 1 (zero-based) is linked up to level 2 level-wide; level 0 is unlinked.
        grid.set_z_link(0, None, None);
        grid.set_z_link(1, Some(2), None);
        grid.set_z_link(2, None, Some(1));
        let low = d.index(1, 1, 1).unwrap();
        let high = d.index(5, 1, 1).unwrap(); // the same level, another slot
        let other = d.index(2, 1, 1).unwrap();
        let above_low = d.index(1, 1, 2).unwrap();
        let link = FaceLink { near: end(low, Face::Up), far: Some(end(high, Face::Down)) };
        let rev = grid.set_connection(9, &[link], false).unwrap();
        assert_eq!(grid.link(low, Face::Up), Some((high, Face::Down)), "up from the lower page is the upper page's cell");
        assert_eq!(grid.link(high, Face::Down), Some((low, Face::Up)), "and back down");
        assert_eq!(grid.step(low, Dir::UP), Some(high));
        assert_eq!(grid.step(high, Dir::DOWN), Some(low));
        assert_eq!(grid.neighbor(other, Face::Up), Some(d.index(2, 1, 2).unwrap()), "another cell keeps its level's z link");
        assert_eq!(grid.neighbor(other, Face::Down), None, "and nothing below: the level is not linked to itself");
        assert_eq!(grid.neighbor(high, Face::Up), Some(d.index(5, 1, 2).unwrap()), "the upper cell's own up is its z link");
        assert_eq!(grid.neighbor(above_low, Face::Down), None, "the cell the z link put over the lower cell is sealed from it");
        assert_eq!(grid.base_neighbor(low, Face::Up), Some(above_low), "the z link is still there under the connection");
        assert!(!grid.has_ports_near(low, 3), "a planar walk beside it takes no seam window");
        assert_eq!(grid.owned_links().collect::<Vec<_>>(), vec![(low, Face::Up, high)], "the lower cell owns the edge");
        assert!(grid.clear_connection(9, rev));
        assert_eq!(grid.neighbor(low, Face::Up), Some(above_low));
        assert_eq!(grid.neighbor(above_low, Face::Down), Some(low));
        assert_eq!(grid.neighbor(high, Face::Down), None);
    }

    fn arb_dims() -> impl Strategy<Value = GridDims> {
        (1u32..40, 1u32..40, 1u32..5).prop_map(|(x, y, z)| GridDims::new(x, y, z).unwrap())
    }

    proptest! {
        /// Every neighbour is inside the grid, differs by exactly one step on
        /// exactly one axis (so it never wraps), and the relation is symmetric.
        #[test]
        fn neighbours_stay_in_bounds_and_never_wrap(d in arb_dims(), seed in any::<u32>()) {
            let len = d.layer_len() * d.max_z();
            let cell = seed % len;
            let (x, y, z) = d.coords(cell).unwrap();
            for face in Face::ALL {
                let expected = match face {
                    Face::North => (y + 1 < d.max_y()).then(|| (x, y + 1, z)),
                    Face::South => y.checked_sub(1).map(|y| (x, y, z)),
                    Face::East => (x + 1 < d.max_x()).then(|| (x + 1, y, z)),
                    Face::West => x.checked_sub(1).map(|x| (x, y, z)),
                    Face::Up => (z + 1 < d.max_z()).then(|| (x, y, z + 1)),
                    Face::Down => z.checked_sub(1).map(|z| (x, y, z)),
                };
                let found = d.neighbor(cell, face);
                prop_assert_eq!(found.and_then(|n| d.coords(n)), expected);
                if let Some(n) = found {
                    prop_assert!(n < len);
                    prop_assert_eq!(d.neighbor(n, face.opposite()), Some(cell));
                }
            }
            prop_assert_eq!(d.index(x, y, z), Some(cell));
            prop_assert_eq!(d.neighbor(len + seed % 100, Face::North), None);
        }

        #[test]
        fn layer_matches_model(d in arb_dims(), writes in prop::collection::vec((any::<u32>(), 0u8..4), 0..100)) {
            let len = d.layer_len() * d.max_z();
            let mut layer = ChunkedLayer::<u8>::new(d);
            let mut model = std::collections::HashMap::new();
            for (i, v) in writes {
                let i = i % (len + 10);
                prop_assert_eq!(layer.set(i, v), i < len);
                if i < len {
                    model.insert(i, v);
                }
            }
            for i in 0..len {
                prop_assert_eq!(layer.get(i), Some(model.get(&i).copied().unwrap_or(0)));
            }
        }
    }
}

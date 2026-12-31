//! Navigation meshes: the triangles on which people and creatures can walk.

use std::collections::BTreeMap;

use crate::{Any, Link, record::Field};

/// A navigation mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavMesh {
    /// Where it is.
    pub place: Option<Place>,
    /// The corners of the triangles.
    pub vertices: Vec<[f32; 3]>,
    /// The triangles.
    pub triangles: Vec<Triangle>,
    /// Where edges lead that have no triangle of this mesh beside them.
    pub links: Vec<EdgeLink>,
    /// Triangles at doors.
    pub doors: Vec<DoorTriangle>,
    /// Edges behind which one can hide.
    pub covers: Vec<Cover>,
    /// Numbers that the game uses to find covers. What they are made of is not known yet.
    pub cover_places: BTreeMap<u16, u16>,
    /// Places to walk through.
    pub waypoints: Vec<Waypoint>,
    /// Which triangles are where.
    pub grid: Grid,
}

/// Where a mesh is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Outside.
    World {
        /// The world.
        world: Link<Any>,
        /// The column of the cell.
        x: i16,
        /// The row of the cell.
        y: i16,
    },
    /// Inside, in this cell. A mesh that belongs to an object has none.
    Cell(Option<Link<Any>>),
}

/// A triangle of a mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Triangle {
    /// The places of its corners in the list.
    pub vertices: [u16; 3],
    /// What is beside each edge: the place of a triangle, or of an [`EdgeLink`] if `flags` say so.
    pub neighbors: [u16; 3],
    /// How much room is above it.
    pub height: f32,
    /// What it is like.
    pub flags: u32,
    /// How one can get over it.
    pub traversal: u8,
}

impl Triangle {
    /// The room above triangles from before that was in the files.
    const LEAST_HEIGHT: f32 = 170.0;
    /// The first version of the editor's format with the room above a triangle.
    const HAS_HEIGHT: u16 = 0x3a;
    /// The flags that stand for each bit of `traversal` in older versions.
    const OLD_TRAVERSAL: [u32; 4] = [0x10, 0x40, 0x200, 0x1000];

    fn read(field: &mut Field<'_>) -> Option<Self> {
        let mut triangle = Self {
            vertices: field.number()?,
            neighbors: field.number()?,
            height: Self::LEAST_HEIGHT,
            ..Self::default()
        };
        if field.version >= Self::HAS_HEIGHT {
            triangle.height = field.number()?;
            triangle.traversal = field.number()?;
        }
        triangle.flags = field.number()?;
        if field.version < Self::HAS_HEIGHT {
            for (bit, flag) in Self::OLD_TRAVERSAL.into_iter().enumerate() {
                triangle.traversal |= u8::from(triangle.flags & flag != 0) << bit;
            }
        }
        Some(triangle)
    }
}

/// How one gets over an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeKind {
    /// By walking.
    Portal,
    /// By going up.
    LedgeUp,
    /// By going down.
    LedgeDown,
    /// By walking, but only at times.
    SwitchedPortal,
    /// Not known to the game.
    Other(u32),
}

/// Where an edge leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeLink {
    /// How one gets there.
    pub kind: EdgeKind,
    /// The mesh there.
    pub mesh: Option<Link<Any>>,
    /// The place of the triangle in that mesh.
    pub triangle: u16,
    /// The edge of that triangle, if it is known.
    pub edge: Option<u8>,
}

impl EdgeLink {
    /// The first version of the editor's format with the edge.
    const HAS_EDGE: u16 = 0x80;
    /// Stands for an edge that is not known.
    const NO_EDGE: u8 = 3;

    fn read(field: &mut Field<'_>) -> Option<Self> {
        let kind = match field.number()? {
            0 => EdgeKind::Portal,
            1 => EdgeKind::LedgeUp,
            2 => EdgeKind::LedgeDown,
            3 => EdgeKind::SwitchedPortal,
            other => EdgeKind::Other(other),
        };
        let mesh = read_link(field)?;
        let triangle = field.number()?;
        let edge = if field.version >= Self::HAS_EDGE { field.number()? } else { Self::NO_EDGE };
        Some(Self { kind, mesh, triangle, edge: Some(edge).filter(|&edge| edge != Self::NO_EDGE) })
    }
}

/// A triangle at a door.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorTriangle {
    /// The place of the triangle.
    pub triangle: u16,
    /// The door.
    pub door: Option<Link<Any>>,
}

/// An edge behind which one can hide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    /// The places of its ends in the list of corners.
    pub vertices: [u16; 2],
    /// How high it is, and more.
    pub data: u32,
}

/// A place to walk through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waypoint {
    /// Where it is.
    pub position: [f32; 3],
    /// The place of the triangle there.
    pub triangle: u16,
    /// What it is like.
    pub flags: u32,
}

/// Squares over a mesh, to find the triangle at a point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    /// How many squares each side has.
    pub size: u32,
    /// How large a square is, along x and y.
    pub square: [f32; 2],
    /// The least coordinates of the mesh.
    pub min: [f32; 3],
    /// The largest coordinates of the mesh.
    pub max: [f32; 3],
    /// The places of the triangles in each square, row after row.
    pub triangles: Vec<Vec<u16>>,
}

impl Grid {
    fn read(field: &mut Field<'_>) -> Option<Self> {
        let mut grid = Self {
            size: field.number()?,
            square: field.number()?,
            min: field.number()?,
            max: field.number()?,
            triangles: Vec::new(),
        };
        for _ in 0..grid.size.wrapping_mul(grid.size) {
            grid.triangles.push(list(field, |field| field.number())?);
        }
        Some(grid)
    }
}

impl NavMesh {
    /// The first version of meshes with covers.
    const HAS_COVERS: u32 = 13;
    /// The first version of meshes with waypoints.
    const HAS_WAYPOINTS: u32 = 14;
    /// The first version of meshes with today's numbers for `cover_places`.
    const NEW_COVER_PLACES: u32 = 15;
    /// The flags that triangles keep if the mesh is from before covers.
    const FLAGS_WITHOUT_COVERS: u32 = 0xb000_ffff;

    /// Reads a mesh. One that ends too early is left out and reported.
    pub fn read(field: &mut Field<'_>) -> Option<Box<Self>> {
        let mesh = Self::read_all(field);
        if mesh.is_none() {
            field.reject();
        }
        mesh.map(Box::new)
    }

    fn read_all(field: &mut Field<'_>) -> Option<Self> {
        let version: u32 = field.number()?;
        let mut mesh = Self {
            place: Place::read(field)?,
            vertices: list(field, |field| field.number())?,
            triangles: list(field, Triangle::read)?,
            links: list(field, EdgeLink::read)?,
            doors: list(field, |field| {
                let triangle = field.number()?;
                Some(DoorTriangle { triangle, door: read_door(field)? })
            })?,
            ..Self::default()
        };
        if version >= Self::HAS_COVERS {
            mesh.covers = list(field, |field| Some(Cover { vertices: field.number()?, data: field.number()? }))?;
            for [key, value] in list(field, |field| field.number::<[u16; 2]>())? {
                let key = if version < Self::NEW_COVER_PLACES { (key & 0xfffe) << 1 | key & 1 } else { key };
                mesh.cover_places.insert(key, value);
            }
        } else {
            // What these numbers were for is not known: the game drops them.
            list(field, |field| field.number::<u16>())?;
            for triangle in &mut mesh.triangles {
                triangle.flags &= Self::FLAGS_WITHOUT_COVERS;
            }
        }
        if version >= Self::HAS_WAYPOINTS {
            mesh.waypoints = list(field, |field| {
                Some(Waypoint { position: field.number()?, triangle: field.number()?, flags: field.number()? })
            })?;
        }
        mesh.grid = Grid::read(field)?;
        Some(mesh)
    }
}

impl Place {
    /// Gives nothing if there are not enough bytes.
    #[expect(clippy::option_option, reason = "a mesh can say that it is nowhere")]
    pub(crate) fn read(field: &mut Field<'_>) -> Option<Option<Self>> {
        // The type of the object that holds the rest.
        if field.number::<u32>()? == 0 {
            return Some(None);
        }
        Some(Some(match read_link(field)? {
            Some(world) => {
                let [y, x] = field.number()?;
                Self::World { world, x, y }
            }
            None => Self::Cell(read_link(field)?),
        }))
    }
}

/// Reads a door. Gives nothing if there are not enough bytes.
#[expect(clippy::option_option, reason = "a door can be missing")]
pub(crate) fn read_door(field: &mut Field<'_>) -> Option<Option<Link<Any>>> {
    // The type of the object that holds the number of the door.
    if field.number::<u32>()? == 0 { Some(None) } else { read_link(field) }
}

/// Reads the number of a form. Gives nothing if there are not enough bytes.
#[expect(clippy::option_option, reason = "0 says that there is no form")]
pub(crate) fn read_link<T>(field: &mut Field<'_>) -> Option<Option<Link<T>>> {
    (field.left() >= size_of::<u32>()).then(|| field.link())
}

/// Reads how many there are, and then all of them.
pub(crate) fn list<T>(field: &mut Field<'_>, mut read: impl FnMut(&mut Field<'_>) -> Option<T>) -> Option<Vec<T>> {
    (0..field.number::<u32>()?).map(|_| read(field)).collect()
}

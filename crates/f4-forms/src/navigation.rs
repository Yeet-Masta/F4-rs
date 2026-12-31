//! How meshes to walk on belong together.

use std::collections::BTreeMap;

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Link,
    navmesh::{NavMesh, Place, list, read_door, read_link},
    record::Field,
};

/// A mesh to walk on that belongs to a cell.
///
/// [`Forms`](crate::store::Forms) does not have these, for the same reason as [`Land`](crate::land::Land).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Navigation {
    /// The mesh.
    pub mesh: Option<Box<NavMesh>>,
    /// The places of the triangles that each of these objects cuts.
    pub cuts: BTreeMap<Link<Any>, Vec<u16>>,
}

/// What there is to know about all meshes of cells without loading them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationMap {
    /// The meshes.
    pub meshes: BTreeMap<Link<Navigation>, MeshInfo>,
    /// Ways through many meshes, one mesh after the other. Those with a mesh that is not in `meshes` are empty.
    pub paths: Vec<Vec<Link<Navigation>>>,
    /// A number for each mesh, by which the game finds the ways.
    pub path_places: BTreeMap<Link<Navigation>, u32>,
    /// Whether a plugin has it in an old format, so that all of it must be made again.
    pub is_old: bool,
}

/// What there is to know about a mesh without loading it.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshInfo {
    /// Bits for what it is like.
    pub flags: u8,
    /// About where it is.
    pub position: [f32; 3],
    /// How much of it is preferred.
    pub preferred: f32,
    /// The meshes beside it.
    pub neighbors: Vec<Option<Link<Navigation>>>,
    /// Those that are beside a preferred part.
    pub preferred_neighbors: Vec<Option<Link<Navigation>>>,
    /// Doors to other meshes.
    pub doors: Vec<Option<Link<Any>>>,
    /// Its rough shape, if it has one.
    pub border: Option<Border>,
    /// The cell that it is in.
    pub place: Option<Place>,
}

/// The rough shape of a [`Navigation`] mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Border {
    /// The two corners of the box around it.
    pub corners: [[f32; 3]; 2],
    /// Triangles, by the places of their corners in `vertices`.
    pub triangles: Vec<[u8; 3]>,
    /// The corners of triangles. They go from 0 at the first corner of the box to 250 at the other. The box counts as at
    /// least 1 wide.
    pub vertices: Vec<[u8; 3]>,
}

impl MeshInfo {
    /// Reads one, with the mesh that it is about. Gives nothing if there are not enough bytes.
    fn read(field: &mut Field<'_>) -> Option<(Option<Link<Navigation>>, Self)> {
        let mesh = read_link(field)?;
        let info = Self {
            flags: field.number::<u32>()? as u8,
            position: field.number()?,
            preferred: field.number()?,
            neighbors: list(field, read_link)?,
            preferred_neighbors: list(field, read_link)?,
            doors: list(field, read_door)?,
            border: if field.number::<u8>()? == 0 { None } else { Some(Border::read(field)?) },
            place: Place::read(field)?,
        };
        Some((mesh, info))
    }
}

impl Border {
    /// Gives nothing if there are not enough bytes.
    fn read(field: &mut Field<'_>) -> Option<Self> {
        /// How many triangles and vertices the original keeps.
        const MOST: usize = 255;
        const SCALE: f32 = 250.0;
        let corners: [[f32; 3]; 2] = [field.number()?, field.number()?];
        let mut triangles = list(field, |field| field.number::<[u16; 3]>())?;
        let mut vertices = list(field, |field| field.number::<[f32; 3]>())?;
        triangles.truncate(MOST);
        vertices.truncate(MOST);
        let small = |vertex: [f32; 3]| {
            [0, 1, 2].map(|axis| {
                let size = corners[1][axis] - corners[0][axis];
                let scale = if size >= 1.0 { SCALE / size } else { SCALE };
                ((vertex[axis] - corners[0][axis]) * scale) as i32 as u8
            })
        };
        Some(Self {
            corners,
            triangles: triangles.into_iter().map(|triangle| triangle.map(|vertex| vertex as u8)).collect(),
            vertices: vertices.into_iter().map(small).collect(),
        })
    }
}

impl Navigation {
    /// Reads all objects that cut a mesh. Gives nothing if there are not enough bytes.
    fn read_cuts(field: &mut Field<'_>) -> Option<BTreeMap<Link<Any>, Vec<u16>>> {
        let mut cuts = BTreeMap::new();
        while field.left() > 0 {
            let object = read_link(field)?;
            let count: u16 = field.number()?;
            let triangles = (0..count).map(|_| field.number()).collect::<Option<Vec<u16>>>()?;
            if let Some(object) = object {
                cuts.insert(object, triangles);
            }
        }
        // Most have none.
        field.skip();
        Some(cuts)
    }
}

impl FormType for Navigation {
    const TAG: Tag = Tag(*b"NAVM");

    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NVNM" => self.mesh = NavMesh::read(field),
            b"MNAM" => match Self::read_cuts(field) {
                Some(cuts) => self.cuts = cuts,
                None => field.reject(),
            },
            // Only the editor uses these.
            b"ONAM" | b"NNAM" => field.skip(),
            _ => {}
        }
    }
}

impl NavigationMap {
    /// Reads the ways. Gives nothing if there are not enough bytes.
    fn read_paths(&mut self, field: &mut Field<'_>) -> Option<()> {
        let known = |mesh: Option<Link<Navigation>>| mesh.filter(|mesh| self.meshes.contains_key(mesh));
        let paths = list(field, |field| list(field, read_link))?;
        let paths =
            paths.into_iter().map(|path| path.into_iter().map(known).collect::<Option<_>>().unwrap_or_default());
        let places = list(field, |field| Some((read_link(field)?, field.number()?)))?;
        let places = places.into_iter().filter_map(|(mesh, place)| Some((known(mesh)?, place)));
        (self.paths, self.path_places) = (paths.collect(), places.collect());
        Some(())
    }
}

impl FormType for NavigationMap {
    const TAG: Tag = Tag(*b"NAVI");

    /// There is only one, and each plugin adds its meshes.
    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        const FIRST_WITH_ALL: i32 = 5;
        match &field.tag.0 {
            b"NVER" => self.is_old |= field.number::<i32>().is_some_and(|version| version < FIRST_WITH_ALL),
            b"NVMI" => match MeshInfo::read(field) {
                Some((mesh, info)) => self.meshes.extend(mesh.map(|mesh| (mesh, info))),
                None => field.reject(),
            },
            b"NVPP" => {
                if self.read_paths(field).is_none() {
                    field.reject();
                }
            }
            _ => {}
        }
    }
}

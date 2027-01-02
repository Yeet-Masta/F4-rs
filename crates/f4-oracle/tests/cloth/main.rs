//! Hair and clothes that move, run by the game's own code, and compared with ours.

mod bones;
mod files;
mod original;
mod pair;

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{LazyLock, Mutex},
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::{
    data::{archives, each, path_of},
    game::Game,
    havok::{Cloth, ClothFile},
    scenes::SceneObject,
};
use f4_scene::cloth::Limits;
use glam::{Mat3, Quat, Vec3};

/// The time of a step of cloth, as the game has it with its default settings.
const STEP: f32 = 1.0 / 60.0;

/// A mesh with cloth. Meshes with the same cloth, such as most heads with long hair, are here once.
struct Clothing {
    path: String,
    mesh: Vec<u8>,
    /// What the mesh has for Havok.
    cloth: Vec<u8>,
    /// How many meshes have this cloth.
    meshes: usize,
    /// The mesh with the skeleton of who wears it.
    skeleton: &'static [u8],
}

/// The cloth that somebody wears in the game.
struct Dressed<'a> {
    /// The root of their bones.
    body: SceneObject<'a>,
    file: ClothFile<'a>,
    cloths: Vec<Cloth<'a>>,
}

/// Every cloth in the archives of the game and its add-ons.
static CLOTHING: LazyLock<Vec<Clothing>> = LazyLock::new(|| {
    let archives: Vec<_> = archives().into_iter().filter(|(path, _)| is_own(path)).collect();
    let meshes: Vec<_> = archives
        .iter()
        .flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)))
        .filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".nif"))
        .collect();
    let found = Mutex::new(BTreeMap::new());
    each(&meshes, |(archive, entry)| {
        let mesh = archive.read(entry).map_err(|error| error.to_string())?;
        if let Some(cloth) = cloth_of(&mesh) {
            found.lock().unwrap().insert(path_of(entry).to_owned(), (mesh, cloth));
        }
        Ok(())
    });

    let mut clothing: Vec<Clothing> = Vec::new();
    for (path, (mesh, cloth)) in found.into_inner().unwrap() {
        if let Some(known) = clothing.iter_mut().find(|known| known.cloth == cloth) {
            known.meshes += 1;
            continue;
        }
        let skeleton = skeleton_for(&path, &archives);
        clothing.push(Clothing { path, mesh, cloth, meshes: 1, skeleton });
    }
    clothing
});

/// Whether an archive is the game's or of one of its add-ons. Others would change what the tests find.
fn is_own(archive: &Path) -> bool {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with("Fallout4 - ") || name.starts_with("DLC")
}

/// What a mesh has for the cloth of Havok. No mesh of the game has more than one such block.
fn cloth_of(mesh: &[u8]) -> Option<Vec<u8>> {
    const CLASS: &[u8] = b"BSClothExtraData";
    // The names of all classes of blocks are near the start of the file.
    let start = &mesh[..mesh.len().min(0x1000)];
    if !start.windows(CLASS.len()).any(|found| found == CLASS) {
        return None;
    }
    Nif::read(mesh).unwrap().blocks.into_iter().find_map(|block| match block {
        Block::BSClothExtraData(system) => Some(system.data.to_vec()),
        _ => None,
    })
}

/// The mesh of the skeleton that fits the bones of a cloth. All others are for people.
fn skeleton_for(path: &str, archives: &[(std::path::PathBuf, Archive)]) -> &'static [u8] {
    static SKELETONS: Mutex<BTreeMap<&str, &[u8]>> = Mutex::new(BTreeMap::new());
    let who = ["Mirelurk", "FeralGhoul"].into_iter().find(|who| path.contains(who)).unwrap_or("Character");
    SKELETONS.lock().unwrap().entry(who).or_insert_with(|| {
        let path = format!(r"Meshes\Actors\{who}\CharacterAssets\skeleton.nif");
        let found = archives.iter().find_map(|(_, archive)| Some(archive.read(archive.find(&path)?).unwrap()));
        found.unwrap_or_else(|| panic!("no {path}")).leak()
    })
}

impl Clothing {
    /// Lets the game put it on somebody at a place.
    fn wear<'a>(&self, game: &'a Game, place: &Transform) -> Dressed<'a> {
        self.wear_on(self.skeleton, game, place)
    }

    /// The same for somebody with any bones.
    fn wear_on<'a>(&self, skeleton: &[u8], game: &'a Game, place: &Transform) -> Dressed<'a> {
        // Other tests may have changed them.
        game.settings::<Limits>(0);
        let is_node = |class: &str| matches!(class, "NiNode" | "BSFadeNode");
        let body = game.load_scene(skeleton.to_vec(), is_node);
        body.place(place);
        body.update(None);
        let mesh = game.load_scene(self.mesh.clone(), is_node);
        let file = game.havok().load_cloth(&self.cloth);
        let cloths = file.dress(mesh, body, place);
        Dressed { body, file, cloths }
    }
}

/// Somewhere in the world, turned in any way.
fn any_place(random: &mut Random) -> Transform {
    Transform { rotation: any_rotation(random), translation: any_vector(random) * 500.0, scale: 1.0 }
}

/// A vector whose parts are all between -1 and 1.
fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_rotation(random: &mut Random) -> Mat3 {
    Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0))
}

//! The game with stand-ins for its resources, and what it makes of a thing.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    sync::{LazyLock, MutexGuard, Once},
};

use f4_core::maths::Transform;
use f4_forms::{FormId, instance::Assembly};
use f4_oracle::{
    game::{Game, game, text},
    scenes::SceneObject,
    shading::nothing,
};
use f4_scene::parts::{Files, Thing, Viewer};
use glam::{Mat3, Vec3};

use super::{
    Address, call, is_loaded, locked, read,
    things::{FORMS, Owned, contents, last_records},
    write, zeros,
};
#[path = "../plugin_scene/original.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
pub mod meshes;
pub use meshes::name;

use std::sync::Mutex;

/// The color that a shape has if nothing has changed it.
pub const NO_COLOR: f32 = -7.0;
/// Fields of a shape.
const SHADER: usize = 0x138;
/// A shader's material, and its flags.
const MATERIAL: usize = 0x58;
const FLAGS: usize = 0x30;
/// The place for the palette in the material of a surface and of an effect.
const COLORS: [usize; 2] = [0xb8, 0x84];

/// The forms of the game by number.
static LOADED: Mutex<BTreeMap<u32, Address>> = Mutex::new(BTreeMap::new());
/// The names of materials that were asked for, by their address.
static MATERIALS: Mutex<BTreeMap<Address, String>> = Mutex::new(BTreeMap::new());
/// Which material a shape has got.
static GIVEN: Mutex<BTreeMap<Address, String>> = Mutex::new(BTreeMap::new());

extern "win64" fn form_of_number(number: u32) -> Address {
    locked(&LOADED).get(&number).copied().unwrap_or(0)
}

unsafe extern "win64" fn has_mesh(path: *const u8) -> bool {
    // SAFETY: the name of a file.
    Owned.has_mesh(&unsafe { text(path) })
}

/// Stands for `BSModelDB::Demand`: each time, the model is loaded anew.
unsafe extern "win64" fn demand_model(path: *const u8, entry: *mut Address, _: Address) -> u32 {
    const NO_FILE: u32 = 1;
    // SAFETY: the name of a file.
    let Some(contents) = contents(&unsafe { text(path) }) else { return NO_FILE };
    // SAFETY: the game called this, so it is there, and its lock is held by the test.
    let game = unsafe { &*(*locked(&GAME) as *const Game) };
    let model = zeros(0x40);
    write(model, 0x20, load(game, &contents).address());
    // SAFETY: the callers have a place for it.
    unsafe { entry.write(model) };
    0
}

/// Where the game is while it puts something together.
static GAME: Mutex<Address> = Mutex::new(0);

/// Stands for `BSMaterialDB::Demand`.
unsafe extern "win64" fn demand_material(path: *const u8, entry: *mut Address, _: bool) -> u32 {
    const NO_FILE: u32 = 1;
    // SAFETY: the name of a file.
    let path = unsafe { text(path) }.to_ascii_lowercase();
    let path = path.strip_prefix(r"data\materials\").expect("materials are asked for with their folder");
    if !Owned.has_material(path) {
        return NO_FILE;
    }
    let [handle, data] = [zeros(0x40), zeros(0x10)];
    write(handle, 0x20, data);
    locked(&MATERIALS).insert(data, path.to_owned());
    // SAFETY: the callers have a place for it.
    unsafe { entry.write(handle) };
    0
}

/// Stands for `BSShaderData::ApplyMaterialData`. The material comes with a color of its own.
extern "win64" fn apply_material(data: Address, shape: Address, _: bool) {
    locked(&GIVEN).insert(shape, locked(&MATERIALS)[&data].clone());
    reset_color(read(shape, SHADER));
}

fn reset_color(shader: Address) {
    COLORS.iter().for_each(|&color| write(read(shader, MATERIAL), color, NO_COLOR));
}

/// Stands for `BSShaderProperty::SetMaterial`, which would look for an equal one that is known. Each gets a copy here.
unsafe extern "win64" fn copy_material(shader: Address, material: *const u8, _: bool) {
    /// The size of the largest one.
    const SIZE: usize = 0xf0;
    if material.is_null() {
        return write(shader, MATERIAL, 0_usize);
    }
    let copy = zeros(0x200);
    // SAFETY: the game makes materials in memory of which there is more, and there is room for the copy.
    unsafe { (copy as *mut u8).copy_from(material, SIZE) };
    write(shader, MATERIAL, copy);
}

extern "win64" fn same(object: Address) -> Address {
    object
}

extern "win64" fn no() -> bool {
    false
}

/// The game, ready to put things together.
pub fn ready() -> MutexGuard<'static, Game> {
    let mut game = game();
    let replaced: [(usize, *const c_void); 14] = [
        // `TESForm::GetFormByNumericID`.
        (0x1_4015_2c90, form_of_number as *const c_void),
        // `TESModelDB::ExistsIn`.
        (0x1_4013_7540, has_mesh as *const c_void),
        (0x1_41c8_df60, demand_model as *const c_void),
        // `NiObject::Clone`, as each model is there only once.
        (0x1_41b9_4be0, same as *const c_void),
        // `EntryDBBaseUtil::ReleaseEntryAction`.
        (0x1_41b6_e100, no as *const c_void),
        (0x1_41c9_cfd0, demand_material as *const c_void),
        (0x1_427c_4550, apply_material as *const c_void),
        // `BSStringPool::Entry::Release`: the copies of materials below have texts of their own.
        (0x1_41b4_2fd0, nothing as *const c_void),
        (0x1_427b_c560, copy_material as *const c_void),
        // `BSEffectShaderMaterial::LoadTextures` and `BSShaderManager::GetTexture`.
        (0x1_4288_4cc0, nothing as *const c_void),
        (0x1_427d_61f0, nothing as *const c_void),
        // This counts what makes particles.
        (0x1_41cd_5e40, nothing as *const c_void),
        // This would read the file with the bones of segments.
        (0x1_41b9_b9d0, nothing as *const c_void),
        // `TESObjectREFR::HasAddonFlags`.
        (0x1_403f_6880, no as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures are those of the originals, or nothing is read of them.
        unsafe { game.replace(address, function) };
    }
    *locked(&GAME) = std::ptr::from_ref(&*game).expose_provenance();
    game
}

/// Lets the game load a mesh, which stays. Its shaders get materials with a place for a color.
pub fn load<'a>(game: &'a Game, contents: &[u8]) -> SceneObject<'a> {
    const USERS: usize = 8;
    static READY: Once = Once::new();
    meshes::prepare(game, contents);
    // `BSConnectPoint::RegisterLoaders`.
    READY.call_once(|| call!(game, 0x1_41d6_9340, fn()));
    let scene = game.load_scene(contents.to_vec(), is_loaded);
    for object in scene.all() {
        // SAFETY: all objects have the number of their users here.
        unsafe { object.set(USERS, 1000_u32) };
        if !object.is("NiNode") {
            let shader: Address = read(object.address(), SHADER);
            if shader != 0 {
                let material = zeros(0x200);
                // It belongs to this shader alone, and the surface takes its color from a palette.
                write(material, 0x30, 1_u32);
                write(shader, MATERIAL, material);
                write(shader, FLAGS, read::<u64>(shader, FLAGS) | 0x10);
                reset_color(shader);
            }
        }
    }
    scene
}

/// The form of a part or of a list of materials in the game.
fn loaded(game: &Game, id: FormId) -> Address {
    /// Where a part has its own materials.
    const SWAP_OF_PART: usize = 0x78;
    type Records = BTreeMap<FormId, (&'static f4_forms::load_order::Plugin, &'static super::things::Raw)>;
    static RECORDS: LazyLock<HashMap<FormId, (&'static f4_forms::load_order::Plugin, &'static super::things::Raw)>> =
        LazyLock::new(|| {
            let all: [Records; 2] = [last_records(b"OMOD"), last_records(b"MSWP")];
            all.into_iter().flatten().collect()
        });
    if let Some(&known) = locked(&LOADED).get(&id.0) {
        return known;
    }
    let (plugin, raw) = RECORDS[&id];
    let form = game.load_form_with(raw.tag, raw.flags, raw.version, &raw.data).address;
    write(form, 0x14, id.0);
    if &raw.tag.0 == b"OMOD" {
        // Links are still the numbers of the file.
        let swap: u64 = read(form, SWAP_OF_PART);
        if swap != 0 {
            let swap = plugin.form_id(u32::try_from(swap).unwrap());
            let swap = if RECORDS.contains_key(&swap) { loaded(game, swap) } else { 0 };
            write(form, SWAP_OF_PART, swap);
        }
    }
    locked(&LOADED).insert(id.0, form);
    form
}

/// Instance data that gives materials and a color.
fn instance(game: &Game, thing: &Thing<'_>) -> Address {
    const SWAPS: usize = 0x50 / 8;
    const COLOR: usize = 0x80 / 8;
    extern "win64" fn swaps(instance: Address) -> Address {
        instance + 0x10
    }
    extern "win64" fn color(instance: Address) -> f32 {
        read(instance, 0x40)
    }
    static FUNCTIONS: LazyLock<Address> = LazyLock::new(|| {
        let mut functions = vec![nothing as *const c_void; 32];
        functions[SWAPS] = swaps as *const c_void;
        functions[COLOR] = color as *const c_void;
        functions.leak().as_ptr().expose_provenance()
    });
    let Some(additions) = thing.additions else { return 0 };
    let instance = zeros(0x60);
    write(instance, 0, *FUNCTIONS);
    write(instance, 8, 1000_u32);
    let found: Vec<Address> = additions
        .material_swaps
        .iter()
        .filter(|swap| FORMS.get(**swap).is_some())
        .map(|swap| loaded(game, swap.id))
        .collect();
    write(instance, 0x10 + 0x10, found.len() as u32);
    write(instance, 0x10, found.leak().as_ptr().expose_provenance());
    write(instance, 0x40, additions.color.unwrap_or(f32::MAX));
    instance
}

/// The extra data of the game for parts.
pub fn make_parts(game: &Game, assembly: &Assembly) -> Address {
    let extra = call!(game, 0x1_4004_2480, fn(Address) -> Address, zeros(0x28));
    for part in &assembly.parts {
        let form = loaded(game, part.part.id);
        call!(game, 0x1_4003_bf70, fn(Address, Address, u8, u8, bool), extra, form, part.index, part.rank, false);
    }
    // Each part has eight bytes, with this behind its form, its place and its rank.
    for (place, _) in assembly.parts.iter().enumerate().filter(|(_, part)| part.is_disabled) {
        write(read(read(extra, 0x18), 0), place * 8 + 6, true);
    }
    extra
}

/// Changes materials as `BGSModelMaterialSwap::SwapMaterials` does.
fn swap_materials(game: &Game, root: Address, thing: &Thing<'_>, instance: Address) {
    let own = zeros(0x40);
    write(own, 0x30, thing.paint.swap.map_or(0, |swap| loaded(game, swap.id)));
    write(own, 0x38, thing.paint.color.unwrap_or(f32::MAX));
    call!(game, 0x1_4005_3080, fn(Address, Address, Address, Address, Address), root, own, 0, instance, 0);
}

/// Lets the game put a thing together, and gives its root and how many parts have found their place.
pub fn put_together<'a>(
    game: &'a Game,
    base: &[u8],
    thing: &Thing<'_>,
    moved: &[(f4_core::name::Name, f4_core::name::Name)],
) -> (SceneObject<'a>, u32) {
    use f4_scene::parts::Order;
    /// The one player.
    const PLAYER: usize = 0x1_459d_6fd0;
    locked(&GIVEN).clear();
    locked(&MATERIALS).clear();
    let root = load(game, base);
    let instance = instance(game, thing);
    let parts = make_parts(game, thing.assembly);
    if thing.order == Order::PartsLast {
        swap_materials(game, root.address(), thing, instance);
    }
    let old: Address = read(PLAYER, 0);
    // Nobody owns the thing, and is not the player either.
    write(PLAYER, 0, 1_usize);
    let [is_first_person, is_fine] = [thing.viewer == Viewer::PlayersEyes, thing.viewer != Viewer::Anybody];
    let attached = call!(
        game,
        0x1_4003_bc90,
        fn(Address, Address, Address, Address, Address, bool, Address, bool) -> u32,
        parts,
        root.address(),
        zeros(0x20),
        0,
        0,
        is_first_person,
        instance,
        is_fine
    );
    write(PLAYER, 0, old);
    for (node, place) in moved {
        // `BGSKeywordFunc::RemapNode` with the words of a keyword.
        let words = vec![0, name(game, node), name(game, place)];
        let parameters = zeros(0x40);
        write(parameters, 0x18, words.len() as u32);
        write(parameters, 8, words.leak().as_ptr().expose_provenance());
        write(parameters, 0x28, root.address());
        call!(game, 0x1_401b_14f0, fn(Address), parameters);
    }
    if thing.order == Order::ThingLast {
        swap_materials(game, root.address(), thing, instance);
    }
    (root, attached)
}

/// The material that a shape has got, if it has another one than its own, and its color, if it has one.
pub fn look(shape: SceneObject<'_>) -> (Option<String>, Option<f32>) {
    let shader = read::<Address>(shape.address(), SHADER);
    let material = locked(&GIVEN).get(&shape.address()).cloned();
    if shader == 0 {
        return (material, None);
    }
    let place = COLORS[usize::from(unsafe_is(shape, "BSEffectShaderProperty"))];
    let color: f32 = read(read(shader, MATERIAL), place);
    (material, (color != NO_COLOR).then_some(color))
}

fn unsafe_is(shape: SceneObject<'_>, class: &str) -> bool {
    // SAFETY: a shape has the address of its shader here, which the caller has looked at.
    unsafe { shape.at(SHADER) }.is(class)
}

/// Where an object is in the world, since the last update.
pub fn world(object: SceneObject<'_>) -> Transform {
    place_at(object.address() + 0x70)
}

/// A place in the memory of the game: three rows of a rotation, then where it is, and its size.
pub fn place_at(address: Address) -> Transform {
    let rows: [[f32; 4]; 3] = read(address, 0);
    let [x, y, z, scale] = read::<[f32; 4]>(address, 0x30);
    let rotation = Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]));
    Transform { rotation, translation: Vec3::new(x, y, z), scale }
}

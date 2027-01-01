//! The ground outside, compared with the game.

use std::{array, cell::RefCell, collections::HashMap, ffi::c_void, fs, slice};

use f4_core::maths::Sphere;
use f4_formats::plugin::{self, Item, Items};
use f4_forms::{
    FormType,
    form::{Form, FormId, Link},
    land::{Heights, Land, Layer, Quarter},
    landscape::GroundTexture,
    load_order::{Plugin, Slot},
    material::TextureSet,
    record::Origin,
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_scene::land::{Ground, grounds};
use glam::Vec3;
use proptest::prelude::*;

const POINTS: usize = Quarter::POINTS;

thread_local! {
    /// The corners that the game has made.
    static CORNERS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The place of each texture set in the material, with the address of the shader's data in the set.
    static TEXTURES: RefCell<Vec<(u32, usize)>> = const { RefCell::new(Vec::new()) };
    /// Stands for the shader property, whose functions do nothing.
    static PROPERTY: RefCell<Box<Memory>> = RefCell::new(Memory::new());
}

/// Stands for `Renderer::CreateTriShape`.
unsafe extern "win64" fn keep_corners(_: usize, size: *const u32, corners: *const u8, layout: u64, _: usize) -> usize {
    assert_eq!(layout, Ground::LAYOUT.bits);
    // SAFETY: the game passes the size of the corners and where they are.
    let corners = unsafe { slice::from_raw_parts(corners, *size as usize) };
    CORNERS.with_borrow_mut(|kept| corners.clone_into(kept));
    0
}

/// Stands for `BSLightingShaderProperty::SetLandscapeTextureSet`.
extern "win64" fn keep_textures(_: usize, place: u32, _: usize, shader_data: usize) {
    TEXTURES.with_borrow_mut(|kept| kept.push((place, shader_data)));
}

/// Stands for the constructor of `BSLightingShaderProperty`.
extern "win64" fn property(_: usize) -> usize {
    static FUNCTIONS: [extern "win64" fn() -> usize; 0x40] = [nothing; 0x40];
    PROPERTY.with_borrow_mut(|property| {
        property.set(0, FUNCTIONS.as_ptr());
        property.address()
    })
}

/// Makes the game ready to build land without a graphics card.
fn prepare(game: &mut Game) {
    const REPLACED: [(usize, *const c_void); 7] = [
        // Making index buffers, connecting triangles to a shape, setting materials, and looking for the world.
        (0x141d0d8c0, nothing as *const c_void),
        (0x141bb15e0, nothing as *const c_void),
        (0x1427bc560, nothing as *const c_void),
        (0x1400f7a80, nothing as *const c_void),
        (0x141d0bd60, keep_corners as *const c_void),
        (0x1427ccf60, keep_textures as *const c_void),
        (0x1427cc880, property as *const c_void),
    ];
    /// What all land shares: `LoadedLandData::InitSDM`.
    const START: usize = 0x1403a7190;
    /// The triangles that it makes.
    const TRIANGLES: usize = 0x1459d6b10;
    // SAFETY: the replacements have the signatures of the originals, or do not look at what they get. The last function
    // has no arguments, and is needed once.
    unsafe {
        for (address, function) in REPLACED {
            game.replace(address, function);
        }
        if (*game.global::<*const u16>(TRIANGLES)).is_null() {
            game.function::<unsafe extern "win64" fn()>(START)();
        }
        let triangles = (*game.global::<*const [[u16; 3]; 512]>(TRIANGLES)).read();
        assert_eq!(Ground::triangles(), triangles);
    }
}

/// Stands for `LoadedLandData`.
#[repr(C, align(16))]
struct Loaded([u8; 0x6580]);

impl Loaded {
    fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside.
        unsafe { (&raw mut self.0).byte_add(offset).cast::<T>().write_unaligned(value) };
    }
}

/// The default ground of the game, and its texture set.
const DEFAULT_GROUND: usize = 0x1459d6b78;
const TEXTURE_SET: usize = 0x20;

/// What the game makes of a land: its corners, its texture sets, and the sphere around it.
type Made = (Vec<u8>, Vec<Option<Link<TextureSet>>>, Sphere);

/// Lets the game build a quarter of a land.
fn original(
    game: &Game,
    land: &Land,
    height: f32,
    quarter: usize,
    textures: impl Fn(Link<GroundTexture>) -> Option<Link<TextureSet>>,
) -> Made {
    const UP: [i8; 3] = [0, 0, 127];
    /// Where the shader's data is in a texture set.
    const SHADER_DATA: usize = 0x170;
    // SAFETY: the type of the global, which `prepare` has set.
    let default_ground = unsafe { *game.global::<*const Memory>(DEFAULT_GROUND) };
    // SAFETY: the ground of the game is there, and has a place for the address of its texture set.
    let default_set = unsafe { default_ground.byte_add(TEXTURE_SET).cast::<usize>().read() };
    // Each sort of ground has an object of its own, but the same set is always the same object.
    let mut sets: Vec<(Link<TextureSet>, Box<Memory>)> = Vec::new();
    let mut kept = Vec::new();
    let mut ground = |link: Option<Link<GroundTexture>>| {
        let Some(link) = link else { return default_ground as usize };
        let set = textures(link).map_or(default_set, |link| {
            let known = sets.iter().find(|(known, _)| *known == link).map(|(_, set)| set.address());
            known.unwrap_or_else(|| {
                sets.push((link, Memory::new()));
                sets.last().unwrap().1.address()
            })
        });
        let mut ground = Memory::new();
        ground.set(TEXTURE_SET, set);
        kept.push(ground);
        kept.last().unwrap().address()
    };

    let mut loaded = Box::new(Loaded([0; 0x6580]));
    let points: [usize; POINTS] = array::from_fn(|point| Land::point(quarter, point));
    let base = land.heights.as_ref().map_or(0.0, |heights| heights.base);
    let heights = points.map(|point| land.heights.as_ref().map_or(height, |heights| heights.points[point] - base));
    let normals = points.map(|point| land.normals.as_ref().map_or(UP, |normals| normals[point]));
    let colors = points.map(|point| land.colors.as_ref().map_or([255; 3], |colors| colors[point]));
    let mut amounts = [[0_u8; Quarter::LAYERS]; POINTS];
    let source = &land.quarters[quarter];
    // The game gives layers behind a missing one the amounts of others, so it gets them without gaps.
    for (place, layer) in source.layers.iter().flatten().enumerate() {
        amounts.iter_mut().zip(*layer.amounts).for_each(|(point, amount)| point[place] = amount);
        loaded.set(0x63e0 + (quarter * Quarter::LAYERS + place) * 8, ground(layer.texture));
    }
    let shape = Memory::new();
    loaded.set(0x20 + quarter * size_of_val(&heights), heights);
    loaded.set(0x1230 + quarter * size_of_val(&amounts), amounts);
    loaded.set(0x4860 + quarter * size_of_val(&colors), colors);
    loaded.set(0x55ec + quarter * size_of_val(&normals), normals);
    loaded.set(0x6390 + quarter * 8, shape.address());
    loaded.set(0x63c0 + quarter * 8, ground(source.texture));
    TEXTURES.take();
    // SAFETY: `TESObjectLAND::CreateGeometry`, which does not look at the land itself. All that it reads is there.
    unsafe {
        let make: unsafe extern "win64" fn(*mut Loaded, u32) = game.function(0x1403a8040);
        make(&raw mut *loaded, quarter as u32);
    }
    let textures = TEXTURES.take().into_iter().enumerate().map(|(number, (place, data))| {
        assert_eq!(place as usize, number, "a texture set is missing");
        sets.iter().find(|(_, set)| set.address() == data - SHADER_DATA).map(|&(link, _)| link)
    });
    let (textures, [x, y, z, radius]) = (textures.collect(), shape.get::<[f32; 4]>(0x120));
    (CORNERS.take(), textures, Sphere { center: Vec3::new(x, y, z), radius })
}

/// Says where ours differs from the game's.
fn compare(
    land: &Land,
    height: f32,
    textures: impl Fn(Link<GroundTexture>) -> Option<Link<TextureSet>>,
) -> Result<(), String> {
    for (quarter, ours) in grounds(land, height, &textures).into_iter().enumerate() {
        let (corners, sets, bound) = original(&game(), land, height, quarter, &textures);
        if ours.textures != sets {
            return Err(format!("textures of {quarter}: {:?} {sets:?}", ours.textures));
        }
        let size = Ground::LAYOUT.size();
        for (point, (ours, theirs)) in ours.corners.chunks(size).zip(corners.chunks(size)).enumerate() {
            if ours != theirs {
                return Err(format!("corner {point} of {quarter}:\n{ours:?}\n{theirs:?}"));
            }
        }
        if ours.corners.len() != corners.len() || ours.bound != bound {
            return Err(format!("sphere of {quarter}: {:?} {bound:?}", ours.bound));
        }
    }
    Ok(())
}

fn layer() -> impl Strategy<Value = Option<Layer>> {
    let amounts = prop_oneof![Just(0_u8), Just(255), any::<u8>()];
    let layer = (0_u32..9, prop::collection::vec(amounts, POINTS));
    prop::option::of(layer.prop_map(|(ground, amounts)| Layer {
        texture: FormId(ground).link(),
        amounts: amounts.into_boxed_slice().try_into().unwrap(),
    }))
}

prop_compose! {
    fn land()(
        heights in prop::option::of((prop::collection::vec(-300_i16..300, Land::POINTS), -100_i16..100)),
        normals in prop::option::of(prop::collection::vec(any::<[i8; 3]>(), Land::POINTS)),
        colors in prop::option::of(prop::collection::vec(any::<[u8; 3]>(), Land::POINTS)),
        quarters in prop::array::uniform4((0_u32..9, prop::collection::vec(layer(), Quarter::LAYERS))),
    ) -> Land {
        let mut land = Land::default();
        land.heights = heights.map(|(points, base)| Heights {
            points: points.into_iter().map(|point| f32::from(point) * 8.0).collect(),
            base: f32::from(base) * 4.0,
        });
        land.normals = normals;
        land.colors = colors;
        land.quarters = quarters.map(|(ground, layers)| Quarter {
            texture: FormId(ground).link(),
            layers: layers.try_into().unwrap(),
        });
        land
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn random_land_is_the_same(land in land(), height in -500_i16..500) {
        prepare(&mut game());
        // Several sorts of ground have the same textures, and some have those of the default ground.
        let textures = |ground: Link<GroundTexture>| FormId(ground.id.0 % 4).link();
        prop_assert_eq!(compare(&land, f32::from(height), textures), Ok(()));
    }
}

/// The game gives the first normal a length of 1 again and again, which moves its last digits.
#[test]
#[ignore = "needs the game's executable"]
fn first_normals_are_the_same() {
    prepare(&mut game());
    let mut land = Land::default();
    for x in -12..=12 {
        for y in -12..=12 {
            land.normals = Some(vec![[x * 10 + 4, y * 10 + 2, 81]; Land::POINTS]);
            assert_eq!(compare(&land, 0.0, |_| None), Ok(()), "{x} {y}");
        }
    }
}

/// Gives all land and sorts of ground of a plugin to `add_land` and `add_ground`.
fn visit(items: Items<'_>, plugin: &Plugin, lands: &mut Vec<Land>, sorts: &mut HashMap<FormId, GroundTexture>) {
    let origin = Origin { plugin, texts: None };
    for item in items {
        match item.unwrap() {
            Item::Group(group) => visit(group.items, plugin, lands, sorts),
            Item::Record(record) if record.tag == Land::TAG => {
                lands.push(Form::<Land>::read(&record, origin, None).unwrap().0.data);
            }
            Item::Record(record) if record.tag == GroundTexture::TAG => {
                let form = Form::<GroundTexture>::read(&record, origin, None).unwrap().0;
                sorts.insert(form.id, form.data);
            }
            Item::Record(_) => {}
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_land_is_the_same() {
    prepare(&mut game());
    let mut count = 0;
    for path in data::files("esm") {
        let contents = fs::read(&path).unwrap();
        let (header, items) = plugin::read(&contents).unwrap();
        // Other plugins have other numbers, which do not matter here.
        let masters = (0..=0xff).map(Slot::Normal).collect();
        let plugin = Plugin { name: String::new(), header, slot: Slot::Normal(0xff), masters };
        let (mut lands, mut sorts) = (Vec::new(), HashMap::new());
        visit(items, &plugin, &mut lands, &mut sorts);
        for (id, sort) in &sorts {
            assert!(sort.textures.is_some(), "{id:?} has no textures");
        }
        let has_gaps =
            |quarter: &Quarter| quarter.layers.iter().skip_while(|layer| layer.is_some()).any(Option::is_some);
        let gaps = lands.iter().flat_map(|land| &land.quarters).filter(|quarter| has_gaps(quarter)).count();
        println!("{}: {} land, {gaps} quarters with missing layers", path.display(), lands.len());
        count += lands.len();
        data::each(&lands, |land| compare(land, 0.0, |ground| sorts.get(&ground.id).and_then(|sort| sort.textures)));
    }
    assert!(count > 1000, "only {count}");
}

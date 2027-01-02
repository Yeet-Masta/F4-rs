//! What land is made of, and places on it.

use f4_core::{maths::Sphere, random::Random};
use f4_forms::{
    FormId, Link,
    land::{Land, Layer, Quarter},
    landscape::GroundTexture,
    material::TextureSet,
};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_scene::land::{
    Ground,
    extra::{is_within, touched},
};
use glam::{Vec2, Vec3};

const POINTS: usize = Quarter::POINTS;
const LAYERS: usize = Quarter::LAYERS;

/// Where a land has its flags and what is only there while it is loaded.
const FLAGS: usize = 0x28;
const LOADED: usize = 0x40;
/// Where that has the amounts, the shapes of the quarters, the ground below and the layers, and the square.
const AMOUNTS: usize = 0x1230;
const SHAPES: usize = 0;
const BELOW: usize = 0x63c0;
const ABOVE: usize = 0x63e0;
const SQUARE: usize = 0x6560;
const SIZE: usize = 0x6578;
/// The default ground of the game, and where ground has its textures.
const DEFAULT_GROUND: usize = 0x1_459d_6b78;
const TEXTURES: usize = 0x20;

/// How many sorts of ground there are, and sets of textures for them. 0 is the default ground.
const SORTS: u32 = 9;
const SETS: u32 = 6;

/// A land of the game with a single quarter that has something.
struct Theirs {
    land: Box<Memory>,
    loaded: Vec<u64>,
    sorts: Vec<Box<Memory>>,
    quarter: usize,
}

impl Theirs {
    fn new(game: &Game, quarter: usize, ours: &Quarter) -> Self {
        let sorts: Vec<_> = (0..SORTS)
            .map(|sort| {
                let mut ground = Memory::new();
                ground.set(TEXTURES, set_of(sort) as usize);
                ground
            })
            .collect();
        // SAFETY: the game has the address of its default ground there.
        unsafe { *game.global::<usize>(DEFAULT_GROUND) = sorts[0].address() };
        let mut theirs = Self { land: Memory::new(), loaded: vec![0; SIZE / 8], sorts, quarter };
        // It is loaded, so that the game does not read it.
        theirs.land.set(FLAGS, 8_u32);
        theirs.land.set(LOADED, theirs.loaded.as_ptr() as usize);
        theirs.put(BELOW + quarter * 8, theirs.address(ours.texture));
        for (place, layer) in ours.layers.iter().enumerate() {
            let Some(layer) = layer else { continue };
            theirs.put(ABOVE + (quarter * LAYERS + place) * 8, theirs.address(layer.texture));
            for (point, &amount) in layer.amounts.iter().enumerate() {
                theirs.put(AMOUNTS + (quarter * POINTS + point) * LAYERS + place, amount);
            }
        }
        theirs
    }

    fn put<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= SIZE);
        // SAFETY: just checked that it is inside.
        unsafe { self.loaded.as_mut_ptr().byte_add(offset).cast::<T>().write(value) };
    }

    fn take<T: Copy>(&self, offset: usize) -> T {
        assert!(offset + size_of::<T>() <= SIZE);
        // SAFETY: as above.
        unsafe { self.loaded.as_ptr().byte_add(offset).cast::<T>().read_volatile() }
    }

    /// The default ground has no address in a quarter.
    fn address(&self, ground: Option<Link<GroundTexture>>) -> usize {
        ground.map_or(0, |ground| self.sorts[ground.id.0 as usize].address())
    }

    /// Whether the game has the same now.
    fn compare(&self, ours: &Quarter) {
        for (place, layer) in ours.layers.iter().enumerate() {
            let ground = layer.as_ref().map_or(0, |layer| self.address(layer.texture));
            assert_eq!(ground, self.take::<usize>(ABOVE + (self.quarter * LAYERS + place) * 8));
            for point in 0..POINTS {
                let amount = layer.as_ref().map_or(0, |layer| layer.amounts[point]);
                let theirs: u8 = self.take(AMOUNTS + (self.quarter * POINTS + point) * LAYERS + place);
                assert_eq!(amount, theirs, "layer {place} at {point}");
            }
        }
    }
}

/// The textures of a sort of ground. Some have the same.
fn set_of(sort: u32) -> u32 {
    0x900 + sort % SETS
}

fn textures(ground: Option<Link<GroundTexture>>) -> Option<Link<TextureSet>> {
    FormId(set_of(ground.map_or(0, |ground| ground.id.0))).link()
}

fn any_quarter(random: &mut Random) -> Quarter {
    let mut ground = || FormId(random.below(SORTS)).link();
    let texture = ground();
    // In the game, a layer with the default ground is an empty one.
    let mut sorts: Vec<_> = (0..LAYERS).map(|_| ground()).collect();
    let most = random.below(LAYERS as u32 + 1) as usize;
    for place in 0..LAYERS {
        if place >= most || sorts[..place].contains(&sorts[place]) {
            sorts[place] = None;
        }
    }
    let rare = random.below(3) == 0;
    let layer = |texture: Link<GroundTexture>| {
        let mut amounts = Box::new([0; POINTS]);
        for _ in 0..if rare { 2 } else { 20 } {
            amounts[random.below(POINTS as u32) as usize] = [1, 127, 128, 255][random.below(4) as usize];
        }
        Layer { texture: Some(texture), amounts }
    };
    let layers: Vec<_> = sorts
        .into_iter()
        .map({
            let mut layer = layer;
            move |sort| sort.map(&mut layer)
        })
        .collect();
    Quarter { texture, layers: layers.try_into().unwrap() }
}

#[test]
#[ignore = "needs the game's executable"]
fn ground_is_found_and_added_the_same() {
    let game = game();
    let mut random = Random::new(1);
    let mut counts = [0; 2];
    for _ in 0..1500 {
        let mut ours = any_quarter(&mut random);
        let quarter = random.below(4) as usize;
        let theirs = Theirs::new(&game, quarter, &ours);
        let land = theirs.land.address();
        for _ in 0..8 {
            let sort = 1 + random.below(SORTS - 1);
            let ground = Link::new(FormId(sort));
            let address = theirs.address(Some(ground));
            let none = |place: Option<usize>| place.map_or(-1, |place| place as i32);
            let found = call!(game, 0x1_4039_d910, fn(usize, u8, usize) -> i32, land, quarter as u8, address);
            assert_eq!(none(ours.layer_of(ground)), found);
            let free = call!(game, 0x1_4039_d960, fn(usize, u8, usize) -> i32, land, quarter as u8, address);
            assert_eq!(none(ours.free_layer(ground, textures)), free);
            counts[usize::from(free >= 0)] += 1;
            let [layer, point] = [random.below(14), random.below(POINTS as u32 + 2)];
            let amount = call!(
                game,
                0x1_4039_dcd0,
                fn(usize, u8, u16, u16) -> f32,
                land,
                quarter as u8,
                point as u16,
                layer as u16
            );
            assert_eq!(ours.amount(layer as usize, point as usize).to_bits(), amount.to_bits());
            if random.below(8) == 0 {
                let least = [0.0, 0.5, 1.0, 3.0][random.below(4) as usize];
                let is_changed = call!(game, 0x1_4039_ed80, fn(usize, u8, f32) -> bool, land, quarter as u8, least);
                assert_eq!(ours.remove_rare(least), is_changed);
            } else {
                let amount = [-1.0, 0.0, 0.0005, 0.25, 0.7, 1.0, 2.0, f32::NAN][random.below(8) as usize];
                ours.add_amount(ground, point as usize, amount, textures);
                call!(
                    game,
                    0x1_4039_e3c0,
                    fn(usize, u8, u16, usize, f32),
                    land,
                    quarter as u8,
                    point as u16,
                    address,
                    amount
                );
            }
            theirs.compare(&ours);
        }
        // SAFETY: as in `Theirs::new`.
        unsafe { *game.global::<usize>(DEFAULT_GROUND) = 0 };
    }
    println!("{counts:?} without and with room");
    assert!(counts.iter().all(|&count| count > 500));
}

#[test]
#[ignore = "needs the game's executable"]
fn land_says_the_same_about_its_detail() {
    let game = game();
    let mut land = Memory::new();
    let mut ours = Land::default();
    for flags in 0..=0xff {
        ours.flags = flags;
        land.set(FLAGS, flags);
        let theirs = call!(game, 0x1_403a_6d30, fn(usize) -> u32, land.address());
        assert_eq!(u32::from(ours.is_detailed()), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn points_are_within_the_same_areas() {
    let game = game();
    let mut random = Random::new(1);
    let mut land = Memory::new();
    let mut loaded = vec![0_i32; SIZE / 4];
    land.set(LOADED, loaded.as_ptr() as usize);
    let mut counts = [0; 2];
    for _ in 0..20_000 {
        let square = [(); 2].map(|()| random.below(5) as i32 - 2);
        loaded[SQUARE / 4..][..2].copy_from_slice(&square);
        let point = [(); 2].map(|()| (random.below(9) as f32 - 4.0) * 512.0);
        let mut corner = [(); 4].map(|()| (random.below(33) as i32 - 16) * 512);
        if random.below(4) != 0 {
            corner = [
                corner[0].min(corner[2]),
                corner[1].max(corner[3]),
                corner[0].max(corner[2]),
                corner[1].min(corner[3]),
            ];
        }
        // Left, top, right and bottom of a `RECT`, where the top is the greater one.
        let [left, top, right, bottom] = corner;
        let point3 = [point[0], point[1], 0.0];
        let theirs = call!(
            game,
            0x1_403a_5e10,
            fn(usize, *const i32, *const f32) -> bool,
            land.address(),
            corner.as_ptr(),
            point3.as_ptr()
        );
        let area = [[left, bottom], [right, top]].map(|corner| Vec2::from(corner.map(|side| side as f32)));
        assert_eq!(is_within(square, Vec2::from(point), area), theirs);
        counts[usize::from(theirs)] += 1;
    }
    println!("{counts:?} outside and inside");
    assert!(counts.iter().all(|&count| count > 1000));
}

#[test]
#[ignore = "needs the game's executable"]
fn spheres_touch_the_same_quarters() {
    /// Where a shape has the sphere around it in the world.
    const BOUND: usize = 0xb0;
    /// Where a node has its children. Here the only child of each is the node itself.
    const CHILDREN: usize = 0x128;
    extern "win64" fn note(shape: usize, found: *mut Vec<usize>) {
        // SAFETY: the test passes a list.
        unsafe { (*found).push(shape) };
    }
    let game = game();
    let mut random = Random::new(1);
    let mut any = |most: u32| random.below(most) as f32;
    let mut count = 0;
    for _ in 0..5000 {
        let bounds: [Sphere; 4] =
            std::array::from_fn(|_| Sphere { center: Vec3::new(any(40), any(40), any(4)), radius: any(20) });
        let sphere = Sphere { center: Vec3::new(any(40), any(40), any(4)), radius: any(20) };
        let mut shapes: Vec<_> = bounds.iter().map(|_| Memory::new()).collect();
        let mut land = Memory::new();
        let mut loaded = vec![0_usize; SIZE / 8];
        for (place, (shape, bound)) in shapes.iter_mut().zip(&bounds).enumerate() {
            shape.set(BOUND, [bound.center.x, bound.center.y, bound.center.z, bound.radius]);
            loaded[SHAPES / 8 + place] = shape.address();
            shape.set(CHILDREN, std::ptr::from_ref(&loaded[SHAPES / 8 + place]) as usize);
        }
        land.set(FLAGS, 8_u32);
        land.set(LOADED, loaded.as_ptr() as usize);
        let sphere_of_game = [sphere.center.x, sphere.center.y, sphere.center.z, sphere.radius, 0.0];
        let mut found = Vec::new();
        call!(
            game,
            0x1_403a_5fd0,
            fn(usize, *const f32, extern "win64" fn(usize, *mut Vec<usize>), *mut Vec<usize>),
            land.address(),
            sphere_of_game.as_ptr(),
            note,
            &raw mut found
        );
        let grounds = bounds.map(|bound| Ground { corners: Vec::new(), bound, textures: Vec::new() });
        let ours: Vec<_> = touched(&grounds, sphere).map(|(place, _)| shapes[place].address()).collect();
        assert_eq!(ours, found);
        count += found.len();
    }
    println!("{count} quarters");
    assert!((1000..19_000).contains(&count));
}

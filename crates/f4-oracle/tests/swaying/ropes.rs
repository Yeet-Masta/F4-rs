use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, MutexGuard, Once, PoisonError},
};

use f4_forms::{effect::Spline, placed::Wire};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_render::Features;
use f4_scene::ropes::{Rope, RopeSettings, Tube, curve::Curve};
use glam::Vec3;
use proptest::{prelude::*, test_runner::TestCaseError};

use super::{bits, check_close, list, of_sphere, prepare_tables, set_list};

/// `BendableSpline::GenerationParams`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Params {
    ends: [Vec3; 2],
    thickness: f32,
    piece_length: f32,
    piece_growth: f32,
    slack: f32,
    swing_rate: f32,
    swing: f32,
    is_loose: bool,
    tiles: f32,
    color: [f32; 3],
    sides: u16,
    flat_axis: u8,
    stretches_picture: bool,
}

const _: () = assert!(size_of::<Params>() == 72);

impl Params {
    fn new(rope: &Rope) -> Self {
        const NONE: u8 = 0xff;
        let Rope { ends, thickness, piece_length, piece_growth, slack, .. } = *rope;
        let Rope { swing_rate, swing, is_loose, tiles, color, sides, stretches_picture, .. } = *rope;
        Self {
            ends,
            thickness,
            piece_length,
            piece_growth,
            slack,
            swing_rate,
            swing,
            is_loose,
            tiles,
            color,
            sides,
            flat_axis: NONE,
            stretches_picture,
        }
    }
}

/// The corners as the game gives them to the graphics card: in a list for each part.
#[derive(Clone, Debug, Default)]
struct Shape {
    triangles: Vec<u16>,
    positions: Vec<f32>,
    texture: Vec<f32>,
    normals: Vec<f32>,
    around: Vec<f32>,
    along: Vec<f32>,
    colors: Vec<f32>,
    /// Features, how often the picture is repeated, and how fast it swings.
    look: Option<(u64, [f32; 2], f32)>,
}

static MADE: Mutex<Option<Shape>> = Mutex::new(None);

fn made() -> MutexGuard<'static, Option<Shape>> {
    MADE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stands for `IRendererResourceManager::CreateTriShape`, and keeps what it gets.
#[expect(clippy::too_many_arguments, reason = "the original has them")]
unsafe extern "win64" fn create_shape(
    _: usize,
    triangles: u32,
    indices: *const u16,
    corners: u32,
    positions: *const f32,
    texture: *const f32,
    _: usize,
    normals: *const f32,
    around: *const f32,
    along: *const f32,
    colors: *const f32,
) -> *const Memory {
    let corners = corners as usize;
    // SAFETY: the game has lists with these lengths.
    let list = |items: *const f32, size: usize| unsafe { std::slice::from_raw_parts(items, corners * size) }.to_vec();
    let shape = Shape {
        // SAFETY: as above.
        triangles: unsafe { std::slice::from_raw_parts(indices, triangles as usize * 3) }.to_vec(),
        positions: list(positions, 3),
        texture: list(texture, 2),
        normals: list(normals, 3),
        around: list(around, 3),
        along: list(along, 3),
        colors: list(colors, 4),
        look: None,
    };
    *made() = Some(shape);
    Box::leak(Memory::new())
}

/// Stands for `BSShaderProperty::SetMaterial`. Each shader has its own here, which may be empty.
unsafe extern "win64" fn set_material(property: *mut u8, _: usize, _: bool) {
    const MATERIAL: usize = 0x58;
    // SAFETY: every shader has its material there.
    unsafe { property.add(MATERIAL).cast::<*const Memory>().write_unaligned(Box::leak(Memory::new())) };
}

/// Stands for `BSLightingShaderProperty::MakeValidForRendering`, and keeps the look of the rope.
unsafe extern "win64" fn finish(property: *const Memory, _: usize) {
    // SAFETY: a `BSLightingShaderProperty` with the material of `set_material`. One that does not swing ends before the
    // last number, but the memory of the game goes on.
    let look = unsafe {
        let property = property.cast::<u8>();
        let material = property.add(0x58).cast::<*const u8>().read();
        let swing_rate = property.add(0xf4).cast::<f32>().read();
        (property.add(0x30).cast::<u64>().read(), material.add(0x1c).cast::<[f32; 2]>().read(), swing_rate)
    };
    if let Some(shape) = &mut *made() {
        shape.look = Some(look);
    }
}

/// The game, which gives its ropes to the functions above.
fn rope_maker() -> MutexGuard<'static, Game> {
    const RESOURCES: usize = 0x1_45c0_8f08;
    const SET_MATERIAL: usize = 0x1_427b_c560;
    const FINISH: usize = 0x1_427c_cb70;
    const LOAD_TEXTURES: usize = 0x1_427c_d200;
    static READY: Once = Once::new();
    let mut game = game();
    prepare_tables(&game);
    READY.call_once(|| {
        // SAFETY: the signatures of what is replaced. No other test here needs these.
        unsafe {
            game.replace(SET_MATERIAL, set_material as *const c_void);
            game.replace(FINISH, finish as *const c_void);
            game.replace(LOAD_TEXTURES, nothing as *const c_void);
        }
    });
    let mut functions = [nothing as *const c_void; 64];
    functions[1] = create_shape as *const c_void;
    let manager = Box::leak(Box::new(ptr::from_ref(Box::leak(Box::new(functions)))));
    // SAFETY: the pointer to the manager. Meshes get theirs when they are loaded, and that one is only asked for shapes
    // that are skipped.
    unsafe { game.global::<*const c_void>(RESOURCES).write(ptr::from_ref(manager).cast()) };
    game
}

/// The shape that the game makes of a rope, or nothing if it makes none.
fn original(rope: &Rope, settings: u32, has_texture: bool) -> (Option<Shape>, RopeSettings) {
    const CREATE: usize = 0x1_41cd_9200;
    type Create = unsafe extern "win64" fn(*const Memory, *const Params, *const Memory, bool, bool);
    let game = rope_maker();
    let settings = game.settings(settings);
    let functions = [nothing as *const c_void; 128];
    let [mut node, mut textures] = [(); 2].map(|()| Memory::new());
    node.set(0, functions.as_ptr());
    textures.set(0, functions.as_ptr());
    textures.set(8, 100_u32);
    let textures = if has_texture { &raw const *textures } else { ptr::null() };
    let params = Params::new(rope);
    *made() = None;
    // SAFETY: the signature of `BendableSpline::CreateInstance`, whose objects have all that it reads.
    unsafe { game.function::<Create>(CREATE)(&raw const *node, &raw const params, textures, false, false) };
    let shape = made().take();
    drop(game);
    (shape, settings)
}

fn point() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-2048.0_f32..2048.0).prop_map(Vec3::from)
}

fn rope() -> impl Strategy<Value = Rope> {
    let form = (1.0_f32..40.0, 0.0_f32..2.0, 1_u16..13, prop::array::uniform3(0.0_f32..1.0), any::<[bool; 2]>());
    let pieces = (prop_oneof![Just(0.0_f32), 16.0_f32..256.0], prop_oneof![Just(1.0_f32), 1.0_f32..1.5]);
    let wind = (prop_oneof![Just(0.0_f32), 0.0_f32..4.0], 0.0_f32..8.0, 0.125_f32..8.0);
    (point(), form, pieces, wind).prop_map(
        |(
            half,
            (thickness, slack, sides, color, [is_loose, stretches_picture]),
            pieces,
            (swing, swing_rate, tiles),
        )| {
            Rope {
                ends: [-half, half],
                thickness,
                piece_length: pieces.0,
                piece_growth: pieces.1,
                slack,
                swing_rate,
                swing,
                is_loose,
                tiles,
                color,
                sides,
                stretches_picture,
            }
        },
    )
}

fn check_shape(rope: &Rope, tube: &Tube, original: &Shape) -> Result<(), TestCaseError> {
    /// Corners are this near each other, as a part of the length of the rope: each is a sum of numbers of that size.
    const NEAR: f32 = 1e-6;
    let [start, end] = rope.ends;
    let all = |part: fn(&f4_scene::ropes::Corner) -> [f32; 3]| tube.corners.iter().flat_map(part).collect::<Vec<_>>();
    prop_assert_eq!(tube.triangles.as_flattened(), &original.triangles);
    check_close(
        "position",
        &all(|corner| corner.position.to_array()),
        &original.positions,
        NEAR * start.distance(end).max(1.0),
    )?;
    let texture: Vec<_> = tube.corners.iter().flat_map(|corner| corner.texture.to_array()).collect();
    check_close("texture", &texture, &original.texture, 1e-6)?;
    // The positions are large, and a direction is a small difference of two.
    let fine = 8.0 * 2048.0 * f32::EPSILON / rope.thickness.min(1.0) + 1e-3;
    // For normals, the game has a table of square roots with 256 entries, which is not exact.
    check_close("normal", &all(|corner| corner.normal.to_array()), &original.normals, fine + 4e-3)?;
    // A short last piece has only a rough direction, as its corners are large numbers that are almost the same.
    let size = usize::from(rope.sides) + 1;
    let steps = tube.corners.iter().zip(&tube.corners[size..]).map(|(a, b)| a.position.distance(b.position));
    let steps: Vec<f32> = vec![1.0; size].into_iter().chain(steps.map(|step| step.min(1.0))).collect();
    let weighed = |list: Vec<f32>| list.iter().enumerate().map(|(at, part)| part * steps[at / 3]).collect::<Vec<_>>();
    let [along, around] = [all(|corner| corner.along.to_array()), all(|corner| corner.around.to_array())].map(weighed);
    check_close("along", &along, &weighed(original.along.clone()), fine)?;
    check_close("around", &around, &weighed(original.around.clone()), fine)?;
    let colors: Vec<_> = tube.corners.iter().flat_map(|corner| corner.color.to_array()).collect();
    check_close("color", &colors, &original.colors, 1e-3)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn ropes_have_the_same_corners(rope in rope(), has_texture: bool) {
        let (original, settings) = original(&rope, 0, has_texture);
        let tube = rope.tube(&settings, has_texture);
        let original = original.expect("its ends are not at the same place");
        check_shape(&rope, &tube, &original)?;
        let (features, uv_scale, swing_rate) = original.look.expect("every rope has a look");
        let known = Features::VERTEX_COLORS | Features::CAST_SHADOWS | Features::WIND | Features::PIPBOY_SCREEN;
        prop_assert_eq!(rope.features().bits(), features & known.bits());
        prop_assert_eq!(uv_scale, [rope.tiles, 1.0]);
        if rope.swings() {
            prop_assert_eq!(swing_rate, rope.swing_rate);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn curves_are_the_same(
        pulls in prop::collection::vec(point(), 1..8), samples in 1_u16..64,
        ways in prop::collection::vec(0.0_f32..30_000.0, 8), part in 0.0_f32..1.0,
    ) {
        let curve = Curve::new(pulls.clone(), samples);
        let game = game();
        let mut theirs = Memory::new();
        let mut source = Memory::new();
        // A `BSScrapArray` begins with its heap.
        set_list(&mut source, 8, &pulls);
        // SAFETY: the signature of `BSBezierCurve::GenerateCurve`, which copies the points.
        unsafe {
            let generate: unsafe extern "win64" fn(*const Memory, *const Memory, u32) = game.function(0x1_41cf_7ae0);
            generate(&raw const *theirs, &raw const *source, samples.into());
        }
        // With a single sample, the original reads in front of it, if it is asked for a place.
        check_curve(&game, &curve, &theirs, if samples == 1 { &[] } else { &ways })?;
        let mut at = Vec3::ZERO;
        // SAFETY: the signature of `BSBezierCurve::GetPosition`.
        unsafe {
            let position: unsafe extern "win64" fn(*const Memory, *mut Vec3, f32) = game.function(0x1_41cf_7b50);
            position(&raw const *theirs, &raw mut at, part);
        }
        prop_assert_eq!(bits(curve.at(part).to_array()), bits(at.to_array()));
        theirs.set(0, 0_usize);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn lines_are_the_same(points in prop::collection::vec(point(), 1..8), ways in prop::collection::vec(0.0_f32..20_000.0, 8)) {
        let (mut curve, game, theirs) = (Curve::default(), game(), Memory::new());
        for point in points {
            curve.push(point);
            // SAFETY: the signature of `BSBezierCurve::AddSamplePoint`.
            unsafe {
                let add: unsafe extern "win64" fn(*const Memory, *const Vec3) = game.function(0x1_41cf_7ed0);
                add(&raw const *theirs, &raw const point);
            }
        }
        check_curve(&game, &curve, &theirs, &ways)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn records_make_the_same_ropes(
        half in point(), (thickness, slack, is_loose) in (1.0_f32..40.0, 0.0_f32..2.0, any::<bool>()),
        (tiles, slices, flags) in (0.0_f32..4.0, 1_u16..12, 0_u16..4),
        color in prop::array::uniform3(0.0_f32..1.0), (wind_sensibility, flexibility) in (0.0_f32..4.0, 0.0_f32..4.0),
        has_wire: bool, seed in 0_u32..40,
    ) {
        let form = Spline { tiles, slices, flags, color, wind_sensibility, flexibility, textures: None };
        // As far as meshes of settlements go. The sum for the length takes long otherwise.
        let wire = Wire { slack, thickness, half_extents: half * 0.25, is_loose };
        let wire = has_wire.then_some(wire);
        let (theirs, settings) = original_record(&form, wire.as_ref(), seed);
        let ours = Params::new(&Rope::new(&form, wire.as_ref(), &settings));
        prop_assert_eq!(format!("{ours:?}"), format!("{theirs:?}"));
    }
}

/// The length of a curve, its samples, and where it goes after some ways.
fn check_curve(game: &Game, curve: &Curve, theirs: &Memory, ways: &[f32]) -> Result<(), TestCaseError> {
    const SAMPLES: usize = 0x18;
    // SAFETY: the signatures of `QApproximateLength`, `GetPositionAtDistance` and `GetTangentAtDistance`, and a curve has
    // its samples there.
    unsafe {
        let length: unsafe extern "win64" fn(*const Memory) -> f32 = game.function(0x1_41cf_7ea0);
        prop_assert_eq!(curve.length(), length(theirs));
        let samples: Vec<_> =
            curve.samples().iter().map(|sample| sample.position.extend(sample.distance).to_array()).collect();
        prop_assert_eq!(samples, list::<[f32; 4]>(theirs, SAMPLES));
        let position: unsafe extern "win64" fn(*const Memory, f32, *mut Vec3) = game.function(0x1_41cf_7c40);
        let direction: unsafe extern "win64" fn(*const Memory, f32, *mut Vec3) = game.function(0x1_41cf_7e00);
        let whole = (!ways.is_empty()).then(|| curve.length());
        for way in ways.iter().copied().chain(whole) {
            let mut at = Vec3::NAN;
            position(theirs, way, &raw mut at);
            prop_assert_eq!(bits(curve.at_distance(way).to_array()), bits(at.to_array()), "after {}", way);
            let mut towards = Vec3::MAX;
            direction(theirs, way, &raw mut towards);
            prop_assert_eq!(curve.direction_at(way).unwrap_or(Vec3::MAX), towards, "after {}", way);
        }
    }
    Ok(())
}

/// What `TESObjectREFR::GetSplineGenerationParams` makes of a record and the data of a reference.
fn original_record(form: &Spline, wire: Option<&Wire>, seed: u32) -> (Params, RopeSettings) {
    const KIND: u8 = 0x35;
    let [mut reference, mut base, list] = [(); 3].map(|()| Memory::new());
    base.set(0x1a, KIND);
    base.set(0x68, form.tiles);
    base.set(0x6c, [form.slices, form.flags]);
    base.set(0x70, form.color);
    base.set(0x7c, [form.wind_sensibility, form.flexibility]);
    reference.set(0xe0, base.address());
    reference.set(0x100, list.address());
    let mut params = Params::new(&Rope::default());
    let game = game();
    let settings = game.settings(seed);
    // SAFETY: the signatures of the constructor of `ExtraDataList`, of its `SetBendableSplineInfo`, and of
    // `GetSplineGenerationParams`.
    unsafe {
        game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4008_0750)(&raw const *list);
        if let Some(Wire { slack, thickness, half_extents, is_loose }) = wire {
            let set: unsafe extern "win64" fn(*const Memory, *const f32, *const f32, *const Vec3, *const bool) =
                game.function(0x1_4009_a800);
            set(&raw const *list, thickness, slack, half_extents, is_loose);
        }
        let get: unsafe extern "win64" fn(*const Memory, *mut Params) = game.function(0x1_4040_b230);
        get(&raw const *reference, &raw mut params);
    }
    (params, settings)
}

#[test]
#[ignore = "needs the game's executable"]
fn special_ropes_are_the_same() {
    let hanging = Rope { slack: 0.5, swing: 1.0, ..Rope::default() };
    let ends = |start: Vec3, end: Vec3| Rope { ends: [start, end], ..hanging };
    let (middle, none) = (Vec3::new(0.0, 0.0, 100.0), ends(Vec3::ONE, Vec3::ONE));
    assert!(original(&none, 0, false).0.is_none() && none.tube(&RopeSettings::default(), false) == Tube::default());
    for rope in [
        ends(middle, -middle),
        ends(-middle, middle),
        ends(-Vec3::X * 100.0, Vec3::X * 100.0),
        // So short that it has the fewest pieces.
        Rope { piece_length: 1000.0, ..ends(-Vec3::Y, Vec3::Y) },
        Rope { piece_length: 9.0, piece_growth: 1.25, ..ends(-Vec3::ONE * 90.0, Vec3::ONE * 90.0) },
    ] {
        let (original, settings) = original(&rope, 0, false);
        let mut original = original.expect("it has a length");
        let tube = rope.tube(&settings, false);
        if rope.ends[0].truncate() == rope.ends[1].truncate() {
            // It does not sag, and the game divides 0 by 0.
            assert!(original.colors.iter().any(|color| color.is_nan()));
            original.colors.iter_mut().filter(|color| !color.is_finite()).for_each(|color| *color = 0.0);
        }
        check_shape(&rope, &tube, &original).unwrap_or_else(|error| panic!("{rope:?}: {error}"));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_sphere_around_a_rope_is_the_same() {
    let rope = Rope { ends: [-Vec3::ONE * 80.0, Vec3::ONE * 80.0], slack: 0.5, ..Rope::default() };
    let tube = rope.tube(&RopeSettings::default(), false);
    let positions: Vec<Vec3> = tube.corners.iter().map(|corner| corner.position).collect();
    let mut bound = [0.0_f32; 4];
    // SAFETY: the signature of `NiBound::ComputeFromData`.
    unsafe {
        let compute: unsafe extern "win64" fn(*mut [f32; 4], i32, *const Vec3) = game().function(0x1_41bb_1a90);
        compute(&raw mut bound, positions.len() as i32, positions.as_ptr());
    }
    assert_eq!(of_sphere(tube.bound), bound);
}

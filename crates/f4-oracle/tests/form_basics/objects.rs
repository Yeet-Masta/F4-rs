//! Objects: how large they are, whether they are only markers, and files that belong to their models.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Record};
use f4_forms::{
    Form, FormType,
    form::file_names::{directional_material, distant_model, far_model, normal_map},
    furnishing::Static,
    load_order::{Plugin, Slot},
    record::Origin,
};
use glam::Vec3;

use super::{Object, alone, call, locked, memory, read, samples::SAMPLES, shared, write};

pub const STAND_INS: [(usize, *const c_void); 4] = [
    (0x1_41c9_6fb0, has_no_texture as *const c_void),
    (0x1_4013_7540, file_exists as *const c_void),
    (0x1_4032_3890, model_of_reference as *const c_void),
    (0x1_403f_8540, scale_of_reference as *const c_void),
];

/// The file that the game looked for, and the model that it takes for the one of a reference.
static WANTED: Mutex<String> = Mutex::new(String::new());
static MODEL: Mutex<Option<CString>> = Mutex::new(None);
/// The bits of the size of a reference.
static SCALE: AtomicU32 = AtomicU32::new(0);

extern "win64" fn file_exists(path: *const c_char) -> bool {
    *locked(&WANTED) = shared::text(path);
    false
}

/// Stands in for what asks the archives for a texture.
extern "win64" fn has_no_texture(_: Object, _: Object) -> bool {
    false
}

extern "win64" fn model_of_reference(_: Object, _: Object) -> *const c_char {
    locked(&MODEL).as_ref().map_or(c"".as_ptr(), |model| model.as_ptr())
}

extern "win64" fn scale_of_reference(_: Object) -> f32 {
    f32::from_bits(SCALE.load(Relaxed))
}

#[test]
#[ignore = "needs the game's executable"]
fn objects_are_as_large() {
    const CORNERS: [usize; 2] = [0x1_4032_50f0, 0x1_4032_5130];
    const RADIUS: usize = 0x1_4032_5170;
    const GROUND_RADIUS: usize = 0x1_4032_51c0;
    const BOUNDS: usize = 0x20;

    let game = alone();
    let form = game.create_form(Static::TAG).unwrap().address;
    let mut ours = Form::<Static>::default();
    let mut random = Random::new(9);
    for round in 0..20_000 {
        // Some as in the game, and some of any size.
        let most = if round % 2 == 0 { 0x200 } else { 0x1_0000 };
        let bounds: [[i16; 3]; 2] = [(); 2].map(|()| [(); 3].map(|()| random.below(most) as i16));
        write(form, BOUNDS, bounds);
        ours.bounds = Some(bounds);
        let corners = CORNERS.map(|address| {
            let mut corner = [0.0_f32; 3];
            call!(game, address, fn(Object, *mut [f32; 3]), form, &raw mut corner);
            Vec3::from_array(corner)
        });
        assert_eq!(ours.corners(), corners);
        let radius = call!(game, RADIUS, fn(Object) -> f32, form);
        let ground_radius = call!(game, GROUND_RADIUS, fn(Object) -> f32, form);
        // The square root of a negative sum is none, whatever its bits.
        let bits = |number: f32| if number.is_nan() { None } else { Some(number.to_bits()) };
        assert_eq!(bits(ours.radius()), bits(radius), "{bounds:?}");
        assert_eq!(bits(ours.ground_radius()), bits(ground_radius), "{bounds:?}");
    }

    // The box is read from its field, whatever the type.
    let bounds = [[1_i16, -2, 3], [-4, 5, -6]];
    let bytes: Vec<u8> = bounds.as_flattened().iter().flat_map(|number| number.to_le_bytes()).collect();
    let data = [&b"OBND\x0C\0"[..], &bytes].concat();
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let origin = Origin { plugin: &plugin, texts: None };
    let (ours, _) = Form::<Static>::read(&Record::new(Static::TAG, 0x800, 131, &data), origin, None).unwrap();
    let theirs = game.load_form(Static::TAG, 131, &data).address;
    assert_eq!((ours.bounds, read(theirs, BOUNDS)), (Some(bounds), bounds));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_objects_are_markers() {
    const IS_MARKER: usize = 0x1_4032_3650;
    const HIDES_WHAT_IS_BEHIND: usize = 0x1_4032_3720;
    /// Where the game has the forms of walls, rooms and ways between rooms, and their numbers.
    const WALLS: [(usize, u32); 3] = [(0x1_459d_6ef8, 0x17), (0x1_459d_6f00, 0x1F), (0x1_459d_6f08, 0x20)];

    let samples = &*SAMPLES;
    let game = alone();
    let (mut markers, mut others) = (0, 0);
    for raw in samples.of(|tag| {
        matches!(
            &tag.0,
            b"STAT" | b"ACTI" | b"LIGH" | b"TXST" | b"SOUN" | b"ASPC" | b"IDLM" | b"MISC" | b"DOOR" | b"FURN" | b"ARMO"
        )
    }) {
        let form = raw.load(&game);
        for (place, id) in WALLS {
            // SAFETY: the game has a pointer there.
            unsafe { *game.global::<Object>(place) = if raw.id.0 == id { form } else { 0 } };
        }
        let ours = samples.forms.is_marker(raw.id);
        assert_eq!(ours, call!(game, IS_MARKER, fn(Object) -> bool, form), "{} {}", raw.tag, raw.id);
        let hides = call!(game, HIDES_WHAT_IS_BEHIND, fn(Object) -> bool, form);
        assert_eq!(WALLS.iter().any(|&(_, id)| id == raw.id.0), hides);
        *(if ours { &mut markers } else { &mut others }) += 1;
    }
    println!("{markers} markers, {others} others");
    assert!(markers > 100 && others > 100);
    for (place, _) in WALLS {
        // SAFETY: as above.
        unsafe { *game.global::<Object>(place) = 0 };
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn files_have_the_same_names() {
    const FAR_MODEL: usize = 0x1_4016_0680;
    const DISTANT_MODEL: usize = 0x1_4032_5830;
    const DIRECTIONAL: usize = 0x1_4032_3a00;
    const DIRECTIONAL_FOR_SIZE: usize = 0x1_4032_3ac0;
    const NORMAL_MAP: usize = 0x1_4016_9330;
    const MOST: usize = 260;

    let game = alone();
    let read_text = |buffer: Object| shared::text(buffer as *const c_char);
    for model in ["Oak.nif", r"Trees\Oak.NIF", r"Old.Trees\Oak", "Oak", r"a.b\c.d.nif", "abcd"] {
        let field = [b"MODL", &(model.len() as u16 + 1).to_le_bytes()[..], model.as_bytes(), b"\0"].concat();
        let form = game.load_form(Static::TAG, 131, &field).address;
        let buffer = memory(MOST);
        call!(game, FAR_MODEL, fn(Object, Object), buffer, form);
        assert_eq!(far_model(model), read_text(buffer));
        // For a shorter name, the game cuts off a part of the folder.
        if model.len() > 4 {
            call!(game, DISTANT_MODEL, fn(Object) -> bool, form);
            assert_eq!(distant_model(model), Some(locked(&WANTED).clone()));
        }

        let c_model = CString::new(model).unwrap();
        *locked(&MODEL) = Some(c_model.clone());
        for in_single_pass in [false, true] {
            call!(game, DIRECTIONAL, fn(Object, Object, Object, bool), form, 0, buffer, in_single_pass);
            assert_eq!(directional_material(model, None, in_single_pass), read_text(buffer));
            for scale in [0.0_f32, 0.05, 0.333, 1.0, 1.25, 10.0] {
                SCALE.store(scale.to_bits(), Relaxed);
                call!(game, DIRECTIONAL_FOR_SIZE, fn(Object, Object, Object, bool), form, form, buffer, in_single_pass);
                assert_eq!(directional_material(model, Some(scale), in_single_pass), read_text(buffer));
            }
        }

        let result = memory(0x10);
        let normal = call!(game, NORMAL_MAP, fn(Object, *const c_char) -> Object, result, c_model.as_ptr());
        assert_eq!(normal_map(model), (normal != 0).then(|| read_text(normal)));
    }
}

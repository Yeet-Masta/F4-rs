//! Heads of people, compared with the finished ones in the archives and with the game.

use std::{
    collections::BTreeMap,
    fs,
    num::NonZero,
    pin::pin,
    sync::{Mutex, OnceLock},
    task::{Context, Poll, Waker},
    thread,
};

use f4_core::{maths::Transform, name::Name};
use f4_formats::{
    face::FaceShape,
    nif::{
        Block, Nif,
        material::{Feature, LightingShader},
        shape::{SegmentedTriShape, Segments, TriShape, VertexPart},
    },
    plugin,
    shader::read_shaders,
};
use f4_forms::{
    Form, Forms, Link,
    color::ColorLook,
    head::HeadPart,
    inheritance::People,
    load_order::{ADD_ONS, Found, LoadOrder},
    person::{BoneShape, Person, PersonStats, Tint, TintLook},
    race::{RaceNumbers, TintColor, TintFiles},
    vitals::VitalSettings,
};
use f4_oracle::{data, game::game, numbers::many_cases, shading::Memory};
use f4_platform::files::{Files, Settings};
use f4_render::shader::{BindingKind, Dimension, Program, Stage, translate};
use f4_scene::head::{
    BoneChange, FinishedHead, HeadMaker, HeadSettings, Piece, RegionBone, Source, apply_change, face_owner, finished,
    hide_covered, parts,
    tints::{Layer, Mixing, Paint, Point, Sample, body_tint, layers},
};
use glam::{Mat3, Quat, Vec2, Vec3};
use half::f16;
use proptest::{prelude::*, test_runner::TestRunner};
use wgpu::{
    util::{DeviceExt, TextureDataOrder},
    *,
};

/// The plugins and archives of the owner's `Data` folder.
struct Owned {
    order: LoadOrder,
    forms: Forms,
    files: Files,
}

fn owned() -> &'static Owned {
    static OWNED: OnceLock<Owned> = OnceLock::new();
    OWNED.get_or_init(|| {
        let mut contents = BTreeMap::new();
        let found = data::files("esm").into_iter().map(|path| {
            let data = fs::read(&path).unwrap();
            let (header, _) = plugin::read(&data).unwrap();
            let written = path.metadata().unwrap().modified().unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            contents.insert(name.clone(), data);
            Found { name, written, header }
        });
        let order = LoadOrder::new(found.collect(), &[], "").unwrap();
        let mut forms = Forms::default();
        for plugin in order.plugins() {
            forms.load(plugin, &contents[&plugin.name], None).unwrap();
        }
        let mut files = Files::new(data::folder());
        files.add_all(&Settings::default(), &ADD_ONS, &[]).unwrap();
        Owned { order, forms, files }
    })
}

fn people() -> &'static People<'static> {
    static PEOPLE: OnceLock<People<'static>> = OnceLock::new();
    PEOPLE.get_or_init(|| People::new(&owned().forms, 1, VitalSettings::default()))
}

/// The finished head of somebody, if the game would take one. All plugins here are the game's own.
fn finished_head(person: &Form<Person>) -> Option<FinishedHead> {
    let Owned { order, forms, .. } = owned();
    let plugin = &order.plugins()[(person.id.0 >> 24) as usize];
    let source = Source { made_by: plugin, changed_by: plugin, creations: &[] };
    finished(person, source, forms, &HeadSettings::default())
}

/// Everybody whose race has faces, and who has the own one.
fn people_with_own_faces() -> Vec<&'static Form<Person>> {
    let forms = &owned().forms;
    let all = forms.people.iter().filter_map(|person| people().get(person.id));
    let has_face = |person: &&Form<Person>| {
        let race = person.data.race.and_then(|race| forms.get(race));
        let has_race = race.is_some_and(|race| race.data.numbers.flags & RaceNumbers::HAS_FACE_SKELETON != 0);
        has_race && face_owner(person, people()).id == person.id
    };
    all.filter(has_face).collect()
}

fn corners(shape: &TriShape) -> Vec<Vec3> {
    let layout = shape.geometry.layout;
    let at = layout.offset(VertexPart::Position).unwrap();
    assert!(!layout.has_full_precision());
    let number = |bytes: &[u8]| f16::from_le_bytes([bytes[0], bytes[1]]).to_f32();
    let corners = shape.vertices.chunks_exact(layout.size()).map(|corner| &corner[at..]);
    corners.map(|corner| Vec3::new(number(corner), number(&corner[2..]), number(&corner[4..]))).collect()
}

/// The bytes that say where the surface faces.
fn normals(shape: &TriShape) -> Option<Vec<&[u8]>> {
    let at = shape.geometry.layout.offset(VertexPart::Normal)?;
    Some(shape.vertices.chunks_exact(shape.geometry.layout.size()).map(|corner| &corner[at..at + 3]).collect())
}

/// How far the corners of parts are from where the files have them.
#[derive(Default)]
struct Distances {
    /// The largest distance of each part, by its kind.
    largest: BTreeMap<u32, Vec<f32>>,
    /// How many corners there are, and how many are more than a hundredth away.
    corners: usize,
    away: usize,
}

/// A file as texts compare it: without the folder, and with one kind of slash.
fn file_name(path: &str) -> String {
    path.to_ascii_lowercase()
        .replace('/', r"\")
        .trim_start_matches(r"data\")
        .trim_start_matches(r"textures\")
        .to_owned()
}

fn same_look(piece: &Piece<'_>, look: &LightingShader, files: &[String], person: &Person, head: &FinishedHead) {
    let name = piece.part.name.unwrap();
    if let Some(line) = piece.look.palette_line {
        assert_eq!(look.palette_scale, line, "{name}");
    }
    let file = |place: usize| files.get(place).map(|file| file_name(file));
    match look.feature {
        Feature::Plain(4) if piece.look.is_face => {
            let ours = head.face.each_ref().map(|file| Some(file_name(file)));
            assert_eq!([0, 1, 7].map(file), ours, "{name}");
            return;
        }
        Feature::Skin(tint) => {
            assert!(tint.abs_diff_eq(glam::Vec4::from(person.looks.body_tint.map(f32::from)) / 255.0, 1e-6), "{name}");
            // Where the records name no file, that of the material stays.
            for (place, ours) in [(1, piece.look.skin.normal), (7, piece.look.skin.shine)] {
                assert!(ours.is_none() || file(place) == ours.map(file_name), "{name}: {:?} and {ours:?}", file(place));
            }
        }
        _ => {}
    }
    if let Some(color) = piece.look.color {
        assert_eq!(file(0), Some(file_name(color)), "{name}");
    }
}

/// Compares the head that we make with the one in the file.
fn same_head(maker: &mut HeadMaker<'_>, person: &Form<Person>, head: &FinishedHead, distances: &Mutex<Distances>) {
    let file = Nif::read(&owned().files.read(&head.mesh).unwrap()).unwrap();
    let theirs: BTreeMap<String, &TriShape> = file
        .blocks
        .iter()
        .filter_map(Block::shape)
        .map(|shape| (shape.geometry.placed.object.name.to_string(), shape))
        .collect();
    let pieces = maker.make(&person.data).unwrap();
    let mut names: Vec<_> = pieces.iter().map(|piece| piece.part.name.unwrap().to_string()).collect();
    names.sort();
    assert!(names.iter().eq(theirs.keys()), "{}: {names:?} and {:?}", person.id, theirs.keys());
    for piece in &pieces {
        let name = piece.part.name.unwrap().to_string();
        let (ours, theirs) = (piece.mesh.blocks.iter().find_map(Block::shape).unwrap(), theirs[&name]);
        assert_eq!(ours.geometry.placed.object.name.to_string(), name);
        assert_eq!(ours.triangles, theirs.triangles, "{}: {name}", person.id);
        assert_eq!(normals(ours), normals(theirs), "{}: {name}", person.id);
        let (ours, corners_there) = (corners(ours), corners(theirs));
        assert_eq!(ours.len(), corners_there.len(), "{}: {name}", person.id);
        let away: Vec<f32> = ours.iter().zip(&corners_there).map(|(ours, theirs)| ours.distance(*theirs)).collect();
        {
            let mut distances = distances.lock().unwrap();
            distances.corners += away.len();
            distances.away += away.iter().filter(|away| **away > 0.01).count();
            distances.largest.entry(piece.part.data.kind).or_default().push(away.into_iter().fold(0.0, f32::max));
        }
        let Some(Block::BSLightingShaderProperty(look)) = file.get(theirs.geometry.shader) else { continue };
        let Some(Block::BSShaderTextureSet(set)) = file.get(look.surface.textures) else { continue };
        let files: Vec<_> = set.textures.iter().map(|file| file.0.to_string()).collect();
        same_look(piece, look, &files, &person.data, head);
    }
}

#[test]
#[ignore = "needs the game's files"]
fn heads_are_as_the_finished_ones() {
    let Owned { forms, files, .. } = owned();
    let with_files: Vec<_> = people_with_own_faces()
        .into_iter()
        .filter_map(|person| Some((person, finished_head(person).filter(|head| files.exists(&head.mesh))?)))
        .collect();
    assert!(with_files.len() >= 1093, "only {}", with_files.len());
    let every = if std::env::var_os("F4_ALL_HEADS").is_some() { 1 } else { 5 };
    let distances = Mutex::new(Distances::default());
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(8);
    thread::scope(|scope| {
        for number in 0..threads {
            let (with_files, distances) = (&with_files, &distances);
            scope.spawn(move || {
                let mut maker = HeadMaker::new(forms, |path| files.read(path).ok());
                for (person, head) in with_files.iter().step_by(every).skip(number).step_by(threads) {
                    same_head(&mut maker, person, head, distances);
                }
            });
        }
    });

    let Distances { mut largest, corners, away } = distances.into_inner().unwrap();
    println!("{} heads, {away} of {corners} corners are more than 0.01 away", with_files.len().div_ceil(every));
    for (kind, distances) in &mut largest {
        distances.sort_by(f32::total_cmp);
        let at = |part: usize| distances[(distances.len() * part / 100).min(distances.len() - 1)];
        println!("kind {kind}: {} parts, half within {}, 90 % {}, all {}", distances.len(), at(50), at(90), at(100));
        let most = match kind {
            // Faces and eyes. Half floats of this size are 0.0078 apart. A single face, of a voice without a body, is further
            // away than that.
            1 | 2 => 0.04,
            // The files with the bones of some hair and beards were changed after the heads were made.
            0 | 3 | 4 => 1.0,
            _ => 0.1,
        };
        assert!(at(100) < most, "kind {kind}: {}", at(100));
        assert!(at(50) < 0.01, "kind {kind}: {}", at(50));
    }
    assert!(away * 40 < corners, "{away} of {corners}");
}

#[test]
#[ignore = "needs the game's files"]
fn the_editor_computed_the_same_skin() {
    let Owned { forms, files, .. } = owned();
    let mut count = 0;
    for person in people_with_own_faces() {
        if !finished_head(person).is_some_and(|head| files.exists(&head.mesh)) {
            continue;
        }
        let (ours, theirs) = (body_tint(&person.data, forms), person.data.looks.body_tint);
        // If there is no tint for the skin, or it has no strength, the editor left what was there before.
        let skin = [128, 128, 128, 255];
        assert!(ours == theirs || ours == skin, "{}: {ours:?} and {theirs:?}", person.id);
        count += usize::from(ours == theirs);
    }
    assert!(count >= 1080, "only {count}");
}

#[test]
#[ignore = "needs the game's files"]
fn all_people_of_the_game_have_a_finished_head() {
    let mut made = Vec::new();
    let mut count = 0;
    for person in people_with_own_faces() {
        let Some(head) = finished_head(person) else {
            made.push(person.name.unwrap().to_string());
            continue;
        };
        // Those who are only choices for the player have none, nor have those who are chosen from a list when they appear.
        let is_choice = person.data.stats.flags & PersonStats::HAS_OWN_FACE != 0;
        let has_one = owned().files.exists(&head.mesh);
        // The archives of add-ons can be missing.
        let is_here = person.id.0 >> 24 == 0;
        assert!(has_one || is_choice || person.data.templates.base.is_some() || !is_here, "{}", person.id);
        count += usize::from(has_one);
    }
    made.sort();
    for name in ["Player", "MQ101PlayerSpouseFemale", "MQ101PlayerSpouseMale", "ShaunChild"] {
        assert!(made.iter().any(|made| made.eq_ignore_ascii_case(name)), "{name} is not in {made:?}");
    }
    assert!(made.len() < 20 && count >= 1093, "{count}, and {made:?}");
}

/// An object of the game with a list of others.
fn list(addresses: &[usize]) -> Box<Memory> {
    let mut memory = Memory::new();
    for (place, address) in addresses.iter().enumerate() {
        memory.set(place * 8, *address);
    }
    memory
}

/// The colors of a tint as the game has them: a list at 0x30, whose members are 0x18 apart, and what it points to.
fn palette_of_game(colors: &[TintColor], forms: &Forms) -> (Box<Memory>, Vec<Box<Memory>>) {
    let (mut palette, mut list, mut all) = (Memory::new(), Memory::new(), Vec::new());
    for color in colors {
        let Some(form) = color.color.and_then(|color| forms.get(color)) else { continue };
        let (bytes, flags) = match form.data.look {
            ColorLook::Color(bytes) => (bytes, 0_u32),
            ColorLook::InPalette(line) => (line.to_le_bytes(), 2),
        };
        let mut object = Memory::new();
        object.set(0x30, bytes);
        object.set(0x40, flags);
        let at = all.len() * 0x18;
        list.set(at, object.address());
        list.set(at + 0x8, color.strength);
        list.set(at + 0xc, color.mixing);
        all.push(object);
    }
    palette.set(0x30, list.address());
    palette.set(0x40, all.len() as u32);
    all.push(list);
    (palette, all)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn colors_of_tints_are_mixed_the_same_way() {
    const SKIN: u16 = 12;
    let forms = &owned().forms;
    let mut kinds = [0; 5];
    for (race, sex) in forms.races.iter().flat_map(|race| [(race, 0), (race, 1)]) {
        for choice in race.data.heads[sex].tints.iter().flat_map(|group| &group.choices) {
            let TintFiles::Palette { file, colors, .. } = &choice.look else { continue };
            if choice.slot == SKIN {
                continue;
            }
            let (palette, _rest) = palette_of_game(colors, forms);
            let there = colors.iter().filter_map(|color| Some((color, forms.get(color.color?)?.data.look)));
            for (color, look) in there {
                let bytes = if let ColorLook::Color(bytes) = look { bytes } else { [0; 4] };
                for percent in
                    [1, 10, 25, 50, 75, 100, (color.strength * 100.0) as u8].into_iter().filter(|part| *part > 0)
                {
                    let strength = f32::from(percent) * 0.01;
                    // SAFETY: the signature of `Palette::GetBlendOpForColor`, which only reads the list.
                    let theirs = unsafe {
                        let mixing: unsafe extern "win64" fn(usize, u32, f32) -> u32 = game().function(0x1_402a_64c0);
                        mixing(palette.address(), u32::from_le_bytes(bytes), strength)
                    };
                    let mut person = Person { race: Some(Link::new(race.id)), ..Person::default() };
                    person.stats.flags = sex as u32;
                    // No number of the race, so that the bytes count.
                    let look = TintLook::Palette(bytes, u16::MAX);
                    person.looks.tints = vec![Tint { id: choice.id, strength: percent, look }];
                    let layers = layers(&person, forms, |_| true);
                    let ours: Vec<_> = layers
                        .iter()
                        .filter(|layer| layer.mask == Some(file) && layer.strength == strength)
                        .filter_map(|layer| match layer.paint {
                            Some(Paint::Color { mixing, .. }) => Some(mixing as u32),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(ours, [theirs], "{file} with {bytes:?} and {percent} %");
                    kinds[theirs as usize] += 1;
                }
            }
        }
    }
    println!("colors by their mixing: {kinds:?}");
    assert!(kinds.iter().sum::<u32>() > 1000);
}

/// The parts that the game finds for somebody, as `TESNPC::GenerateFlattenedHeadPartArray` gives them.
fn parts_of_game(person: &Person, forms: &Forms) -> Vec<Link<HeadPart>> {
    const PERSON: u8 = 0x2d;
    let mut objects: BTreeMap<Link<HeadPart>, Box<Memory>> = BTreeMap::new();
    let race = &forms.get(person.race.unwrap()).unwrap().data;
    let sex = person.stats.flags & PersonStats::IS_FEMALE;
    let of_race = race.heads[sex as usize].parts.iter().map(|part| Link::new(part.id)).collect::<Vec<Link<HeadPart>>>();
    let own: Vec<_> = person.looks.head_parts.iter().flatten().copied().collect();
    let mut left: Vec<_> = own.iter().chain(&of_race).copied().collect();
    while let Some(part) = left.pop() {
        if let Some(form) = forms.get(part).filter(|_| !objects.contains_key(&part)) {
            let mut memory = Memory::new();
            memory.set(0x74, form.data.kind);
            objects.insert(part, memory);
            left.extend(form.data.extra_parts.iter().flatten());
        }
    }
    let addresses = |parts: &mut dyn Iterator<Item = Link<HeadPart>>, objects: &BTreeMap<_, Box<Memory>>| {
        parts.map(|part| objects.get(&part).map_or(0, |part| part.address())).collect::<Vec<_>>()
    };
    let mut lists = Vec::new();
    for part in objects.keys().copied().collect::<Vec<_>>() {
        let extra = addresses(&mut forms.get(part).unwrap().data.extra_parts.iter().flatten().copied(), &objects);
        let (count, extra) = (extra.len() as u32, list(&extra));
        let object = objects.get_mut(&part).unwrap();
        object.set(0x78, extra.address());
        object.set(0x88, count);
        lists.push(extra);
    }
    let [own, of_race] = [own, of_race].map(|parts| addresses(&mut parts.into_iter(), &objects));
    let (own_list, race_list) = (list(&own), list(&of_race));
    let (mut race_parts, mut face, mut race, mut object) = (Memory::new(), Memory::new(), Memory::new(), Memory::new());
    race_parts.set(0, race_list.address());
    race_parts.set(0x10, of_race.len() as u32);
    face.set(0x30, race_parts.address());
    race.set(0x698 + sex as usize * 8, face.address());
    object.set(0x1a, PERSON);
    object.set(0x70, person.stats.flags);
    object.set(0x1b8, race.address());
    object.set(0x2d0, own_list.address());
    object.set(0x2e8, own.len() as u8);
    let (mut found, places) = (Memory::new(), Memory::new());
    // A list with room for what there can be.
    found.set(0x8, places.address());
    found.set(0x10, 0x100_u32);
    let flatten: unsafe extern "win64" fn(usize, usize);
    // SAFETY: the signature of the original, which only reads these fields, and adds to the list.
    unsafe {
        flatten = game().function(0x1_405b_9050);
        flatten(object.address(), found.address());
    }
    let count: u32 = found.get(0x18);
    let found = (0..count as usize).map(|place| places.get::<usize>(place * 8));
    found.map(|found| *objects.iter().find(|(_, object)| object.address() == found).unwrap().0).collect()
}

fn same_parts(person: &Person, forms: &Forms) {
    let ours: Vec<_> = parts(person, forms).iter().map(|part| Link::new(part.id)).collect();
    assert_eq!(ours, parts_of_game(person, forms));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_parts_are_chosen() {
    let forms = &owned().forms;
    let people: Vec<_> = people_with_own_faces();
    for person in &people {
        same_parts(&person.data, forms);
    }
    // People with parts that do not go together.
    let all: Vec<_> = forms.head_parts.iter().map(|part| Link::new(part.id)).collect();
    let mut number = 1_usize;
    let mut next = |count: usize| {
        number = number.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (number >> 33) % count
    };
    for _ in 0..3000 {
        let mut person = people[next(people.len())].data.clone();
        person.looks.head_parts = (0..next(12)).map(|_| Some(all[next(all.len())])).collect();
        same_parts(&person, forms);
    }
}

/// A bone as the game has it, with three rows, each with a place more.
fn rows(memory: &Memory, at: usize) -> Mat3 {
    let rows: [[f32; 4]; 3] = memory.get(at);
    Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]))
}

fn shapes(size: f32) -> impl Strategy<Value = BoneShape> {
    let axes = move || prop::array::uniform3(-size..size);
    (axes(), axes(), axes()).prop_map(|(position, rotation, scale)| BoneShape { position, rotation, scale })
}

fn set_shape(memory: &mut Memory, at: usize, shape: &BoneShape) {
    memory.set(at, [shape.position, shape.rotation, shape.scale]);
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn sliders_move_bones_as_far(least in shapes(20.0), most in shapes(20.0), sliders in shapes(1.0), strength in 0.0f32..2.0) {
        let mut memory = Memory::new();
        set_shape(&mut memory, 0x40, &least);
        set_shape(&mut memory, 0x64, &most);
        set_shape(&mut memory, 0x100, &sliders);
        let start = memory.address();
        // SAFETY: the signature of `TransformMinMax::CalcWeightedTransform`, which reads two and writes one of these.
        unsafe {
            let calculate: unsafe extern "win64" fn(usize, usize, usize, f32) = game().function(0x1_402a_3300);
            calculate(start + 0x40, start + 0x200, start + 0x100, strength);
        }
        let [position, angles, size]: [[f32; 3]; 3] = memory.get(0x200);
        let ours = RegionBone { name: Name::new("bone"), least, most }.change(&sliders, strength);
        // The order of the factors differs.
        prop_assert!(ours.position.abs_diff_eq(position.into(), 1e-5), "{ours:?} and {position:?}");
        prop_assert!(ours.angles.abs_diff_eq(angles.into(), 1e-6), "{ours:?} and {angles:?}");
        prop_assert!(ours.size.abs_diff_eq(size.into(), 1e-5), "{ours:?} and {size:?}");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn bones_are_turned_and_made_larger_as_in_the_game(
        turn in (-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0, 0.125f32..1.0),
        place in prop::array::uniform3(-100.0f32..100.0),
        change in shapes(0.75),
    ) {
        /// What `TESNPC::CalcFacialBoneTransform` would give, whose place is at the start of the person here.
        unsafe extern "win64" fn give_change(person: *const [f32; 9], result: *mut [f32; 9], _: usize) {
            // SAFETY: the caller below gives a person with these numbers, and the game a place for them.
            unsafe { *result = *person };
        }
        let (x, y, z, w) = turn;
        let place = Transform {
            rotation: Mat3::from_quat(Quat::from_xyzw(x, y, z, w).normalize()),
            translation: place.into(),
            scale: 1.0,
        };
        let (mut person, mut bone) = (Memory::new(), Memory::new());
        set_shape(&mut person, 0, &change);
        bone.set_transform(0x30, &place);
        let mut game = game();
        // SAFETY: both have this signature. `TESNPC::MorphFaceBone` reads the name and the place of the bone, and keeps the
        // place that it had before beside it.
        unsafe {
            let name: unsafe extern "win64" fn(usize, *const u8) -> usize = game.function(0x1_41b4_1d40);
            name(bone.address() + 0x10, c"skin_bone_C_Chin".as_ptr().cast());
            game.with_replaced(0x1_405b_4ad0, give_change as *const _, |game| {
                let morph: unsafe extern "win64" fn(usize, usize, bool) = game.function(0x1_405c_09b0);
                morph(person.address(), bone.address(), false);
            });
        }
        let BoneShape { position, rotation, scale } = change;
        let ours = BoneChange { position: position.into(), angles: rotation.into(), size: scale.into() }.applied_to(&place);
        prop_assert!(ours.rotation.abs_diff_eq(rows(&bone, 0x30), 2e-6), "{ours:?} and {}", rows(&bone, 0x30));
        let there: [f32; 3] = bone.get(0x60);
        prop_assert!(ours.translation.abs_diff_eq(there.into(), 2e-5), "{ours:?} and {there:?}");
    }
}

/// A file that the game reads from memory: its functions, the content, and how far it has come.
#[repr(C)]
struct MemoryFile<'a> {
    functions: *const [usize; 16],
    rest: [usize; 16],
    data: &'a [u8],
}

/// Stands for `FutBinaryFileC::read`.
unsafe extern "win64" fn read_file(file: *mut MemoryFile<'_>, to: *mut u8, size: u32, count: u32) -> bool {
    // SAFETY: the test gives one of these, and the game a place for so many bytes.
    unsafe {
        let Some((read, rest)) = (*file).data.split_at_checked(size as usize * count as usize) else { return false };
        to.copy_from_nonoverlapping(read.as_ptr(), read.len());
        (*file).data = rest;
    }
    true
}

/// Stands for `FutBinaryFileC::readHeader`, which has looked at the first eight letters already.
unsafe extern "win64" fn read_header(file: *mut MemoryFile<'_>, to: *mut u8, size: u32, count: u32) -> bool {
    // SAFETY: as above.
    unsafe {
        let data = (*file).data;
        (*file).data = &data[8..];
        read_file(file, to, size, count)
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn shapes_of_faces_change_as_in_the_game() {
    const SIZE_OF_MORPH: usize = 0x38;
    let checked = Mutex::new(0);
    data::check_archived("chargen.tri", |entry, contents| {
        let ours = FaceShape::read(&contents).map_err(|error| error.to_string())?;
        let game = game();
        let mut functions = [0; 16];
        functions[6] = read_header as *const () as usize;
        functions[8] = read_file as *const () as usize;
        // A shape with fewer corners than the file, and one with more.
        for count in [ours.vertices.len() * 2 / 3, ours.vertices.len() + 6] {
            let mut file = MemoryFile { functions: &functions, rest: [0; 16], data: &contents };
            let mut memory = Memory::new();
            // SAFETY: the signature of `fffReadTriFile`, which uses only these two functions, and fills the lists.
            let is_read = unsafe {
                let read: unsafe extern "win64" fn(*mut MemoryFile<'_>, usize, u32) -> bool =
                    game.function(0x1_4293_4c40);
                read(&mut file, memory.address(), count as u32)
            };
            assert!(is_read, "the game cannot read {}", data::path_of(entry));
            let (morphs, number): (usize, u32) = (memory.get(0), memory.get(0x10));
            assert_eq!(number as usize, ours.morphs.len());
            memory.set(0x18, 0_u64);
            for (place, morph) in ours.morphs.iter().enumerate() {
                let strength = [1.0, -1.0, 0.37, -0.08, 0.0][place % 5];
                let start = |corner: usize| ours.vertices.get(corner).copied().unwrap_or(Vec3::splat(corner as f32));
                let mut positions: Vec<Vec3> = (0..count).map(start).collect();
                let mut theirs: Vec<[f32; 3]> = positions.iter().map(|position| position.to_array()).collect();
                // SAFETY: the signature of `ApplyDifferentialMorph`. The list has so many of these.
                unsafe {
                    let apply: unsafe extern "win64" fn(usize, f32, *mut [f32; 3], u32) = game.function(0x1_4068_2a90);
                    apply(morphs + place * SIZE_OF_MORPH, strength, theirs.as_mut_ptr(), count as u32);
                }
                let is_first = ours.morphs.iter().position(|other| other.name == morph.name) == Some(place);
                if !is_first {
                    continue;
                }
                apply_change(&mut positions, &ours, Name::new(&morph.name), strength);
                for (corner, (ours, theirs)) in positions.iter().zip(&theirs).enumerate() {
                    let theirs = Vec3::from(*theirs);
                    if *ours != theirs {
                        return Err(format!("{}, corner {corner} of {count}: {ours} and {theirs}", morph.name));
                    }
                }
                *checked.lock().unwrap() += 1;
            }
        }
        Ok(())
    });
    assert!(*checked.lock().unwrap() >= 1000, "only {} changes", checked.lock().unwrap());
}

/// A shape of the game that can only hide, and that has the groups of triangles of a mesh.
struct GameShape {
    shape: Box<Memory>,
    groups: Box<Memory>,
    /// What the two above lead to.
    _others: [Box<Memory>; 5],
}

impl GameShape {
    const IS_HIDDEN: usize = 0x108;
    const GROUPS: usize = 0x200;
    const SIZE_OF_GROUP: usize = 20;

    fn new(segments: Option<&Segments>) -> Self {
        unsafe extern "win64" fn itself(shape: usize) -> usize {
            shape
        }
        unsafe extern "win64" fn groups(shape: *const Memory) -> usize {
            // SAFETY: the game has the address from the test, which keeps the shape.
            unsafe { (*shape).get(GameShape::GROUPS) }
        }
        unsafe extern "win64" fn hide(shape: *mut Memory, is_hidden: bool) {
            // SAFETY: as above.
            unsafe { (*shape).set(GameShape::IS_HIDDEN, u32::from(is_hidden)) };
        }
        let [mut shape, mut groups_there, mut functions, mut shared, mut list, mut tops, mut uses] =
            std::array::from_fn(|_| Memory::new());
        // `IsGeometry`, `SetAppCulled` and `GetSegmentData`.
        functions.set(0x40, itself as *const () as usize);
        functions.set(0x168, hide as *const () as usize);
        functions.set(0x1d8, groups as *const () as usize);
        shape.set(0, functions.address());
        if let Some(segments) = segments.filter(|segments| !segments.tops.is_empty()) {
            for (place, (segment, of)) in segments.segments.iter().zip(&segments.uses).enumerate() {
                let numbers = [segment.start, segment.triangles, segment.parent, segment.parts];
                list.set(place * Self::SIZE_OF_GROUP, numbers);
                uses.set(place * 40, of.slot);
            }
            segments.tops.iter().enumerate().for_each(|(place, top)| tops.set(place * 4, *top));
            shared.set(0x18, [tops.address(), uses.address()]);
            groups_there.set(0x10, [shared.address(), list.address()]);
            groups_there.set(0x2c, segments.tops.len() as u32);
            groups_there.set(0x38, u32::MAX);
            shape.set(Self::GROUPS, groups_there.address());
        }
        Self { shape, groups: groups_there, _others: [functions, shared, list, tops, uses] }
    }

    /// Lets the game hide or show what something on a place of the body covers.
    fn hide_or_show(&self, place: i32, is_covered: bool) {
        // SAFETY: the signature of `HideShowHair`, which calls the functions above and counts in the groups.
        unsafe {
            let hide: unsafe extern "win64" fn(usize, u32, bool) = game().function(0x1_405a_e640);
            hide(self.shape.address(), place as u32, is_covered);
        }
    }

    fn is_hidden(&self) -> bool {
        self.shape.get::<u32>(Self::IS_HIDDEN) != 0
    }

    /// Whether one sees a group that is a part of another one.
    fn shows(&self, top: u32, part: u32) -> bool {
        // SAFETY: the signature of `BSGeometrySegmentData::GetSegmentEnabled`, which only reads.
        unsafe {
            let is_shown: unsafe extern "win64" fn(usize, u32, u32) -> bool = game().function(0x1_41b9_d650);
            is_shown(self.groups.address(), top, part)
        }
    }
}

/// The triangles of a shape that the game still draws.
fn triangles_left(shape: &GameShape, segmented: &SegmentedTriShape) -> Vec<[u16; 3]> {
    let Segments { segments, tops, .. } = &segmented.segments;
    let parts = tops.iter().zip(0..).flat_map(|(&first, top)| {
        (0..segments[first as usize].parts).map(move |part| (top, part, (first + 1 + part) as usize))
    });
    let hidden: Vec<_> = parts.filter(|&(top, part, _)| !shape.shows(top, part)).map(|(.., number)| number).collect();
    let is_left = |number: usize| {
        !hidden.iter().any(|&group| {
            let start = segments[group].start as usize / 3;
            (start..start + segments[group].triangles as usize).contains(&number)
        })
    };
    let triangles = segmented.shape.triangles.iter().enumerate();
    triangles.filter(|(number, _)| is_left(*number)).map(|(_, triangle)| *triangle).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn hats_hide_the_same_hair() {
    const HAIR: u32 = 3;
    const BEARD: u32 = 4;
    const HIDDEN: u32 = 1;
    let Owned { forms, files, .. } = owned();
    let human = forms.named(Name::new("HumanRace")).and_then(|race| forms.races.get(race)).unwrap();
    let RaceNumbers { hair, beard, .. } = human.data.numbers;
    let mut person = Person { race: Some(Link::new(human.id)), ..Person::default() };
    let (mut with_groups, mut whole) = (0, 0);
    for part in &forms.head_parts {
        let places = match part.data.kind {
            HAIR => vec![hair, hair + 1],
            BEARD => vec![beard],
            _ => continue,
        };
        let Some(path) = &part.data.model.model.path else { continue };
        // The archives of add-ons can be missing.
        let Ok(contents) = files.read(&format!(r"Meshes\{path}")) else { continue };
        let mut before = Nif::read(&contents).unwrap();
        for block in &mut before.blocks {
            match block {
                Block::BSSubIndexTriShape(segmented) => {
                    segmented.shape.geometry.placed.object.name = part.name.unwrap();
                }
                Block::BSTriShape(shape) => shape.geometry.placed.object.name = part.name.unwrap(),
                _ => {}
            }
        }
        person.looks.head_parts = vec![Some(Link::new(part.id))];
        for covered in 0..1_u32 << places.len() {
            let covers = places.iter().enumerate().map(|(number, place)| (*place, covered >> number & 1 != 0));
            let covers: Vec<_> = covers.collect();
            let bits = covers.iter().filter(|(_, is_covered)| *is_covered).map(|(place, _)| 1_u32 << place).sum();
            let mut ours = before.clone();
            hide_covered(&mut ours, &person, forms, bits);
            for (ours, before) in ours.blocks.iter().zip(&before.blocks) {
                let (Some(ours), Some(shape)) = (ours.shape(), before.shape()) else { continue };
                let segmented = match before {
                    Block::BSSubIndexTriShape(segmented) => Some(segmented),
                    _ => None,
                };
                let theirs = GameShape::new(segmented.map(|segmented| &segmented.segments));
                covers.iter().for_each(|&(place, is_covered)| theirs.hide_or_show(place, is_covered));
                let left = segmented.map_or(shape.triangles.clone(), |segmented| triangles_left(&theirs, segmented));
                assert_eq!(ours.geometry.placed.flags & HIDDEN != 0, theirs.is_hidden(), "{path} with {covered:b}");
                assert!(left == ours.triangles, "{path} with {covered:b}: {}, {}", left.len(), ours.triangles.len());
                with_groups += usize::from(left.len() < shape.triangles.len());
                whole += usize::from(theirs.is_hidden());
            }
        }
    }
    assert!(with_groups > 100 && whole > 0, "{with_groups} and {whole}");
}

/// Waits for something that `wgpu` has ready at once.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return value;
        }
    }
}

/// How many points a made-up face has on each side, and how many layers.
const SIDE: u32 = 32;
const LAYERS: u32 = 10;
/// The size of the made-up texture with the colors of hair.
const HAIR: [u32; 2] = [16, 8];

/// The game's shader for faces, with made-up pictures for each layer.
struct FaceShader {
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
    bindings: Vec<f4_render::shader::Binding>,
    /// The pictures: masks, colors, where it faces and how it shines, for each layer, and the colors of hair.
    pictures: [Vec<[u8; 4]>; 5],
}

impl FaceShader {
    fn new() -> Self {
        /// Draws one triangle over everything.
        const EVERYWHERE: &str = "@vertex fn main(@builtin(vertex_index) n: u32) -> @builtin(position) vec4<f32> {
            return vec4(f32(n & 1u) * 4.0 - 1.0, f32(n >> 1u) * 4.0 - 1.0, 0.0, 1.0);
        }";
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapter = wait(instance.request_adapter(&RequestAdapterOptions::default())).unwrap();
        let descriptor = DeviceDescriptor { required_limits: adapter.limits(), ..DeviceDescriptor::default() };
        let (device, queue) = wait(adapter.request_device(&descriptor)).unwrap();
        let file = owned().files.read(r"ShadersFX\Shaders011.fxp").unwrap();
        let groups = read_shaders(&file).unwrap();
        // It is the only one that gives three pictures and reads four lists of them.
        let translations = groups.iter().filter(|group| group.pixel.len() == 1).filter_map(|group| {
            let program = Program::read(group.pixel[0].code).ok().filter(|program| program.outputs.len() == 3)?;
            let translation = translate(&program, 0).ok()?;
            let lists = translation
                .bindings
                .iter()
                .filter(|binding| matches!(binding.kind, BindingKind::Texture { dimension: Dimension::D2Array, .. }));
            (lists.count() == 4).then_some(translation)
        });
        let [translation] = translations.collect::<Vec<_>>().try_into().ok().unwrap();
        let module = |source: &str| {
            device.create_shader_module(ShaderModuleDescriptor {
                label: None,
                source: ShaderSource::Wgsl(source.to_owned().into()),
            })
        };
        let (corners, points) = (module(EVERYWHERE), module(&translation.source));
        let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(Stage::Pixel)).collect();
        let nothing = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &[] });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&nothing), Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let target =
            Some(ColorTargetState { format: TextureFormat::Rgba32Float, blend: None, write_mask: ColorWrites::ALL });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &corners,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &points,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[target.clone(), target.clone(), target],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let mut number = 7_u32;
        let mut pixels = |count: u32| {
            let pixel = |_| {
                number = number.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
                // Also the darkest and the lightest one.
                [0, 8, 16, 24].map(|shift| match (number >> shift) as u8 {
                    ..8 => 0,
                    248.. => 255,
                    byte => byte,
                })
            };
            (0..count).map(pixel).collect::<Vec<_>>()
        };
        let pictures =
            std::array::from_fn(|place| pixels(if place == 4 { HAIR[0] * HAIR[1] } else { SIDE * SIDE * LAYERS }));
        Self { device, queue, pipeline, layout, bindings: translation.bindings, pictures }
    }

    fn picture(&self, place: usize) -> TextureView {
        let (size, layers) = if place == 4 { (HAIR, 1) } else { ([SIDE; 2], LAYERS) };
        let descriptor = TextureDescriptor {
            label: None,
            size: Extent3d { width: size[0], height: size[1], depth_or_array_layers: layers },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let data = self.pictures[place].as_flattened();
        let texture =
            self.device.create_texture_with_data(&self.queue, &descriptor, TextureDataOrder::LayerMajor, data);
        let dimension = if place == 4 { TextureViewDimension::D2 } else { TextureViewDimension::D2Array };
        texture.create_view(&TextureViewDescriptor { dimension: Some(dimension), ..TextureViewDescriptor::default() })
    }

    /// What the shader gives for layers with these flags, colors and strengths.
    fn run(&self, layers: &[(u32, [f32; 4], f32)]) -> [Vec<[f32; 4]>; 3] {
        /// Where the strengths and the numbers of the pictures are behind the flags and colors, as the game has them.
        const MOST: usize = 128;
        let mut numbers = vec![0_u32; MOST * 10];
        for (place, (flags, color, strength)) in layers.iter().enumerate() {
            numbers[place] = *flags;
            numbers[MOST + place * 4..][..4].copy_from_slice(&color.map(f32::to_bits));
            numbers[MOST * 5 + place] = strength.to_bits();
            numbers[MOST * 6 + place * 4..][..4].fill(place as u32);
        }
        let buffer = |numbers: &[u32]| {
            let bytes: Vec<u8> = numbers.iter().flat_map(|number| number.to_ne_bytes()).collect();
            let descriptor = util::BufferInitDescriptor { label: None, contents: &bytes, usage: BufferUsages::UNIFORM };
            self.device.create_buffer_init(&descriptor)
        };
        let (sizes, numbers) = (buffer(&[layers.len() as u32, SIDE, SIDE, 0]), buffer(&numbers));
        let pictures: [_; 5] = std::array::from_fn(|place| self.picture(place));
        let entry = |binding: &f4_render::shader::Binding| BindGroupEntry {
            binding: binding.number,
            resource: match binding.kind {
                BindingKind::Constants(_) if binding.slot == 2 => sizes.as_entire_binding(),
                BindingKind::Constants(_) => numbers.as_entire_binding(),
                _ => BindingResource::TextureView(&pictures[binding.slot as usize]),
            },
        };
        let entries: Vec<_> = self.bindings.iter().map(entry).collect();
        let group = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &entries,
        });
        let size = Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 };
        let targets: [_; 3] = std::array::from_fn(|_| {
            self.device.create_texture(&TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba32Float,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        });
        let views = targets.each_ref().map(|target| target.create_view(&TextureViewDescriptor::default()));
        let attachments = views.each_ref().map(|view| {
            let ops = Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store };
            Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops })
        });
        let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &attachments,
                ..RenderPassDescriptor::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        let row = SIDE * 16;
        let results = targets.each_ref().map(|target| {
            let result = self.device.create_buffer(&BufferDescriptor {
                label: None,
                size: u64::from(row * SIDE),
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                TexelCopyBufferInfo { buffer: &result, layout },
                size,
            );
            result
        });
        self.queue.submit([encoder.finish()]);
        results.map(|result| {
            result.slice(..).map_async(MapMode::Read, Result::unwrap);
            self.device.poll(PollType::wait_indefinitely()).unwrap();
            let bytes = result.slice(..).get_mapped_range().unwrap().to_vec();
            let numbers: Vec<f32> = bytes.as_chunks().0.iter().map(|&bytes| f32::from_ne_bytes(bytes)).collect();
            numbers.as_chunks().0.to_vec()
        })
    }

    fn sample(&self, layer: usize, point: usize) -> Sample {
        let at = layer * (SIDE * SIDE) as usize + point;
        let [mask, color, normal, shine] =
            std::array::from_fn(|place| self.pictures[place][at].map(|byte| f32::from(byte) / 255.0));
        Sample {
            mask: mask[0],
            color: Vec3::new(color[0], color[1], color[2]),
            alpha: color[3],
            normal: Vec2::new(normal[0], normal[1]),
            shine: Vec2::new(shine[0], shine[1]),
        }
    }

    /// The color of hair at a place, for which the shader has no neighbors. There is nothing past the end.
    fn hair(&self, shade: f32, line: f32) -> Vec3 {
        let [x, y] = [shade * HAIR[0] as f32, line * HAIR[1] as f32].map(|place| place as usize);
        if x >= HAIR[0] as usize || y >= HAIR[1] as usize {
            return Vec3::ZERO;
        }
        let [red, green, blue, _] = self.pictures[4][y * HAIR[0] as usize + x].map(|byte| f32::from(byte) / 255.0);
        Vec3::new(red, green, blue)
    }
}

/// The flags that the game gives to a layer, and its color.
fn flags(layer: &Layer<'_>) -> (u32, [f32; 4], f32) {
    let of_mixing = |mixing| match mixing {
        Mixing::Cover => 0x80,
        Mixing::Multiply => 0x100,
        Mixing::Overlay => 0x200,
        Mixing::SoftLight => 0x400,
        Mixing::HardLight => 0x800,
    };
    let (paint, color) = match layer.paint {
        None => (0, [0.0; 4]),
        Some(Paint::Picture { mixing, keeps_alpha, .. }) => {
            (2 | of_mixing(mixing) | if keeps_alpha { 0x40 } else { 0 }, [0.0; 4])
        }
        Some(Paint::Hair { line, .. }) => (2 | 0x20, [line.unwrap_or(f32::MAX), 0.0, 0.0, 0.0]),
        Some(Paint::Color { color, mixing }) => (0x10 | of_mixing(mixing), color.extend(1.0).to_array()),
    };
    let others = [(layer.mask, 1), (layer.normal, 4), (layer.shine, 8)];
    let others: u32 = others.iter().filter(|(file, _)| file.is_some()).map(|(_, flag)| flag).sum();
    (paint | others, color, layer.strength)
}

fn made_up_layers() -> impl Strategy<Value = Vec<Layer<'static>>> {
    let mixing = prop::sample::select(vec![
        Mixing::Cover,
        Mixing::Multiply,
        Mixing::Overlay,
        Mixing::SoftLight,
        Mixing::HardLight,
    ]);
    let file = || any::<bool>().prop_map(|is_there| is_there.then_some("picture"));
    let paint = (0..4, mixing, any::<bool>(), prop::array::uniform3(0.0f32..1.0), 0.0f32..1.0);
    let paint = paint.prop_map(|(kind, mixing, keeps_alpha, color, line)| match kind {
        0 => None,
        1 => Some(Paint::Picture { file: "picture", mixing, keeps_alpha }),
        2 => Some(Paint::Hair { file: "picture", line: Some(line).filter(|line| *line > 0.1) }),
        _ => Some(Paint::Color { color: color.into(), mixing }),
    });
    let layer = (file(), 0.0f32..1.0, paint, file(), file());
    let layer = layer.prop_map(|(mask, strength, paint, normal, shine)| Layer { mask, strength, paint, normal, shine });
    prop::collection::vec(layer, 1..=LAYERS as usize)
}

#[test]
#[ignore = "needs the game's files"]
fn layers_are_mixed_as_by_the_games_shader() {
    let shader = FaceShader::new();
    let mut runner = TestRunner::new(ProptestConfig { cases: 60, failure_persistence: None, ..Default::default() });
    let result = runner.run(&made_up_layers(), |layers| {
        let [colors, normals, shines] = shader.run(&layers.iter().map(flags).collect::<Vec<_>>());
        for point in 0..(SIDE * SIDE) as usize {
            let mut ours = Point::default();
            for (number, layer) in layers.iter().enumerate() {
                let sample = shader.sample(number, point);
                ours = layer.paint_over(ours, &sample, number == 0, |shade, line| shader.hair(shade, line));
            }
            let color = ours.color_in_file().extend(ours.alpha).to_array();
            let normal = [ours.normal.x, ours.normal.y, 0.0, 1.0];
            let shine = [ours.shine.x, ours.shine.y, 0.0, 1.0];
            for (ours, theirs) in [(color, colors[point]), (normal, normals[point]), (shine, shines[point])] {
                // Roots and powers are not exact on graphics cards.
                let is_same = ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() < 2e-3);
                prop_assert!(is_same, "point {point}: {ours:?} and {theirs:?}");
            }
        }
        Ok(())
    });
    result.unwrap();
}
